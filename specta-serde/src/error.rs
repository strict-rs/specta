use std::{borrow::Cow, error, fmt};

use specta::{
    Types,
    datatype::{
        DataType, Declaration, Fields, Generic, NamedDataType, NamedReference, NamedReferenceType,
        Reference,
    },
};

use crate::{Phase, ProjectionIssue};

/// A step from a declaration or an inline root to an invalid Serde representation.
///
/// A field name can contain punctuation. Each field remains one step regardless of its spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProjectionStep {
    /// A named field before renaming.
    Field(String),
    /// An enum variant before renaming.
    Variant(String),
    /// A position in a tuple or tuple struct.
    Index(usize),
    /// A map's key.
    MapKey,
    /// A map's value.
    MapValue,
    /// An element of a list.
    ListItem,
    /// The payload of a nullable value.
    Nullable,
    /// A member of an intersection.
    Intersection(usize),
    /// A type argument supplied for this parameter.
    Generic(Generic),
    /// A structural requirement declared on a parameter.
    Bound(Generic),
    /// A default argument declared on a parameter.
    Default(Generic),
    /// A direction of an explicitly phased type.
    Phase(Phase),
    /// The wire target of a conversion.
    Conversion(Conversion),
}

// Validation can borrow the rejected node directly. A rewrite may already have renamed or removed its children. Follow the recorded steps through the untouched input on failure, without cloning the graph before each rewrite. A variant or a skipped field need not have a standalone datatype, so keep the closest enclosing value.
fn original_subject<'a>(mut ty: &'a DataType, mut path: &[ProjectionStep]) -> &'a DataType {
    loop {
        if let DataType::Reference(Reference::Named(reference)) = ty
            && let NamedReferenceType::Inline { dt, .. } = &reference.inner
        {
            ty = dt;
            continue;
        }
        let Some((step, rest)) = path.split_first() else {
            return ty;
        };
        path = rest;
        let child = match (step, ty) {
            (ProjectionStep::Variant(name), DataType::Enum(enm)) => {
                let Some((field, rest)) = path.split_first() else {
                    return ty;
                };
                path = rest;
                enm.variants
                    .iter()
                    .find(|(key, _)| key == name)
                    .and_then(|(_, variant)| original_field(&variant.fields, field))
            }
            (ProjectionStep::Conversion(conversion), _) => {
                let attributes = match ty {
                    DataType::Struct(record) => &record.attributes,
                    DataType::Enum(enm) => &enm.attributes,
                    _ => return ty,
                };
                attributes.get_as::<DataType>(match conversion {
                    Conversion::Into => "serde:container:into_resolved",
                    Conversion::From => "serde:container:from_resolved",
                    Conversion::TryFrom => "serde:container:try_from_resolved",
                })
            }
            (step, DataType::Struct(record)) => original_field(&record.fields, step),
            (ProjectionStep::Index(index), DataType::Tuple(tuple)) => tuple.elements.get(*index),
            (ProjectionStep::Intersection(index), DataType::Intersection(parts)) => {
                parts.get(*index)
            }
            (ProjectionStep::ListItem, DataType::List(list)) => Some(list.ty.as_ref()),
            (ProjectionStep::MapKey, DataType::Map(map)) => Some(map.key_ty()),
            (ProjectionStep::MapValue, DataType::Map(map)) => Some(map.value_ty()),
            (ProjectionStep::Nullable, DataType::Nullable(inner)) => Some(inner.as_ref()),
            (ProjectionStep::Generic(name), DataType::Reference(Reference::Named(reference))) => {
                reference
                    .generics()
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value)
            }
            (ProjectionStep::Phase(phase), DataType::Reference(Reference::Opaque(reference))) => {
                reference
                    .downcast_ref::<crate::PhasedTy>()
                    .map(|phased| match phase {
                        Phase::Serialize => &phased.serialize,
                        Phase::Deserialize => &phased.deserialize,
                    })
            }
            _ => None,
        };
        let Some(next) = child else { return ty };
        ty = next;
    }
}

fn original_field<'a>(fields: &'a Fields, step: &ProjectionStep) -> Option<&'a DataType> {
    match (step, fields) {
        (ProjectionStep::Field(name), Fields::Named(record)) => record
            .fields
            .iter()
            .find(|(key, _)| key == name)
            .and_then(|(_, field)| field.ty.as_ref()),
        (ProjectionStep::Index(index), Fields::Unnamed(tuple)) => {
            tuple.fields.get(*index)?.ty.as_ref()
        }
        _ => None,
    }
}

/// The Serde attribute that selects a wire type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    /// The output of `into`.
    Into,
    /// The input of `from`.
    From,
    /// The input of `try_from`.
    TryFrom,
}

#[derive(Default)]
struct Evidence {
    issue: Option<ProjectionIssue>,
    declaration: Option<Declaration>,
    subject: Option<DataType>,
    path: Vec<ProjectionStep>,
    conversions: Vec<(Conversion, DataType)>,
}

/// Error type for serde transformation and validation failures.
#[non_exhaustive]
pub struct Error {
    kind: ErrorKind,
    evidence: Option<Box<Evidence>>,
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
    /// The specific projection rule that failed, when [`ErrorKind`] groups several causes or exposes a diagnostic string.
    ///
    /// For example, match [`ProjectionIssue::FieldAliasCollision`] to get the accepted spelling and its existing owner. [`Self::path`] identifies the other field. Cases such as [`ErrorKind::IncompatibleRename`] already carry both rejected names and return `None` here.
    pub fn issue(&self) -> Option<&ProjectionIssue> {
        self.evidence.as_ref()?.issue.as_ref()
    }

    fn explained(
        issue: ProjectionIssue,
        kind: impl FnOnce(Cow<'static, str>) -> ErrorKind,
    ) -> Self {
        Self {
            kind: kind(issue.description()),
            evidence: Some(Box::new(Evidence {
                issue: Some(issue),
                ..Evidence::default()
            })),
        }
    }

    /// The original declaration whose body failed, including its registered handle.
    ///
    /// An anonymous root has no declaration. Inspect [`Self::subject`] for its datatype.
    pub fn declaration(&self) -> Option<&Declaration> {
        self.evidence.as_ref()?.declaration.as_ref()
    }

    /// The innermost rejected datatype, before rewriting. For a variant or a skipped field with no datatype of its own, this is the enclosing value.
    pub fn subject(&self) -> Option<&DataType> {
        let evidence = self.evidence.as_ref()?;
        if let Some(subject) = &evidence.subject {
            return Some(subject);
        }
        let owner = &evidence.declaration.as_ref()?.datatype;
        let (root, path) = match evidence.path.split_first() {
            Some((step @ (ProjectionStep::Bound(name) | ProjectionStep::Default(name)), rest)) => {
                let parameter = owner
                    .generics
                    .iter()
                    .find(|parameter| &parameter.name == name.name())?;
                let input = if matches!(step, ProjectionStep::Bound(_)) {
                    parameter.bound.as_deref()?
                } else {
                    parameter.default.as_ref()?
                };
                (input, rest)
            }
            _ => (owner.ty.as_ref()?, evidence.path.as_slice()),
        };
        Some(original_subject(root, path))
    }

    /// Steps inside the rejected declaration, in traversal order.
    pub fn path(&self) -> &[ProjectionStep] {
        self.evidence.as_ref().map_or(&[], |details| &details.path)
    }

    /// The resolved wire type of an incompatible conversion, if that attribute was present.
    pub fn conversion(&self, attribute: Conversion) -> Option<&DataType> {
        self.evidence
            .as_ref()?
            .conversions
            .iter()
            .find_map(|(kind, ty)| (*kind == attribute).then_some(ty))
    }

    pub(crate) fn with_conversions(mut self, attrs: &crate::SerdeContainerAttrs) -> Self {
        let evidence = self.evidence.get_or_insert_default();
        for (kind, ty) in [
            (Conversion::Into, &attrs.resolved_into),
            (Conversion::From, &attrs.resolved_from),
            (Conversion::TryFrom, &attrs.resolved_try_from),
        ] {
            if let Some(ty) = ty {
                evidence.conversions.push((kind, ty.clone()));
            }
        }
        self
    }

    pub(crate) fn at(mut self, step: ProjectionStep) -> Self {
        let details = self.evidence.get_or_insert_default();
        // A named reference starts a new declaration-relative path.
        if details.declaration.is_none() {
            details.path.insert(0, step);
        }
        self
    }

    pub(crate) fn with_subject(mut self, ty: &DataType) -> Self {
        self.evidence
            .get_or_insert_default()
            .subject
            .get_or_insert_with(|| ty.clone());
        self
    }

    pub(crate) fn with_rewrite_input(self, input: &DataType) -> Self {
        let subject = original_subject(input, self.path());
        self.with_subject(subject)
    }

    pub(crate) fn in_declaration(mut self, types: &Types, ndt: &NamedDataType) -> Self {
        self.evidence
            .get_or_insert_default()
            .declaration
            .get_or_insert_with(|| Declaration::capture(types, ndt));
        self
    }

    pub(crate) fn in_reference(mut self, types: &Types, reference: &NamedReference) -> Self {
        let details = self.evidence.get_or_insert_default();
        if details.declaration.is_none() {
            details.declaration = Declaration::resolve(types, reference);
        }
        self
    }

    /// Retain the source fields of a closed object whose flattened shape cannot be represented.
    pub(crate) fn unsupported_strict_flatten(
        fields: specta::datatype::NamedFields,
        missing_base: bool,
        open_keys: bool,
    ) -> Self {
        Self::explained(
            ProjectionIssue::StrictFlatten {
                missing_base,
                open_keys,
            },
            |_| ErrorKind::UnsupportedStrictFlatten { fields },
        )
    }

    #[must_use]
    /// Borrow the complete structured projection failure.
    ///
    /// Match the returned [`ErrorKind`] by reference to inspect its paths, names, or fields while keeping the error available to return to the caller. See [the projection example](crate#inspecting-a-projection).
    pub const fn kind(&self) -> &ErrorKind {
        &self.kind
    }

    pub(crate) fn invalid_usage_of_skip(path: impl Into<String>, issue: ProjectionIssue) -> Self {
        Self::explained(issue, |reason| ErrorKind::InvalidUsageOfSkip {
            path: path.into(),
            reason,
        })
    }

    pub(crate) fn invalid_internally_tagged_enum(
        path: impl Into<String>,
        variant: impl Into<String>,
        issue: ProjectionIssue,
    ) -> Self {
        let variant = variant.into();
        Self::explained(issue, |reason| ErrorKind::InvalidInternallyTaggedEnum {
            path: path.into(),
            variant: variant.clone(),
            reason,
        })
        .at(ProjectionStep::Variant(variant))
    }

    pub(crate) fn invalid_enum_representation(issue: ProjectionIssue) -> Self {
        Self::explained(issue, |reason| ErrorKind::InvalidEnumRepresentation {
            reason,
        })
    }

    pub(crate) fn invalid_external_tagged_variant(variant: impl Into<String>) -> Self {
        Self {
            evidence: None,
            kind: ErrorKind::InvalidExternalTaggedVariant {
                variant: variant.into(),
            },
        }
    }

    pub(crate) fn invalid_adjacent_tagged_variant(variant: impl Into<String>) -> Self {
        Self {
            evidence: None,
            kind: ErrorKind::InvalidAdjacentTaggedVariant {
                variant: variant.into(),
            },
        }
    }

    pub(crate) fn invalid_internally_tagged_variant(
        variant: impl Into<String>,
        issue: ProjectionIssue,
    ) -> Self {
        // Validation and rewriting can reject the same payload. Keep the rewrite diagnostic while exposing the same rule at both boundaries.
        let message = match &issue {
            ProjectionIssue::HiddenInternalPayload => Some(
                "a payload hidden only from Specta cannot be represented inside an internal tag",
            ),
            ProjectionIssue::MultipleInternalFields => {
                Some("tuple variant must have exactly one non-skipped field")
            }
            ProjectionIssue::InvalidInternalPayload => Some("payload cannot be merged with a tag"),
            _ => None,
        };
        Self::explained(issue, |reason| ErrorKind::InvalidInternallyTaggedVariant {
            variant: variant.into(),
            reason: message.map(Cow::Borrowed).unwrap_or(reason),
        })
    }

    pub(crate) fn incompatible_rename(
        context: impl Into<Cow<'static, str>>,
        name: impl Into<String>,
        serialize: Option<String>,
        deserialize: Option<String>,
    ) -> Self {
        Self {
            evidence: None,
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
            evidence: None,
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
            evidence: None,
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
        attrs: &crate::SerdeContainerAttrs,
    ) -> Self {
        Self::explained(ProjectionIssue::ConflictingConversions, |reason| {
            ErrorKind::InvalidConversionUsage {
                path: path.into(),
                reason,
            }
        })
        .with_conversions(attrs)
    }

    pub(crate) fn unsupported_serde_custom_codec(
        path: impl Into<String>,
        issue: ProjectionIssue,
    ) -> Self {
        Self::explained(issue, |attribute| ErrorKind::UnsupportedSerdeCustomCodec {
            path: path.into(),
            attribute,
        })
    }

    pub(crate) fn invalid_flatten_target(path: impl Into<String>, issue: ProjectionIssue) -> Self {
        Self::explained(issue, |reason| ErrorKind::InvalidFlattenTarget {
            path: path.into(),
            reason,
        })
    }

    pub(crate) fn invalid_phased_type_usage(
        path: impl Into<String>,
        issue: ProjectionIssue,
    ) -> Self {
        Self::explained(issue, |reason| ErrorKind::InvalidPhasedTypeUsage {
            path: path.into(),
            reason,
        })
    }

    pub(crate) fn invalid_rename_rule(
        attribute: impl Into<Cow<'static, str>>,
        value: impl Into<String>,
    ) -> Self {
        Self {
            evidence: None,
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
            ErrorKind::UnsupportedStrictFlatten { .. } => f.write_str(crate::issue::STRICT_FLATTEN),
        }
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl error::Error for Error {}
