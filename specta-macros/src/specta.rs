// inspired by https://github.com/tauri-apps/tauri/blob/2901145c497299f033ba7120af5f2e7ead16c75a/core/tauri-macros/src/command/handler.rs

use inflector::Inflector;
use proc_macro2::TokenStream;
use quote::{ToTokens, format_ident, quote};
use syn::{FnArg, ItemFn, Pat, ReturnType, Visibility, parse};

use crate::{
    r#type::attr::deprecated_as_tokens,
    utils::{AttrExtract as _, format_fn_wrapper, parse_attrs, unraw_raw_ident},
};

/// Extract the exported label from the supported Rust parameter patterns.
fn argument_name(input: &FnArg) -> syn::Result<String> {
    let FnArg::Typed(argument) = input else {
        return Err(syn::Error::new_spanned(
            input,
            "functions with `#[specta]` cannot take 'self'",
        ));
    };
    let tokens = match argument.pat.as_ref() {
        Pat::Ident(identifier) => return Ok(unraw_raw_ident(&identifier.ident)),
        Pat::Macro(pattern) => Some(pattern.mac.tokens.clone()),
        Pat::Struct(record) => Some(record.path.to_token_stream()),
        Pat::Slice(slice) => slice.attrs.first().map(ToTokens::to_token_stream),
        Pat::Tuple(tuple) => tuple.elems.first().map(ToTokens::to_token_stream),
        _ => None,
    }
    .ok_or_else(|| {
        syn::Error::new_spanned(
            input,
            "functions with `#[specta]` must take named arguments",
        )
    })?;
    let label = tokens.to_string();
    Ok(label.strip_prefix("r#").unwrap_or(&label).to_owned())
}

/// Conventions that can be applied to function and argument names.
#[derive(Clone, Copy)]
enum RenameAllRule {
    /// Lowercase every character.
    Lowercase,
    /// Uppercase every character.
    Uppercase,
    /// Capitalize each word and remove separators.
    PascalCase,
    /// Lowercase the first word and capitalize the remaining words.
    CamelCase,
    /// Separate lowercase words with underscores.
    SnakeCase,
    /// Separate uppercase words with underscores.
    ScreamingSnakeCase,
    /// Separate lowercase words with hyphens.
    KebabCase,
    /// Separate uppercase words with hyphens.
    ScreamingKebabCase,
}

impl RenameAllRule {
    /// Parse a supported spelling, preserving the attribute span on error.
    fn parse(value: &str, span: proc_macro2::Span) -> syn::Result<Self> {
        match value {
            "lowercase" => Ok(Self::Lowercase),
            "UPPERCASE" => Ok(Self::Uppercase),
            "PascalCase" => Ok(Self::PascalCase),
            "camelCase" => Ok(Self::CamelCase),
            "snake_case" => Ok(Self::SnakeCase),
            "SCREAMING_SNAKE_CASE" => Ok(Self::ScreamingSnakeCase),
            "kebab-case" => Ok(Self::KebabCase),
            "SCREAMING-KEBAB-CASE" => Ok(Self::ScreamingKebabCase),
            _ => Err(syn::Error::new(
                span,
                "specta: unsupported rename rule. Expected one of lowercase, UPPERCASE, PascalCase, camelCase, snake_case, SCREAMING_SNAKE_CASE, kebab-case, SCREAMING-KEBAB-CASE",
            )),
        }
    }

    /// Apply the selected rule to one source identifier.
    fn apply(self, input: &str) -> String {
        match self {
            Self::Lowercase => input.to_lowercase(),
            Self::Uppercase => input.to_uppercase(),
            Self::PascalCase => input.to_pascal_case(),
            Self::CamelCase => input.to_camel_case(),
            Self::SnakeCase => input.to_snake_case(),
            Self::ScreamingSnakeCase => input.to_screaming_snake_case(),
            Self::KebabCase => input.to_kebab_case(),
            Self::ScreamingKebabCase => input.to_kebab_case().to_uppercase(),
        }
    }
}

/// Explicit names take precedence over the general casing rule.
struct FunctionNameAttrs {
    /// Replacement for the function name alone.
    rename: Option<String>,
    /// Rule for the function and every argument.
    rename_all: Option<RenameAllRule>,
}

/// Resolve the function attribute and supported command metadata together.
fn parse_name_attrs(
    attr: proc_macro::TokenStream,
    function: &ItemFn,
) -> syn::Result<FunctionNameAttrs> {
    let mut attrs = function.attrs.clone();
    let attr = TokenStream::from(attr);
    if !attr.is_empty() {
        let specta_attr: syn::Attribute = syn::parse_quote!(#[specta(#attr)]);
        attrs.push(specta_attr);
    }

    let mut attrs = parse_attrs(&attrs)?;

    let rename = attrs
        .extract("specta", "rename")
        .map(|attr| attr.parse_string())
        .transpose()?;

    let rename_all = attrs
        .extract("specta", "rename_all")
        .or_else(|| attrs.extract("command", "rename_all"))
        .map(|attr| RenameAllRule::parse(&attr.parse_string()?, attr.value_span()))
        .transpose()?;

    Ok(FunctionNameAttrs { rename, rename_all })
}

/// Emit the original function and a signature wrapper in its visibility scope.
pub(super) fn attribute(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> syn::Result<proc_macro::TokenStream> {
    let crate_ref = quote!(specta);
    let function = parse::<ItemFn>(item)?;
    let name_attrs = parse_name_attrs(attr, &function)?;
    let wrapper = format_fn_wrapper(&function.sig.ident);
    let implementation = format_ident!("__specta__impl__{}", function.sig.ident);

    // While using wasm_bindgen and Specta is rare, this should make the DX nicer.
    if matches!(function.sig.safety, syn::Safety::Unsafe(_))
        && function
            .sig
            .ident
            .to_string()
            .starts_with("__wasm_bindgen_generated")
    {
        return Err(syn::Error::new_spanned(
            function.sig.ident,
            "specta: You must apply the #[specta] macro before the #[wasm_bindgen] macro",
        ));
    }

    let visibility = &function.vis;
    let maybe_macro_export = match &visibility {
        Visibility::Public(_) => {
            quote!(#[macro_export])
        }
        _ => Default::default(),
    };

    let function_name = &function.sig.ident;
    let rename = |name: String| match name_attrs.rename_all {
        Some(rule) => rule.apply(&name),
        None => name,
    };
    let function_name_str = name_attrs
        .rename
        .unwrap_or_else(|| rename(unraw_raw_ident(function_name)));
    let function_asyncness = function.sig.asyncness.is_some();

    let arg_names = function
        .sig
        .inputs
        .iter()
        .map(|argument| argument_name(argument).map(rename))
        .collect::<syn::Result<Vec<_>>>()?;
    let arg_signatures = function.sig.inputs.iter().map(|_| quote!(_));

    let mut attrs = parse_attrs(&function.attrs)?;
    let common = crate::r#type::attr::RustCAttr::from_attrs(&mut attrs)?;

    let deprecated = if let Some(deprecated) = common.deprecated {
        let tokens = deprecated_as_tokens(deprecated);
        quote!(#tokens)
    } else {
        quote!(None)
    };
    let docs = common.doc;

    let no_return_type = matches!(function.sig.output, ReturnType::Default);

    Ok(quote! {
        #function

        #maybe_macro_export
        #[doc(hidden)]
        macro_rules! #implementation {
            // We take in `$function` from the invocation so we have `fn_name::<concrete_generics_types>`
            (@export_fn; $function:path) => {{
                use #crate_ref::datatype;
                fn export(types: &mut #crate_ref::Types) -> datatype::Function {
                    let function: fn(#(#arg_signatures),*) -> _ = $function;
                    #crate_ref::internal::get_fn_datatype(
                        function,
                        #function_asyncness,
                        #function_name_str.into(),
                        types,
                        &[#(#arg_names.into()),* ],
                        std::borrow::Cow::Borrowed(#docs),
                        #deprecated,
                        #no_return_type,
                    )
                }

                export
            }}
        }

        // Use one path-based lookup for both local and qualified invocations.
        // A distinct name keeps textual macro scope from bypassing the import.
        #visibility use #implementation as #wrapper;
    }
    .into())
}

#[cfg(test)]
mod tests {
    use proc_macro2::Span;
    use strict_test_support::{PredicateFailure, ensure_that};

    use super::RenameAllRule;

    #[test]
    fn snake_case_converts_mixed_case_inputs_and_rejects_unknown_rules()
    -> Result<(), PredicateFailure<[syn::Result<Vec<String>>; 2]>> {
        let cases = ["snake_case", "invalid"].map(|rule| {
            RenameAllRule::parse(rule, Span::call_site()).map(|rule| {
                ["rename_all_fn", "myArg", "anotherValue"]
                    .map(|name| rule.apply(name))
                    .to_vec()
            })
        });
        ensure_that(
            cases,
            "snake case applies independently to the function and its parameters",
            |[names, invalid]| {
                names
                    .as_ref()
                    .is_ok_and(|values| values == &["rename_all_fn", "my_arg", "another_value"])
                    && invalid.is_err()
            },
        )
        .map(drop)
    }
}
