use proc_macro2::{Span, TokenTree};
use quote::ToTokens;
use syn::{
    Expr, Ident, Lit, Meta, Path, Result, Token, Type, TypePath,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    spanned::Spanned,
    token::Paren,
};

/// Attribute syntax retained until the consumer chooses its expected value type.
#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
pub(super) enum AttributeValue {
    /// Literal value. Eg. `#[specta(name = "hello")]` or `#[specta(name = u32)]`
    Lit(Lit),
    /// Path value. Eg. `#[specta(type = String)]` or `#[specta(type = ::std::string::String)]`
    /// Path doesn't follow the Rust spec hence the need for this custom parser. We are doing this anyway for backwards compatibility.
    Path(Path),
    /// Expression value for values that are not valid paths.
    /// This allows us to later parse richer forms such as tuple/array/reference types.
    Expr(Expr),
    /// A nested attribute. Eg. the `deprecated(note = "some note") in `#[specta(deprecated(note = "some note"))]`
    Attribute {
        /// Span of the containing attribute's identifier.
        span: Span,
        /// Structured child keys in source order.
        attr: Vec<Attribute>,
    },
}

impl AttributeValue {
    /// Locate errors at the offending value.
    fn span(&self) -> Span {
        match self {
            Self::Lit(lit) => lit.span(),
            Self::Path(path) => path.span(),
            Self::Expr(expr) => expr.span(),
            Self::Attribute { span, .. } => *span,
        }
    }
}

impl Parse for AttributeValue {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if input.peek(Lit) {
            return input.parse().map(Self::Lit);
        }
        if input.fork().parse::<Path>().is_ok() {
            return input.parse().map(Self::Path);
        }
        input.parse().map(Self::Expr)
    }
}

/// Preserve the syntactic kind of an already parsed name-value attribute.
fn attribute_value_from_expr(expr: &Expr) -> AttributeValue {
    match expr {
        Expr::Lit(expr_lit) => AttributeValue::Lit(expr_lit.lit.clone()),
        Expr::Path(expr_path) => AttributeValue::Path(expr_path.path.clone()),
        expr => AttributeValue::Expr(expr.clone()),
    }
}

/// A metadata key and its value, qualified by its outer attribute.
#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
pub(super) struct Attribute {
    /// Source of the attribute. Eg. `specta`, `serde`, `repr`, `deprecated`, etc.
    pub source: String,
    /// Key of the current item. Eg. `specta` or `type`in `#[specta(type = String)]`
    pub key: Ident,
    /// Value of the item. Eg. `String` in `#[specta(type = String)]`
    pub value: Option<AttributeValue>,
}

impl Attribute {
    /// Point diagnostics at the value when present or at the bare flag otherwise.
    pub(super) fn value_span(&self) -> Span {
        self.value
            .as_ref()
            .map_or_else(|| self.key.span(), AttributeValue::span)
    }

    /// Require a string literal and preserve its decoded contents.
    pub(super) fn parse_string(&self) -> Result<String> {
        match &self.value {
            Some(AttributeValue::Lit(Lit::Str(string))) => Ok(string.value()),
            _ => Err(syn::Error::new(
                self.value_span(),
                "specta: expected string literal. Eg. `\"somestring\"`",
            )),
        }
    }

    /// A bare flag is equivalent to an explicit `true` value.
    pub(super) fn parse_bool_or_true(&self) -> Result<bool> {
        match &self.value {
            None => Ok(true),
            Some(AttributeValue::Lit(Lit::Bool(b))) => Ok(b.value()),
            _ => Err(syn::Error::new(
                self.value_span(),
                "specta: expected boolean literal. Eg. `true` or `false`",
            )),
        }
    }

    /// Require a Rust path for a remote type or crate override.
    pub(super) fn parse_path(&self) -> Result<Path> {
        match &self.value {
            Some(AttributeValue::Path(path)) => Ok(path.clone()),
            Some(AttributeValue::Expr(Expr::Path(path))) => Ok(path.path.clone()),
            _ => Err(syn::Error::new(
                self.value_span(),
                "specta: expected path. Eg. `String` or `std::string::String`",
            )),
        }
    }

    /// Interpret a metadata value in Rust type position.
    pub(super) fn parse_type(&self) -> Result<Type> {
        match &self.value {
            Some(AttributeValue::Path(path)) => Ok(Type::Path(TypePath {
                attrs: Vec::new(),
                qself: None,
                path: path.clone(),
            })),
            Some(AttributeValue::Expr(expr)) => syn::parse2(expr.to_token_stream()).map_err(|_| {
                syn::Error::new(
                    self.value_span(),
                    "specta: expected type. Eg. `String`, `(String, i32)` or `Vec<T>`",
                )
            }),
            _ => Err(syn::Error::new(
                self.value_span(),
                "specta: expected type. Eg. `String`, `(String, i32)` or `Vec<T>`",
            )),
        }
    }
}

/// Consume recognized attributes and leave unrecognized input for diagnostics.
pub(super) trait AttrExtract {
    /// Remove a single top-level or nested key.
    fn extract(&mut self, source: &str, key: &str) -> Option<Attribute>;
    /// Remove every occurrence of a repeatable key.
    fn extract_all(&mut self, source: &str, key: &str) -> Vec<Attribute>;
}

impl AttrExtract for Vec<Attribute> {
    fn extract(&mut self, source: &str, key: &str) -> Option<Attribute> {
        // 1. Check for top-level match (e.g., #[deprecated])
        if let Some(pos) = self
            .iter()
            .position(|attr| attr.source == source && attr.key == key)
        {
            return Some(self.swap_remove(pos));
        }

        // 2. Check nested attributes within parent matching source
        //    e.g., extract("specta", "inline") from #[specta(inline)]
        //    Structure: Attribute { source: "specta", key: "specta", value: Attribute { key: "inline" } }
        for (i, parent) in self.iter_mut().enumerate() {
            if parent.source == source
                && parent.key == source
                && let Some(AttributeValue::Attribute {
                    attr: nested_attrs, ..
                }) = &mut parent.value
                && let Some(nested_pos) = nested_attrs.iter().position(|a| a.key == key)
            {
                let result = nested_attrs.swap_remove(nested_pos);

                // If parent attribute is now empty, remove it too
                if nested_attrs.is_empty() {
                    drop(self.swap_remove(i));
                }

                return Some(result);
            }
        }

        None
    }

    fn extract_all(&mut self, source: &str, key: &str) -> Vec<Attribute> {
        let mut result: Vec<_> = self
            .extract_if(.., |attr| attr.source == source && attr.key == key)
            .collect();
        self.retain_mut(|parent| {
            if parent.source == source
                && parent.key == source
                && let Some(AttributeValue::Attribute { attr, .. }) = &mut parent.value
            {
                result.extend(attr.extract_if(.., |nested| nested.key == key));
                return !attr.is_empty();
            }
            true
        });

        result
    }
}

/// Separate parsed metadata from unrelated macro syntax.
struct NestedAttributeList {
    /// Successfully parsed nested keys.
    attrs: Vec<Attribute>,
    /// First argument that cannot be interpreted as structured metadata.
    unstructured_argument: Option<Span>,
}

impl Parse for NestedAttributeList {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut attrs = Vec::new();
        let mut unstructured_argument = None;
        while !input.is_empty() {
            let span = input.span();
            let key = input
                .peek(Ident::peek_any)
                .then(|| input.call(Ident::parse_any))
                .transpose()?;
            if let Some(key) = key
                && (input.is_empty()
                    || input.peek(Paren)
                    || input.peek(Token![=])
                    || input.peek(Token![,]))
            {
                let value = if input.peek(Paren) {
                    let content;
                    syn::parenthesized!(content in input);
                    let nested = content.parse::<Self>()?;
                    unstructured_argument = unstructured_argument.or(nested.unstructured_argument);
                    Some(AttributeValue::Attribute {
                        span: key.span(),
                        attr: nested.attrs,
                    })
                } else if input.parse::<Option<Token![=]>>()?.is_some() {
                    Some(input.parse()?)
                } else {
                    None
                };
                attrs.push(Attribute {
                    source: String::new(),
                    key,
                    value,
                });
            } else {
                unstructured_argument = unstructured_argument.or(Some(span));
                while !input.is_empty() && !input.peek(Token![,]) {
                    input.parse::<TokenTree>().map(drop)?;
                }
            }
            input.parse::<Option<Token![,]>>().map(drop)?;
        }
        Ok(NestedAttributeList {
            attrs,
            unstructured_argument,
        })
    }
}

/// Collect attribute keys for the derive and function parsers.
pub(super) fn parse_attrs(attrs: &[syn::Attribute]) -> Result<Vec<Attribute>> {
    parse_attrs_with_filter(attrs, &[])
}

/// Same as `parse_attrs` but allows skipping attributes by name.
/// This is useful for skipping attributes that may have non-standard syntax that we can't parse.
pub(super) fn parse_attrs_with_filter(
    attrs: &[syn::Attribute],
    skip_attrs: &[String],
) -> Result<Vec<Attribute>> {
    let mut result = Vec::new();

    for attr in attrs {
        let Some(segment) = attr.path().segments.last() else {
            return Err(syn::Error::new_spanned(attr, "expected an attribute name"));
        };
        let ident = &segment.ident;

        // Skip attributes that are in the skip list. `#[tracing::instrument]`
        // accepts shorthand syntax such as `%value` that is not valid for
        // Specta's generic metadata parser and should never be interpreted as
        // Specta configuration.
        let attr_name = ident.to_string();
        if attr_name == "instrument" || skip_attrs.contains(&attr_name) {
            continue;
        }

        let value = match &attr.meta {
            Meta::Path(_) => None,
            Meta::List(meta) => {
                let mut parsed = syn::parse2::<NestedAttributeList>(meta.tokens.clone())?;
                if attr_name == "specta"
                    && let Some(span) = parsed.unstructured_argument
                {
                    return Err(syn::Error::new(
                        span,
                        "specta: unsupported attribute syntax",
                    ));
                }
                for child in &mut parsed.attrs {
                    child.source.clone_from(&attr_name);
                }
                Some(AttributeValue::Attribute {
                    span: ident.span(),
                    attr: parsed.attrs,
                })
            }
            Meta::NameValue(meta) => Some(attribute_value_from_expr(&meta.value)),
        };
        result.push(Attribute {
            source: attr_name,
            key: ident.clone(),
            value,
        });
    }

    Ok(result)
}

/// Use the identifier's semantic spelling in exported names.
pub(super) fn unraw_raw_ident(ident: &Ident) -> String {
    ident.unraw().to_string()
}

/// Share the wrapper symbol between attribute expansion and signature lookup.
#[cfg(feature = "DO_NOT_USE_function")]
pub(super) fn format_fn_wrapper(function: &Ident) -> Ident {
    quote::format_ident!("__specta__fn__{}", function)
}

#[cfg(test)]
mod tests {
    use strict_test_support::{PredicateFailure, ensure_that};
    use syn::{DeriveInput, parse_str};

    use super::{AttrExtract as _, Attribute, AttributeValue, parse_attrs};

    /// Separate invalid fixture syntax from the attribute parser's outcome.
    #[derive(Debug, thiserror::Error)]
    enum ParseFailure {
        /// Rust rejected the fixture before the attribute parser could inspect it.
        #[error(transparent)]
        Syntax(#[from] syn::Error),
        /// A projection returned the wrong structure or error.
        #[error(transparent)]
        Structure(#[from] PredicateFailure<syn::Result<Vec<Attribute>>>),
        /// Extraction did not preserve the expected fields.
        #[error(transparent)]
        Metadata(#[from] PredicateFailure<Metadata>),
    }

    /// Values extracted from the Serde metadata and the unconsumed attributes.
    #[derive(Debug)]
    struct Metadata {
        rename: Option<syn::Result<String>>,
        untagged: Option<Attribute>,
        remaining: Vec<Attribute>,
    }

    #[test]
    fn ignores_method_calls_in_unrelated_attributes() -> Result<(), ParseFailure> {
        let input = parse_str::<DeriveInput>(
            r#"
            #[error("Circular dependency detected: {}", chain.join(" -> "))]
            enum InheritanceError { CircularDependency { chain: Vec<String> } }
        "#,
        )?;
        ensure_that(parse_attrs(&input.attrs), "an unrelated expression must not be consumed as metadata", |result| {
            result.as_ref().is_ok_and(|attributes| {
                matches!(attributes.as_slice(), [attribute] if attribute.source == "error" && matches!(attribute.value.as_ref(), Some(AttributeValue::Attribute { attr, .. }) if attr.is_empty()))
            })
        }).map(drop).map_err(Into::into)
    }

    #[test]
    fn parses_structured_metadata_alongside_unstructured_arguments() -> Result<(), ParseFailure> {
        let input = parse_str::<DeriveInput>(
            r#"
            #[error("Circular dependency detected: {}", chain.join(" -> "))]
            #[serde(rename_all = "camelCase", untagged)]
            enum InheritanceError { CircularDependency { chain: Vec<String> } }
        "#,
        )?;
        let mut attributes = parse_attrs(&input.attrs)?;
        let metadata = Metadata {
            untagged: attributes.extract("serde", "untagged"),
            rename: attributes
                .extract("serde", "rename_all")
                .map(|attribute| attribute.parse_string()),
            remaining: attributes,
        };
        ensure_that(metadata, "extract the Serde keys and preserve unrelated metadata", |observed| {
            observed.untagged.as_ref().is_some_and(|attribute| attribute.value.is_none())
                && matches!(&observed.rename, Some(Ok(rename)) if rename == "camelCase")
                && matches!(observed.remaining.as_slice(), [attribute] if attribute.source == "error")
        }).map(drop).map_err(Into::into)
    }

    #[test]
    fn rejects_unstructured_specta_arguments() -> Result<(), ParseFailure> {
        let input = parse_str::<DeriveInput>(
            r#"
            #[specta(collect = false, typo.missing)]
            struct Invalid;
        "#,
        )?;
        ensure_that(
            parse_attrs(&input.attrs),
            "Specta arguments require structured keys",
            Result::is_err,
        )
        .map(drop)
        .map_err(Into::into)
    }
}
