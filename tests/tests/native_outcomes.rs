//! Check the values available to an exporter or a framework after reflection, formatting, and rendering. Two errors can print the same message while carrying different declarations or paths, so these tests inspect the original error and its sources.

use std::{borrow::Cow, error::Error as StdError};

use specta::{
    Type, Types,
    datatype::{
        DataType, Field, Fields, Generic, Map, NamedDataType, Primitive, Reference, Struct,
    },
};
use specta_serde::{ErrorKind, Format, Phase, PhasesFormat, select_phase_datatype};
use specta_typescript::{Exporter, Typescript};
use specta_valibot::Valibot;
use specta_zod::{RenderError, TypeAnnotations, Zod, primitives};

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
    assert!(matches!(skip.kind(), ErrorKind::IncompatibleSkip {
        name, skip_serializing: true, skip_deserializing: false, ..
    } if name.ends_with(".secret")));
    PhasesFormat.resolve_types(&input)?;

    let code = Types::default().register::<Code>();
    let conversion = Format
        .resolve_types(&code)
        .expect_err("asymmetric conversion");
    assert!(
        matches!(conversion.kind(), ErrorKind::IncompatibleConversion {
        serialize: Some(output), deserialize: Some(input), ..
    } if output == "String" && input == "u8")
    );
    PhasesFormat.resolve_types(&code)?;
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

    for graph in [
        Types::default().register::<NoBase>(),
        Types::default().register::<OpenKeys>(),
    ] {
        let error = Format
            .resolve_types(&graph)
            .expect_err("closure needs a finite base");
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
fn rendering_errors_preserve_native_values_and_nested_paths() {
    let graph = Types::default();
    let exporter = Zod::default();
    let render = |ty| {
        let record = Struct::named().field("payload", Field::new(ty)).build();
        primitives::inline(&exporter, &graph, &record).unwrap_err()
    };
    let mut other = Types::default();
    let missing = other.declare(NamedDataType::new("Missing"));
    assert!(
        matches!(render(Reference::Named(missing.clone()).into()).render_error(),
        Some(RenderError::DanglingNamedReference(handle)) if handle == &missing)
    );
    let foreign = Reference::opaque("unknown");
    assert!(
        matches!((render(foreign.clone().into()).render_error(), &foreign),
        (Some(RenderError::UnsupportedOpaqueReference(rejected)), Reference::Opaque(original)) if rejected == original)
    );
    assert!(matches!(render(Primitive::i128.into()).render_error(),
        Some(RenderError::BigIntForbidden { primitive: Primitive::i128, path }) if path.as_slice() == ["payload"]));
    let tuple = <(String, String)>::definition(&mut other);
    assert!(
        matches!(render(Map::new(tuple, Primitive::u8.into()).into()).render_error(),
        Some(RenderError::InvalidMapKey { path, reason }) if path == "payload.<key>" && reason.contains("tuple"))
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
