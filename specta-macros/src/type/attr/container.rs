//! Parse container-level reflection attributes before constructing the datatype.

use proc_macro2::TokenStream;
use quote::ToTokens as _;
use syn::{Error, Result, Type, WhereClause, WherePredicate, parse_str};

use super::{RustCAttr, flag};
use crate::utils::{AttrExtract as _, Attribute};

/// User-selected container behavior for a derived type.
pub(in crate::r#type) struct ContainerAttr {
    /// Override for the reflected datatype.
    pub r#type: Option<Type>,
    /// Optional downstream path to the Specta crate.
    pub crate_name: Option<TokenStream>,
    /// Whether to substitute this body at each use site.
    pub inline: bool,
    /// External type receiving the generated implementation.
    pub remote: Option<TokenStream>,
    /// Override for automatic registration when collection is available.
    pub collect: Option<bool>,
    /// Attribute namespaces owned by unrelated macros.
    pub skip_attrs: Vec<String>,
    /// Documentation and deprecation metadata.
    pub common: RustCAttr,
    /// Delegate the reflected shape to the single live field.
    pub transparent: bool,
    /// Explicit predicates replace inferred bounds, including an empty list.
    pub bound: Option<Vec<WherePredicate>>,
}

impl ContainerAttr {
    /// Consume container keys while retaining unknown attributes for validation.
    pub(in crate::r#type) fn from_attrs(
        attrs: &mut Vec<Attribute>,
        is_struct: bool,
    ) -> Result<Self> {
        let common = RustCAttr::from_attrs(attrs)?;
        let crate_name = path_tokens(attrs.extract("specta", "crate"))?;
        let override_type = attrs
            .extract("specta", "type")
            .as_ref()
            .map(Attribute::parse_type)
            .transpose()?;
        let inline = flag(attrs.extract("specta", "inline"))?.unwrap_or_default();
        let remote = path_tokens(attrs.extract("specta", "remote"))?;
        let collect = flag(attrs.extract("specta", "collect"))?;
        let skip_attrs = attrs
            .extract_all("specta", "skip_attr")
            .iter()
            .map(Attribute::parse_string)
            .collect::<Result<_>>()?;

        // An explicit Specta setting takes precedence. The representation hint
        // only describes struct layout, while Serde transparency also sets the wire shape.
        let transparency = attrs
            .extract("specta", "transparent")
            .or_else(|| {
                is_struct
                    .then(|| attrs.extract("repr", "transparent"))
                    .flatten()
            })
            .or_else(|| attrs.extract("serde", "transparent"));
        let transparent = flag(transparency)?.unwrap_or_default();
        let bound = attrs
            .extract("specta", "bound")
            .as_ref()
            .map(parse_bounds)
            .transpose()?;

        Ok(Self {
            r#type: override_type,
            crate_name,
            inline,
            remote,
            collect,
            skip_attrs,
            common,
            transparent,
            bound,
        })
    }
}

/// Retain the original path tokens for downstream name resolution.
fn path_tokens(attribute: Option<Attribute>) -> Result<Option<TokenStream>> {
    attribute
        .as_ref()
        .map(|value| value.parse_path().map(|path| path.to_token_stream()))
        .transpose()
}

/// Parse a bound list at the attribute's span. An empty value disables inference.
fn parse_bounds(attribute: &Attribute) -> Result<Vec<WherePredicate>> {
    let bounds = attribute.parse_string()?;
    if bounds.is_empty() {
        return Ok(Vec::new());
    }
    let clause = parse_str::<WhereClause>(&format!("where {bounds}")).map_err(|cause| {
        Error::new(
            attribute.value_span(),
            format!("Failed to parse bound attribute: {cause}"),
        )
    })?;
    Ok(clause.predicates.into_iter().collect())
}
