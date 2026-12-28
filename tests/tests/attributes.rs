use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use specta::datatype::{
    Attributes, DataType, Field, Fields, NamedFields, Primitive, Struct, StructBuilder,
    UnnamedFields,
};

fn hash(attributes: &Attributes) -> u64 {
    let mut hasher = DefaultHasher::new();
    attributes.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn insert_replaces_an_existing_key() {
    let mut attributes = Attributes::default();
    attributes.insert("a", 1u32);
    attributes.insert("a", 2u32);

    assert_eq!(attributes.len(), 1);
    assert_eq!(attributes.get_as::<u32>("a"), Some(&2));
}

#[test]
fn get_as_requires_the_stored_type() {
    let mut attributes = Attributes::default();
    attributes.insert("a", "value".to_string());

    assert_eq!(
        attributes.get_as::<String>("a").map(String::as_str),
        Some("value")
    );
    assert_eq!(attributes.get_as::<u32>("a"), None);
    assert!(attributes.contains_key("a"));
    assert!(!attributes.contains_key("b"));
}

#[test]
fn remove_reports_whether_the_key_was_present() {
    let mut attributes = Attributes::default();
    attributes.insert("a", true);
    attributes.insert("b", true);

    assert!(attributes.remove("a"));
    assert!(!attributes.remove("a"));
    assert_eq!(attributes.len(), 1);
    assert!(attributes.contains_key("b"));
}

#[test]
fn removing_selected_keys_preserves_the_other_values_and_clones() {
    let mut keep = Attributes::default();
    keep.insert("keep", vec![1_u8, 2]);
    let mut attrs = keep.clone();
    attrs.insert("first", 1_u16);
    attrs.insert("last", false);
    let original = attrs.clone();
    let keys = [
        "first".to_owned(),
        "missing".to_owned(),
        "first".to_owned(),
        "last".to_owned(),
    ];
    attrs.remove_all(keys.iter().map(String::as_str));
    assert_eq!(attrs, keep);
    assert_eq!(original.get_as::<u16>("first"), Some(&1));
    assert_eq!(original.get_as::<bool>("last"), Some(&false));
    attrs.remove_all([]);
    assert_eq!(attrs, keep);
}

#[test]
fn concrete_builders_preserve_field_layout_and_container_metadata() {
    const RECORD: StructBuilder<NamedFields> = Struct::named();
    const TUPLE: StructBuilder<UnnamedFields> = Struct::unnamed();
    let ty = DataType::Primitive(Primitive::bool);
    let optional = Field::new(ty.clone()).optional();
    let named = RECORD
        .field("flag", ty.clone())
        .field("other", optional.clone());
    let unnamed = TUPLE.field(ty.clone()).field(optional.clone());
    let record = named.clone().build_struct();
    let tuple = unnamed.clone().build_struct();
    assert!(matches!(&record.fields, Fields::Named(fields)
        if fields.fields == [("flag".into(), Field::new(ty.clone())), ("other".into(), optional.clone())]));
    assert!(matches!(&tuple.fields, Fields::Unnamed(fields)
        if fields.fields == [Field::new(ty), optional]));
    for (mut concrete, ordinary) in [(record, named.build()), (tuple, unnamed.build())] {
        assert_eq!(DataType::from(concrete.clone()), ordinary);
        concrete.attributes.insert("version", 3_u8);
        let DataType::Struct(registered) = DataType::from(concrete) else {
            panic!("a struct must preserve its container");
        };
        assert_eq!(registered.attributes.get_as::<u8>("version"), Some(&3));
    }
}

#[test]
fn extend_prefers_the_incoming_value() {
    let mut attributes = Attributes::default();
    attributes.insert("a", 1u32);
    attributes.insert("b", 1u32);

    let mut other = Attributes::default();
    other.insert("b", 2u32);
    other.insert("c", 2u32);
    attributes.extend(other);

    assert_eq!(attributes.len(), 3);
    assert_eq!(attributes.get_as::<u32>("a"), Some(&1));
    assert_eq!(attributes.get_as::<u32>("b"), Some(&2));
    assert_eq!(attributes.get_as::<u32>("c"), Some(&2));
}

#[test]
fn equality_and_hash_ignore_insertion_order() {
    let mut forwards = Attributes::default();
    forwards.insert("a", 1u32);
    forwards.insert("b", "two".to_string());

    let mut backwards = Attributes::default();
    backwards.insert("b", "two".to_string());
    backwards.insert("a", 1u32);

    assert_eq!(forwards, backwards);
    assert_eq!(hash(&forwards), hash(&backwards));
    assert_eq!(format!("{forwards:?}"), format!("{backwards:?}"));

    backwards.insert("a", 2u32);
    assert_ne!(forwards, backwards);
}

#[test]
fn iter_yields_every_entry() {
    let mut attributes = Attributes::default();
    attributes.insert("a", 1u32);
    attributes.insert("b", 2u32);

    let mut entries = attributes
        .iter()
        .map(|(key, value)| (key, value.downcast_ref::<u32>().copied()))
        .collect::<Vec<_>>();
    entries.sort();

    assert_eq!(entries, [("a", Some(1)), ("b", Some(2))]);
}
