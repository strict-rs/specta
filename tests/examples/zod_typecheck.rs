//! Generates the sources compiled by the `tests/zod-typecheck` harness.

use std::{
    collections::{BTreeSet, HashMap},
    num::NonZeroU16,
    path::Path,
};

use serde::{Deserialize, Serialize};
use specta::{
    Type, Types,
    datatype::{
        DataType, Field, LengthUnit, List, Literal, Map, NamedDataType, Primitive, Reference,
        Refinement, Struct,
    },
};
use specta_typescript::Typescript;
use specta_util::Remapper;
use specta_zod::{Layout, ObjectDeclaration, SchemaNames, TypeAnnotations, Zod};

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IntegerDomains {
    signed8: i8,
    signed16: i16,
    signed32: i32,
    unsigned8: u8,
    unsigned16: u16,
    unsigned32: u32,
}

#[derive(Type, Serialize, Deserialize)]
struct TextDomains {
    text: String,
    scalar: char,
    words: HashMap<String, u8>,
    scalars: HashMap<char, u8>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Tree {
    value: u8,
    children: Vec<Tree>,
}

#[derive(Type, Serialize, Deserialize)]
struct Forward {
    tree: Tree,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Contact {
    #[serde(alias = "display")]
    name: String,
    #[serde(alias = "identifier")]
    id: u32,
    #[serde(default, alias = "years")]
    age: u8,
}

#[derive(Type, Serialize, Deserialize)]
struct Details {
    value: String,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClosedRecord {
    id: u32,
    #[serde(flatten)]
    details: Details,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClosedDetails {
    value: String,
}

#[derive(Type, Serialize, Deserialize)]
struct OpenRecord {
    id: u32,
    #[serde(flatten)]
    details: ClosedDetails,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum Event {
    Entry {
        #[serde(alias = "label")]
        value: String,
    },
    Flattened {
        #[serde(flatten)]
        details: Details,
    },
    Empty,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", deny_unknown_fields)]
enum Adjacent {
    Entry { value: String },
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum External {
    Entry { value: String },
}

#[derive(Type, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Untagged {
    Text { value: String },
    Count { count: u8 },
}

#[derive(Type, Serialize, Deserialize)]
struct Recursive {
    children: Vec<Recursive>,
}

#[derive(Type, Serialize, Deserialize)]
struct Generic<T = String, U = T> {
    first: T,
    second: U,
}

#[derive(Type, Serialize, Deserialize, Eq, Hash, PartialEq)]
struct IntegerKey(i32);

#[derive(Type, Serialize, Deserialize, Eq, Hash, PartialEq)]
struct BooleanKey(bool);

#[derive(Type, Serialize, Deserialize, Eq, Hash, PartialEq)]
struct GenericKey<T>(T);

#[derive(Type, Serialize, Deserialize, Eq, Hash, PartialEq)]
struct OuterKey<T>(GenericKey<T>);

#[derive(Type, Serialize, Deserialize, Eq, Hash, PartialEq)]
enum FiniteKey {
    First,
    Second,
}

#[derive(Type, Serialize, Deserialize)]
struct WireTypes {
    character: char,
    optional_text: Option<String>,
    // `String` is an inline named reference, so a string-keyed map must not
    // import a non-existent `std/string` module in `Layout::Files`.
    string_keys: HashMap<String, String>,
    char_keys: HashMap<char, String>,
    integer_keys: HashMap<i32, String>,
    boolean_keys: HashMap<bool, String>,
    newtype_keys: HashMap<IntegerKey, String>,
    boolean_newtype_keys: HashMap<BooleanKey, String>,
    enum_keys: HashMap<FiniteKey, String>,
    generic_finite_keys: HashMap<GenericKey<FiniteKey>, String>,
    nested_generic_finite_keys: HashMap<OuterKey<FiniteKey>, String>,
    remote_keys: HashMap<keys::RemoteKey, String>,
}

#[derive(Type, Serialize, Deserialize)]
struct DefinedMapKey {
    value: HashMap<i64, String>,
    named: HashMap<DefinedKey, String>,
}

#[derive(Type, Serialize, Deserialize, Eq, Hash, PartialEq)]
struct DefinedKey(i64);

#[derive(Type, Serialize, Deserialize)]
struct OptionalFlattenInner {
    inner: String,
}

#[derive(Type, Serialize, Deserialize)]
struct OptionalFlatten {
    id: String,
    #[serde(flatten)]
    inner: Option<OptionalFlattenInner>,
}

#[derive(Type, Serialize, Deserialize)]
struct ProtoField {
    #[serde(rename = "__proto__")]
    prototype: String,
}

// Reserve the first candidate for the temporary key. The decoder must keep both properties when present and leave an omitted `__proto__` absent.
#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OptionalProto {
    #[serde(rename = "$proto")]
    label: String,
    #[serde(rename = "__proto__")]
    prototype: Option<u8>,
}

#[derive(Type, Serialize, Deserialize)]
struct GenericMap<K: Eq + std::hash::Hash = bool> {
    values: HashMap<K, String>,
}

#[derive(Type, Serialize, Deserialize)]
struct GenericMapHolder {
    booleans: GenericMap<bool>,
    integers: GenericMap<i32>,
    finite: GenericMap<FiniteKey>,
    chained: ChainedDefaultMap,
}

#[derive(Type, Serialize, Deserialize)]
struct ChainedDefaultMap<T = bool, U = T>
where
    U: Eq + std::hash::Hash,
{
    marker: Option<T>,
    values: HashMap<U, String>,
}

#[derive(Type)]
#[allow(dead_code)]
struct OpaqueTypes {
    any: specta_zod::Any<String>,
    unknown: specta_zod::Unknown<String>,
    never: specta_zod::Never<String>,
}

#[derive(Type, Serialize, Deserialize)]
enum ExternalEnum {
    Unit,
    Newtype(String),
    Tuple(i32, bool),
}

#[derive(Type, Serialize, Deserialize)]
enum ContextualExternalPayload {
    Unit,
    Newtype(i32),
}

#[derive(Type, Serialize, Deserialize)]
#[serde(tag = "kind")]
enum ContextualExternalWrapper {
    Value(ContextualExternalPayload),
}

#[derive(Type, Serialize, Deserialize)]
enum MapOnlyExternalPayload<T> {
    First { value: T },
    Second { label: String },
}

#[derive(Type, Serialize, Deserialize)]
#[serde(tag = "kind")]
enum MapOnlyExternalWrapper {
    Value(MapOnlyExternalPayload<i32>),
}

#[derive(Type, Serialize, Deserialize)]
#[serde(untagged)]
enum UntaggedMatchingField {
    Variant {
        #[serde(rename = "Variant")]
        value: String,
    },
    Empty {},
}

// The TypeScript fixture consumes a generic constrained by this type. The
// previous intersection-of-unions lowering expanded it into 2^16 branches.
#[derive(Type, Serialize, Deserialize)]
struct AliasHeavy {
    #[serde(alias = "first_old")]
    first: String,
    #[serde(alias = "second_old")]
    second: String,
    #[serde(alias = "third_old")]
    third: String,
    #[serde(alias = "fourth_old")]
    fourth: String,
    #[serde(alias = "fifth_old")]
    fifth: String,
    #[serde(alias = "sixth_old")]
    sixth: String,
    #[serde(alias = "seventh_old")]
    seventh: String,
    #[serde(alias = "eighth_old")]
    eighth: String,
    #[serde(alias = "ninth_old")]
    ninth: String,
    #[serde(alias = "tenth_old")]
    tenth: String,
    #[serde(alias = "eleventh_old")]
    eleventh: String,
    #[serde(alias = "twelfth_old")]
    twelfth: String,
    #[serde(alias = "thirteenth_old")]
    thirteenth: String,
    #[serde(alias = "fourteenth_old")]
    fourteenth: String,
    #[serde(alias = "fifteenth_old")]
    fifteenth: String,
    #[serde(alias = "sixteenth_old")]
    sixteenth: String,
}

#[derive(Type, Serialize, Deserialize)]
struct OptionalAlias {
    #[serde(default, alias = "value_old")]
    value: Option<String>,
    #[serde(default, alias = "other_old")]
    other: Option<String>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CanonicalModelPricing {
    #[serde(default, alias = "input_cost")]
    input_cost: Option<f64>,
    #[serde(default, alias = "output_cost")]
    output_cost: Option<f64>,
    #[serde(default, alias = "cache_read_cost")]
    cache_read_cost: Option<f64>,
    #[serde(default, alias = "cache_write_cost")]
    cache_write_cost: Option<f64>,
    #[serde(default, alias = "image_cost")]
    image_cost: Option<f64>,
    #[serde(default, alias = "audio_cost")]
    audio_cost: Option<f64>,
    #[serde(default, alias = "request_cost")]
    request_cost: Option<f64>,
    #[serde(default, alias = "training_cost")]
    training_cost: Option<f64>,
    #[serde(default, alias = "batch_discount")]
    batch_discount: Option<f64>,
    #[serde(default, alias = "storage_cost")]
    storage_cost: Option<f64>,
    #[serde(default, alias = "embedding_cost")]
    embedding_cost: Option<f64>,
    #[serde(default, alias = "search_cost")]
    search_cost: Option<f64>,
    #[serde(default, alias = "reasoning_cost")]
    reasoning_cost: Option<f64>,
    #[serde(default, alias = "minimum_cost")]
    minimum_cost: Option<f64>,
    #[serde(default, alias = "currency_code")]
    currency_code: Option<String>,
    #[serde(default, alias = "billing_unit")]
    billing_unit: Option<String>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogProvider {
    #[serde(default, alias = "display_name")]
    display_name: Option<String>,
    #[serde(default, alias = "base_url")]
    base_url: Option<String>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogCapability {
    #[serde(default, alias = "supports_tools")]
    supports_tools: Option<bool>,
    #[serde(default, alias = "context_window")]
    context_window: Option<u32>,
}

macro_rules! optional_alias_part {
    ($name:ident, $field:ident: $ty:ty, $alias:literal) => {
        #[derive(Type, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct $name {
            #[serde(default, alias = $alias)]
            $field: Option<$ty>,
        }
    };
}

optional_alias_part!(ThinkingEffort, effort_levels: Vec<String>, "effort_levels");
optional_alias_part!(ThinkingReasoning, include_reasoning_in_response: bool, "include_reasoning_in_response");
optional_alias_part!(ThinkingOutput, counts_against_output: bool, "counts_against_output");
optional_alias_part!(ThinkingSummary, supports_summary: bool, "supports_summary");
optional_alias_part!(ThinkingBudget, supports_budget: bool, "supports_budget");
optional_alias_part!(ThinkingMinimum, minimum_effort: String, "minimum_effort");
optional_alias_part!(ThinkingMaximum, maximum_effort: String, "maximum_effort");
optional_alias_part!(ThinkingDefault, default_effort: String, "default_effort");
optional_alias_part!(ThinkingFormat, summary_format: String, "summary_format");
optional_alias_part!(ThinkingUnit, budget_unit: String, "budget_unit");
optional_alias_part!(ThinkingTokens, reasoning_tokens: u32, "reasoning_tokens");
optional_alias_part!(ThinkingVisible, visible_tokens: u32, "visible_tokens");
optional_alias_part!(ThinkingStreaming, supports_streaming: bool, "supports_streaming");
optional_alias_part!(ThinkingTraces, supports_traces: bool, "supports_traces");
optional_alias_part!(ThinkingRedaction, supports_redaction: bool, "supports_redaction");
optional_alias_part!(ThinkingEncryption, supports_encryption: bool, "supports_encryption");
optional_alias_part!(ThinkingCache, caches_reasoning: bool, "caches_reasoning");
optional_alias_part!(ThinkingParallel, supports_parallel: bool, "supports_parallel");
optional_alias_part!(ThinkingToolUse, supports_tool_use: bool, "supports_tool_use");
optional_alias_part!(ThinkingRetention, retention_days: u32, "retention_days");

#[derive(Type, Serialize, Deserialize)]
struct ThinkingConfig {
    #[serde(flatten)]
    effort: ThinkingEffort,
    #[serde(flatten)]
    reasoning: ThinkingReasoning,
    #[serde(flatten)]
    output: ThinkingOutput,
    #[serde(flatten)]
    summary: ThinkingSummary,
    #[serde(flatten)]
    budget: ThinkingBudget,
    #[serde(flatten)]
    minimum: ThinkingMinimum,
    #[serde(flatten)]
    maximum: ThinkingMaximum,
    #[serde(flatten)]
    default: ThinkingDefault,
    #[serde(flatten)]
    format: ThinkingFormat,
    #[serde(flatten)]
    unit: ThinkingUnit,
    #[serde(flatten)]
    tokens: ThinkingTokens,
    #[serde(flatten)]
    visible: ThinkingVisible,
    #[serde(flatten)]
    streaming: ThinkingStreaming,
    #[serde(flatten)]
    traces: ThinkingTraces,
    #[serde(flatten)]
    redaction: ThinkingRedaction,
    #[serde(flatten)]
    encryption: ThinkingEncryption,
    #[serde(flatten)]
    cache: ThinkingCache,
    #[serde(flatten)]
    parallel: ThinkingParallel,
    #[serde(flatten)]
    tool_use: ThinkingToolUse,
    #[serde(flatten)]
    retention: ThinkingRetention,
}

#[derive(Type, Serialize, Deserialize)]
struct ExtensibleThinkingConfig {
    #[serde(flatten)]
    config: ThinkingConfig,
    #[serde(flatten)]
    extra: HashMap<String, String>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum CanonicalModelThinking {
    Configured(ThinkingConfig),
    Extensible(ExtensibleThinkingConfig),
}

#[derive(Type, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogMetadata {
    #[serde(default, alias = "display_label")]
    display_label: Option<String>,
    #[serde(default, alias = "release_stage")]
    release_stage: Option<String>,
    #[serde(default, alias = "documentation_url")]
    documentation_url: Option<String>,
    #[serde(default, alias = "deprecation_date")]
    deprecation_date: Option<String>,
    #[serde(flatten)]
    extra: HashMap<String, String>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogLimits {
    #[serde(default, alias = "max_input_tokens")]
    max_input_tokens: Option<u32>,
    #[serde(default, alias = "max_output_tokens")]
    max_output_tokens: Option<u32>,
    #[serde(default, alias = "max_images")]
    max_images: Option<u32>,
    #[serde(default, alias = "max_tools")]
    max_tools: Option<u32>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogEntry {
    #[serde(default, alias = "model_id")]
    model_id: Option<String>,
    #[serde(default, alias = "provider_info")]
    provider_info: Option<CatalogProvider>,
    #[serde(default, alias = "model_pricing")]
    model_pricing: Option<CanonicalModelPricing>,
    #[serde(default, alias = "model_capability")]
    model_capability: Option<CatalogCapability>,
    #[serde(default, alias = "model_thinking")]
    model_thinking: Option<CanonicalModelThinking>,
    #[serde(default, alias = "model_limits")]
    model_limits: Option<CatalogLimits>,
    #[serde(default, alias = "model_metadata")]
    model_metadata: Option<CatalogMetadata>,
}

#[derive(Type, Serialize, Deserialize)]
struct CatalogResponse {
    entries: Vec<CatalogEntry>,
}

#[derive(Type, Serialize, Deserialize)]
struct Pick {
    value: String,
}

mod r#type {
    use super::*;

    #[derive(Type, Serialize, Deserialize)]
    pub struct KeywordModule {
        value: String,
    }

    #[derive(Type, Serialize, Deserialize)]
    pub struct SameKeywordModule {
        value: KeywordModule,
    }

    #[allow(clippy::module_inception)]
    pub mod r#type {
        use super::*;

        #[derive(Type, Serialize, Deserialize)]
        pub struct NestedKeywordModule {
            value: String,
        }
    }
}

mod keys {
    use super::*;

    #[derive(Type, Serialize, Deserialize, Eq, Hash, PartialEq)]
    pub struct RemoteKey(pub i8);
}

#[derive(Type, Serialize, Deserialize)]
struct UsesKeywordModule {
    value: r#type::KeywordModule,
    same_module: r#type::SameKeywordModule,
    nested: r#type::r#type::NestedKeywordModule,
}

// A constant has a narrower wire domain than its Rust storage type. Keep the actual Serde decoder here so the generated discriminator can be compared with the same accepted values.
#[derive(Clone, Serialize, Deserialize)]
#[serde(try_from = "bool", into = "bool")]
struct Flag<const VALUE: bool>;

impl<const VALUE: bool> From<Flag<VALUE>> for bool {
    fn from(_: Flag<VALUE>) -> Self {
        VALUE
    }
}

impl<const VALUE: bool> TryFrom<bool> for Flag<VALUE> {
    type Error = &'static str;
    fn try_from(value: bool) -> Result<Self, Self::Error> {
        (value == VALUE)
            .then_some(Self)
            .ok_or("incorrect discriminator")
    }
}

impl<const VALUE: bool> Type for Flag<VALUE> {
    fn definition(_: &mut Types) -> DataType {
        Literal::Boolean(VALUE).into()
    }
}

#[derive(Type, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Reply<T, E> {
    Accepted { accepted: Flag<true>, value: T },
    Refused { accepted: Flag<false>, problem: E },
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Detail {
    code: String,
    line: NonZeroU16,
}

#[derive(Type, Serialize, Deserialize)]
struct Branch<T> {
    item: T,
    children: Vec<Branch<T>>,
}

#[derive(Type, Serialize, Deserialize)]
struct Mixed<T> {
    required: Box<T>,
    #[specta(optional)]
    optional: T,
    siblings: Vec<T>,
    detail: Detail,
}

// Both variants accept a record with a value. The first successful decoder wins, even when the second decoder would produce a different result.
#[derive(Type, Serialize, Deserialize)]
#[serde(untagged)]
enum Overlap<T, U> {
    First { value: T },
    Second { value: U },
}

#[derive(Type, Serialize, Deserialize)]
struct Dependent<T, U = T> {
    original: T,
    replacement: U,
}

#[derive(Type, Serialize, Deserialize)]
struct CheckedRoot {
    response: Reply<Branch<String>, Detail>,
    pair: Generic<u16, u16>,
    branches: Branch<Generic<u8, String>>,
    names: BTreeSet<String>,
    wide: HashMap<u64, NonZeroU16>,
}

// Select the structural requirement by the declaration handle. The exporter must accept any parameter name and position, and the concrete problem still carries its extra fields.
fn checked_types() -> Result<Types, &'static str> {
    let mut types = Types::default()
        .register::<CheckedRoot>()
        .register::<Mixed<String>>()
        .register::<Overlap<String, String>>()
        .register::<GenericMapHolder>()
        .register::<Untagged>();
    specta_tests::register_key_factories(&mut types);
    let DataType::Reference(Reference::Named(handle)) =
        types.define::<Reply<Branch<String>, Detail>>()
    else {
        return Err("the generic reply must have a declaration");
    };
    // This module is used only in a type parameter bound. File exports must import it even though there is no call to its runtime schema.
    let mut code = NamedDataType::new("Code");
    code.module_path = "constraints".into();
    code.ty = Some(Primitive::str.into());
    let code = types.declare(code);
    let mut has_code = NamedDataType::new("HasCode");
    has_code.module_path = "constraints".into();
    has_code.ty = Some(
        Struct::named()
            .field("code", Field::new(code.reference(vec![]).into()))
            .build(),
    );
    let has_code = types.declare(has_code);
    let reply = types.get_mut(&handle).ok_or("the reply is missing")?;
    let problem = reply
        .generics
        .to_mut()
        .iter_mut()
        .find(|parameter| parameter.name == "E")
        .ok_or("the problem slot is missing")?;
    problem.bound = Some(Box::new(has_code.reference(vec![]).into()));
    let DataType::Reference(Reference::Named(dependent)) = types.define::<Dependent<String>>()
    else {
        return Err("the dependent pair must have a declaration");
    };
    let pair = types
        .get_mut(&dependent)
        .ok_or("the dependent pair is missing")?;
    let [original, replacement] = pair.generics.to_mut().as_mut_slice() else {
        return Err("the dependent pair requires both parameters");
    };
    // A caller can replace the original with a narrower type. The default and the bound both refer to the first validator's output.
    replacement.bound = Some(Box::new(original.reference().into()));

    let mut domains = NamedDataType::new("Domains");
    let text = |unit, min, max| {
        DataType::from(Primitive::str).refined(Refinement::Text {
            unit,
            min,
            max: Some(max),
        })
    };
    let mut record = Struct::named()
        .field(
            "level",
            DataType::from(Primitive::u16).refined(Refinement::range(1..5)),
        )
        .field(
            "ratio",
            DataType::from(Primitive::f64).refined(Refinement::range(0..=1)),
        )
        .field(
            "total",
            DataType::from(Primitive::str).refined(Refinement::Decimal(Primitive::u64)),
        )
        .field(
            "delta",
            DataType::from(Primitive::str).refined(Refinement::Decimal(Primitive::i128)),
        )
        .field(
            "key",
            text(LengthUnit::Utf8Bytes, 1, 4).refined(Refinement::Brand("Key".into())),
        )
        .field("symbol", text(LengthUnit::UnicodeScalars, 1, 1))
        .field("units", text(LengthUnit::Utf16Units, 2, 2))
        .field(
            "items",
            DataType::from(List::new(Primitive::u8.into()))
                .refined(Refinement::Cardinality {
                    min: 1,
                    max: Some(3),
                })
                .refined(Refinement::Unique),
        )
        .field(
            "required",
            DataType::Nullable(Box::new(Primitive::str.into())),
        )
        .field("status", DataType::from(Literal::String("ready".into())))
        .field(
            "flags",
            DataType::Map(Map::new(
                Literal::Boolean(true).into(),
                Primitive::u8.into(),
            )),
        )
        .field(
            "part",
            text(LengthUnit::UnicodeScalars, 2, 3).refined(Refinement::Decimal(Primitive::u8)),
        )
        .field("revision", DataType::from(Literal::Integer(3)))
        .build_struct();
    record
        .attributes
        .insert("serde:container:deny_unknown_fields", true);
    domains.ty = Some(record.into());
    types.declare(domains);
    Ok(types)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut types = Remapper::new()
        .rule(
            Primitive::i64.into(),
            specta_zod::define("z.string()").into(),
        )
        .remap_types(
            Types::default()
                .register::<Recursive>()
                .register::<Generic>()
                .register::<WireTypes>()
                .register::<DefinedMapKey>()
                .register::<OptionalFlatten>()
                .register::<ProtoField>()
                .register::<OptionalProto>()
                .register::<GenericMapHolder>()
                .register::<OpaqueTypes>()
                .register::<ExternalEnum>()
                .register::<ContextualExternalWrapper>()
                .register::<MapOnlyExternalWrapper>()
                .register::<UntaggedMatchingField>()
                .register::<UsesKeywordModule>(),
        );
    specta_tests::register_wire_constraints(&mut types);
    let z_type = {
        let mut ndt = NamedDataType::new("PreludeCollision");
        ndt.module_path = "z".into();
        ndt.ty = Some(Primitive::str.into());
        types.declare(ndt)
    };
    {
        let mut ndt = NamedDataType::new("UsesZ");
        ndt.module_path = "other".into();
        ndt.ty = Some(specta::datatype::DataType::Reference(
            z_type.reference(vec![]),
        ));
        types.declare(ndt)
    };
    let root_type = {
        let mut ndt = NamedDataType::new("RootReference");
        ndt.module_path = "".into();
        ndt.ty = Some(Primitive::str.into());
        types.declare(ndt)
    };
    {
        let mut ndt = NamedDataType::new("UsesRoot");
        ndt.module_path = "other".into();
        ndt.ty = Some(specta::datatype::DataType::Reference(
            root_type.reference(vec![]),
        ));
        types.declare(ndt)
    };
    let parent_type = {
        let mut ndt = NamedDataType::new("ParentReference");
        ndt.module_path = "parent".into();
        ndt.ty = Some(Primitive::str.into());
        types.declare(ndt)
    };
    {
        let mut ndt = NamedDataType::new("UsesParent");
        ndt.module_path = "parent::child".into();
        ndt.ty = Some(specta::datatype::DataType::Reference(
            parent_type.reference(vec![]),
        ));
        types.declare(ndt)
    };
    let index_type = {
        let mut ndt = NamedDataType::new("IndexType");
        ndt.module_path = "index".into();
        ndt.ty = Some(Primitive::str.into());
        types.declare(ndt)
    };
    {
        let mut ndt = NamedDataType::new("UsesIndex");
        ndt.module_path = "other".into();
        ndt.ty = Some(specta::datatype::DataType::Reference(
            index_type.reference(vec![]),
        ));
        types.declare(ndt)
    };
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("zod-typecheck/generated");
    std::fs::create_dir_all(&out).unwrap();

    let records = Types::default()
        .register::<Contact>()
        .register::<ClosedRecord>()
        .register::<OpenRecord>()
        .register::<Event>()
        .register::<Adjacent>()
        .register::<External>()
        .register::<Untagged>()
        .register::<Recursive>()
        .register::<Forward>()
        .register::<TextDomains>()
        .register::<IntegerDomains>();
    let exporter = Zod::default()
        .schema_names(SchemaNames::ByDeclaration)
        .object_declaration(ObjectDeclaration::Interface);
    // The separate checked graph exercises both a lazy concrete initializer and a recursive factory. Keep the original pair of modules as controls for each annotation mode's defaults.
    let checked = checked_types()?;
    for (file, layout, annotations) in [
        ("checked.ts", Layout::FlatFile, TypeAnnotations::Explicit),
        (
            "checked-namespaces.ts",
            Layout::Namespaces,
            TypeAnnotations::Explicit,
        ),
        (
            "checked-prefixed.ts",
            Layout::ModulePrefixedName,
            TypeAnnotations::Inferred,
        ),
        ("checked-files", Layout::Files, TypeAnnotations::Explicit),
    ] {
        exporter
            .clone()
            .layout(layout)
            .type_annotations(annotations)
            .checked_factories(true)
            .export_to(out.join(file), &checked, specta_serde::PhasesFormat)?;
    }
    let mut directional = Types::default();
    let wire = specta_serde::phased(Primitive::u8.into(), Primitive::bool.into());
    specta_tests::directional_items(&mut directional, wire);
    for (file, phase) in [
        ("sent.ts", specta_serde::Phase::Serialize),
        ("received.ts", specta_serde::Phase::Deserialize),
    ] {
        exporter
            .clone()
            .type_annotations(TypeAnnotations::Explicit)
            .checked_factories(true)
            .export_to(out.join(file), &directional, phase)?;
    }
    // Both modules exercise the same concrete records. Without checked factories, only the inferred export accepts the generic declaration.
    exporter
        .clone()
        .type_annotations(TypeAnnotations::Explicit)
        .export_to(
            out.join("explicit.ts"),
            &records,
            specta_serde::PhasesFormat,
        )
        .unwrap();
    exporter
        .export_to(
            out.join("records.ts"),
            &records.register::<Generic>(),
            specta_serde::PhasesFormat,
        )
        .unwrap();

    Zod::default()
        .export_to(out.join("bindings.ts"), &types, specta_serde::Format)
        .unwrap();
    Zod::default()
        .layout(Layout::Namespaces)
        .export_to(out.join("namespaces.ts"), &types, specta_serde::Format)
        .unwrap();
    let mut module_prefixed_types = Types::default();
    let module_prefixed_root = {
        let mut ndt = NamedDataType::new("RootType");
        ndt.module_path = "".into();
        ndt.ty = Some(Primitive::str.into());
        module_prefixed_types.declare(ndt)
    };
    {
        let mut ndt = NamedDataType::new("UsesRootType");
        ndt.module_path = "".into();
        ndt.ty = Some(specta::datatype::DataType::Reference(
            module_prefixed_root.reference(vec![]),
        ));
        module_prefixed_types.declare(ndt)
    };
    Zod::default()
        .layout(Layout::ModulePrefixedName)
        .export_to(
            out.join("module-prefixed.ts"),
            &module_prefixed_types,
            specta_serde::Format,
        )
        .unwrap();
    Zod::default()
        .layout(Layout::Files)
        .with_raw("export const runtime = true;")
        .export_to(out.join("files"), &types, specta_serde::Format)
        .unwrap();
    let alias_types = Types::default()
        .register::<AliasHeavy>()
        .register::<OptionalAlias>()
        .register::<CatalogResponse>()
        .register::<CatalogEntry>()
        .register::<CatalogProvider>()
        .register::<CanonicalModelPricing>()
        .register::<CatalogCapability>()
        .register::<CanonicalModelThinking>()
        .register::<CatalogLimits>()
        .register::<CatalogMetadata>()
        .register::<Pick>();
    Typescript::default()
        .export_to(
            out.join("serde-aliases.ts"),
            &alias_types,
            specta_serde::Format,
        )
        .unwrap();
    Ok(())
}
