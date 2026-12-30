use std::borrow::Cow;

use specta::datatype::NamedReference;

pub(crate) const STRICT_FLATTEN: &str =
    "Strict flattened fields require a merged object projection";

/// The specific rule behind a Serde projection failure.
///
/// [`ErrorKind`](crate::ErrorKind) groups failures by operation. For example, an alias collision and an omission that shifts tuple positions both prevent a unified projection. Use [`Error::issue`](crate::Error::issue) to distinguish those cases without parsing the diagnostic. [`Error::path`](crate::Error::path) locates the rejected field or variant in its declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProjectionIssue {
    /// A struct declares an enum identifier attribute.
    IdentifierOnStruct,
    /// A struct requests an untagged enum representation.
    UntaggedStruct,
    /// A struct declares an enum content field.
    ContentOnStruct,
    /// A struct without named fields cannot contain the declared tag.
    TagRequiresNamedFields,
    /// A tagged struct needs a declaration name or a Serde rename to provide the tag value.
    MissingTagValue,
    /// An enum requests a struct default.
    DefaultOnEnum,
    /// A newtype's only field was skipped even though Serde sends it as the bare payload.
    SkippedNewtypePayload,
    /// A nonempty enum has no unskipped variants.
    AllVariantsSkipped,
    /// The shared formatter cannot choose a side of an explicit [`Phased`](crate::Phased) value.
    ExplicitPhases,
    /// A declaration projected in both directions refers to a split declaration.
    SplitReference(NamedReference),
    /// A container requests both identifier modes.
    ConflictingIdentifiers,
    /// An identifier enum accepts additional input spellings on deserialization.
    IdentifierNeedsPhases,
    /// A variant identifier has a payload.
    NonUnitVariantIdentifier(String),
    /// A field identifier has a payload outside the final newtype fallback.
    InvalidFieldIdentifier(String),
    /// A container declares both `from` and `try_from`. See [`Error::conversion`](crate::Error::conversion) for their targets.
    ConflictingConversions,
    /// A different field already accepts the rejected field's alias.
    FieldAliasCollision {
        /// The spelling that has two possible destinations.
        alias: String,
        /// The Rust field that already accepts that spelling.
        owner: String,
    },
    /// A different variant already accepts the rejected variant's alias.
    VariantAliasCollision {
        /// The spelling that has two possible destinations.
        alias: String,
        /// The Rust variant that already accepts that spelling.
        owner: String,
    },
    /// Omitting a tuple element would move another element into its place.
    NonTrailingOmission {
        /// The source index of the conditionally serialized element.
        omitted: usize,
        /// The source index of the next element that can be serialized.
        following: usize,
    },
    /// A tuple struct serializes as a sequence instead of named entries.
    FlattenedTupleStruct,
    /// The flattened wire value has no object entries.
    FlattenedNonObject,
    /// The combined keys cannot express a closed object.
    StrictFlatten {
        /// No ordinary field can carry the outer policy.
        missing_base: bool,
        /// The flattened fields admit arbitrary keys.
        open_keys: bool,
    },
    /// The field has no declared representation for `serialize_with`.
    SerializeWith,
    /// The field has no declared representation for `deserialize_with`.
    DeserializeWith,
    /// The field has no declared representation for a `with` module.
    With,
    /// An adjacent variant omits its content on output but requires a null content field on input.
    SkippedAdjacentPayload,
    /// A tagged variant follows an untagged variant.
    TaggedAfterUntagged(String),
    /// A fallback variant needs a tag to match.
    OtherWithoutTag,
    /// More than one variant declares `other`, in declaration order.
    MultipleOtherVariants(Vec<String>),
    /// A fallback variant carries a payload.
    NonUnitOther(String),
    /// A common tag domain would admit a known name as a fallback.
    OtherNeedsPhases,
    /// An enum has a content field but no tag.
    ContentWithoutTag(String),
    /// An adjacent enum uses this field for both tag and content.
    DuplicateTagField(String),
    /// Specta cannot see the payload Serde needs to merge with the tag.
    HiddenInternalPayload,
    /// An internally tagged tuple variant has more than one serialized field.
    MultipleInternalFields,
    /// An internally tagged payload cannot contribute object entries.
    InvalidInternalPayload,
    /// An instantiation would require a different tag representation from its generic declaration.
    ContextDependentTag,
    /// An external fallback payload cannot be merged into the internal tag.
    ExternalFallback,
    /// An inline untagged payload cannot supply entries for the internal tag.
    InlineUntaggedPayload,
    /// An untagged payload cannot supply entries for the internal tag.
    UntaggedPayload,
}

impl ProjectionIssue {
    // Preserve the reason strings exposed by ErrorKind. Derive them from the typed decision at the point of rejection so callers never have to reconstruct the decision from text.
    pub(crate) fn description(&self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::IdentifierOnStruct => "`#[serde(variant_identifier)]` and `#[serde(field_identifier)]` are only valid on enums",
            Self::UntaggedStruct => "`#[serde(untagged)]` is only valid on enums",
            Self::ContentOnStruct => "`#[serde(content = ...)]` is only valid on enums",
            Self::TagRequiresNamedFields => "`#[serde(tag = ...)]` on structs requires named fields",
            Self::MissingTagValue => "`#[serde(tag = ...)]` on structs requires either a named type or `#[serde(rename = ...)]`",
            Self::DefaultOnEnum => "`#[serde(default)]` is only valid on structs",
            Self::SkippedNewtypePayload => "serde ignores `skip` on a newtype struct's only field (the wire format stays the bare inner value), so the export cannot represent it; remove the attribute -- it has no effect on the serde wire format",
            Self::AllVariantsSkipped => "all variants are skipped, resulting in an invalid non-empty enum",
            Self::ExplicitPhases => "`specta_serde::Phased<Serialize, Deserialize>` requires `PhasesFormat`",
            Self::SplitReference(_) => "a shared declaration cannot reference a split type",
            Self::ConflictingIdentifiers => "`variant_identifier` and `field_identifier` cannot be used together",
            Self::IdentifierNeedsPhases => "identifier enums require `PhasesFormat` because they widen deserialize-only input shape",
            Self::NonUnitVariantIdentifier(name) => return format!("`variant_identifier` requires all unit variants, but variant `{name}` is not unit").into(),
            Self::InvalidFieldIdentifier(name) => return format!("`field_identifier` requires unit variants and an optional final newtype fallback; invalid variant `{name}`").into(),
            Self::ConflictingConversions => "`from` and `try_from` cannot be used together",
            Self::FieldAliasCollision { alias, owner } => return format!("field alias `{alias}` collides with a key already accepted by `{owner}`; unified alias lowering cannot represent serde's key precedence safely").into(),
            Self::VariantAliasCollision { alias, owner } => return format!("variant alias `{alias}` collides with a name already accepted by `{owner}`; unified alias lowering cannot represent serde's name precedence safely").into(),
            Self::NonTrailingOmission { .. } => "`skip_serializing_if` on an unnamed field is only representable on the final live field because omitting an earlier element shifts every following value",
            Self::FlattenedTupleStruct => "tuple structs serialize as a sequence; serde can only flatten structs and maps",
            Self::FlattenedNonObject => "serde can only flatten structs and maps, but this field's type serializes as a sequence, tuple, or scalar value",
            Self::StrictFlatten { .. } => STRICT_FLATTEN,
            Self::SerializeWith => "serialize_with",
            Self::DeserializeWith => "deserialize_with",
            Self::With => "with",
            Self::SkippedAdjacentPayload => "`#[serde(skip)]` on an adjacently tagged newtype variant's non-`Option` field requires `PhasesFormat` because serde's serializer omits the `content` key while its deserializer requires `content: null`",
            Self::TaggedAfterUntagged(name) => return format!("`#[serde(untagged)]` variants must be ordered last, but variant `{name}` appears after an untagged variant").into(),
            Self::OtherWithoutTag => "`#[serde(other)]` requires a tagged enum representation",
            Self::MultipleOtherVariants(_) => "`#[serde(other)]` can only be used on a single enum variant",
            Self::NonUnitOther(name) => return format!("`#[serde(other)]` variant `{name}` must be a unit variant").into(),
            Self::OtherNeedsPhases => "`#[serde(other)]` requires `PhasesFormat` because a shared tag type cannot exclude known variants soundly",
            Self::ContentWithoutTag(_) => "`content` is set without `tag`",
            Self::DuplicateTagField(_) => "serde adjacent tagging requires distinct `tag` and `content` field names",
            Self::HiddenInternalPayload => "a payload hidden only from Specta cannot be merged with an internal tag",
            Self::MultipleInternalFields => "tuple variant must have at most one non-skipped field",
            Self::InvalidInternalPayload => "payload cannot be merged with an internal tag",
            Self::ContextDependentTag => "a concrete generic payload requires context-sensitive enum encoding; use a non-generic wrapper variant",
            Self::ExternalFallback => "an external enum payload with `#[serde(other)]` cannot be represented generically inside an internal tag",
            Self::InlineUntaggedPayload => "an inline untagged payload cannot be merged with an internal tag",
            Self::UntaggedPayload => "untagged payload cannot be merged with a tag",
        })
    }
}
