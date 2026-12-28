use std::{borrow::Cow, error, fmt};

/// Error type for serde transformation and validation failures.
#[non_exhaustive]
pub struct Error {
    kind: ErrorKind,
}

/// The structured reason a Serde wire projection could not be constructed.
///
/// Inspect [`Error::kind`] to decide how to handle a failure. For example, [`IncompatibleRename`](Self::IncompatibleRename) retains the two directional names. [`UnsupportedSerdeCustomCodec`](Self::UnsupportedSerdeCustomCodec) identifies the attribute that needs a wire-type override.
#[derive(Debug)]
pub enum ErrorKind {
    /// A field or variant cannot be skipped in the selected representation.
    InvalidUsageOfSkip {
        /// Complete source path.
        path: String,
        /// The violated representation rule.
        reason: Cow<'static, str>,
    },
    /// An internally tagged enum has an incompatible payload.
    InvalidInternallyTaggedEnum {
        /// Complete source path.
        path: String,
        /// Rejected variant.
        variant: String,
        /// The violated representation rule.
        reason: Cow<'static, str>,
    },
    /// Enum container attributes do not define a supported representation.
    InvalidEnumRepresentation {
        /// The violated representation rule.
        reason: Cow<'static, str>,
    },
    /// An externally tagged variant has no surviving payload.
    InvalidExternalTaggedVariant {
        /// Rejected variant.
        variant: String,
    },
    /// An adjacently tagged variant has no surviving payload.
    InvalidAdjacentTaggedVariant {
        /// Rejected variant.
        variant: String,
    },
    /// An internally tagged variant has an incompatible payload.
    InvalidInternallyTaggedVariant {
        /// Rejected variant.
        variant: String,
        /// The violated representation rule.
        reason: Cow<'static, str>,
    },
    /// The two wire directions require different names.
    IncompatibleRename {
        /// The kind of declaration being renamed.
        context: Cow<'static, str>,
        /// Original declaration name.
        name: String,
        /// Name used during serialization.
        serialize: Option<String>,
        /// Name accepted during deserialization.
        deserialize: Option<String>,
    },
    /// A field or variant is skipped in only one wire direction.
    IncompatibleSkip {
        /// The kind of declaration being skipped.
        context: Cow<'static, str>,
        /// Original declaration name.
        name: String,
        /// Whether serialization skips this declaration.
        skip_serializing: bool,
        /// Whether deserialization skips this declaration.
        skip_deserializing: bool,
    },
    /// The two wire directions require different conversion types.
    IncompatibleConversion {
        /// The kind of declaration being converted.
        context: Cow<'static, str>,
        /// Original declaration name.
        name: String,
        /// Serialization conversion type.
        serialize: Option<String>,
        /// Deserialization conversion type.
        deserialize: Option<String>,
    },
    /// Conversion attributes violate a construction rule.
    InvalidConversionUsage {
        /// Complete source path.
        path: String,
        /// The violated conversion rule.
        reason: Cow<'static, str>,
    },
    /// A custom codec has no declared wire-type override.
    UnsupportedSerdeCustomCodec {
        /// Complete source path.
        path: String,
        /// Codec attribute requiring an override.
        attribute: Cow<'static, str>,
    },
    /// A flattened field has an unsupported wire shape.
    InvalidFlattenTarget {
        /// Complete source path.
        path: String,
        /// The violated flattening rule.
        reason: Cow<'static, str>,
    },
    /// A directional type was used with an incompatible projection mode.
    InvalidPhasedTypeUsage {
        /// Complete source path.
        path: String,
        /// The violated projection rule.
        reason: Cow<'static, str>,
    },
    /// A rename rule is not supported.
    InvalidRenameRule {
        /// Attribute containing the rule.
        attribute: Cow<'static, str>,
        /// Rejected rule value.
        value: String,
    },
    /// Flattening this closed field set requires a merged object projection.
    ///
    /// A record with `deny_unknown_fields` needs an ordinary field to carry the outer policy and a finite set of flattened keys. A record with only flattened fields or a flattened map with arbitrary keys cannot meet both conditions. The fields below still include the original flattened entries.
    UnsupportedStrictFlatten {
        /// Complete field metadata whose rejection policy must be preserved.
        fields: specta::datatype::NamedFields,
    },
}

impl Error {
    /// Retain the source fields of a closed object whose flattened shape cannot be represented.
    pub(crate) const fn unsupported_strict_flatten(fields: specta::datatype::NamedFields) -> Self {
        Self {
            kind: ErrorKind::UnsupportedStrictFlatten { fields },
        }
    }
    #[must_use]
    /// Borrow the complete structured projection failure.
    ///
    /// Match the returned [`ErrorKind`] by reference to inspect its paths, names, or fields while keeping the error available to return to the caller. See [the projection example](crate#inspecting-a-projection).
    pub const fn kind(&self) -> &ErrorKind {
        &self.kind
    }

    pub(crate) fn invalid_usage_of_skip(
        path: impl Into<String>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            kind: ErrorKind::InvalidUsageOfSkip {
                path: path.into(),
                reason: reason.into(),
            },
        }
    }

    pub(crate) fn invalid_internally_tagged_enum(
        path: impl Into<String>,
        variant: impl Into<String>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            kind: ErrorKind::InvalidInternallyTaggedEnum {
                path: path.into(),
                variant: variant.into(),
                reason: reason.into(),
            },
        }
    }

    pub(crate) fn invalid_enum_representation(reason: impl Into<Cow<'static, str>>) -> Self {
        Self {
            kind: ErrorKind::InvalidEnumRepresentation {
                reason: reason.into(),
            },
        }
    }

    pub(crate) fn invalid_external_tagged_variant(variant: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::InvalidExternalTaggedVariant {
                variant: variant.into(),
            },
        }
    }

    pub(crate) fn invalid_adjacent_tagged_variant(variant: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::InvalidAdjacentTaggedVariant {
                variant: variant.into(),
            },
        }
    }

    pub(crate) fn invalid_internally_tagged_variant(
        variant: impl Into<String>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            kind: ErrorKind::InvalidInternallyTaggedVariant {
                variant: variant.into(),
                reason: reason.into(),
            },
        }
    }

    pub(crate) fn incompatible_rename(
        context: impl Into<Cow<'static, str>>,
        name: impl Into<String>,
        serialize: Option<String>,
        deserialize: Option<String>,
    ) -> Self {
        Self {
            kind: ErrorKind::IncompatibleRename {
                context: context.into(),
                name: name.into(),
                serialize,
                deserialize,
            },
        }
    }

    pub(crate) fn incompatible_skip(
        context: impl Into<Cow<'static, str>>,
        name: impl Into<String>,
        skip_serializing: bool,
        skip_deserializing: bool,
    ) -> Self {
        Self {
            kind: ErrorKind::IncompatibleSkip {
                context: context.into(),
                name: name.into(),
                skip_serializing,
                skip_deserializing,
            },
        }
    }

    pub(crate) fn incompatible_conversion(
        context: impl Into<Cow<'static, str>>,
        name: impl Into<String>,
        serialize: Option<String>,
        deserialize: Option<String>,
    ) -> Self {
        Self {
            kind: ErrorKind::IncompatibleConversion {
                context: context.into(),
                name: name.into(),
                serialize,
                deserialize,
            },
        }
    }

    pub(crate) fn invalid_conversion_usage(
        path: impl Into<String>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            kind: ErrorKind::InvalidConversionUsage {
                path: path.into(),
                reason: reason.into(),
            },
        }
    }

    pub(crate) fn unsupported_serde_custom_codec(
        path: impl Into<String>,
        attribute: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            kind: ErrorKind::UnsupportedSerdeCustomCodec {
                path: path.into(),
                attribute: attribute.into(),
            },
        }
    }

    pub(crate) fn invalid_flatten_target(
        path: impl Into<String>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            kind: ErrorKind::InvalidFlattenTarget {
                path: path.into(),
                reason: reason.into(),
            },
        }
    }

    pub(crate) fn invalid_phased_type_usage(
        path: impl Into<String>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self {
            kind: ErrorKind::InvalidPhasedTypeUsage {
                path: path.into(),
                reason: reason.into(),
            },
        }
    }

    pub(crate) fn invalid_rename_rule(
        attribute: impl Into<Cow<'static, str>>,
        value: impl Into<String>,
    ) -> Self {
        Self {
            kind: ErrorKind::InvalidRenameRule {
                attribute: attribute.into(),
                value: value.into(),
            },
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::InvalidUsageOfSkip { path, reason } => {
                write!(f, "Invalid usage of #[serde(skip)] at '{path}': {reason}")
            }
            ErrorKind::InvalidInternallyTaggedEnum {
                path,
                variant,
                reason,
            } => write!(
                f,
                "Invalid internally tagged enum at '{path}', variant '{variant}': {reason}"
            ),
            ErrorKind::InvalidEnumRepresentation { reason } => {
                write!(f, "Invalid serde enum representation: {reason}")
            }
            ErrorKind::InvalidExternalTaggedVariant { variant } => write!(
                f,
                "Invalid externally tagged enum variant '{variant}': variant payload is fully skipped"
            ),
            ErrorKind::InvalidAdjacentTaggedVariant { variant } => write!(
                f,
                "Invalid adjacently tagged enum variant '{variant}': variant payload is fully skipped"
            ),
            ErrorKind::InvalidInternallyTaggedVariant { variant, reason } => write!(
                f,
                "Invalid internally tagged enum variant '{variant}': {reason}"
            ),
            ErrorKind::IncompatibleRename {
                context,
                name,
                serialize,
                deserialize,
            } => write!(
                f,
                "Incompatible {context} for '{name}' in unified mode: serialize={serialize:?}, deserialize={deserialize:?}. Use PhasesFormat for one-sided or asymmetric serde renames"
            ),
            ErrorKind::IncompatibleSkip {
                context,
                name,
                skip_serializing,
                skip_deserializing,
            } => write!(
                f,
                "Incompatible {context} for '{name}' in unified mode: skip_serializing={skip_serializing}, skip_deserializing={skip_deserializing}. Use PhasesFormat for one-sided serde skips"
            ),
            ErrorKind::IncompatibleConversion {
                context,
                name,
                serialize,
                deserialize,
            } => write!(
                f,
                "Incompatible {context} for '{name}' in unified mode: serialize={serialize:?}, deserialize={deserialize:?}. Use PhasesFormat for asymmetric serde conversions"
            ),
            ErrorKind::InvalidConversionUsage { path, reason } => {
                write!(
                    f,
                    "Invalid usage of serde conversion attributes at '{path}': {reason}"
                )
            }
            ErrorKind::UnsupportedSerdeCustomCodec { path, attribute } => write!(
                f,
                "Unsupported serde attribute at '{path}': #[serde({attribute})] changes the wire type. Add #[specta(type = ...)] (or #[specta(type = specta_serde::Phased<Serialize, Deserialize>)])"
            ),
            ErrorKind::InvalidFlattenTarget { path, reason } => write!(
                f,
                "Invalid `#[serde(flatten)]` target at '{path}': {reason}"
            ),
            ErrorKind::InvalidPhasedTypeUsage { path, reason } => {
                write!(f, "Invalid phased type usage at '{path}': {reason}")
            }
            ErrorKind::InvalidRenameRule { attribute, value } => {
                write!(f, "Invalid serde rename rule for '{attribute}': {value:?}")
            }
            ErrorKind::UnsupportedStrictFlatten { .. } => write!(
                f,
                "Strict flattened fields require a merged object projection"
            ),
        }
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl error::Error for Error {}
