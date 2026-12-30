use std::time::SystemTime;

use specta::{
    Type, Types,
    datatype::{DataType, Fields, NamedReferenceType, Primitive, Reference},
};

pub(super) fn inline_data_type(data_type: &DataType) -> &DataType {
    match data_type {
        DataType::Reference(Reference::Named(reference)) => match &reference.inner {
            NamedReferenceType::Inline { dt, .. } => inline_data_type(dt),
            _ => data_type,
        },
        _ => data_type,
    }
}

fn named_data_type<T: Type>(name: &str) -> DataType {
    let mut types = Types::default();
    T::definition(&mut types);
    types
        .iter_unsorted()
        .find(|data_type| data_type.name == name)
        .and_then(|data_type| data_type.ty.clone())
        .unwrap_or_else(|| panic!("missing named datatype {name}"))
}

fn assert_untagged(data_type: &DataType) {
    let DataType::Enum(data_type) = inline_data_type(data_type) else {
        panic!("expected enum, got {data_type:#?}");
    };
    assert_eq!(
        data_type
            .attributes
            .get_as::<bool>("serde:container:untagged"),
        Some(&true)
    );
}

fn assert_variable_list<T: Type>(element: Primitive) {
    let mut types = Types::default();
    let data_type = T::definition(&mut types);
    let DataType::List(list) = inline_data_type(&data_type) else {
        panic!("expected list, got {data_type:#?}");
    };
    assert_eq!(list.length, None);
    assert_eq!(list.ty.as_ref(), &DataType::Primitive(element));
}

#[test]
fn both_ipnetwork_versions_export_the_callers_address_types_as_strings() {
    let mut types = Types::default();
    for ty in [
        ipnetwork021::IpNetwork::definition(&mut types),
        ipnetwork021::Ipv4Network::definition(&mut types),
        ipnetwork021::Ipv6Network::definition(&mut types),
        ipnetwork::IpNetwork::definition(&mut types),
        ipnetwork::Ipv4Network::definition(&mut types),
        ipnetwork::Ipv6Network::definition(&mut types),
    ] {
        assert_eq!(inline_data_type(&ty), &DataType::Primitive(Primitive::str));
    }
}

#[test]
fn nested_passthrough_wrappers_use_concrete_generics() {
    let mut types = Types::default();
    let data_type = <Box<Box<u32>>>::definition(&mut types);

    assert_eq!(
        inline_data_type(&data_type),
        &DataType::Primitive(Primitive::u32)
    );
    assert!(!format!("{data_type:#?}").contains("Recursive"));
}

#[derive(Type)]
#[specta(collect = false)]
struct RecursiveNode {
    child: Option<Box<RecursiveNode>>,
}

#[test]
fn concrete_wrapper_generics_preserve_named_recursion() {
    let mut types = Types::default();
    let root = RecursiveNode::definition(&mut types);
    let DataType::Reference(Reference::Named(handle)) = &root else {
        panic!("expected a named node");
    };
    let Some(DataType::Struct(node)) = &types.get(handle).expect("registered node").ty else {
        panic!("expected a node body");
    };
    let Fields::Named(fields) = &node.fields else {
        panic!("expected named fields");
    };
    assert!(matches!(fields.fields.as_slice(), [(name, child)]
        if name == "child" && child.ty == Some(DataType::Nullable(Box::new(root)))));
}

/// A list or nullable wrapper contributes structure on the way back to the recursive declaration. Stopping at the wrapper would make an exporter report a cycle through `Vec` or `Option` instead of the user's type.
#[test]
fn inline_cycles_end_at_the_node_inside_passthrough_wrappers() {
    #[derive(Type)]
    #[specta(collect = false)]
    struct Tree {
        #[specta(inline)]
        children: Vec<Tree>,
    }
    #[derive(Type)]
    #[specta(collect = false)]
    struct Chain {
        #[specta(inline)]
        next: Option<Box<Chain>>,
    }

    let mut types = Types::default();
    for node in [Tree::definition(&mut types), Chain::definition(&mut types)] {
        let DataType::Reference(Reference::Named(handle)) = &node else {
            panic!("expected a named root");
        };
        let mut body = types
            .get(handle)
            .and_then(|ty| ty.ty.as_ref())
            .expect("node body");
        loop {
            body = match inline_data_type(body) {
                DataType::Struct(record) => {
                    let Fields::Named(fields) = &record.fields else {
                        panic!("expected named fields");
                    };
                    let [(_, edge)] = fields.fields.as_slice() else {
                        panic!("expected one recursive field");
                    };
                    edge.ty.as_ref().expect("recursive field")
                }
                DataType::List(list) => &list.ty,
                DataType::Nullable(inner) => inner,
                DataType::Reference(Reference::Named(edge)) => {
                    assert!(matches!(edge.inner, NamedReferenceType::Recursive(_)));
                    assert_eq!(edge.with_generics(Vec::new()), *handle);
                    break;
                }
                other => panic!("unexpected child {other:?}"),
            };
        }
    }
}

#[test]
fn serialized_value_enums_are_untagged() {
    assert_untagged(&named_data_type::<serde_json::Value>("Value"));

    let mut types = Types::default();
    assert_untagged(&serde_yaml::Value::definition(&mut types));

    let mut types = Types::default();
    assert_untagged(&serde_yaml::Number::definition(&mut types));

    let mut types = Types::default();
    assert_untagged(&toml::Value::definition(&mut types));

    assert_untagged(&named_data_type::<bson::Bson>("Bson"));
}

/// A lookup by concrete type alone would bind both payloads to `T`. Check the symbolic declaration as well as the use site, where both arguments really are `u32`.
#[test]
fn same_concrete_result_arguments_keep_distinct_parameter_positions() {
    let mut types = Types::default();
    let DataType::Reference(Reference::Named(reference)) =
        Result::<u32, u32>::definition(&mut types)
    else {
        panic!("expected a named Result");
    };
    let declaration = types.get(&reference).expect("registered Result");
    let Some(DataType::Enum(result)) = &declaration.ty else {
        panic!("expected a Result enum");
    };
    let NamedReferenceType::Reference { generics, .. } = &reference.inner else {
        panic!("expected concrete Result arguments");
    };
    assert_eq!(generics.len(), 2);
    assert_eq!(declaration.generics.len(), 2);
    assert_eq!(result.variants.len(), 2);
    for (index, (variant, parameter)) in [("Ok", "T"), ("Err", "E")].into_iter().enumerate() {
        let generic = declaration.generics[index].reference();
        assert_eq!(generic.name().as_ref(), parameter);
        assert_eq!(generics[index], (generic.clone(), Primitive::u32.into()));
        let (name, payload) = &result.variants[index];
        assert_eq!(name, variant);
        assert!(matches!(&payload.fields, Fields::Unnamed(fields)
            if matches!(fields.fields.as_slice(), [field] if field.ty == Some(DataType::Generic(generic)))));
    }
}

#[test]
fn result_uses_externally_tagged_enum_shape() {
    let DataType::Enum(result) = named_data_type::<Result<u32, String>>("Result") else {
        panic!("Result should be modeled as an enum");
    };

    assert_eq!(
        result
            .variants
            .iter()
            .map(|(name, _)| name.as_ref())
            .collect::<Vec<_>>(),
        ["Ok", "Err"]
    );
    assert!(result.attributes.is_empty());
    assert!(result
        .variants
        .iter()
        .all(|(_, variant)| matches!(&variant.fields, Fields::Unnamed(fields) if fields.fields.len() == 1)));
}

#[test]
fn system_time_uses_serde_field_shape() {
    let DataType::Struct(system_time) = named_data_type::<SystemTime>("SystemTime") else {
        panic!("SystemTime should be modeled as a struct");
    };
    let Fields::Named(fields) = system_time.fields else {
        panic!("SystemTime should have named fields");
    };

    assert_eq!(
        fields
            .fields
            .iter()
            .map(|(name, field)| (name.as_ref(), field.ty.as_ref()))
            .collect::<Vec<_>>(),
        [
            (
                "secs_since_epoch",
                Some(&DataType::Primitive(Primitive::u64))
            ),
            (
                "nanos_since_epoch",
                Some(&DataType::Primitive(Primitive::u32))
            ),
        ]
    );
}

#[test]
fn bounded_sequence_containers_are_variable_length_lists() {
    assert_variable_list::<heapless::Vec<i32, 8>>(Primitive::i32);
    assert_variable_list::<heapless::Deque<i32, 8>>(Primitive::i32);
    assert_variable_list::<heapless::HistoryBuf<i32, 8>>(Primitive::i32);
    assert_variable_list::<heapless::BinaryHeap<i32, heapless::binary_heap::Min, 8>>(
        Primitive::i32,
    );
    assert_variable_list::<arrayvec::ArrayVec<i32, 8>>(Primitive::i32);
}

#[test]
fn hash_builders_do_not_change_the_reflected_collection() {
    use std::{
        collections::{HashMap, HashSet},
        hash::{BuildHasherDefault, DefaultHasher},
    };

    type State = BuildHasherDefault<DefaultHasher>;
    let mut types = Types::default();
    let map = HashMap::<u32, bool, State>::definition(&mut types);
    assert_eq!(map, HashMap::<u32, bool>::definition(&mut types));
    let DataType::Map(map) = inline_data_type(&map) else {
        panic!("expected a map");
    };
    assert_eq!(map.key_ty(), &DataType::Primitive(Primitive::u32));
    assert_eq!(map.value_ty(), &DataType::Primitive(Primitive::bool));

    let set = HashSet::<u16, State>::definition(&mut types);
    assert_eq!(set, HashSet::<u16>::definition(&mut types));
    let DataType::List(list) = inline_data_type(&set) else {
        panic!("expected a set");
    };
    assert!(list.unique);
    assert_eq!(list.ty.as_ref(), &DataType::Primitive(Primitive::u16));
}

#[test]
fn smallvec_uses_its_item_type() {
    assert_variable_list::<smallvec1::SmallVec<[i32; 8]>>(Primitive::i32);
    assert_variable_list::<smallvec::SmallVec<i32, 8>>(Primitive::i32);
}

#[test]
fn nested_smallvecs_do_not_trigger_false_recursion() {
    fn assert_nested<T: Type>() {
        let DataType::List(outer) = T::definition(&mut Types::default()) else {
            panic!("outer SmallVec should be modeled as a list");
        };
        let DataType::List(inner) = outer.ty.as_ref() else {
            panic!("inner SmallVec should be modeled as a list");
        };

        assert_eq!(outer.length, None);
        assert_eq!(inner.length, None);
        assert_eq!(inner.ty.as_ref(), &DataType::Primitive(Primitive::i32));
    }

    assert_nested::<smallvec1::SmallVec<[smallvec1::SmallVec<[i32; 4]>; 4]>>();
    assert_nested::<smallvec::SmallVec<smallvec::SmallVec<i32, 4>, 4>>();
    assert_nested::<smallvec::SmallVec<smallvec1::SmallVec<[i32; 4]>, 8>>();
}

#[test]
fn uhlc_id_uses_its_byte_array_shape() {
    let mut types = Types::default();
    let data_type = uhlc::ID::definition(&mut types);
    let DataType::List(list) = inline_data_type(&data_type) else {
        panic!("uhlc::ID should be modeled as an array");
    };

    assert_eq!(list.length, Some(16));
    assert_eq!(list.ty.as_ref(), &DataType::Primitive(Primitive::u8));
}

#[derive(Type)]
#[specta(collect = false)]
struct ConstGenericUhlcWrapper<const N: usize> {
    id: uhlc::ID,
}

#[test]
fn uhlc_id_keeps_its_length_inside_const_generic_types() {
    let DataType::Struct(wrapper) =
        named_data_type::<ConstGenericUhlcWrapper<8>>("ConstGenericUhlcWrapper")
    else {
        panic!("wrapper should be modeled as a struct");
    };
    let Fields::Named(fields) = wrapper.fields else {
        panic!("wrapper should have named fields");
    };
    let id = fields
        .fields
        .iter()
        .find_map(|(name, field)| (name == "id").then_some(field.ty.as_ref()))
        .flatten()
        .expect("wrapper should contain an ID field");
    let DataType::List(list) = inline_data_type(id) else {
        panic!("uhlc::ID should be modeled as an array");
    };

    assert_eq!(list.length, Some(16));
    assert_eq!(list.ty.as_ref(), &DataType::Primitive(Primitive::u8));
}

#[derive(Type)]
#[specta(collect = false)]
struct IterA;

#[derive(Type)]
#[specta(collect = false)]
struct IterB;

#[test]
fn unsorted_iterator_len_tracks_consumption() {
    let types = Types::default().register::<IterA>().register::<IterB>();
    let mut iter = types.iter_unsorted();

    assert_eq!(iter.len(), 2);
    assert!(iter.next().is_some());
    assert_eq!(iter.len(), 1);
    assert!(iter.next().is_some());
    assert_eq!(iter.len(), 0);
    assert!(iter.next().is_none());
}
