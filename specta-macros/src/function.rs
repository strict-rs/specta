//! Function metadata and path-based lookup for reflected Rust functions.
//!
//! The attribute sees the argument names and documentation. Only the lookup site knows which concrete types replace the generic parameters. Passing the function to its companion as a function pointer lets Rust infer those types without calling it.

use inflector::Inflector;
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, format_ident, quote};
use syn::{
    Error, FnArg, Ident, ItemFn, LitStr, Pat, Path, Result, ReturnType, Token,
    parse::{ParseStream, Parser},
    punctuated::Punctuated,
};

use crate::derive::{
    RenameRule,
    attr::{RustCAttr, unraw_raw_ident},
};

fn companion(name: &Ident) -> Ident {
    format_ident!("__specta_fn_{}", name)
}

/// In `api::get::<User>`, the arguments belong to `get`. Its companion lives in the same module and infers its own arguments from the concrete function pointer.
fn lookup(function: Path, types: &Ident) -> Result<TokenStream> {
    let mut path = function.clone();
    let Some(last) = path.segments.last_mut() else {
        return Err(Error::new_spanned(function, "expected a function path"));
    };
    last.ident = companion(&last.ident);
    last.arguments = syn::PathArguments::None;
    Ok(quote!(#path(#function, #types)))
}

pub(crate) fn single(function: Path) -> Result<TokenStream> {
    let types = Ident::new("types", Span::mixed_site());
    let signature = lookup(function, &types)?;
    Ok(quote! {
        (|#types: &mut ::specta::Types| #signature)
            as fn(&mut ::specta::Types) -> ::specta::datatype::Function
    })
}

pub(crate) fn collect(input: TokenStream) -> Result<TokenStream> {
    let parse = |input: ParseStream<'_>| {
        // An empty collection also accepts a lone trailing comma.
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            return Ok(Punctuated::new());
        }
        Punctuated::<Path, Token![,]>::parse_terminated(input)
    };
    let types = Ident::new("types", Span::mixed_site());
    let signatures = parse
        .parse2(input)?
        .into_iter()
        .map(|function| lookup(function, &types))
        .collect::<Result<Vec<_>>>()?;
    Ok(quote! {
        (|#types: &mut ::specta::Types| ::std::vec![#(#signatures),*])
            as fn(&mut ::specta::Types) -> ::std::vec::Vec<::specta::datatype::Function>
    })
}

fn argument_name(input: &FnArg) -> Result<String> {
    let FnArg::Typed(argument) = input else {
        return Err(Error::new_spanned(
            input,
            "functions with `#[specta]` cannot take 'self'",
        ));
    };
    let tokens = match argument.pat.as_ref() {
        Pat::Ident(pattern) => return Ok(unraw_raw_ident(&pattern.ident)),
        Pat::Macro(pattern) => Some(pattern.mac.tokens.clone()),
        Pat::Struct(pattern) => Some(pattern.path.to_token_stream()),
        Pat::Slice(pattern) => pattern.attrs.first().map(ToTokens::to_token_stream),
        Pat::Tuple(pattern) => pattern.elems.first().map(ToTokens::to_token_stream),
        _ => None,
    }
    .ok_or_else(|| {
        Error::new_spanned(
            input,
            "functions with `#[specta]` must take named arguments",
        )
    })?;
    let label = tokens.to_string();
    Ok(label.strip_prefix("r#").unwrap_or(&label).to_owned())
}

struct Names {
    function: String,
    arguments: Vec<String>,
}

impl Names {
    /// Resolve names from the Rust signature and Specta's own options. Another attribute may use the same option names with a different grammar or apply them only to the arguments.
    fn parse(args: TokenStream, sig: &syn::Signature) -> Result<Self> {
        let mut rename = None;
        let mut rule = None;
        syn::meta::parser(|meta| {
            if meta.path.is_ident("rename") {
                rename = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("rename_all") {
                let literal = meta.value()?.parse::<LitStr>()?;
                let spelling = literal.value();
                rule = Some(RenameRule::from_spelling(&spelling).ok_or_else(|| {
                    Error::new(
                        literal.span(),
                        format!("specta: unsupported rename rule `{spelling}`"),
                    )
                })?);
            } else {
                return Err(meta.error("unsupported function attribute"));
            }
            Ok(())
        })
        .parse2(args)?;

        let apply = |name: String| match rule {
            None => name,
            Some(RenameRule::Lower) => name.to_lowercase(),
            Some(RenameRule::Upper) => name.to_uppercase(),
            Some(RenameRule::Pascal) => name.to_pascal_case(),
            Some(RenameRule::Camel) => name.to_camel_case(),
            Some(RenameRule::Snake) => name.to_snake_case(),
            Some(RenameRule::ScreamingSnake) => name.to_screaming_snake_case(),
            Some(RenameRule::Kebab) => name.to_kebab_case(),
            Some(RenameRule::ScreamingKebab) => name.to_kebab_case().to_uppercase(),
        };
        Ok(Self {
            function: rename.unwrap_or_else(|| apply(unraw_raw_ident(&sig.ident))),
            arguments: sig
                .inputs
                .iter()
                .map(|arg| argument_name(arg).map(apply))
                .collect::<Result<_>>()?,
        })
    }
}

pub(crate) fn expand(function: ItemFn, args: TokenStream) -> Result<TokenStream> {
    let sig = &function.sig;
    if matches!(sig.safety, syn::Safety::Unsafe(_))
        && sig
            .ident
            .to_string()
            .starts_with("__wasm_bindgen_generated")
    {
        return Err(Error::new_spanned(
            &sig.ident,
            "specta: You must apply the #[specta] macro before the #[wasm_bindgen] macro",
        ));
    }
    let Names {
        function: name,
        arguments: labels,
    } = Names::parse(args, sig)?;
    let parameters = (0..labels.len())
        .map(|i| format_ident!("__Arg{i}"))
        .collect::<Vec<_>>();
    let asyncness = sig.asyncness.is_some();
    let result = (!matches!(sig.output, ReturnType::Default)).then(|| quote! {
        signature.result = ::core::option::Option::Some(<__Result as ::specta::function::FunctionResult<__Marker>>::to_datatype(types));
    });
    let metadata = RustCAttr::from_syn_attrs(&function.attrs, &[])?;
    let docs = metadata.doc;
    let deprecated = match metadata.deprecated {
        None => quote!(::core::option::Option::None),
        Some(info) => {
            let option = |value: Option<std::borrow::Cow<'static, str>>| match value {
                Some(text) => {
                    quote!(::core::option::Option::Some(::std::borrow::Cow::Borrowed(#text)))
                }
                None => quote!(::core::option::Option::None),
            };
            let since = option(info.since);
            let note = option(info.note);
            quote!({
                let mut deprecated = ::specta::datatype::Deprecated::new();
                deprecated.since = #since;
                deprecated.note = #note;
                ::core::option::Option::Some(deprecated)
            })
        }
    };
    let visibility = &function.vis;
    let resolver = companion(&sig.ident);
    let documentation = format!(
        "Reflect [`{}`] without calling it. Use `specta::function::fn_datatype!` with the original function path to supply the concrete argument and result types.",
        sig.ident
    );
    // A `#[macro_export]` helper would put both `api::get` and `admin::get` at the crate root. Keep each resolver beside its function and give it the same visibility.
    Ok(quote! {
        #function

        #[doc = #documentation]
        #visibility fn #resolver<#(#parameters: ::specta::function::FunctionArg,)* __Result, __Marker>(
            _: fn(#(#parameters),*) -> __Result,
            types: &mut ::specta::Types,
        ) -> ::specta::datatype::Function
        where
            __Result: ::specta::function::FunctionResult<__Marker>,
        {
            let mut signature = ::specta::datatype::Function::new(#name);
            signature.asyncness = #asyncness;
            signature.docs = ::std::borrow::Cow::Borrowed(#docs);
            signature.deprecated = #deprecated;
            #(
                if let ::core::option::Option::Some(ty) = <#parameters as ::specta::function::FunctionArg>::to_datatype(types) {
                    signature.args.push((::std::borrow::Cow::Borrowed(#labels), ty));
                }
            )*
            #result
            signature
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::{Item, Visibility, parse_quote};

    // A later attribute must still receive the original function. Compare the resolver separately so an attribute cannot silently change the reflected signature.
    fn resolver(function: ItemFn, options: TokenStream) -> Result<ItemFn> {
        let expanded = syn::parse2::<syn::File>(expand(function.clone(), options)?)?;
        let [Item::Fn(original), Item::Fn(resolver)] = expanded.items.as_slice() else {
            return Err(Error::new_spanned(
                expanded,
                "expected the function and its resolver",
            ));
        };
        assert_eq!(original, &function);
        Ok(resolver.clone())
    }

    #[test]
    fn the_resolver_cannot_expose_a_private_or_restricted_function() -> Result<()> {
        for visibility in [Visibility::Inherited, parse_quote!(pub(super))] {
            let function = parse_quote!(#visibility fn get() {});
            assert_eq!(resolver(function, quote!())?.vis, visibility);
        }
        Ok(())
    }

    #[test]
    fn command_options_leave_the_reflected_signature_unchanged() -> Result<()> {
        let function: ItemFn = parse_quote!(
            fn load_data(my_arg: i32) {}
        );
        for options in [
            quote!(),
            quote!(rename = "read"),
            quote!(rename_all = "SCREAMING_SNAKE_CASE"),
        ] {
            let expected = resolver(function.clone(), options.clone())?;
            for attribute in [
                quote!(#[command(rename_all = "camelCase")]),
                quote!(#[tauri::command(async)]),
                quote!(#[tauri::command(async, rename_all = "camelCase")]),
                quote!(#[tauri::command(rename_all = "camelCase", async,)]),
                quote!(#[other::command(rename = "fetch", rename_all = "camelCase")]),
            ] {
                let annotated = parse_quote!(#attribute #function);
                assert_eq!(resolver(annotated, options.clone())?, expected);
            }
        }
        Ok(())
    }

    #[test]
    fn framework_syntax_is_left_to_the_owning_attribute() -> Result<()> {
        // A framework can accept tokens that are neither Rust metadata nor valid Specta options.
        for attribute in [
            quote!(#[other::command(GET => "/users/:id")]),
            quote!(#[command(async, rename_all = 1)]),
            quote!(#[command(async, rename_all = "invalid")]),
            quote!(#[command(async rename_all = "camelCase")]),
        ] {
            let item: ItemFn = parse_quote! {
                #attribute
                fn load_data() {}
            };
            resolver(item, quote!())?;
        }
        Ok(())
    }

    #[test]
    fn only_specta_options_select_and_validate_the_reflected_names() -> Result<()> {
        let item: ItemFn = parse_quote! {
            #[command(rename_all = "snake_case")]
            fn load_data(my_arg: i32) {}
        };
        let names = Names::parse(quote!(), &item.sig)?;
        assert_eq!(names.function, "load_data");
        assert_eq!(names.arguments, ["my_arg"]);
        let renamed = Names::parse(quote!(rename = "read"), &item.sig)?;
        assert_eq!(renamed.function, "read");
        assert_eq!(renamed.arguments, ["my_arg"]);
        let names = Names::parse(quote!(rename_all = "camelCase"), &item.sig)?;
        assert_eq!(names.function, "loadData");
        assert_eq!(names.arguments, ["myArg"]);
        for options in [
            quote!(rename_all = "invalid"),
            quote!(rename_all = 1),
            quote!(rename = "fetch" rename_all = "camelCase"),
            quote!(async),
        ] {
            assert!(expand(item.clone(), options).is_err());
        }
        Ok(())
    }

    #[test]
    fn function_metadata_uses_the_derive_parser() -> Result<()> {
        let item: ItemFn = parse_quote! {
            #[doc = "first"]
            #[deprecated(since = "1.2.3", note = "use load")]
            #[doc = "second"]
            #[wasm_bindgen]
            fn fetch() {}
        };
        let attrs = RustCAttr::from_syn_attrs(&item.attrs, &[])?;
        assert_eq!(attrs.doc, "first\nsecond");
        let deprecation = attrs.deprecated.as_ref();
        assert_eq!(deprecation.and_then(|d| d.since.as_deref()), Some("1.2.3"));
        assert_eq!(
            deprecation.and_then(|d| d.note.as_deref()),
            Some("use load")
        );
        assert!(expand(item, quote!()).is_ok());
        assert!(
            expand(
                parse_quote!(
                    #[deprecated(since = 1)]
                    fn fetch() {}
                ),
                quote!()
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn reject_receivers_unnamed_arguments_and_rewritten_wasm_wrappers() {
        for item in [
            parse_quote!(
                fn method(&self) {}
            ),
            parse_quote!(
                fn hidden(_: u8) {}
            ),
            parse_quote!(
                unsafe fn __wasm_bindgen_generated_call() {}
            ),
        ] {
            assert!(expand(item, quote!()).is_err());
        }
        assert!(
            expand(
                parse_quote!(
                    fn __wasm_bindgen_generated_call() {}
                ),
                quote!()
            )
            .is_ok()
        );
    }
}
