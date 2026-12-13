//! Decode the metadata written by the derive into directional Serde rules.

use crate::{Error, inflection::RenameRule};
use specta::datatype::{Attributes, DataType};

// The wire keys themselves live in `specta::markers`. Re-export the ones this
// crate's other modules reference as `parser::*` so each key still has exactly
// one literal definition across the workspace.
pub(super) use specta::markers::{
    SERDE_CONTAINER_CONTENT, SERDE_CONTAINER_DEFAULT, SERDE_CONTAINER_DENY_UNKNOWN_FIELDS,
    SERDE_CONTAINER_FIELD_IDENTIFIER, SERDE_CONTAINER_FROM_RESOLVED, SERDE_CONTAINER_FROM_TYPE_SRC,
    SERDE_CONTAINER_INTO_RESOLVED, SERDE_CONTAINER_INTO_TYPE_SRC,
    SERDE_CONTAINER_RENAME_ALL_DESERIALIZE, SERDE_CONTAINER_RENAME_ALL_FIELDS_DESERIALIZE,
    SERDE_CONTAINER_RENAME_ALL_FIELDS_SERIALIZE, SERDE_CONTAINER_RENAME_ALL_SERIALIZE,
    SERDE_CONTAINER_RENAME_DESERIALIZE, SERDE_CONTAINER_RENAME_SERIALIZE, SERDE_CONTAINER_TAG,
    SERDE_CONTAINER_TRANSPARENT, SERDE_CONTAINER_TRY_FROM_RESOLVED,
    SERDE_CONTAINER_TRY_FROM_TYPE_SRC, SERDE_CONTAINER_UNTAGGED,
    SERDE_CONTAINER_VARIANT_IDENTIFIER, SERDE_FIELD_ALIASES, SERDE_FIELD_DEFAULT,
    SERDE_FIELD_FLATTEN, SERDE_FIELD_HAS_DESERIALIZE_WITH, SERDE_FIELD_HAS_SERIALIZE_WITH,
    SERDE_FIELD_HAS_WITH, SERDE_FIELD_RENAME_DESERIALIZE, SERDE_FIELD_RENAME_SERIALIZE,
    SERDE_FIELD_SKIP_DESERIALIZING, SERDE_FIELD_SKIP_SERIALIZING, SERDE_FIELD_SKIP_SERIALIZING_IF,
    SERDE_VARIANT_ALIASES, SERDE_VARIANT_HAS_DESERIALIZE_WITH, SERDE_VARIANT_HAS_SERIALIZE_WITH,
    SERDE_VARIANT_HAS_WITH, SERDE_VARIANT_OTHER, SERDE_VARIANT_RENAME_ALL_DESERIALIZE,
    SERDE_VARIANT_RENAME_ALL_SERIALIZE, SERDE_VARIANT_RENAME_DESERIALIZE,
    SERDE_VARIANT_RENAME_SERIALIZE, SERDE_VARIANT_SKIP_DESERIALIZING,
    SERDE_VARIANT_SKIP_SERIALIZING, SERDE_VARIANT_UNTAGGED,
};

/// Keys that require interpreting a struct or enum as a Serde container.
const CONTAINER_ATTR_KEYS: &[&str] = &[
    SERDE_CONTAINER_RENAME_SERIALIZE,
    SERDE_CONTAINER_RENAME_DESERIALIZE,
    SERDE_CONTAINER_RENAME_ALL_SERIALIZE,
    SERDE_CONTAINER_RENAME_ALL_DESERIALIZE,
    SERDE_CONTAINER_RENAME_ALL_FIELDS_SERIALIZE,
    SERDE_CONTAINER_RENAME_ALL_FIELDS_DESERIALIZE,
    SERDE_CONTAINER_TAG,
    SERDE_CONTAINER_CONTENT,
    SERDE_CONTAINER_UNTAGGED,
    SERDE_CONTAINER_DEFAULT,
    SERDE_CONTAINER_TRANSPARENT,
    SERDE_CONTAINER_DENY_UNKNOWN_FIELDS,
    SERDE_CONTAINER_FROM_TYPE_SRC,
    SERDE_CONTAINER_FROM_RESOLVED,
    SERDE_CONTAINER_TRY_FROM_TYPE_SRC,
    SERDE_CONTAINER_TRY_FROM_RESOLVED,
    SERDE_CONTAINER_INTO_TYPE_SRC,
    SERDE_CONTAINER_INTO_RESOLVED,
    SERDE_CONTAINER_VARIANT_IDENTIFIER,
    SERDE_CONTAINER_FIELD_IDENTIFIER,
];

/// Keys attached to an individual enum variant.
const VARIANT_ATTR_KEYS: &[&str] = &[
    SERDE_VARIANT_RENAME_SERIALIZE,
    SERDE_VARIANT_RENAME_DESERIALIZE,
    SERDE_VARIANT_ALIASES,
    SERDE_VARIANT_RENAME_ALL_SERIALIZE,
    SERDE_VARIANT_RENAME_ALL_DESERIALIZE,
    SERDE_VARIANT_SKIP_SERIALIZING,
    SERDE_VARIANT_SKIP_DESERIALIZING,
    SERDE_VARIANT_HAS_SERIALIZE_WITH,
    SERDE_VARIANT_HAS_DESERIALIZE_WITH,
    SERDE_VARIANT_HAS_WITH,
    SERDE_VARIANT_OTHER,
    SERDE_VARIANT_UNTAGGED,
];

/// Keys attached to a named or positional field.
const FIELD_ATTR_KEYS: &[&str] = &[
    SERDE_FIELD_RENAME_SERIALIZE,
    SERDE_FIELD_RENAME_DESERIALIZE,
    SERDE_FIELD_ALIASES,
    SERDE_FIELD_DEFAULT,
    SERDE_FIELD_FLATTEN,
    SERDE_FIELD_SKIP_SERIALIZING,
    SERDE_FIELD_SKIP_DESERIALIZING,
    SERDE_FIELD_SKIP_SERIALIZING_IF,
    SERDE_FIELD_HAS_SERIALIZE_WITH,
    SERDE_FIELD_HAS_DESERIALIZE_WITH,
    SERDE_FIELD_HAS_WITH,
];

/// Source identity of a declared conversion, independent of its resolved graph.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ConversionType {
    /// Rust type expression supplied by the conversion attribute.
    pub type_src: String,
}

/// Naming, representation, and conversion policy for one container.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct SerdeContainerAttrs {
    /// Container name emitted on write.
    pub rename_serialize: Option<String>,
    /// Container name recognized on read.
    pub rename_deserialize: Option<String>,
    /// Case convention for serialized fields or variants.
    pub rename_all_serialize: Option<RenameRule>,
    /// Case convention for deserialized fields or variants.
    pub rename_all_deserialize: Option<RenameRule>,
    /// Case convention for named variant fields on write.
    pub rename_all_fields_serialize: Option<RenameRule>,
    /// Case convention for named variant fields on read.
    pub rename_all_fields_deserialize: Option<RenameRule>,
    /// Discriminator key of an internal or adjacent representation.
    pub tag: Option<String>,
    /// Payload key of an adjacent representation.
    pub content: Option<String>,
    /// Match variants by shape without a discriminator.
    pub untagged: bool,
    /// Allow missing fields to use container defaults.
    pub default: bool,
    /// Delegate the wire representation to a single field.
    pub transparent: bool,
    /// Reject keys outside the complete projected record.
    pub deny_unknown_fields: bool,
    /// Infallible conversion source used for deserialization.
    pub from: Option<ConversionType>,
    /// Fallible conversion source used for deserialization.
    pub try_from: Option<ConversionType>,
    /// Conversion target used for serialization.
    pub into: Option<ConversionType>,
    /// Resolved wire graph for `from`.
    pub resolved_from: Option<DataType>,
    /// Resolved wire graph for `try_from`.
    pub resolved_try_from: Option<DataType>,
    /// Resolved wire graph for `into`.
    pub resolved_into: Option<DataType>,
    /// Read this enum as a variant identifier.
    pub variant_identifier: bool,
    /// Read this enum as a field identifier.
    pub field_identifier: bool,
}

impl SerdeContainerAttrs {
    /// Decode container metadata and validate its directional casing rules.
    pub(super) fn from_attributes(attributes: &Attributes) -> Result<Option<Self>, Error> {
        has_any_attr(attributes, CONTAINER_ATTR_KEYS)
            .then(|| {
                Ok(Self {
                    rename_serialize: get_string(attributes, SERDE_CONTAINER_RENAME_SERIALIZE),
                    rename_deserialize: get_string(attributes, SERDE_CONTAINER_RENAME_DESERIALIZE),
                    rename_all_serialize: get_rename_rule(
                        attributes,
                        SERDE_CONTAINER_RENAME_ALL_SERIALIZE,
                    )?,
                    rename_all_deserialize: get_rename_rule(
                        attributes,
                        SERDE_CONTAINER_RENAME_ALL_DESERIALIZE,
                    )?,
                    rename_all_fields_serialize: get_rename_rule(
                        attributes,
                        SERDE_CONTAINER_RENAME_ALL_FIELDS_SERIALIZE,
                    )?,
                    rename_all_fields_deserialize: get_rename_rule(
                        attributes,
                        SERDE_CONTAINER_RENAME_ALL_FIELDS_DESERIALIZE,
                    )?,
                    tag: get_string(attributes, SERDE_CONTAINER_TAG),
                    content: get_string(attributes, SERDE_CONTAINER_CONTENT),
                    untagged: has_attr(attributes, SERDE_CONTAINER_UNTAGGED),
                    default: has_attr(attributes, SERDE_CONTAINER_DEFAULT),
                    transparent: has_attr(attributes, SERDE_CONTAINER_TRANSPARENT),
                    deny_unknown_fields: has_attr(attributes, SERDE_CONTAINER_DENY_UNKNOWN_FIELDS),
                    from: get_string(attributes, SERDE_CONTAINER_FROM_TYPE_SRC)
                        .map(|type_src| ConversionType { type_src }),
                    try_from: get_string(attributes, SERDE_CONTAINER_TRY_FROM_TYPE_SRC)
                        .map(|type_src| ConversionType { type_src }),
                    into: get_string(attributes, SERDE_CONTAINER_INTO_TYPE_SRC)
                        .map(|type_src| ConversionType { type_src }),
                    resolved_from: get_datatype(attributes, SERDE_CONTAINER_FROM_RESOLVED),
                    resolved_try_from: get_datatype(attributes, SERDE_CONTAINER_TRY_FROM_RESOLVED),
                    resolved_into: get_datatype(attributes, SERDE_CONTAINER_INTO_RESOLVED),
                    variant_identifier: has_attr(attributes, SERDE_CONTAINER_VARIANT_IDENTIFIER),
                    field_identifier: has_attr(attributes, SERDE_CONTAINER_FIELD_IDENTIFIER),
                })
            })
            .transpose()
    }
}

/// Rules that override the enclosing enum's representation for one variant.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct SerdeVariantAttrs {
    /// Variant name emitted on write.
    pub rename_serialize: Option<String>,
    /// Primary variant name accepted on read.
    pub rename_deserialize: Option<String>,
    /// Additional variant spellings accepted on read.
    pub aliases: Vec<String>,
    /// Casing of named fields on write.
    pub rename_all_serialize: Option<RenameRule>,
    /// Casing of named fields on read.
    pub rename_all_deserialize: Option<RenameRule>,
    /// Exclude this variant from the output representation.
    pub skip_serializing: bool,
    /// Exclude this variant from the input representation.
    pub skip_deserializing: bool,
    /// A custom function writes the payload.
    pub has_serialize_with: bool,
    /// A custom function reads the payload.
    pub has_deserialize_with: bool,
    /// A module supplies both payload codecs.
    pub has_with: bool,
    /// Handle an unrecognized discriminator.
    pub other: bool,
    /// Omit the enclosing enum's tag on this variant.
    pub untagged: bool,
}

impl SerdeVariantAttrs {
    /// Decode the overrides for one variant, if present.
    pub(super) fn from_attributes(attributes: &Attributes) -> Result<Option<Self>, Error> {
        has_any_attr(attributes, VARIANT_ATTR_KEYS)
            .then(|| {
                Ok(Self {
                    rename_serialize: get_string(attributes, SERDE_VARIANT_RENAME_SERIALIZE),
                    rename_deserialize: get_string(attributes, SERDE_VARIANT_RENAME_DESERIALIZE),
                    aliases: get_strings(attributes, SERDE_VARIANT_ALIASES),
                    rename_all_serialize: get_rename_rule(
                        attributes,
                        SERDE_VARIANT_RENAME_ALL_SERIALIZE,
                    )?,
                    rename_all_deserialize: get_rename_rule(
                        attributes,
                        SERDE_VARIANT_RENAME_ALL_DESERIALIZE,
                    )?,
                    skip_serializing: has_attr(attributes, SERDE_VARIANT_SKIP_SERIALIZING),
                    skip_deserializing: has_attr(attributes, SERDE_VARIANT_SKIP_DESERIALIZING),
                    has_serialize_with: has_attr(attributes, SERDE_VARIANT_HAS_SERIALIZE_WITH),
                    has_deserialize_with: has_attr(attributes, SERDE_VARIANT_HAS_DESERIALIZE_WITH),
                    has_with: has_attr(attributes, SERDE_VARIANT_HAS_WITH),
                    other: has_attr(attributes, SERDE_VARIANT_OTHER),
                    untagged: has_attr(attributes, SERDE_VARIANT_UNTAGGED),
                })
            })
            .transpose()
    }
}

/// Directional key and value rules for one field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct SerdeFieldAttrs {
    /// Field key emitted on write.
    pub rename_serialize: Option<String>,
    /// Primary field key accepted on read.
    pub rename_deserialize: Option<String>,
    /// Additional spellings for the same logical input field.
    pub aliases: Vec<String>,
    /// Supply a default when the input key is absent.
    pub default: bool,
    /// Merge this field's keys into the surrounding record.
    pub flatten: bool,
    /// Omit this field from the emitted shape.
    pub skip_serializing: bool,
    /// Ignore this field while reading the input.
    pub skip_deserializing: bool,
    /// Predicate deciding when to omit the output key.
    pub skip_serializing_if: Option<String>,
    /// A custom function writes the field.
    pub has_serialize_with: bool,
    /// A custom function reads the field.
    pub has_deserialize_with: bool,
    /// A module supplies both field codecs.
    pub has_with: bool,
}

impl SerdeFieldAttrs {
    /// Decode the metadata of one field, leaving unannotated fields untouched.
    pub(super) fn from_attributes(attributes: &Attributes) -> Result<Option<Self>, Error> {
        has_any_attr(attributes, FIELD_ATTR_KEYS)
            .then(|| {
                Ok(Self {
                    rename_serialize: get_string(attributes, SERDE_FIELD_RENAME_SERIALIZE),
                    rename_deserialize: get_string(attributes, SERDE_FIELD_RENAME_DESERIALIZE),
                    aliases: get_strings(attributes, SERDE_FIELD_ALIASES),
                    default: has_attr(attributes, SERDE_FIELD_DEFAULT),
                    flatten: has_attr(attributes, SERDE_FIELD_FLATTEN),
                    skip_serializing: has_attr(attributes, SERDE_FIELD_SKIP_SERIALIZING),
                    skip_deserializing: has_attr(attributes, SERDE_FIELD_SKIP_DESERIALIZING),
                    skip_serializing_if: get_string(attributes, SERDE_FIELD_SKIP_SERIALIZING_IF),
                    has_serialize_with: has_attr(attributes, SERDE_FIELD_HAS_SERIALIZE_WITH),
                    has_deserialize_with: has_attr(attributes, SERDE_FIELD_HAS_DESERIALIZE_WITH),
                    has_with: has_attr(attributes, SERDE_FIELD_HAS_WITH),
                })
            })
            .transpose()
    }
}

/// Copy a string value from shared reflection metadata.
fn get_string(attributes: &Attributes, key: &str) -> Option<String> {
    attributes.get_named_as::<String>(key).cloned()
}

/// Read repeated metadata in declaration order.
fn get_strings(attributes: &Attributes, key: &str) -> Vec<String> {
    attributes
        .get_named_as::<Vec<String>>(key)
        .cloned()
        .unwrap_or_default()
}

/// Bare Serde flags are represented by the presence of a marker.
fn has_attr(attributes: &Attributes, key: &str) -> bool {
    attributes.contains_key(key)
}

/// Retrieve the resolved representation of a conversion.
fn get_datatype(attributes: &Attributes, key: &str) -> Option<DataType> {
    attributes.get_named_as::<DataType>(key).cloned()
}

/// Keep an absent rule distinct from an invalid spelling.
fn get_rename_rule(attributes: &Attributes, key: &str) -> Result<Option<RenameRule>, Error> {
    match get_string(attributes, key) {
        Some(value) => RenameRule::parse(&value)
            .map(Some)
            .ok_or_else(|| Error::invalid_rename_rule(key.to_owned(), value)),
        None => Ok(None),
    }
}

/// Skip constructing metadata for nodes with no applicable keys.
fn has_any_attr(attributes: &Attributes, keys: &[&str]) -> bool {
    keys.iter().copied().any(|key| attributes.contains_key(key))
}
