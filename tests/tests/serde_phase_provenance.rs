use std::borrow::Cow;

use serde::Serialize;
use specta::{
    Format as _, Type, Types,
    datatype::{DataType, Field, Fields, NamedDataType, NamedReferenceType, Primitive, Reference},
};
use specta_serde::{
    ErrorKind, Format, Phase, ProjectionIssue, ProjectionStep, select_phase_datatype,
};

use super::core_type_impls::inline_data_type;

fn declaration<'a>(graph: &'a Types, ty: &DataType) -> &'a NamedDataType {
    let DataType::Reference(Reference::Named(handle)) = ty else {
        panic!("expected a named reference, got {ty:?}");
    };
    graph.get(handle).expect("the handle must resolve")
}

fn record_fields(ty: &DataType) -> &[(Cow<'static, str>, Field)] {
    let DataType::Struct(record) = inline_data_type(ty) else {
        panic!("expected a record, got {ty:?}");
    };
    let Fields::Named(fields) = &record.fields else {
        panic!("expected named fields");
    };
    &fields.fields
}

fn child_type(field: &Field) -> &DataType {
    let DataType::List(children) = inline_data_type(field.ty.as_ref().expect("children")) else {
        panic!("expected a list");
    };
    &children.ty
}

#[test]
fn single_phase_projection_keeps_bounds_defaults_and_references_together()
-> Result<(), specta::FormatError> {
    let wire = specta_serde::phased(Primitive::u8.into(), Primitive::bool.into());
    let mut types = Types::default();
    let (handle, parent, parameter) = specta_tests::directional_items(&mut types, wire.clone());
    let error = Format
        .resolve_types(&types)
        .expect_err("the argument has two wire types");
    assert_eq!(error.path(), [ProjectionStep::Bound(parameter.reference())]);
    assert_eq!(error.subject(), Some(&wire));
    let split = specta_serde::PhasesFormat.resolve_types(&types)?;
    for (phase, primitive) in [
        (Phase::Serialize, Primitive::u8),
        (Phase::Deserialize, Primitive::bool),
    ] {
        let projected = phase.resolve_types(&types)?;
        let direct = projected.get(&handle).ok_or("lost declaration identity")?;
        let selected =
            select_phase_datatype(&DataType::from(handle.reference(vec![])), &split, phase);
        assert!(
            matches!(&selected, DataType::Reference(Reference::Named(target)) if target.generics().is_empty())
        );
        let twin = declaration(&split, &selected);
        assert_eq!(direct.name, "Item");
        assert_eq!(projected.named_len(), types.named_len());
        assert_eq!(direct.generics, twin.generics);
        let [slot] = direct.generics.as_ref() else {
            return Err("missing type parameter".into());
        };
        assert_eq!(slot.bound.as_deref(), Some(&DataType::Primitive(primitive)));
        assert_eq!(slot.default, Some(DataType::Primitive(primitive)));
        let body = projected
            .get(&parent)
            .and_then(|ndt| ndt.ty.as_ref())
            .ok_or("missing parent")?;
        let [(_, item), (_, other)] = record_fields(body) else {
            return Err("missing uses of Item".into());
        };
        assert_eq!(item.ty, Some(handle.reference(vec![]).into()));
        assert_eq!(
            other.ty,
            Some(
                handle
                    .reference(vec![(parameter.reference(), primitive.into())])
                    .into()
            )
        );
        let exporter = specta_zod::Zod::default().checked_factories(true);
        exporter.export(&types, phase)?;
        assert_eq!(
            types.format(&phase)?.get(&handle).map(|ty| &ty.generics),
            Some(&direct.generics)
        );
    }
    let original = types
        .get_mut(&handle)
        .ok_or("missing original declaration")?;
    assert_eq!(original.generics.as_ref(), std::slice::from_ref(&parameter));
    let [slot] = original.generics.to_mut().as_mut_slice() else {
        return Err("missing original parameter".into());
    };
    slot.bound = None;
    let error = Format
        .resolve_types(&types)
        .expect_err("the default still requires a direction");
    assert_eq!(
        error.path(),
        [ProjectionStep::Default(parameter.reference())]
    );
    assert_eq!(error.subject(), Some(&wire));
    Ok(())
}

#[test]
fn a_custom_decoder_requires_an_override_only_when_reading()
-> Result<(), Box<dyn std::error::Error>> {
    fn read<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<u8, D::Error> {
        let text = <String as serde::Deserialize>::deserialize(decoder)?;
        text.parse().map_err(serde::de::Error::custom)
    }
    #[derive(Type, Serialize, serde::Deserialize)]
    #[specta(collect = false)]
    struct Code {
        #[serde(deserialize_with = "read")]
        digit: u8,
    }
    let decoded: Code = serde_json::from_str(r#"{"digit":"7"}"#)?;
    assert_eq!(serde_json::to_string(&decoded)?, r#"{"digit":7}"#);
    let types = Types::default().register::<Code>();
    let sent = Phase::Serialize.resolve_types(&types)?;
    let code = sent
        .iter_unsorted()
        .find(|ndt| ndt.name == "Code")
        .ok_or("missing code")?;
    let [(_, field)] = record_fields(code.ty.as_ref().ok_or("missing body")?) else {
        return Err("missing digit".into());
    };
    assert_eq!(field.ty, Some(Primitive::u8.into()));
    for error in [
        Phase::Deserialize
            .resolve_types(&types)
            .expect_err("custom decoder"),
        specta_serde::PhasesFormat
            .resolve_types(&types)
            .expect_err("custom decoder"),
    ] {
        assert_eq!(error.path(), [ProjectionStep::Field("digit".into())]);
        assert_eq!(error.issue(), Some(&ProjectionIssue::DeserializeWith));
        assert!(
            matches!(error.kind(), ErrorKind::UnsupportedSerdeCustomCodec { attribute, .. } if attribute == "deserialize_with")
        );
    }
    Ok(())
}

#[test]
fn set_uniqueness_follows_the_phase_of_each_argument() -> Result<(), Box<dyn std::error::Error>> {
    use std::collections::BTreeSet;

    #[derive(Type, Serialize, serde::Deserialize)]
    #[specta(collect = false)]
    struct Page<T> {
        entries: T,
    }

    #[derive(Type, Serialize, serde::Deserialize)]
    #[specta(collect = false)]
    struct Directory {
        page: Page<BTreeSet<String>>,
    }

    // Insertion coalesces duplicates after the decoder has accepted the sequence. A wire validator should still see both input elements.
    let decoded: Directory = serde_json::from_str(r#"{"page":{"entries":["x","x"]}}"#)?;
    assert_eq!(
        serde_json::to_string(&decoded)?,
        r#"{"page":{"entries":["x"]}}"#
    );
    let mut types = Types::default();
    let directory = Directory::definition(&mut types);
    let page = Page::<BTreeSet<String>>::definition(&mut types);
    let projected = specta_serde::PhasesFormat.resolve_types(&types)?;
    for phase in [Phase::Serialize, Phase::Deserialize] {
        let selected = select_phase_datatype(&directory, &projected, phase);
        let Some(body) = declaration(&projected, &selected).ty.as_ref() else {
            return Err("missing directory definition".into());
        };
        let [(_, field)] = record_fields(body) else {
            return Err("missing page field".into());
        };
        let selected_page = select_phase_datatype(&page, &projected, phase);
        assert_eq!(field.ty.as_ref(), Some(&selected_page));
        let DataType::Reference(Reference::Named(handle)) = &selected_page else {
            return Err("missing shared page declaration".into());
        };
        assert_eq!(declaration(&projected, &selected_page).name, "Page");
        let NamedReferenceType::Reference { generics, .. } = &handle.inner else {
            return Err("expected a page reference".into());
        };
        let [(_, argument)] = generics.as_slice() else {
            return Err("missing set argument".into());
        };
        let DataType::List(list) = inline_data_type(argument) else {
            return Err("expected a set represented as an array".into());
        };
        assert_eq!(list.unique, phase == Phase::Serialize);
        assert_eq!(inline_data_type(&list.ty), &Primitive::str.into());
    }
    Ok(())
}

#[derive(Type, Serialize, serde::Deserialize)]
#[specta(collect = false)]
struct InlineNode<T> {
    payload: Option<T>,
    #[specta(inline)]
    children: Vec<InlineNode<T>>,
}

#[derive(Type, Serialize, serde::Deserialize)]
#[specta(collect = false)]
struct InlineTree<T> {
    #[specta(inline)]
    node: InlineNode<T>,
}

fn inline_node(body: &DataType) -> (&Field, &DataType) {
    let [(name, node)] = record_fields(body) else {
        panic!("expected the inline node");
    };
    assert_eq!(name, "node");
    let [(payload_name, payload), (children_name, children)] =
        record_fields(node.ty.as_ref().expect("inline body"))
    else {
        panic!("expected an inline payload and recursive children");
    };
    assert_eq!(payload_name, "payload");
    assert_eq!(children_name, "children");
    (payload, child_type(children))
}

#[test]
fn specializing_a_recursive_inline_argument_preserves_the_original_cycle()
-> Result<(), Box<dyn std::error::Error>> {
    let mut types = Types::default();
    let tree = InlineTree::<i32>::definition(&mut types);
    let source = declaration(&types, &tree);
    let [parameter] = source.generics.as_ref() else {
        return Err("missing tree parameter".into());
    };
    let body = source.ty.as_ref().ok_or("missing tree body")?;
    let (_, original) = inline_node(body);
    let DataType::Reference(Reference::Named(original)) = original else {
        return Err("missing recursive reference".into());
    };
    let symbolic = DataType::Generic(parameter.reference());
    let concrete = DataType::Primitive(Primitive::i32);
    let mut specialized = body.clone();
    specialized.substitute_generics(&[(parameter.reference(), concrete.clone())]);
    let remapped = specta_util::Remapper::new()
        .rule(symbolic.clone(), concrete.clone())
        .remap_dt(body.clone());
    assert_eq!(specialized, remapped);
    let (field, child) = inline_node(&specialized);
    assert_eq!(
        field.ty,
        Some(DataType::Nullable(Box::new(concrete.clone())))
    );
    let DataType::Reference(Reference::Named(child)) = child else {
        return Err("specialization removed the back edge".into());
    };
    assert!(matches!(&child.inner, NamedReferenceType::Recursive(_)));
    assert_eq!(original.with_generics(vec![]), child.with_generics(vec![]));
    assert!(matches!(child.generics(), [(_, actual)] if actual == &concrete));
    assert!(matches!(original.generics(), [(_, actual)] if actual == &symbolic));
    Ok(())
}

/// The inline body holds the fields, but the reference that ends the cycle holds the type arguments. Check the concrete and symbolic forms separately so substituting `i32` into a shared declaration cannot pass unnoticed.
#[test]
fn inline_recursion_binds_the_selected_generic_at_the_back_edge() {
    #[derive(Type)]
    #[specta(collect = false)]
    struct ConcreteTree {
        #[specta(inline)]
        node: InlineNode<i32>,
    }

    let mut types = Types::default();
    let tree = ConcreteTree::definition(&mut types);
    let node = InlineNode::<i32>::definition(&mut types);
    let symbolic = InlineTree::<i32>::definition(&mut types);
    let source = declaration(&types, &tree)
        .ty
        .as_ref()
        .expect("original body");
    let (_, back_edge) = inline_node(source);
    let original = back_edge.clone();
    assert!(
        matches!(back_edge, DataType::Reference(Reference::Named(handle))
        if matches!(&handle.inner, NamedReferenceType::Recursive(cycle)
            if matches!(cycle.generics(), [(_, DataType::Primitive(Primitive::i32))])))
    );
    let graph = specta_serde::PhasesFormat
        .resolve_types(&types)
        .expect("project both phases");
    for (phase, suffix) in [
        (Phase::Serialize, "Serialize"),
        (Phase::Deserialize, "Deserialize"),
    ] {
        let select = |ty| select_phase_datatype(ty, &graph, phase);
        let expected = select(&node);
        let target = declaration(&graph, &expected);
        assert_eq!(target.name, format!("InlineNode_{suffix}"));
        assert_eq!(select(back_edge), expected);
        let [parameter] = target.generics.as_ref() else {
            panic!("expected the original generic parameter");
        };
        let generic = DataType::Generic(parameter.reference());
        let Some((_, generic_payload)) =
            record_fields(target.ty.as_ref().expect("generic body")).first()
        else {
            panic!("missing generic payload");
        };
        assert_eq!(
            generic_payload.ty,
            Some(DataType::Nullable(Box::new(generic.clone())))
        );
        let (payload, child) = inline_node(
            declaration(&graph, &select(&tree))
                .ty
                .as_ref()
                .expect("projected tree"),
        );
        assert_eq!(payload.optional, phase == Phase::Deserialize);
        assert_eq!(
            payload.ty,
            Some(DataType::Nullable(Box::new(Primitive::i32.into())))
        );
        assert_eq!(child, &expected);
        let (symbolic_payload, symbolic_child) = inline_node(
            declaration(&graph, &select(&symbolic))
                .ty
                .as_ref()
                .expect("symbolic tree"),
        );
        assert_eq!(symbolic_payload.ty, generic_payload.ty);
        assert!(
            matches!(symbolic_child, DataType::Reference(Reference::Named(handle))
            if matches!(&handle.inner, NamedReferenceType::Reference { generics, .. }
                if matches!(generics.as_slice(), [(_, arg)] if *arg == generic)))
        );

        let rendered = specta_zod::primitives::inline(&specta_zod::Zod::default(), &graph, child)
            .expect("render the selected recursive child");
        assert_eq!(
            rendered,
            format!(
                "z.lazy(() => InlineNode_{suffix}Schema(z.int().min(-2147483648).max(2147483647)))"
            )
        );
    }
    assert_eq!(back_edge, &original);
}

/// Both the node and its argument split by direction. A reference to the right node with the original unsplit argument would still describe the wrong wire type.
#[test]
fn recursive_arguments_follow_their_own_split_declarations() {
    #[derive(Type)]
    #[specta(collect = false)]
    struct NestedTree {
        #[specta(inline)]
        node: InlineNode<GenericPhaseItem<bool>>,
    }

    let mut types = Types::default();
    let tree = NestedTree::definition(&mut types);
    let node = InlineNode::<GenericPhaseItem<bool>>::definition(&mut types);
    let argument = GenericPhaseItem::<bool>::definition(&mut types);
    let graph = specta_serde::PhasesFormat
        .resolve_types(&types)
        .expect("nested projection");
    let (_, original) = inline_node(
        declaration(&types, &tree)
            .ty
            .as_ref()
            .expect("original tree"),
    );
    assert!(
        matches!(original, DataType::Reference(Reference::Named(handle))
        if matches!(&handle.inner, NamedReferenceType::Recursive(cycle)
            if matches!(cycle.generics(), [(_, arg)] if arg == &argument)))
    );
    for phase in [Phase::Serialize, Phase::Deserialize] {
        let select = |ty| select_phase_datatype(ty, &graph, phase);
        let (_, child) = inline_node(
            declaration(&graph, &select(&tree))
                .ty
                .as_ref()
                .expect("selected tree"),
        );
        assert_eq!(child, &select(&node));
        assert_eq!(child, &select(original));
        let DataType::Reference(Reference::Named(reference)) = child else {
            panic!("missing projected back edge");
        };
        let expected = select(&argument);
        assert_ne!(expected, argument);
        assert!(
            matches!(&reference.inner, NamedReferenceType::Reference { generics, .. }
            if matches!(generics.as_slice(), [(_, actual)] if *actual == expected))
        );
    }
}

#[test]
fn a_recursive_parent_and_its_split_leaf_use_the_same_direction() {
    #[derive(Type)]
    #[specta(collect = false)]
    struct Branch {
        children: Vec<Branch>,
        leaf: GenericPhaseItem<bool>,
    }
    let mut types = Types::default();
    let parent = Branch::definition(&mut types);
    let leaf = GenericPhaseItem::<bool>::definition(&mut types);
    let graph = specta_serde::PhasesFormat
        .resolve_types(&types)
        .expect("split the parent");
    for phase in [Phase::Serialize, Phase::Deserialize] {
        let branch = select_phase_datatype(&parent, &graph, phase);
        let target = select_phase_datatype(&leaf, &graph, phase);
        assert_ne!(branch, parent);
        assert_ne!(target, leaf);
        let body = declaration(&graph, &branch)
            .ty
            .as_ref()
            .expect("parent body");
        let [(_, children), (_, nested)] = record_fields(body) else {
            panic!("expected children and leaf");
        };
        assert_eq!(child_type(children), &branch);
        assert_eq!(nested.ty.as_ref(), Some(&target));
    }
}

pub(super) fn assert_optional_field<T: Type>(
    graph: &Types,
    original: &DataType,
    module: &str,
    key: &str,
    skip_none: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let value = T::definition(&mut Types::default());
    let nullable = DataType::Nullable(Box::new(value.clone()));
    for (phase, suffix, optional, expected) in [
        (
            Phase::Serialize,
            "_Serialize",
            skip_none,
            if skip_none { &value } else { &nullable },
        ),
        (Phase::Deserialize, "_Deserialize", true, &nullable),
    ] {
        let DataType::Reference(Reference::Named(handle)) =
            select_phase_datatype(original, graph, phase)
        else {
            return Err("expected a named phase".into());
        };
        let declaration = graph.get(&handle).ok_or("missing phase declaration")?;
        assert_eq!(declaration.module_path, module);
        assert!(declaration.name.ends_with(suffix));
        let Some(DataType::Struct(record)) = &declaration.ty else {
            return Err("expected a phase record".into());
        };
        let Fields::Named(fields) = &record.fields else {
            return Err("expected a named field".into());
        };
        let [(name, field)] = fields.fields.as_slice() else {
            return Err("expected exactly one field".into());
        };
        assert_eq!(name, key);
        assert_eq!(field.optional, optional);
        assert_eq!(field.ty.as_ref(), Some(expected));
    }
    Ok(())
}

#[derive(Type, Serialize)]
#[specta(collect = false)]
#[serde(untagged)]
enum LegitimatePhaseNames {
    Serialize(String),
    Deserialize(bool),
}

#[test]
fn user_enums_that_look_like_phase_wrappers_are_preserved() {
    let mut types = Types::default();
    let dt = LegitimatePhaseNames::definition(&mut types);
    let resolved = specta_serde::PhasesFormat
        .map_types(&types)
        .expect("the enum should format")
        .into_owned();

    for phase in [Phase::Serialize, Phase::Deserialize] {
        let selected = select_phase_datatype(&dt, &resolved, phase);
        let DataType::Reference(Reference::Named(reference)) = selected else {
            panic!("the user's enum must not be treated as a generated phase wrapper");
        };
        assert_eq!(
            resolved.get(&reference).map(|ndt| ndt.name.as_ref()),
            Some("LegitimatePhaseNames")
        );
    }
}

#[derive(Type, Serialize)]
#[specta(collect = false)]
struct GenericPhaseItem<T> {
    value: Option<T>,
}

#[test]
fn phase_selection_keeps_concrete_generic_arguments() {
    let mut types = Types::default();
    let dt = GenericPhaseItem::<String>::definition(&mut types);
    let resolved = specta_serde::PhasesFormat
        .map_types(&types)
        .expect("the generic type should format")
        .into_owned();

    for phase in [Phase::Serialize, Phase::Deserialize] {
        let selected = select_phase_datatype(&dt, &resolved, phase);
        let DataType::Reference(Reference::Named(reference)) = selected else {
            panic!("expected a named phase projection");
        };
        let specta::datatype::NamedReferenceType::Reference { generics, .. } = reference.inner
        else {
            panic!("expected a reference projection");
        };
        let argument = generics
            .first()
            .map(|(_, dt)| dt)
            .expect("the projection should keep its generic argument");
        assert!(
            !matches!(argument, DataType::Generic(_)),
            "selection leaked the declaration's placeholder: {argument:?}"
        );
        assert_eq!(
            argument,
            &<String as Type>::definition(&mut Types::default())
        );
    }
}

mod same_name_a {
    #[derive(specta::Type)]
    pub struct Item {
        pub left: Option<String>,
    }
}

mod same_name_b {
    #[derive(specta::Type)]
    pub struct Item {
        pub right: Option<bool>,
    }
}

#[test]
fn generated_phase_bodies_are_updated_by_identity() -> Result<(), Box<dyn std::error::Error>> {
    let mut types = Types::default();
    let left = same_name_a::Item::definition(&mut types);
    let right = same_name_b::Item::definition(&mut types);
    let resolved = specta_serde::PhasesFormat
        .map_types(&types)
        .expect("same-named types in different modules should format")
        .into_owned();

    let fields = resolved
        .iter_unsorted()
        .filter(|ndt| ndt.name == "Item_Serialize")
        .map(|ndt| {
            let Some(DataType::Struct(structure)) = &ndt.ty else {
                panic!("the generated phase type should be a struct");
            };
            let specta::datatype::Fields::Named(fields) = &structure.fields else {
                panic!("the generated phase type should have named fields");
            };
            (ndt.module_path.to_string(), fields.fields[0].0.to_string())
        })
        .collect::<std::collections::HashMap<_, _>>();

    assert_eq!(fields.len(), 2, "both module-scoped types should survive");
    assert_eq!(
        fields
            .iter()
            .find(|(module, _)| module.ends_with("same_name_a"))
            .map(|(_, field)| field.as_str()),
        Some("left")
    );
    assert_eq!(
        fields
            .iter()
            .find(|(module, _)| module.ends_with("same_name_b"))
            .map(|(_, field)| field.as_str()),
        Some("right")
    );
    assert_optional_field::<String>(
        &resolved,
        &left,
        concat!(module_path!(), "::same_name_a"),
        "left",
        false,
    )?;
    assert_optional_field::<bool>(
        &resolved,
        &right,
        concat!(module_path!(), "::same_name_b"),
        "right",
        false,
    )
}

#[derive(Type, Serialize, serde::Deserialize)]
#[specta(collect = false)]
struct SplitBySkip {
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<String>,
}

// `PhasesFormat::map_type` returns a split declaration's wrapper body as is,
// whether it's handed the body from the graph or an equal copy of it.
#[test]
fn map_type_keeps_registered_phase_wrappers() {
    let mut types = Types::default();
    let DataType::Reference(Reference::Named(reference)) = SplitBySkip::definition(&mut types)
    else {
        panic!("expected a named reference");
    };
    let mapped = specta_serde::PhasesFormat
        .map_types(&types)
        .expect("the struct should format");
    let wrapper = mapped
        .get(&reference)
        .and_then(|ndt| ndt.ty.as_ref())
        .expect("the split declaration keeps a body");
    assert!(
        matches!(wrapper, DataType::Enum(_)),
        "the declaration should be split: {wrapper:?}"
    );

    for dt in [wrapper, &wrapper.clone()] {
        let result = specta_serde::PhasesFormat
            .map_type(&mapped, dt)
            .expect("the wrapper should map");
        assert_eq!(result.as_ref(), wrapper);
    }
}

#[derive(Type, Serialize, serde::Deserialize)]
#[specta(collect = false)]
#[serde(rename_all = "camelCase")]
struct SharedRenamed {
    some_value: String,
}

// Mapping this formatted body again strips its rename attributes, so
// `map_type` only returns it unchanged by recognising it as a declaration,
// which for a copy means comparing it with every body.
#[test]
fn map_type_keeps_copies_of_registered_bodies() {
    let mut types = Types::default();
    let DataType::Reference(Reference::Named(reference)) = SharedRenamed::definition(&mut types)
    else {
        panic!("expected a named reference");
    };
    let mapped = specta_serde::PhasesFormat
        .map_types(&types)
        .expect("the struct should format");
    let body = mapped
        .get(&reference)
        .and_then(|ndt| ndt.ty.clone())
        .expect("the declaration keeps a body");

    let result = specta_serde::PhasesFormat
        .map_type(&mapped, &body)
        .expect("the body should map");
    assert_eq!(result.as_ref(), &body);
}

#[derive(Clone, Type, Serialize)]
#[specta(collect = false)]
#[serde(into = "Vec<T>")]
struct GenericConversion<T: Clone> {
    value: T,
}

impl<T: Clone> From<GenericConversion<T>> for Vec<T> {
    fn from(value: GenericConversion<T>) -> Self {
        vec![value.value]
    }
}

// A body whose own mapping *changes* it is still a registered body. The
// serialize twin carries the converted shape (`Vec<T>`), while the deserialize
// twin keeps the struct - with the serialize-only `into` attribute still on it -
// so mapping that body again under the serialize phase would replace it. The
// body check is what keeps the deserialize shape.
#[test]
fn map_type_keeps_a_body_its_own_mapping_would_change() {
    let types = Types::default().register::<GenericConversion<String>>();
    let mapped = specta_serde::PhasesFormat
        .map_types(&types)
        .expect("the conversion should format")
        .into_owned();

    let body = mapped
        .iter_unsorted()
        .find(|ndt| ndt.name == "GenericConversion_Deserialize")
        .and_then(|ndt| ndt.ty.as_ref())
        .expect("the deserialize twin keeps a body");

    let result = specta_serde::PhasesFormat
        .map_type(&mapped, body)
        .expect("the body should map");
    assert_eq!(
        result.as_ref(),
        body,
        "the deserialize twin must keep its own shape"
    );
}
