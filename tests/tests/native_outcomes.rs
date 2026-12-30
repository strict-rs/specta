//! Check the values available to an exporter or a framework after reflection, formatting, and rendering. Two errors can print the same message while carrying different declarations or paths, so these tests inspect the original error and its sources.

use std::{borrow::Cow, error::Error as StdError};

use specta::{
    Type, Types,
    datatype::{
        DataType, Field, Fields, Generic, GenericDefinition, List, Map, NamedDataType, Primitive,
        Reference, Refinement, RefinementIssue, Struct,
    },
};
use specta_effect::Effect;
use specta_serde::{
    Conversion, ErrorKind, Format, Phase, PhasesFormat, ProjectionIssue, ProjectionStep,
    select_phase_datatype,
};
use specta_typescript::{Exporter, Typescript, primitives::validation};
use specta_valibot::Valibot;
use specta_zod::{GenericIssue, RenderError, TypeAnnotations, Zod, primitives};

#[derive(Type, serde::Serialize, serde::Deserialize)]
#[specta(collect = false)]
#[serde(rename(serialize = "OutputRecord", deserialize = "InputRecord"))]
struct Asymmetric {
    value: String,
}

#[derive(Type, serde::Serialize, serde::Deserialize)]
#[specta(collect = false)]
struct Envelope<T> {
    payload: T,
}

#[test]
fn registry_queries_in_const_functions_distinguish_roots_from_declarations() {
    const fn counts(types: &Types) -> (usize, bool, bool) {
        (types.named_len(), types.is_empty(), types.has_roots())
    }

    let mut graph = Types::default();
    assert_eq!(counts(&graph), (0, true, false));
    graph.register_mut::<bool>();
    assert_eq!(counts(&graph), (0, true, true));
    let handle = graph.declare(NamedDataType::new("Dynamic"));
    assert_eq!(counts(&graph), (1, false, true));
    assert_eq!(graph.iter_sorted().len(), graph.named_len());
    assert_eq!(graph.iter_unsorted().len(), graph.named_len());
    assert_eq!(graph.get(&handle).expect("registered").name, "Dynamic");
}

/// Constructing the exporters can allocate. Passing each one into a `const fn` isolates the settings that callers can apply in a constant context.
#[test]
fn const_exporter_settings_preserve_each_exporters_own_layout() {
    use specta_typescript::{Layout as TypeScriptLayout, ObjectDeclaration};
    use specta_zod::{Layout as ZodLayout, SchemaNames};

    const fn configure_typescript(exporter: Exporter) -> Exporter {
        exporter
            .layout(TypeScriptLayout::Namespaces)
            .object_declaration(ObjectDeclaration::Interface)
    }
    const fn configure_zod(exporter: Zod) -> Zod {
        exporter
            .layout(ZodLayout::Files)
            .schema_names(SchemaNames::ByDeclaration)
            .object_declaration(ObjectDeclaration::Interface)
            .type_annotations(TypeAnnotations::Explicit)
    }
    let typescript = configure_typescript(Typescript::default().into());
    let zod = configure_zod(Zod::default());
    assert_eq!(typescript.layout, TypeScriptLayout::Namespaces);
    assert_eq!(zod.layout, ZodLayout::Files);
    assert_eq!(zod.object_declaration, ObjectDeclaration::Interface);
    assert_eq!(typescript.object_declaration, zod.object_declaration);
    assert_eq!(zod.schema_names, SchemaNames::ByDeclaration);
    assert_eq!(zod.type_annotations, TypeAnnotations::Explicit);
}

#[test]
fn serde_skip_on_a_newtype_preserves_the_only_payload() -> Result<(), Box<dyn StdError>> {
    #[derive(Type, serde::Serialize)]
    #[specta(collect = false)]
    struct SinglePayload<T: serde::Serialize>(#[serde(skip)] T);

    #[derive(Type, serde::Serialize)]
    #[specta(collect = false)]
    struct MultiplePayloads<T>(#[serde(skip)] T, u8);

    struct Unreflected;

    let single = SinglePayload(42_u16);
    let multiple = MultiplePayloads(Unreflected, 7);
    assert_eq!(serde_json::to_value(&single)?, 42);
    assert_eq!(serde_json::to_value(&multiple)?, serde_json::json!([7]));
    let mut graph = Types::default();
    let single = SinglePayload::<u16>::definition(&mut graph);
    let multiple = MultiplePayloads::<Unreflected>::definition(&mut graph);
    for (root, width, retained) in [(single, 1, true), (multiple, 2, false)] {
        let DataType::Reference(Reference::Named(handle)) = root else {
            return Err("missing tuple declaration".into());
        };
        let decl = graph.get(&handle).ok_or("missing tuple body")?;
        assert_eq!(decl.generics.len(), usize::from(retained));
        let Some(DataType::Struct(body)) = &decl.ty else {
            return Err("expected a tuple struct".into());
        };
        let Fields::Unnamed(fields) = &body.fields else {
            return Err("expected unnamed fields".into());
        };
        assert_eq!(fields.fields.len(), width);
        let first = fields.fields.first().ok_or("missing first position")?;
        assert_eq!(first.ty.is_some(), retained);
        assert_eq!(
            first
                .attributes
                .contains_key("specta:serde_newtype_skip_ignored"),
            retained
        );
    }
    Ok(())
}

#[test]
fn projection_preserves_direction_identity_and_the_source_graph() -> Result<(), Box<dyn StdError>> {
    let mut graph = Types::default();
    let original = Asymmetric::definition(&mut graph);
    let DataType::Reference(Reference::Named(handle)) = &original else {
        return Err("expected a named declaration".into());
    };
    let original_declaration = || {
        graph.get(handle).map(|decl| {
            (
                decl.name.clone(),
                decl.module_path.clone(),
                decl.attributes.clone(),
                decl.ty.clone(),
            )
        })
    };
    let before = original_declaration().ok_or("missing original declaration")?;
    let error = Format.resolve_types(&graph).expect_err("asymmetric rename");
    assert_eq!(
        error.declaration().and_then(|d| d.reference.as_ref()),
        Some(handle)
    );
    // A Result returned from main prints the error with Debug. Preserve the same guidance a caller gets from Display.
    let diagnostic = error.to_string();
    assert_eq!(format!("{error:?}"), diagnostic);
    assert!(diagnostic.contains("PhasesFormat"));
    assert!(matches!(error.kind(), ErrorKind::IncompatibleRename {
        name, serialize: Some(output), deserialize: Some(input), ..
    } if name == "Asymmetric" && output == "OutputRecord" && input == "InputRecord"));
    assert_eq!(original_declaration().as_ref(), Some(&before));
    let projected = PhasesFormat.resolve_types(&graph)?;
    for (phase, expected) in [
        (Phase::Serialize, "OutputRecord"),
        (Phase::Deserialize, "InputRecord"),
    ] {
        let selected = select_phase_datatype(&original, &projected, phase);
        let DataType::Reference(Reference::Named(selected)) = selected else {
            return Err("phase lost the named reference".into());
        };
        assert_eq!(
            projected.get(&selected).map(|ty| ty.name.as_ref()),
            Some(expected)
        );
    }
    assert_eq!(original_declaration().as_ref(), Some(&before));
    let primitive = DataType::Primitive(Primitive::bool);
    assert!(
        matches!(Format.resolve_type(&graph, &primitive)?, Cow::Borrowed(node) if std::ptr::eq(node, &primitive))
    );
    Ok(())
}

#[test]
fn unified_errors_preserve_directional_skips_and_conversion_types() -> Result<(), Box<dyn StdError>>
{
    #[derive(Type, serde::Serialize, serde::Deserialize)]
    #[specta(collect = false)]
    struct Input {
        #[serde(skip_serializing)]
        secret: String,
    }

    #[derive(Type, Clone, serde::Serialize, serde::Deserialize)]
    #[specta(collect = false)]
    #[serde(from = "u8", into = "String")]
    struct Code(u8);

    impl From<u8> for Code {
        fn from(code: u8) -> Self {
            Self(code)
        }
    }

    impl From<Code> for String {
        fn from(code: Code) -> Self {
            code.0.to_string()
        }
    }

    let input = Types::default().register::<Input>();
    let skip = Format
        .resolve_types(&input)
        .expect_err("one-sided field skip");
    assert_eq!(skip.path(), &[ProjectionStep::Field("secret".into())]);
    assert!(matches!(skip.kind(), ErrorKind::IncompatibleSkip {
        name, skip_serializing: true, skip_deserializing: false, ..
    } if name.ends_with(".secret")));
    PhasesFormat.resolve_types(&input)?;

    let code = Types::default().register::<Code>();
    let conversion = Format
        .resolve_types(&code)
        .expect_err("asymmetric conversion");
    assert_eq!(
        conversion.conversion(Conversion::Into),
        Some(&String::definition(&mut Types::default()))
    );
    assert_eq!(
        conversion.conversion(Conversion::From),
        Some(&DataType::Primitive(Primitive::u8))
    );
    assert_eq!(conversion.conversion(Conversion::TryFrom), None);
    assert_eq!(
        conversion.declaration().map(|d| d.datatype.name.as_ref()),
        Some("Code")
    );
    assert!(
        matches!(conversion.kind(), ErrorKind::IncompatibleConversion {
        serialize: Some(output), deserialize: Some(input), ..
    } if output == "String" && input == "u8")
    );
    PhasesFormat.resolve_types(&code)?;
    Ok(())
}

#[test]
fn projection_paths_preserve_field_boundaries_and_the_rejected_declaration()
-> Result<(), Box<dyn StdError>> {
    let mut graph = Types::default();
    let mut rejected = Field::new(Primitive::u8.into());
    rejected
        .attributes
        .insert("serde:field:skip_serializing", true);
    let body = Struct::named().field("a.b", rejected).build();
    let mut ndt = NamedDataType::new("Outer");
    ndt.ty = Some(
        Struct::named()
            .field(
                "records",
                Field::new(specta::datatype::List::new(body.clone()).into()),
            )
            .build(),
    );
    let original = graph.declare(ndt);
    let error = Format
        .resolve_types(&graph)
        .expect_err("one direction skips the field");
    assert_eq!(
        error.path(),
        &[
            ProjectionStep::Field("records".into()),
            ProjectionStep::ListItem,
            ProjectionStep::Field("a.b".into()),
        ]
    );
    assert_eq!(error.subject(), Some(&body));
    let declaration = error.declaration().ok_or("missing declaration")?;
    assert_eq!(declaration.reference.as_ref(), Some(&original));
    assert_eq!(
        declaration.datatype.ty,
        graph.get(&original).ok_or("unregistered")?.ty
    );
    PhasesFormat.resolve_types(&graph)?;
    Ok(())
}

#[test]
fn complete_exports_preserve_the_typescript_failure_and_use_site() -> Result<(), Box<dyn StdError>>
{
    use specta_typescript::ErrorKind as TypeError;
    let missing = Types::default().declare(NamedDataType::new("Foreign"));
    let invalid_key = DataType::Tuple(specta::datatype::Tuple::new(vec![Primitive::bool.into()]));
    let keys: DataType = Map::new(invalid_key.clone(), Primitive::u8.into()).into();
    for value in [
        DataType::Primitive(Primitive::i128),
        Reference::Named(missing.clone()).into(),
        keys,
    ] {
        let mut types = Types::default();
        let mut ndt = NamedDataType::new("RecordValue");
        ndt.module_path = "".into();
        ndt.ty = Some(
            Struct::named()
                .field("data.value", Field::new(value.clone()))
                .build(),
        );
        let handle = types.declare(ndt);
        let direct = Typescript::default()
            .export(&types, Format)
            .expect_err("unsupported output");
        assert_eq!(
            direct.declaration().and_then(|d| d.reference.as_ref()),
            Some(&handle)
        );
        let full = Zod::default()
            .export(&types, Format)
            .expect_err("unsupported output");
        let projected = Zod::default()
            .export_projected(&types)
            .expect_err("unsupported output");
        for failure in [&full, &projected] {
            assert_eq!(
                failure.declaration().and_then(|d| d.reference.as_ref()),
                Some(&handle)
            );
            let Some(RenderError::TypeScript(source)) = failure.render_error() else {
                return Err("expected a native TypeScript cause".into());
            };
            assert_eq!(failure.path(), source.path());
            assert_eq!(source.path(), direct.path());
            for error in [&direct, source] {
                match (error.kind(), &value) {
                    (
                        TypeError::BigIntForbidden { path, primitive },
                        DataType::Primitive(expected),
                    ) => {
                        assert_eq!(path.as_slice(), ["RecordValue", "data.value"]);
                        assert_eq!(primitive, expected);
                    }
                    (
                        TypeError::DanglingNamedReference { path, reference },
                        DataType::Reference(_),
                    ) => {
                        assert_eq!(path.as_slice(), ["RecordValue", "data.value"]);
                        assert_eq!(reference, &missing);
                    }
                    (TypeError::InvalidMapKey { path, reason }, DataType::Map(_)) => {
                        assert_eq!(path.as_slice(), ["RecordValue", "data.value", "<map_key>"]);
                        assert_eq!(reason.issue, specta_typescript::MapKeyIssue::Tuple);
                        assert_eq!(reason.key, invalid_key);
                    }
                    _ => return Err("the TypeScript failure lost its subject".into()),
                }
            }
        }
    }
    Ok(())
}

#[test]
fn scoped_exports_distinguish_declarations_at_the_same_location() -> Result<(), Box<dyn StdError>> {
    use specta_typescript::ExportSource;
    let mut types = Types::default();
    let mut ndt = NamedDataType::new("UserProfile");
    ndt.module_path = "".into();
    ndt.ty = Some(Primitive::str.into());
    let first = types.declare(ndt.clone());
    ndt.name = "User_Profile".into();
    let second = types.declare(ndt);
    let exporter = Zod::default().schema_names(specta_zod::SchemaNames::ByDeclaration);
    primitives::export(&exporter, &types, types.iter_sorted(), "")?;
    Zod::default().export_projected(&types)?;
    for error in [
        exporter
            .export_projected(&types)
            .expect_err("duplicate constant"),
        exporter
            .export(&types, Format)
            .expect_err("duplicate constant"),
    ] {
        let collision = error.collision().ok_or("missing collision")?;
        assert_eq!(collision.name, "USER_PROFILE_SCHEMA");
        let (ExportSource::Declaration(left), ExportSource::Declaration(right)) =
            (&collision.first, &collision.second)
        else {
            return Err("expected two declarations".into());
        };
        assert_eq!(left.datatype.location, right.datatype.location);
        assert_eq!(left.reference.as_ref(), Some(&first));
        assert_eq!(right.reference.as_ref(), Some(&second));
        assert_ne!(first, second);
    }
    types.get_mut(&second).ok_or("missing second")?.name = "UserProfile".into();
    let err = Typescript::default()
        .export(&types, Format)
        .expect_err("duplicate type");
    let collision = err.collision().ok_or("no type collision")?;
    assert!(matches!((&collision.first, &collision.second),
        (ExportSource::Declaration(a), ExportSource::Declaration(b)) if a.reference != b.reference && a.reference.is_some() && b.reference.is_some()));
    Ok(())
}

#[test]
fn explicit_annotations_wrap_concrete_schemas_in_a_lazy_declaration()
-> Result<(), Box<dyn StdError>> {
    #[derive(Type)]
    #[specta(collect = false)]
    struct Payload {
        value: bool,
    }

    let graph = Types::default().register::<Payload>();
    let inferred = Zod::default().export(&graph, Format)?;
    let explicit = Zod::default()
        .type_annotations(TypeAnnotations::Explicit)
        .export(&graph, Format)?;
    let declaration = "export const PayloadSchema: z.ZodType<Payload> = ";
    assert!(inferred.contains(&format!("{declaration}z.object(")));
    assert!(explicit.contains(&format!("{declaration}z.lazy(() => z.object(")));
    let mut types = Types::default();
    let vector = Vec::<u8>::definition(&mut types);
    let exporter = Zod::default().type_annotations(TypeAnnotations::Explicit);
    assert_eq!(
        primitives::inline(&exporter, &types, &vector)?,
        "z.array(z.int().min(0).max(255))"
    );
    Ok(())
}

#[test]
fn rewrite_errors_refer_to_the_original_wire_before_renaming() -> Result<(), Box<dyn StdError>> {
    let mut flattened = Field::new(Map::new(Primitive::str.into(), Primitive::u16.into()).into());
    flattened.attributes.insert("serde:field:flatten", true);
    let mut record = Struct::named().field("entries", flattened).build_struct();
    record
        .attributes
        .insert("serde:container:deny_unknown_fields", true);
    let rejected = DataType::from(record);
    let mut rows = Field::new(List::new(rejected.clone()).into());
    for attribute in [
        "serde:field:rename_serialize",
        "serde:field:rename_deserialize",
    ] {
        rows.attributes.insert(attribute, String::from("data.rows"));
    }
    let body = Struct::named().field("rows", rows).build();
    let mut graph = Types::default();
    let mut owner = NamedDataType::new("Report");
    owner.ty = Some(body.clone());
    let handle = graph.declare(owner);
    let named = Format
        .resolve_types(&graph)
        .expect_err("flattening cannot close an open key space");
    let anonymous = Format
        .resolve_type(&Types::default(), &body)
        .expect_err("the same rule applies to a fragment");
    assert_eq!(
        named.declaration().and_then(|decl| decl.reference.as_ref()),
        Some(&handle)
    );
    assert!(anonymous.declaration().is_none());
    for error in [named, anonymous] {
        assert_eq!(
            error.path(),
            [
                ProjectionStep::Field("rows".into()),
                ProjectionStep::ListItem
            ]
        );
        assert_eq!(error.subject(), Some(&rejected));
        assert_eq!(
            error.issue(),
            Some(&ProjectionIssue::StrictFlatten {
                missing_base: true,
                open_keys: true
            })
        );
    }
    assert_eq!(
        graph.get(&handle).and_then(|decl| decl.ty.as_ref()),
        Some(&body)
    );

    // A bound or default can be the only use of a directional type. Its input conversion is invalid, while its output is just a number.
    let mut input = Struct::unit();
    input.attributes.insert(
        "serde:container:try_from_type_src",
        String::from("Incoming"),
    );
    input
        .attributes
        .insert("serde:container:try_from_resolved", rejected.clone());
    let wire = specta_serde::phased(Primitive::u8.into(), input.into());
    for is_default in [true, false] {
        let mut graph = Types::default();
        let mut item = NamedDataType::new("Item");
        let mut parameter = GenericDefinition::new("T".into(), None);
        let step = if is_default {
            parameter.default = Some(wire.clone());
            ProjectionStep::Default(parameter.reference())
        } else {
            parameter = parameter.with_bound(wire.clone());
            ProjectionStep::Bound(parameter.reference())
        };
        item.ty = Some(parameter.reference().into());
        item.generics = vec![parameter].into();
        let handle = graph.declare(item);
        Phase::Serialize.resolve_types(&graph)?;
        for error in [
            Phase::Deserialize
                .resolve_types(&graph)
                .expect_err("unrepresentable input"),
            PhasesFormat
                .resolve_types(&graph)
                .expect_err("both directions include the input"),
        ] {
            assert_eq!(
                error.path(),
                [
                    step.clone(),
                    ProjectionStep::Phase(Phase::Deserialize),
                    ProjectionStep::Conversion(Conversion::TryFrom)
                ]
            );
            assert_eq!(error.subject(), Some(&rejected));
            assert_eq!(
                error.declaration().and_then(|decl| decl.reference.as_ref()),
                Some(&handle)
            );
        }
    }
    Ok(())
}

#[test]
fn conflicting_conversions_preserve_both_resolved_inputs() {
    // Serde's derive rejects this combination. A graph assembled at runtime can still contain both attributes.
    let mut record = Struct::unit();
    record
        .attributes
        .insert("serde:container:from_type_src", String::from("Text"));
    record.attributes.insert(
        "serde:container:from_resolved",
        DataType::Primitive(Primitive::str),
    );
    record
        .attributes
        .insert("serde:container:try_from_type_src", String::from("Flag"));
    record.attributes.insert(
        "serde:container:try_from_resolved",
        DataType::Primitive(Primitive::bool),
    );
    let error = PhasesFormat
        .resolve_type(&Types::default(), &record.into())
        .expect_err("conflicting adapters");
    assert_eq!(
        error.issue(),
        Some(&ProjectionIssue::ConflictingConversions)
    );
    assert_eq!(
        error.conversion(Conversion::From),
        Some(&Primitive::str.into())
    );
    assert_eq!(
        error.conversion(Conversion::TryFrom),
        Some(&Primitive::bool.into())
    );
    assert_eq!(error.conversion(Conversion::Into), None);
}

#[test]
fn closed_flattening_retains_the_unrepresentable_fields() {
    #[derive(Type, serde::Serialize, serde::Deserialize)]
    #[specta(collect = false)]
    struct Record {
        label: String,
    }

    #[derive(Type, serde::Serialize, serde::Deserialize)]
    #[specta(collect = false)]
    #[serde(deny_unknown_fields)]
    struct NoBase {
        #[serde(flatten)]
        inner: Record,
    }

    #[derive(Type, serde::Serialize, serde::Deserialize)]
    #[specta(collect = false)]
    #[serde(deny_unknown_fields)]
    struct OpenKeys {
        id: u32,
        #[serde(flatten)]
        inner: std::collections::HashMap<String, bool>,
    }

    for (graph, missing_base, open_keys) in [
        (Types::default().register::<NoBase>(), true, false),
        (Types::default().register::<OpenKeys>(), false, true),
    ] {
        let error = Format
            .resolve_types(&graph)
            .expect_err("closure needs a finite base");
        assert_eq!(
            error.issue(),
            Some(&ProjectionIssue::StrictFlatten {
                missing_base,
                open_keys
            })
        );
        assert!(
            matches!(error.kind(), ErrorKind::UnsupportedStrictFlatten { fields }
            if fields.fields.iter().any(|(name, field)| name == "inner" && field.ty.is_some()))
        );
    }
}

#[test]
fn explicit_annotations_refuse_generics_without_changing_inference() -> Result<(), Box<dyn StdError>>
{
    let inferred = Zod::default();
    let checked = Zod::default().type_annotations(TypeAnnotations::Explicit);
    let mut graph = Types::default();
    let reference = Envelope::<u8>::definition(&mut graph);
    assert!(inferred.export(&graph, Format).is_ok());
    let error = checked
        .export(&graph, Format)
        .expect_err("a generic declaration needs a factory");
    assert!(
        matches!(error.source().and_then(|e| e.downcast_ref::<RenderError>()),
        Some(RenderError::UnsupportedGeneric(decl)) if decl.name == "Envelope")
    );
    let DataType::Reference(target @ Reference::Named(handle)) = &reference else {
        return Err("expected a named Envelope reference".into());
    };
    let declaration = graph.get(handle).ok_or("missing Envelope declaration")?;
    // A caller returning the result directly relies on the exact error type. Using `?` here would also accept a different error with a From implementation.
    let render = |exporter: &Zod| -> [Result<String, specta_zod::Error>; 3] {
        [
            primitives::export(exporter, &graph, std::iter::once(declaration), ""),
            primitives::inline(exporter, &graph, &reference),
            primitives::reference(exporter, &graph, target),
        ]
    };
    for output in render(&inferred) {
        assert!(output?.contains("EnvelopeSchema"));
    }
    for output in render(&checked) {
        let error = output.expect_err("explicit rendering requires a concrete declaration");
        let cause = error.render_error().ok_or("missing rendering failure")?;
        let RenderError::UnsupportedGeneric(rejected) = cause else {
            return Err("expected a rejected generic declaration".into());
        };
        assert_eq!(rejected.name, declaration.name);
        assert_eq!(rejected.module_path, declaration.module_path);
        assert_eq!(rejected.location, declaration.location);
        assert_eq!(rejected.generics, declaration.generics);
        assert_eq!(rejected.ty, declaration.ty);
        assert_eq!(rejected.docs, declaration.docs);
        assert_eq!(rejected.deprecated, declaration.deprecated);
        assert_eq!(rejected.attributes, declaration.attributes);
        assert!(
            error
                .source()
                .and_then(|err| err.downcast_ref::<RenderError>())
                .is_some_and(|source| std::ptr::eq(source, cause))
        );
    }
    let generic = Generic::new("T".into());
    let free = DataType::Generic(generic.clone());
    for ty in [free.clone(), Map::new(free, Primitive::u8.into()).into()] {
        let error = primitives::inline(&checked, &graph, &ty).unwrap_err();
        assert!(matches!(error.render_error(),
            Some(RenderError::UnboundGeneric(parameter)) if parameter == &generic));
        assert!(primitives::inline(&inferred, &graph, &ty).is_ok());
    }
    Ok(())
}

#[test]
fn checked_references_preserve_argument_order_and_the_rejected_use_site()
-> Result<(), Box<dyn StdError>> {
    let checked = Zod::default().checked_factories(true);
    let mut types = Types::default();
    let DataType::Reference(Reference::Named(handle)) = Envelope::<u8>::definition(&mut types)
    else {
        return Err("missing envelope".into());
    };
    let constraint = Struct::named()
        .field("name", DataType::Primitive(Primitive::str))
        .build();
    let parameter = GenericDefinition::new("T".into(), None).with_bound(constraint.clone());
    types
        .get_mut(&handle)
        .ok_or("missing declaration")?
        .generics = vec![parameter.clone()].into();
    let key = parameter.reference();
    let other = Generic::new("Other".into());
    let good = Struct::named()
        .field("name", DataType::Primitive(Primitive::str))
        .field("extra", DataType::Primitive(Primitive::u32))
        .build();
    let optional = Struct::named()
        .field("name", Field::new(Primitive::str.into()).optional())
        .build();
    let valid = (key.clone(), good);
    primitives::reference(&checked, &types, &handle.reference(vec![valid.clone()]))?;
    for (arguments, expected) in [
        (vec![], GenericIssue::Missing(key.clone())),
        (
            vec![(other.clone(), valid.1.clone())],
            GenericIssue::WrongPosition {
                expected: key.clone(),
                actual: other.clone(),
            },
        ),
        (
            vec![valid, (other.clone(), Primitive::bool.into())],
            GenericIssue::Unexpected(other),
        ),
        (
            vec![(key.clone(), optional.clone())],
            GenericIssue::Bound {
                parameter: key,
                bound: Box::new(constraint),
                argument: Box::new(optional),
            },
        ),
    ] {
        let supplied = handle.with_generics(arguments);
        let reference = Reference::Named(supplied.clone());
        let record = Struct::named()
            .field("a.b", DataType::from(reference.clone()))
            .build();
        for (result, expected_path) in [
            (primitives::reference(&checked, &types, &reference), vec![]),
            (primitives::inline(&checked, &types, &record), vec!["a.b"]),
        ] {
            let error = result.expect_err("malformed reference");
            let Some(RenderError::InvalidGeneric {
                declaration,
                reference,
                issue,
                path,
            }) = error.render_error()
            else {
                return Err("expected a generic argument failure".into());
            };
            assert_eq!(path, &expected_path);
            assert_eq!(declaration.name, "Envelope");
            assert_eq!(
                declaration.generics.as_ref(),
                std::slice::from_ref(&parameter)
            );
            assert_eq!(reference.as_deref(), Some(&supplied));
            assert_eq!(issue.as_ref(), &expected);
        }
    }
    Ok(())
}

#[test]
fn factory_parameters_cannot_depend_on_unavailable_evidence() -> Result<(), Box<dyn StdError>> {
    let checked = Zod::default().checked_factories(true);
    let first = GenericDefinition::new("T".into(), None);
    let second = GenericDefinition::new("U".into(), None);
    let default = GenericDefinition::new("T".into(), Some(Primitive::u8.into()));
    let forward = GenericDefinition::new("T".into(), Some(second.reference().into()));
    let nonzero = DataType::from(Primitive::u16).refined(Refinement::NonZero);
    for (parameters, expected) in [
        (
            vec![first.clone(), first.clone()],
            GenericIssue::Duplicate(first.reference()),
        ),
        (
            vec![default.clone(), second.clone()],
            GenericIssue::RequiredAfterDefault(second.reference()),
        ),
        (
            vec![forward, second.clone()],
            GenericIssue::OutOfScope {
                parameter: first.reference(),
                dependency: second.reference(),
            },
        ),
        (
            vec![default.with_bound(Primitive::str.into())],
            GenericIssue::Bound {
                parameter: first.reference(),
                bound: Box::new(Primitive::str.into()),
                argument: Box::new(Primitive::u8.into()),
            },
        ),
        (
            vec![first.clone().with_bound(nonzero.clone())],
            GenericIssue::UnsupportedBound {
                parameter: first.reference(),
                bound: Box::new(nonzero),
            },
        ),
    ] {
        let mut types = Types::default();
        let mut ty = NamedDataType::new("Invalid");
        ty.generics = parameters.clone().into();
        ty.ty = Some(first.reference().into());
        let handle = types.declare(ty);
        let err = checked
            .export_projected(&types)
            .expect_err("unprovable parameter");
        assert_eq!(
            err.declaration().and_then(|decl| decl.reference.as_ref()),
            Some(&handle)
        );
        let Some(RenderError::InvalidGeneric {
            declaration,
            reference: None,
            issue,
            ..
        }) = err.render_error()
        else {
            return Err("missing declaration failure".into());
        };
        assert_eq!(declaration.generics.as_ref(), &parameters);
        assert_eq!(issue.as_ref(), &expected);
    }
    Ok(())
}

#[test]
fn a_named_bound_cannot_hide_a_runtime_predicate() -> Result<(), Box<dyn StdError>> {
    let exporter = Zod::default().checked_factories(true);
    let mut types = Types::default();
    let mut constraint = NamedDataType::new("Requirement");
    constraint.ty = Some(Primitive::u16.into());
    let target = types.declare(constraint);
    let bound = DataType::from(target.reference(vec![]));
    let parameter = GenericDefinition::new("Item".into(), None).with_bound(bound.clone());
    let mut declaration = NamedDataType::new("Collection");
    declaration.generics = vec![parameter.clone()].into();
    declaration.ty = Some(List::new(parameter.reference().into()).into());
    let handle = types.declare(declaration);
    exporter.export_projected(&types)?;
    for subject in [
        DataType::from(Primitive::u16).refined(Refinement::NonZero),
        DataType::from(specta_zod::define("z.number()")),
        {
            let mut list = List::new(Primitive::u16.into());
            list.unique = true;
            list.into()
        },
    ] {
        types.get_mut(&target).ok_or("missing bound")?.ty = Some(subject);
        let error = exporter
            .export_projected(&types)
            .expect_err("unproven constraint");
        assert_eq!(
            error.declaration().and_then(|d| d.reference.as_ref()),
            Some(&handle)
        );
        let Some(RenderError::InvalidGeneric { issue, .. }) = error.render_error() else {
            return Err("expected the generic constraint failure".into());
        };
        assert_eq!(
            **issue,
            GenericIssue::UnsupportedBound {
                parameter: parameter.reference(),
                bound: Box::new(bound.clone()),
            }
        );
    }
    Ok(())
}

#[test]
fn checked_factories_reject_raw_expressions_and_name_collisions() -> Result<(), Box<dyn StdError>> {
    let checked = Zod::default().checked_factories(true);
    let mut types = Types::default();
    let raw = specta_zod::define("z.string()");
    let mut ty = NamedDataType::new("Token");
    ty.ty = Some(
        Struct::named()
            .field("value", DataType::from(raw.clone()))
            .build(),
    );
    let handle = types.declare(ty);
    Zod::default().export_projected(&types)?;
    let error = checked
        .export_projected(&types)
        .expect_err("raw code has no output type");
    assert!(matches!((error.render_error(), &raw),
        (Some(RenderError::UnverifiableSchema { reference, path }), Reference::Opaque(original)) if reference == original && path.as_slice() == ["Token", "value"]));
    types.get_mut(&handle).ok_or("missing token")?.ty =
        Some(DataType::from(Primitive::str).refined(Refinement::Brand("Token".into())));
    let mut reserved = NamedDataType::new("Token_Input");
    reserved.ty = Some(Primitive::str.into());
    let other = types.declare(reserved);
    Zod::default().export_projected(&types)?;
    let error = checked
        .export_projected(&types)
        .expect_err("a generated input conflicts with a declaration");
    let collision = error.collision().ok_or("missing input collision")?;
    assert_eq!(collision.name, "Token_Input");
    assert!(matches!((&collision.first, &collision.second),
        (specta_zod::ExportSource::Declaration(left), specta_zod::ExportSource::Declaration(right))
        if left.reference.as_ref() == Some(&handle) && right.reference.as_ref() == Some(&other)));
    Ok(())
}

#[test]
fn invalid_refinements_retain_the_rule_and_payload_through_both_renderers()
-> Result<(), Box<dyn StdError>> {
    let exporter = Zod::default().checked_factories(true);
    for (subject, rule, issue) in [
        (
            Primitive::bool.into(),
            Refinement::NonZero,
            RefinementIssue::IncompatibleType,
        ),
        (
            Primitive::u8.into(),
            Refinement::range(2..2),
            RefinementIssue::EmptyRange,
        ),
        (
            Primitive::str.into(),
            Refinement::Decimal(Primitive::usize),
            RefinementIssue::InvalidDecimalWidth,
        ),
        (
            DataType::List(List::new(
                Struct::named()
                    .field("field", DataType::Primitive(Primitive::str))
                    .build(),
            )),
            Refinement::Unique,
            RefinementIssue::UnsupportedEquality,
        ),
    ] {
        let mut types = Types::default();
        let mut ty = NamedDataType::new("Invalid");
        ty.module_path = "fixtures".into();
        let body = Struct::named()
            .field("value", subject.clone().refined(rule.clone()))
            .build();
        ty.ty = Some(body.clone());
        types.declare(ty);
        let inline =
            primitives::inline(&exporter, &types, &body).expect_err("invalid inline constraint");
        let full = exporter
            .export_projected(&types)
            .expect_err("invalid constraint");
        let Some(RenderError::InvalidRefinement { path, source }) = inline.render_error() else {
            return Err("missing inline constraint failure".into());
        };
        assert_eq!(path.as_slice(), ["value"]);
        assert_eq!(source.subject, subject);
        assert_eq!(source.rule, rule);
        assert_eq!(source.issue, issue);
        let effect = specta_effect::primitives::inline(&Effect::default(), &types, &body)
            .expect_err("Effect cannot validate the projected constraint");
        let valibot = specta_valibot::primitives::inline(&Valibot::default(), &types, &body)
            .expect_err("Valibot cannot validate the projected constraint");
        for error in [effect.validation_error(), valibot.validation_error()] {
            let Some(validation::Error::InvalidRefinement {
                path,
                source: rejected,
            }) = error
            else {
                return Err("missing runtime constraint failure".into());
            };
            assert_eq!(path.as_slice(), ["value"]);
            assert_eq!(rejected, source);
        }
        let Some(RenderError::TypeScript(inner)) = full.render_error() else {
            return Err("missing companion failure".into());
        };
        assert!(
            matches!(inner.kind(), specta_typescript::ErrorKind::InvalidRefinement { path, source: cause }
            if path.as_slice() == ["fixtures::Invalid", "value"] && cause == source)
        );
    }
    Ok(())
}

#[test]
fn unsupported_factory_bounds_preserve_the_parameter_and_the_declaration()
-> Result<(), Box<dyn StdError>> {
    let mut types = Types::default();
    let parameter = GenericDefinition::new("T".into(), None).with_bound(Primitive::str.into());
    let mut wrapper = NamedDataType::new("Bounded");
    wrapper.ty = Some(parameter.reference().into());
    wrapper.generics = vec![parameter.clone()].into();
    let handle = types.declare(wrapper);
    let effect = Effect::default()
        .export(&types, Format)
        .expect_err("unbounded Effect factory");
    let valibot = Valibot::default()
        .export(&types, Format)
        .expect_err("unbounded Valibot factory");
    for error in [effect.validation_error(), valibot.validation_error()] {
        let Some(validation::Error::UnsupportedBound {
            declaration,
            parameter: rejected,
        }) = error
        else {
            return Err("missing rejected factory bound".into());
        };
        assert_eq!(declaration.reference.as_ref(), Some(&handle));
        assert_eq!(rejected.as_ref(), &parameter);
        let original = types.get(&handle).ok_or("missing bounded declaration")?;
        assert_eq!(declaration.datatype.name, original.name);
        assert_eq!(declaration.datatype.ty, original.ty);
        assert_eq!(declaration.datatype.generics, original.generics);
    }
    Ok(())
}

#[test]
fn a_window_reference_keeps_its_entity_identity_when_the_wire_codec_changes()
-> Result<(), Box<dyn StdError>> {
    use bevy_input::mouse::MouseButtonInput;
    use specta_jsonschema::JsonSchema;
    use specta_util::Remapper;

    // The input adapter reaches the ECS adapter through the window field. A schema that silently rounds its u64 would let two different windows share an identifier.
    let mut types = Types::default();
    let DataType::Reference(Reference::Named(event)) = MouseButtonInput::definition(&mut types)
    else {
        return Err("missing input declaration".into());
    };
    let Some(DataType::Struct(record)) = types.get(&event).and_then(|decl| decl.ty.as_ref()) else {
        return Err("missing mouse input record".into());
    };
    let Fields::Named(fields) = &record.fields else {
        return Err("expected named event fields".into());
    };
    let Some(DataType::Reference(Reference::Named(window))) = fields
        .fields
        .iter()
        .find(|(name, _)| name == "window")
        .and_then(|(_, field)| field.ty.as_ref())
    else {
        return Err("missing window reference".into());
    };
    let entity = types.get(window).ok_or("missing ECS entity")?;
    assert_eq!(entity.name, "Entity");
    assert_eq!(entity.ty, Some(Primitive::u64.into()));
    let exporter = Zod::default().checked_factories(true);
    let err = exporter
        .export(&types, Format)
        .expect_err("the caller must select a lossless representation");
    assert_eq!(
        err.declaration()
            .and_then(|declaration| declaration.reference.as_ref()),
        Some(window)
    );
    assert!(
        matches!(err.render_error(), Some(RenderError::TypeScript(source))
        if matches!(source.kind(), specta_typescript::ErrorKind::BigIntForbidden { primitive: Primitive::u64, .. }))
    );

    // A caller that encodes identifiers as decimal strings can describe that choice without replacing the declaration or rewriting its references.
    let decimal = DataType::from(Primitive::str).refined(Refinement::Decimal(Primitive::u64));
    let wire = Remapper::new()
        .rule(Primitive::u64.into(), decimal.clone())
        .remap_types(types.clone());
    assert_eq!(wire.get(window).and_then(|d| d.ty.as_ref()), Some(&decimal));
    assert_eq!(
        wire.get(&event).and_then(|d| d.ty.as_ref()),
        types.get(&event).and_then(|d| d.ty.as_ref())
    );
    exporter.export(&wire, Format)?;
    let schema = JsonSchema::default().export_ref_value(&wire, Format, "Entity")?;
    let validator = jsonschema::validator_for(&schema)?;
    assert!(validator.is_valid(&serde_json::json!(u64::MAX.to_string())));
    assert!(!validator.is_valid(&serde_json::json!("18446744073709551616")));
    assert!(!validator.is_valid(&serde_json::json!(u64::MAX)));
    Ok(())
}

#[test]
fn a_nested_generic_keeps_the_same_path_through_both_renderers() -> Result<(), Box<dyn StdError>> {
    let mut types = Types::default();
    let envelope = types.define::<Envelope<Option<Vec<i128>>>>();
    let body = Struct::named().field("page.id", envelope).build();
    let mut owner = NamedDataType::new("Owner");
    owner.module_path = "".into();
    owner.ty = Some(body.clone());
    types.declare(owner);
    let exporter = Zod::default().checked_factories(true);
    let fragment = primitives::inline(&exporter, &types, &body).expect_err("unsafe argument");
    let module = exporter
        .export_projected(&types)
        .expect_err("unsafe argument");
    let direct = Typescript::default()
        .export(&types, Format)
        .expect_err("unsafe argument");
    let fragments = ["page.id", "<generic T>", "<nullable>", "<list_item>"];
    assert_eq!(fragment.path().ok_or("missing use site")?, fragments);
    assert_eq!(module.path(), direct.path());
    let complete = module.path().ok_or("missing declaration")?;
    assert_eq!(
        complete.split_first().map(|(root, _)| root.as_ref()),
        Some("Owner")
    );
    assert_eq!(complete.get(1..).ok_or("missing nested path")?, fragments);
    assert!(matches!(
        fragment.render_error(),
        Some(RenderError::BigIntForbidden {
            primitive: Primitive::i128,
            ..
        })
    ));
    assert!(matches!(
        direct.kind(),
        specta_typescript::ErrorKind::BigIntForbidden {
            primitive: Primitive::i128,
            ..
        }
    ));
    Ok(())
}

#[test]
fn rendering_errors_preserve_native_values_and_nested_paths() {
    let graph = Types::default();
    let exporter = Zod::default();
    let render = |ty| {
        let record = Struct::named().field("payload", Field::new(ty)).build();
        primitives::inline(&exporter, &graph, &record).unwrap_err()
    };
    let mut other = Types::default();
    let missing = other.declare(NamedDataType::new("Missing"));
    let dangling = render(Reference::Named(missing.clone()).into());
    assert!(matches!(dangling.path(), Some(path) if path == ["payload"]));
    assert!(matches!(dangling.render_error(),
        Some(RenderError::DanglingNamedReference(handle)) if handle == &missing));
    let foreign = Reference::opaque("unknown");
    let opaque = render(foreign.clone().into());
    assert!(matches!(opaque.path(), Some(path) if path == ["payload"]));
    assert!(matches!((opaque.render_error(), &foreign),
        (Some(RenderError::UnsupportedOpaqueReference(rejected)), Reference::Opaque(original)) if rejected == original));
    assert!(matches!(render(Primitive::i128.into()).render_error(),
        Some(RenderError::BigIntForbidden { primitive: Primitive::i128, path }) if path.as_slice() == ["payload"]));
    let tuple = <(String, String)>::definition(&mut other);
    assert!(
        matches!(render(Map::new(tuple.clone(), Primitive::u8.into()).into()).render_error(),
        Some(RenderError::InvalidMapKey { path, reason }) if path.as_slice() == ["payload", "<key>"] && reason.issue == specta_zod::MapKeyIssue::Tuple && reason.key == tuple)
    );
}

#[test]
fn strict_intersection_reports_the_operand_with_unknown_keys() -> Result<(), Box<dyn StdError>> {
    let DataType::Struct(mut base) = Struct::named()
        .field("id", Field::new(Primitive::u8.into()))
        .build()
    else {
        return Err("expected a struct".into());
    };
    base.attributes
        .insert("serde:container:deny_unknown_fields", true);
    let map: DataType = Map::new(Primitive::str.into(), Primitive::bool.into()).into();
    let intersection = DataType::Intersection(vec![base.into(), map.clone()]);
    let error = primitives::inline(&Zod::default(), &Types::default(), &intersection).unwrap_err();
    assert!(matches!(error.render_error(),
        Some(RenderError::UnsupportedStrictIntersection { path, part }) if path.is_empty() && part.as_ref() == &map));
    Ok(())
}

/// The formatter can fail before Zod sees a declaration. A later failure in the companion TypeScript renderer must be reachable through the intermediate `RenderError`.
#[test]
fn exporter_errors_expose_the_original_projection_and_type_errors() {
    let exporter = Zod::default().type_annotations(TypeAnnotations::Explicit);
    let graph = Types::default().register::<Asymmetric>();
    let err = exporter
        .export(&graph, Format)
        .expect_err("incompatible names");
    assert!(err.render_error().is_none());
    assert!(matches!(
        err.source()
            .and_then(|e| e.downcast_ref::<specta_serde::Error>())
            .map(specta_serde::Error::kind),
        Some(ErrorKind::IncompatibleRename { .. })
    ));
    let mut graph = Types::default();
    let mut declaration = NamedDataType::new("Foreign");
    declaration.ty = Some(Reference::opaque("unknown").into());
    graph.declare(declaration);
    let err = exporter
        .export(&graph, Format)
        .expect_err("unrecognized opaque type");
    let source = err.source().and_then(|e| e.downcast_ref::<RenderError>());
    assert!(matches!(
        err.render_error(),
        Some(RenderError::TypeScript(_))
    ));
    assert!(
        source
            .and_then(StdError::source)
            .is_some_and(|e| e.is::<specta_typescript::Error>())
    );
}

#[test]
fn framework_errors_keep_their_own_source_even_when_it_is_a_render_error() {
    let parameter = Generic::new("T".into());
    let error = specta_zod::Error::framework(
        "failed to render a nested schema",
        RenderError::UnboundGeneric(parameter.clone()),
    );
    assert!(error.render_error().is_none());
    assert!(matches!(
        error.source().and_then(|source| source.downcast_ref::<RenderError>()),
        Some(RenderError::UnboundGeneric(rejected)) if rejected == &parameter
    ));
}

#[derive(Debug, thiserror::Error)]
#[error("Unresolved generic reference in a rejected container")]
struct Rejected(DataType);

struct RejectContainer;

impl specta::Format for RejectContainer {
    fn map_types<'a>(&'a self, types: &'a Types) -> Result<Cow<'a, Types>, specta::FormatError> {
        Ok(Cow::Borrowed(types))
    }

    fn map_type<'a>(
        &'a self,
        _: &'a Types,
        dt: &'a DataType,
    ) -> Result<Cow<'a, DataType>, specta::FormatError> {
        Err(Rejected(dt.clone()).into())
    }
}

#[test]
fn framework_formatters_preserve_a_rejected_generic_container() {
    let payload = || DataType::Nullable(Box::new(Generic::new("T".into()).into()));
    let types = Types::default();
    let ts = Exporter::from(Typescript::default())
        .framework_runtime(move |fw| fw.inline(&payload()).map(Cow::Owned))
        .export(&types, RejectContainer);
    let zod = Zod::default()
        .framework_runtime(move |fw| fw.inline(&payload()).map(Cow::Owned))
        .export(&types, RejectContainer);
    let valibot = Valibot::default()
        .framework_runtime(move |fw| fw.inline(&payload()).map(Cow::Owned))
        .export(&types, RejectContainer);
    for source in [
        ts.as_ref().err().and_then(StdError::source),
        zod.as_ref().err().and_then(StdError::source),
        valibot.as_ref().err().and_then(StdError::source),
    ] {
        assert!(
            source
                .and_then(|e| e.downcast_ref::<Rejected>())
                .is_some_and(|rejected| rejected.0 == payload())
        );
    }
}
