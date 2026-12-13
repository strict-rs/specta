//! Exercise typed failures at the Serde projection and Zod rendering boundaries.

#[cfg(test)]
mod tests {
    use std::{borrow::Cow, error::Error as StdError};

    use serde::{Deserialize, Serialize};
    use specta::{
        Type, Types,
        datatype::{
            DataType, Field, Generic, Map, NamedDataType, Primitive, Reference, Struct, Tuple,
        },
        markers::{ALIAS_UNION_MARKER, SERDE_CONTAINER_DENY_UNKNOWN_FIELDS, SERDE_FIELD_ALIASES},
    };
    use specta_jsonschema::JsonSchema;
    use specta_serde::{Error, ErrorKind, Format};
    use specta_typescript::{Exporter, Typescript};
    use specta_valibot::Valibot;
    use specta_zod::{RenderError, TypeAnnotations, Zod, primitives};
    use strict_test_support::{PredicateFailure, ensure_that};

    /// Each spelling is an alternative in the same closed record.
    #[derive(Type, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct AliasRecord {
        #[serde(alias = "display")]
        name: String,
        #[serde(alias = "identifier")]
        id: u8,
    }

    /// A pair of schemas compiled under permissive and closed exporter defaults.
    #[derive(Debug, thiserror::Error)]
    enum SchemaFailure {
        /// Projection or schema rendering failed.
        #[error(transparent)]
        Export(#[from] specta_jsonschema::Error),
        /// The exported schema was invalid.
        #[error(transparent)]
        Compile(#[from] jsonschema::ValidationError<'static>),
        /// A validator or the native decoder disagreed with the wire contract.
        #[error(transparent)]
        Acceptance(#[from] strict_test_support::ComparisonFailure<[[bool; 3]; 5], [[bool; 3]; 5]>),
    }

    #[test]
    fn json_schema_closes_the_whole_alias_intersection() -> Result<(), SchemaFailure> {
        let types = Types::default().register::<AliasRecord>();
        let validator = |allow| -> Result<jsonschema::Validator, SchemaFailure> {
            let schema = JsonSchema::default()
                .allow_additional_properties(allow)
                .export_ref_value(&types, Format, "AliasRecord")?;
            Ok(jsonschema::validator_for(&schema)?)
        };
        let closed = validator(false)?;
        let permissive = validator(true)?;
        let observed = [
            serde_json::json!({"name":"first","id":1}),
            serde_json::json!({"display":"second","identifier":2}),
            serde_json::json!({"display":"third","id":3}),
            serde_json::json!({"display":"fourth","name":"other","id":4}),
            serde_json::json!({"display":"fifth","id":5,"extra":true}),
        ]
        .map(|input| {
            [
                closed.is_valid(&input),
                permissive.is_valid(&input),
                serde_json::from_value::<AliasRecord>(input).is_ok(),
            ]
        });
        strict_test_support::ensure_eq(
            observed,
            [[true; 3], [true; 3], [true; 3], [false; 3], [false; 3]],
            "allow every combination of one spelling per field and reject duplicates and extra keys",
        ).map(drop).map_err(Into::into)
    }

    /// A third-party formatter may use the same wording as a generic lookup error.
    #[derive(Debug, thiserror::Error)]
    #[error("Unresolved generic reference in a rejected container")]
    struct RejectedContainer(DataType);

    /// Accept the registry and reject the anonymous payload passed to a framework.
    struct RejectContainer;

    impl specta::Format for RejectContainer {
        fn map_types(&'_ self, types: &Types) -> Result<Cow<'_, Types>, specta::FormatError> {
            Ok(Cow::Owned(types.clone()))
        }

        fn map_type(
            &'_ self,
            _: &Types,
            datatype: &DataType,
        ) -> Result<Cow<'_, DataType>, specta::FormatError> {
            Err(RejectedContainer(datatype.clone()).into())
        }
    }

    /// Capture all three adapters' native failures for the same parameterized value.
    #[derive(Debug)]
    struct FrameworkResults {
        typescript: Result<String, specta_typescript::Error>,
        zod: Result<String, specta_zod::Error>,
        valibot: Result<String, specta_valibot::Error>,
    }

    #[test]
    fn generic_containers_preserve_formatter_errors_regardless_of_display_text()
    -> Result<(), PredicateFailure<FrameworkResults>> {
        let payload = || DataType::Nullable(Box::new(Generic::new("T".into()).into()));
        let types = Types::default();
        let results = FrameworkResults {
            typescript: Exporter::from(Typescript::default())
                .framework_runtime(move |framework| framework.inline(&payload()).map(Cow::Owned))
                .export(&types, RejectContainer),
            zod: Zod::default()
                .framework_runtime(move |framework| framework.inline(&payload()).map(Cow::Owned))
                .export(&types, RejectContainer),
            valibot: Valibot::default()
                .framework_runtime(move |framework| framework.inline(&payload()).map(Cow::Owned))
                .export(&types, RejectContainer),
        };
        ensure_that(
            results,
            "the source must be the actual rejected container",
            |observed| {
                [
                    observed
                        .typescript
                        .as_ref()
                        .err()
                        .and_then(StdError::source),
                    observed.zod.as_ref().err().and_then(StdError::source),
                    observed.valibot.as_ref().err().and_then(StdError::source),
                ]
                .into_iter()
                .all(|source| {
                    source
                        .and_then(|error| error.downcast_ref::<RejectedContainer>())
                        .is_some_and(|rejected| rejected.0 == payload())
                })
            },
        )
        .map(drop)
    }

    #[derive(Type, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Record {
        value: u8,
    }

    #[derive(Type, Serialize, Deserialize)]
    #[serde(rename(serialize = "OutputRecord", deserialize = "InputRecord"))]
    struct Asymmetric {
        value: String,
    }

    #[derive(Type, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct StrictFlatten {
        #[serde(flatten)]
        inner: Record,
    }

    #[derive(Type, Serialize, Deserialize)]
    struct Envelope<T> {
        value: T,
    }

    #[derive(Type, Serialize, Deserialize)]
    struct Nested {
        child: Asymmetric,
    }

    /// Observed Serde projections for a valid type and two unsupported shapes.
    #[derive(Debug)]
    struct Projections {
        valid: Result<Types, Error>,
        asymmetric: Result<Types, Error>,
        flattened: Result<Types, Error>,
    }

    /// Resolve one registered type without erasing the projection outcome.
    fn project<T: Type>() -> Result<Types, Error> {
        Format
            .resolve_types(&Types::default().register::<T>())
            .map(Cow::into_owned)
    }

    #[test]
    fn closed_records_project_independent_alias_groups()
    -> Result<(), PredicateFailure<Result<DataType, Error>>> {
        let mut builder = Struct::named();
        for index in 0..10 {
            let mut field = Field::new(Primitive::Str.into());
            field
                .attributes
                .insert(SERDE_FIELD_ALIASES, vec![format!("old_{index}")]);
            builder.field_mut(format!("field_{index}"), field);
        }
        let mut record = builder.build_struct();
        record
            .attributes
            .insert(SERDE_CONTAINER_DENY_UNKNOWN_FIELDS, true);
        let projected = Format
            .resolve_type(&Types::default(), &record.into())
            .map(Cow::into_owned);
        ensure_that(
            projected,
            "ten independent aliases must remain ten two-way choices",
            |result| {
                let Ok(DataType::Intersection(groups)) = result.as_ref() else {
                    return false;
                };
                groups.len() == 10
                    && groups.iter().all(|group| {
                        matches!(group, DataType::Enum(choices) if choices.variants.len() == 2
                    && choices.attributes.contains_key(ALIAS_UNION_MARKER)
                    && choices.attributes.contains_key(SERDE_CONTAINER_DENY_UNKNOWN_FIELDS))
                    })
            },
        )
        .map(drop)
    }

    #[test]
    fn a_closed_intersection_with_an_open_key_space_preserves_the_rejected_operand()
    -> Result<(), PredicateFailure<(DataType, Result<String, RenderError>)>> {
        let mut record = Struct::named()
            .field("id", Field::new(Primitive::U8.into()))
            .build_struct();
        record
            .attributes
            .insert(SERDE_CONTAINER_DENY_UNKNOWN_FIELDS, true);
        let map = DataType::Map(Map::new(Primitive::Str.into(), Primitive::Bool.into()));
        let merged = DataType::Intersection(vec![record.into(), map.clone()]);
        let result = primitives::inline(&Zod::default(), &Types::default(), &merged);
        ensure_that((map, result), "an unbounded map cannot supply a finite list of valid keys", |(map, result)| {
            matches!(result, Err(RenderError::UnsupportedStrictIntersection { path, part }) if path.is_empty() && part.as_ref() == map)
        }).map(drop)
    }

    #[test]
    fn projection_retains_native_reasons_and_refuses_to_discard_strictness()
    -> Result<(), PredicateFailure<Projections>> {
        let observed = Projections {
            valid: project::<Record>(),
            asymmetric: project::<Asymmetric>(),
            flattened: project::<StrictFlatten>(),
        };
        ensure_that(observed, "strict projection must preserve directional names and rejected fields", |observed| {
        observed.valid.is_ok()
            && observed.asymmetric.as_ref().is_err_and(|cause| matches!(cause.kind(), ErrorKind::IncompatibleRename { serialize: Some(output), deserialize: Some(input), .. } if output == "OutputRecord" && input == "InputRecord"))
            && observed.flattened.as_ref().is_err_and(|cause| matches!(cause.kind(), ErrorKind::UnsupportedStrictFlatten { fields } if fields.fields.iter().any(|(name, _)| name == "inner")))
    }).map(drop)
    }

    /// Rendering outcomes and the native reference submitted to the exporter.
    #[derive(Debug)]
    struct Renderings {
        reference: Reference,
        unresolved: Result<String, RenderError>,
        integer: Result<String, RenderError>,
        generic: Result<String, RenderError>,
        inferred_generic: Result<String, RenderError>,
    }

    #[test]
    fn rendering_failures_retain_reference_identity_and_native_primitive()
    -> Result<(), PredicateFailure<Renderings>> {
        let mut original = Types::default();
        let named = NamedDataType::new("Unavailable", &mut original, |_, named| {
            named.ty = Some(DataType::Primitive(Primitive::Str));
        });
        let reference = named.reference(Vec::new());
        let types = Types::default();
        let exporter = Zod::default();
        let unresolved = primitives::reference(&exporter, &types, &reference);
        let integer = primitives::inline(&exporter, &types, &DataType::Primitive(Primitive::U64));
        let generic_types = Types::default().register::<Envelope<u8>>();
        let generic = primitives::export(
            &Zod::default().type_annotations(TypeAnnotations::Explicit),
            &generic_types,
            generic_types.into_sorted_iter(),
            "",
        );
        let inferred_generic = primitives::export(
            &exporter,
            &generic_types,
            generic_types.into_sorted_iter(),
            "",
        );
        let observed = Renderings {
            reference,
            unresolved,
            integer,
            generic,
            inferred_generic,
        };
        ensure_that(observed, "rendering must retain rejected subjects and support generic inference", |observed| {
        matches!(&observed.unresolved, Err(RenderError::DanglingNamedReference(reference)) if Reference::Named(reference.clone()) == observed.reference)
        && matches!(
            &observed.integer,
            Err(RenderError::BigIntForbidden {
                primitive: Primitive::U64,
                ..
            })
        )
        && matches!(&observed.generic, Err(RenderError::UnsupportedGeneric(declaration)) if declaration.name == "Envelope" && declaration.generics.iter().any(|generic| generic.name == "T"))
        && observed.inferred_generic.is_ok()
    }).map(drop)
    }

    /// Direct decoder failures alongside their native inputs.
    #[derive(Debug)]
    struct InvalidInputs {
        opaque: Reference,
        unsupported: Result<String, RenderError>,
        key: Result<String, RenderError>,
        integer: Result<String, RenderError>,
        valid_key: Result<String, RenderError>,
    }

    #[test]
    fn rejected_nested_inputs_keep_their_reference_and_field_paths()
    -> Result<(), PredicateFailure<InvalidInputs>> {
        let exporter = Zod::default().type_annotations(TypeAnnotations::Explicit);
        let types = Types::default();
        let opaque = Reference::opaque(("vendor", 73_u8));
        let render = |ty| {
            primitives::inline(
                &exporter,
                &types,
                &Struct::named().field("payload", Field::new(ty)).build(),
            )
        };
        let map = |key| DataType::Map(Map::new(key, Primitive::Bool.into()));
        let observed = InvalidInputs {
            unsupported: render(opaque.clone().into()),
            opaque,
            key: render(map(Tuple::new(vec![
                Primitive::Str.into(),
                Primitive::U8.into(),
            ])
            .into())),
            integer: render(Primitive::I128.into()),
            valid_key: render(map(Primitive::Char.into())),
        };
        ensure_that(observed, "preserve the rejected opaque value, field, and key", |observed| {
        matches!(&observed.unsupported, Err(RenderError::UnsupportedOpaqueReference(reference)) if Reference::Opaque(reference.clone()) == observed.opaque)
            && matches!(&observed.key, Err(RenderError::InvalidMapKey { path, reason }) if path == "payload.<key>" && reason.contains("tuple"))
            && matches!(&observed.integer, Err(RenderError::BigIntForbidden { primitive: Primitive::I128, path }) if path.as_slice() == ["payload"])
            && observed.valid_key.is_ok()
    }).map(drop)
    }

    /// Native stage failures retained by the top-level exporter.
    #[derive(Debug)]
    struct ExportFailures {
        projection: Result<String, specta_zod::Error>,
        render: Result<String, specta_zod::Error>,
        recursive_source: Result<String, specta_zod::Error>,
    }

    #[test]
    fn top_level_errors_keep_typed_sources_through_nested_projections()
    -> Result<(), PredicateFailure<ExportFailures>> {
        let exporter = Zod::default().type_annotations(TypeAnnotations::Explicit);
        let mut types = Types::default();
        drop(NamedDataType::new("Foreign", &mut types, |_, named| {
            named.ty = Some(Reference::opaque("unrecognized").into());
        }));
        let observed = ExportFailures {
            projection: exporter.export(&Types::default().register::<Nested>(), Format),
            render: exporter.export(&Types::default().register::<Envelope<u8>>(), Format),
            recursive_source: exporter.export(&types, Format),
        };
        ensure_that(observed, "preserve each failure in the source chain", |observed| {
        let projection = observed.projection.as_ref().err().and_then(StdError::source);
        let render = observed.render.as_ref().err().and_then(StdError::source);
        let nested = observed.recursive_source.as_ref().err().and_then(StdError::source);
        matches!(projection.and_then(|cause| cause.downcast_ref::<Error>()).map(Error::kind), Some(ErrorKind::IncompatibleRename { name, .. }) if name == "Asymmetric")
            && matches!(render.and_then(|cause| cause.downcast_ref::<RenderError>()), Some(RenderError::UnsupportedGeneric(declaration)) if declaration.name == "Envelope")
            && matches!(nested.and_then(|cause| cause.downcast_ref::<RenderError>()), Some(RenderError::TypeScript(_)))
            && nested.and_then(|cause| cause.source()).is_some_and(|cause| cause.is::<specta_typescript::Error>())
    }).map(drop)
    }

    /// All entry points must reject unsupported checked generics consistently.
    #[derive(Debug)]
    struct Parameters {
        parameter: Generic,
        free: Result<String, RenderError>,
        key: Result<String, RenderError>,
        named: Result<String, RenderError>,
        inferred: Result<String, RenderError>,
    }

    #[test]
    fn checked_parameters_refuse_unverifiable_declarations_and_references()
    -> Result<(), PredicateFailure<Parameters>> {
        let exporter = Zod::default().type_annotations(TypeAnnotations::Explicit);
        let mut types = Types::default();
        let named = Envelope::<u8>::definition(&mut types);
        let parameter = Generic::new("Unbound".into());
        let free = DataType::Generic(parameter.clone());
        let key = DataType::Map(Map::new(free.clone(), Primitive::Str.into()));
        let observed = Parameters {
            parameter,
            free: primitives::inline(&exporter, &types, &free),
            key: primitives::inline(&exporter, &types, &key),
            named: primitives::inline(&exporter, &types, &named),
            inferred: primitives::inline(&Zod::default(), &types, &named),
        };
        ensure_that(observed, "checked output needs a concrete declaration", |observed| {
        [&observed.free, &observed.key].into_iter().all(|result| matches!(result, Err(RenderError::UnboundGeneric(parameter)) if parameter == &observed.parameter))
            && matches!(&observed.named, Err(RenderError::UnsupportedGeneric(declaration)) if declaration.name == "Envelope")
            && observed.inferred.is_ok()
    }).map(drop)
    }
}
