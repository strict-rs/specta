use syn::{Result, Type};

use crate::utils::{AttrExtract as _, Attribute};

use super::{RustCAttr, flag, skip_source};

/// Reflection settings for a single enum variant.
pub(in crate::r#type) struct VariantAttr {
    /// Override the entire variant payload.
    pub r#type: Option<Type>,
    /// Skip the payload before generating trait bounds.
    pub skip: bool,
    /// Expand the payload at this variant.
    pub inline: bool,
    /// Documentation and deprecation information.
    pub common: RustCAttr,
}

impl VariantAttr {
    /// Accept both ordinary and raw spellings of the variant type override.
    pub(in crate::r#type) fn from_attrs(attrs: &mut Vec<Attribute>) -> Result<Self> {
        let common = RustCAttr::from_attrs(attrs)?;
        let skip = skip_source(attrs)?.is_some();
        let inline = flag(attrs.extract("specta", "inline"))?.unwrap_or_default();
        let override_type = attrs
            .extract("specta", "type")
            .or_else(|| attrs.extract("specta", "r#type"))
            .as_ref()
            .map(Attribute::parse_type)
            .transpose()?;
        Ok(Self {
            r#type: override_type,
            skip,
            inline,
            common,
        })
    }
}
