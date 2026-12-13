use syn::{Result, Type};

use crate::utils::{AttrExtract as _, Attribute};

use super::{RustCAttr, SkipSource, flag, skip_source};

/// Instructions needed to build a reflected field and its Serde metadata.
pub(in crate::r#type) struct FieldAttr {
    /// Explicit replacement for the field type.
    pub r#type: Option<Type>,
    /// Expand references at this position.
    pub inline: bool,
    /// Omit the field's datatype during reflection.
    pub skip: bool,
    /// Serde supplied a skip in at least one direction.
    pub serde_skip: bool,
    /// The containing newtype requires retaining its sole field.
    pub serde_newtype_skip_ignored: bool,
    /// Permit the field to be absent.
    pub optional: bool,
    /// Documentation and deprecation information.
    pub common: RustCAttr,
}

impl FieldAttr {
    /// Preserve skip provenance and the precedence of explicit defaults.
    pub(in crate::r#type) fn from_attrs(attrs: &mut Vec<Attribute>) -> Result<Self> {
        let common = RustCAttr::from_attrs(attrs)?;
        let override_type = attrs
            .extract("specta", "type")
            .as_ref()
            .map(Attribute::parse_type)
            .transpose()?;
        let inline = flag(attrs.extract("specta", "inline"))?.unwrap_or_default();
        let source = skip_source(attrs)?;
        let mut serde_skip = source == Some(SkipSource::Serde);

        for attr in ["skip_serializing", "skip_deserializing"] {
            serde_skip |= flag(attrs.extract("serde", attr))?.unwrap_or_default();
        }

        let optional = flag(attrs.extract("specta", "optional"))?;
        let default = flag(attrs.extract("specta", "default"))?;
        Ok(Self {
            common,
            r#type: override_type,
            inline,
            skip: source.is_some(),
            serde_skip,
            serde_newtype_skip_ignored: false,
            optional: default.or(optional).unwrap_or_default(),
        })
    }
}
