//! Building blocks for rendering Effect Schema expressions.

use std::{borrow::Cow, collections::HashSet, fmt::Write as _};

use specta::{
    Types,
    datatype::{
        DataType, Enum, Field, Fields, Generic, List, Map, NamedDataType, NamedReference,
        NamedReferenceType, OpaqueReference, Primitive, Reference, Refinement, Struct, Tuple,
    },
};

use specta_typescript::primitives::{
    escape_typescript_string_literal as escape_string_literal,
    validation::{self, Decimal, Position},
};

use crate::{Effect, Error, Layout, opaque, reserved_names::RESERVED_TYPE_NAMES};

mod factory;

use factory::{Argument, Parameter, RenderContext};

type Generics = [(Generic, DataType)];

/// Render named types as Effect Schema declarations.
pub fn export<'a>(
    exporter: &dyn AsRef<Effect>,
    types: &Types,
    ndts: impl Iterator<Item = &'a NamedDataType>,
    indent: &str,
) -> Result<String, Error> {
    let mut out = String::new();
    export_internal(&mut out, exporter.as_ref(), types, ndts, indent)?;
    Ok(out)
}

pub(crate) fn export_internal<'a>(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    ndts: impl Iterator<Item = &'a NamedDataType>,
    indent: &str,
) -> Result<(), Error> {
    for (index, ndt) in ndts.enumerate() {
        if index != 0 {
            out.push('\n');
        }
        export_single(out, exporter, types, ndt, indent)?;
    }
    Ok(())
}

/// Render a datatype as an Effect Schema expression.
///
/// Ordinary named references are preserved and suspended so forward and
/// recursive references are safe at runtime.
pub fn inline(exporter: &dyn AsRef<Effect>, types: &Types, dt: &DataType) -> Result<String, Error> {
    let mut out = String::new();
    datatype(
        &mut out,
        exporter.as_ref(),
        types,
        dt,
        Vec::new(),
        &[],
        false,
        &mut RenderContext::default(),
    )?;
    Ok(out)
}

/// Render a reference as an Effect Schema expression.
pub fn reference(
    exporter: &dyn AsRef<Effect>,
    types: &Types,
    reference: &Reference,
) -> Result<String, Error> {
    let mut out = String::new();
    reference_dt(
        &mut out,
        exporter.as_ref(),
        types,
        reference,
        Vec::new(),
        &[],
        &mut RenderContext::default(),
    )?;
    Ok(out)
}

fn export_single(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    ndt: &NamedDataType,
    indent: &str,
) -> Result<(), Error> {
    let Some(ty) = ndt.ty.as_ref() else {
        return Ok(());
    };
    validation::require_unbounded(types, ndt)?;
    let base = exported_type_name(exporter, ndt);
    validate_type_name(&base, rust_type_path(ndt))?;
    let name = format!("{base}Schema");
    let parameters = Parameter::for_declaration(types, ndt);
    let mut context = RenderContext::new(ndt, &name, &parameters);
    let mut body = String::new();
    datatype(
        &mut body,
        exporter,
        types,
        ty,
        vec![ndt.name.clone()],
        &[],
        false,
        &mut context,
    )?;
    let body_parameters = std::mem::take(&mut context.used);
    let mut defaults = Vec::with_capacity(parameters.len());
    for parameter in &parameters {
        let name = parameter.generic.name();
        validate_type_name(name, format!("{}<{name}>", rust_type_path(ndt)))?;
        let default = ndt
            .generics
            .iter()
            .find(|g| &g.name == name)
            .and_then(|g| g.default.as_ref());
        defaults.push(
            default
                .map(|ty| {
                    let location =
                        vec![ndt.name.clone(), format!("<generic {name} default>").into()];
                    typed_argument(
                        exporter,
                        types,
                        ty,
                        location,
                        parameter.position,
                        &mut context,
                    )
                })
                .transpose()?,
        );
    }
    let rendered = context.declaration(&body, &body_parameters, &defaults)?;
    writeln!(out, "{indent}{}", indent_continuations(&rendered, indent))?;
    Ok(())
}

fn indent_continuations<'a>(value: &'a str, indent: &str) -> Cow<'a, str> {
    if indent.is_empty() || !value.contains('\n') {
        Cow::Borrowed(value)
    } else {
        Cow::Owned(value.replace('\n', &format!("\n{indent}")))
    }
}

fn datatype(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    dt: &DataType,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    force_inline_reference: bool,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    match dt {
        DataType::Primitive(primitive) => primitive_dt(out, *primitive, location)?,
        DataType::Generic(generic) => {
            out.push_str(&context.parameter(generic, Position::Value).expression)
        }
        DataType::List(list) => list_dt(out, exporter, types, list, location, generics, context)?,
        DataType::Map(map) => map_dt(out, exporter, types, map, location, generics, context, None)?,
        DataType::Nullable(inner) => {
            let mut value = String::new();
            datatype(
                &mut value,
                exporter,
                types,
                inner,
                location,
                generics,
                force_inline_reference,
                context,
            )?;
            write!(out, "Schema.NullOr({value})")?;
        }
        DataType::Struct(strct) => {
            struct_dt(out, exporter, types, strct, location, generics, context)?
        }
        DataType::Enum(enm) => enum_dt(out, exporter, types, enm, location, generics, context)?,
        DataType::Tuple(tuple) => {
            tuple_dt(out, exporter, types, tuple, location, generics, context)?
        }
        DataType::Intersection(parts) => {
            intersection_dt(out, exporter, types, parts, location, generics, context)?
        }
        DataType::Reference(reference) if force_inline_reference => match reference {
            Reference::Named(named) => {
                let mut ty = named_reference_ty(types, named, &location)?.clone();
                ty.substitute_generics(&rendered_reference_generics(named, generics, types)?);
                datatype(out, exporter, types, &ty, location, &[], false, context)?;
            }
            Reference::Opaque(_) => {
                reference_dt(out, exporter, types, reference, location, generics, context)?
            }
        },
        DataType::Reference(reference) => {
            reference_dt(out, exporter, types, reference, location, generics, context)?
        }
    }
    Ok(())
}

fn primitive_dt(
    out: &mut String,
    primitive: Primitive,
    location: Vec<Cow<'static, str>>,
) -> Result<(), Error> {
    use Primitive::*;

    if let Some((negative, positive)) = primitive.integer_limits()
        && let Ok(positive) = u32::try_from(positive)
    {
        let minimum = negative.map_or_else(|| "0".to_string(), |n| format!("-{n}"));
        write!(
            out,
            "Schema.Int.check(Schema.isBetween({{ minimum: {minimum}, maximum: {positive} }}))"
        )?;
        return Ok(());
    }
    out.push_str(match primitive {
        f16 => "Schema.NullOr(Schema.Finite.check(Schema.isBetween({ minimum: -65504, maximum: 65504 })))",
        f32 => "Schema.NullOr(Schema.Finite.check(Schema.isBetween({ minimum: -3.4028235e38, maximum: 3.4028235e38 })))",
        f64 => "Schema.NullOr(Schema.Finite)",
        Primitive::bool => "Schema.Boolean",
        str => {
            r#"Schema.String.pipe(Schema.check(Schema.makeFilter((value: string) => !/[\uD800-\uDFFF]/u.test(value))))"#
        }
        char => {
            r#"Schema.String.pipe(Schema.check(Schema.makeFilter((value: string) => [...value].length === 1 && !/[\uD800-\uDFFF]/u.test(value))))"#
        }
        _ => return Err(Error::bigint_forbidden(location.join("."))),
    });
    Ok(())
}

fn list_dt(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    list: &List,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    list.validate_scalar_equality()
        .map_err(|source| validation::Error::refinement(&location, source))?;
    let mut element = String::new();
    datatype(
        &mut element,
        exporter,
        types,
        &list.ty,
        child_location(&location, "<item>"),
        generics,
        false,
        context,
    )?;

    if let Some(length) = list.length {
        let elements = std::iter::repeat_n(element, length).collect::<Vec<_>>();
        write!(out, "Schema.Tuple([{}])", elements.join(", "))?;
    } else {
        write!(out, "Schema.Array({element})")?;
    }
    if list.unique {
        out.push_str(".check(Schema.isUnique())");
    }
    Ok(())
}

fn map_dt(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    map: &Map,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
    excluded_keys: Option<&[String]>,
) -> Result<(), Error> {
    let mut resolved_key = map.key_ty().clone();
    resolved_key.substitute_generics(generics);
    validation::key(
        &resolved_key,
        types,
        child_location(&location, "<key>"),
        |r| r.downcast_ref::<opaque::Define>().is_some(),
    )?;

    let mut key = String::new();
    map_key_datatype(
        &mut key,
        types,
        map.key_ty(),
        child_location(&location, "<key>"),
        generics,
        context,
    )?;
    if let Some(excluded_keys) = excluded_keys {
        key = exclude_record_keys(&key, excluded_keys);
    }

    let mut value = String::new();
    datatype(
        &mut value,
        exporter,
        types,
        map.value_ty(),
        child_location(&location, "<value>"),
        generics,
        false,
        context,
    )?;
    // Effect uses an index signature to select matching keys. With its default parse options a nonmatching key disappears. Check every encoded key before selection, keeping the original issue and its property path. Use the encoded value type at this boundary so only the original record runs value transformations. A flattened record shares its object with sibling fields, so it cannot close the entire input here.
    if excluded_keys.is_none() && needs_key_check(&resolved_key) {
        write!(
            out,
            r#"(() => {{
	const $record = Schema.Record({key}, {value});
	const $keys = Schema.decodeUnknownResult(Schema.Record(Schema.toEncoded($record.key), Schema.Unknown), {{ onExcessProperty: "error" }});
	return Schema.Record(Schema.String, Schema.toEncoded($record.value)).check(Schema.makeFilter((record) => {{
		const result = $keys(record);
		return result._tag === "Failure" ? result.failure.issue : undefined;
	}})).pipe(Schema.decodeTo($record));
}})()"#
        )?;
    } else {
        write!(out, "Schema.Record({key}, {value})")?;
    }
    Ok(())
}

// A plain string accepts every property name. Other keys require a check before Effect selects the matching entries.
fn needs_key_check(key: &DataType) -> bool {
    !matches!(key, DataType::Primitive(Primitive::str))
}

fn exclude_record_keys(key_schema: &str, excluded_keys: &[String]) -> String {
    if excluded_keys.is_empty() || !key_schema.starts_with("Schema.String") {
        return key_schema.to_string();
    }

    let keys = excluded_keys
        .iter()
        .map(|key| format!("\"{}\"", escape_string_literal(key)))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{key_schema}.pipe(Schema.check(Schema.makeFilter((key: PropertyKey) => ![{keys}].includes(String(key)) ? undefined : \"key is reserved\")))"
    )
}

fn map_key_datatype(
    out: &mut String,
    types: &Types,
    dt: &DataType,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    match dt {
        DataType::Primitive(primitive) => match primitive {
            Primitive::str | Primitive::char => out.push_str("Schema.String"),
            Primitive::bool => {
                out.push_str(&filtered_string_literals(&[
                    "true".to_string(),
                    "false".to_string(),
                ]));
            }
            Primitive::i8
            | Primitive::i16
            | Primitive::i32
            | Primitive::u8
            | Primitive::u16
            | Primitive::u32 => primitive_dt(out, *primitive, location)?,
            Primitive::f16 | Primitive::f32 | Primitive::f64 => out.push_str("Schema.Finite"),
            Primitive::usize
            | Primitive::isize
            | Primitive::i64
            | Primitive::u64
            | Primitive::i128
            | Primitive::u128
            | Primitive::f128 => return Err(Error::bigint_forbidden(location.join("."))),
        },
        DataType::Struct(strct) => {
            if let Some((rule, payload)) = validation::refinement(strct, &location)? {
                return render_refinement(out, rule, payload, &location, Position::Key, |out| {
                    map_key_datatype(out, types, payload, location.clone(), generics, context)
                });
            }
            let Fields::Unnamed(fields) = &strct.fields else {
                return Err(Error::invalid_map_key(
                    location.join("."),
                    "struct keys must serialize as a newtype struct",
                ));
            };
            let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
            let Some(inner) = fields.next() else {
                return Err(Error::invalid_map_key(
                    location.join("."),
                    "newtype struct map keys must have exactly one field",
                ));
            };
            if fields.next().is_some() {
                return Err(Error::invalid_map_key(
                    location.join("."),
                    "newtype struct map keys must have exactly one field",
                ));
            }
            map_key_datatype(out, types, inner, location, generics, context)?;
        }
        DataType::Enum(enm) => {
            let untagged = enm.attributes.contains_key("serde:container:untagged");
            let mut literals = Vec::new();
            let mut all_unit = true;
            for (name, variant) in enm.variants.iter().filter(|(_, variant)| !variant.skip) {
                match &variant.fields {
                    Fields::Unit
                        if !untagged
                            && !variant.attributes.contains_key("serde:variant:untagged") =>
                    {
                        literals.push(name.to_string());
                    }
                    Fields::Unit => {
                        return Err(Error::invalid_map_key(
                            location.join("."),
                            format!(
                                "untagged enum key variant '{name}' does not serialize as a string"
                            ),
                        ));
                    }
                    Fields::Unnamed(fields) => {
                        all_unit = false;
                        let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
                        let Some(inner) = fields.next() else {
                            continue;
                        };
                        if fields.next().is_none()
                            && let Some(values) = string_literal_values(inner, types, generics)
                        {
                            literals.extend(values);
                        }
                    }
                    Fields::Named(_) => {
                        return Err(Error::invalid_map_key(
                            location.join("."),
                            "struct enum keys cannot be serialized as serde_json map keys",
                        ));
                    }
                }
            }
            if all_unit || !literals.is_empty() {
                out.push_str(&filtered_string_literals(&literals));
            } else {
                out.push_str("Schema.String");
            }
        }
        DataType::Reference(Reference::Named(reference)) => {
            let ty = named_reference_ty(types, reference, &location)?;
            let reference_generics = rendered_reference_generics(reference, generics, types)?;
            map_key_datatype(out, types, ty, location, &reference_generics, context)?;
        }
        DataType::Generic(generic) => {
            if let Some((_, replacement)) = generics
                .iter()
                .find(|(candidate, _)| candidate == generic)
                .filter(
                    |(_, ty)| !matches!(ty, DataType::Generic(candidate) if candidate == generic),
                )
            {
                map_key_datatype(out, types, replacement, location, &[], context)?;
            } else {
                out.push_str(&context.parameter(generic, Position::Key).expression);
            }
        }
        DataType::Reference(Reference::Opaque(reference))
            if reference.downcast_ref::<opaque::Define>().is_some() =>
        {
            let raw = reference
                .downcast_ref::<opaque::Define>()
                .map(|define| define.0.as_ref())
                .unwrap_or_default();
            write!(out, "(({raw}) satisfies Schema.Record.Key)")?;
        }
        DataType::Tuple(_)
        | DataType::List(_)
        | DataType::Map(_)
        | DataType::Nullable(_)
        | DataType::Intersection(_)
        | DataType::Reference(Reference::Opaque(_)) => {
            return Err(Error::invalid_map_key(
                location.join("."),
                "collection, map, nullable, intersection, and opaque keys are not supported",
            ));
        }
    }
    Ok(())
}

fn filtered_string_literals(literals: &[String]) -> String {
    let values = literals
        .iter()
        .map(|value| format!("\"{}\"", escape_string_literal(value)))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "Schema.String.pipe(Schema.check(Schema.makeFilter((key: string) => [{values}].includes(key) ? undefined : \"invalid map key\")))"
    )
}

fn string_literal_values(dt: &DataType, types: &Types, generics: &Generics) -> Option<Vec<String>> {
    match dt {
        DataType::Enum(enm) => {
            let untagged = enm.attributes.contains_key("serde:container:untagged");
            enm.variants
                .iter()
                .filter(|(_, variant)| !variant.skip)
                .map(|(name, variant)| {
                    if matches!(variant.fields, Fields::Unit)
                        && !untagged
                        && !variant.attributes.contains_key("serde:variant:untagged")
                    {
                        Some(name.to_string())
                    } else {
                        None
                    }
                })
                .collect()
        }
        DataType::Struct(strct) => {
            if let Some((Refinement::Literal(value), _)) = strct.refinement().ok()? {
                return Some(vec![value.property_name().into_owned()]);
            }
            let Fields::Unnamed(fields) = &strct.fields else {
                return None;
            };
            let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
            let inner = fields.next()?;
            fields
                .next()
                .is_none()
                .then(|| string_literal_values(inner, types, generics))
                .flatten()
        }
        DataType::Reference(Reference::Named(reference)) => {
            let ty = named_reference_ty(types, reference, &[]).ok()?;
            let reference_generics =
                rendered_reference_generics(reference, generics, types).ok()?;
            string_literal_values(ty, types, &reference_generics)
        }
        DataType::Generic(generic) => generics
            .iter()
            .find(|(candidate, _)| candidate == generic)
            .filter(|(_, ty)| !matches!(ty, DataType::Generic(candidate) if candidate == generic))
            .and_then(|(_, ty)| string_literal_values(ty, types, &[])),
        _ => None,
    }
}

fn tuple_dt(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    tuple: &Tuple,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    if tuple.elements.is_empty() {
        out.push_str("Schema.Null");
        return Ok(());
    }

    let mut elements = Vec::with_capacity(tuple.elements.len());
    for (index, element) in tuple.elements.iter().enumerate() {
        let mut rendered = String::new();
        datatype(
            &mut rendered,
            exporter,
            types,
            element,
            child_location(&location, index.to_string()),
            generics,
            false,
            context,
        )?;
        elements.push(rendered);
    }
    write!(out, "Schema.Tuple([{}])", elements.join(", "))?;
    Ok(())
}

fn render_refinement(
    out: &mut String,
    rule: &Refinement,
    payload: &DataType,
    location: &[Cow<'static, str>],
    position: Position,
    render_payload: impl FnOnce(&mut String) -> Result<(), Error>,
) -> Result<(), Error> {
    match rule {
        Refinement::Literal(value) => match position {
            Position::Value => write!(out, "Schema.Literal({})", position.literal(value))?,
            // A record may omit a key. A literal key schema would make that property mandatory.
            Position::Key => out.push_str(&filtered_string_literals(&[value
                .property_name()
                .into_owned()])),
        },
        Refinement::Decimal(width) => {
            render_payload(out)?;
            let Decimal {
                syntax,
                within_limits,
            } = Decimal::try_from(*width)
                .map_err(|source| validation::Error::refinement(location, source))?;
            write!(
                out,
                ".check(Schema.isPattern({syntax}), Schema.makeFilter((value: string) => {within_limits}))"
            )?;
        }
        Refinement::NonZero => {
            render_payload(out)?;
            out.push_str(".check(Schema.makeFilter((value: number) => value !== 0))");
        }
        Refinement::Number { min, max } => {
            render_payload(out)?;
            if position == Position::Value {
                // JSON floats also permit a null sentinel. Narrow both the value and the inferred type before comparing the bounds.
                out.push_str(".pipe(Schema.refine((value) => typeof value === \"number\"))");
            }
            for condition in Position::Value.bounds(*min, *max) {
                write!(
                    out,
                    ".check(Schema.makeFilter((value: number) => {condition}))"
                )?;
            }
        }
        Refinement::Text { unit, min, max } => {
            render_payload(out)?;
            write!(
                out,
                ".check(Schema.makeFilter((value: string) => {}))",
                validation::length(Some(*unit), *min, *max)
            )?;
        }
        Refinement::Cardinality { min, max } => {
            render_payload(out)?;
            write!(out, ".check(Schema.isMinLength({min})")?;
            if let Some(max) = max {
                write!(out, ", Schema.isMaxLength({max})")?;
            }
            out.push(')');
        }
        Refinement::Unique => {
            render_payload(out)?;
            out.push_str(".check(Schema.isUnique())");
        }
        Refinement::Brand(label) if position == Position::Value => {
            render_payload(out)?;
            write!(
                out,
                ".pipe(Schema.brand(\"{}\"))",
                escape_string_literal(label)
            )?;
        }
        Refinement::Brand(_) => {
            return Err(validation::Error::refinement(location, rule.unsupported(payload)).into());
        }
    }
    Ok(())
}

fn struct_dt(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    strct: &Struct,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    if let Some((rule, payload)) = validation::refinement(strct, &location)? {
        return render_refinement(out, rule, payload, &location, Position::Value, |out| {
            datatype(
                out,
                exporter,
                types,
                payload,
                location.clone(),
                generics,
                false,
                context,
            )
        });
    }
    match &strct.fields {
        Fields::Unit => out.push_str("Schema.Null"),
        Fields::Unnamed(unnamed) => {
            let declared_len = unnamed.fields.len();
            let fields = unnamed
                .fields
                .iter()
                .filter_map(|field| field.ty.as_ref().map(|ty| (field, ty)))
                .collect::<Vec<_>>();
            if declared_len == 1 && fields.len() == 1 {
                return datatype(
                    out,
                    exporter,
                    types,
                    fields[0].1,
                    location,
                    generics,
                    false,
                    context,
                );
            }

            let required_len = fields
                .iter()
                .rposition(|(field, _)| !field.optional)
                .map_or(0, |index| index + 1);
            let mut items = Vec::with_capacity(fields.len());
            for (index, (_, ty)) in fields.iter().enumerate() {
                let mut rendered = String::new();
                datatype(
                    &mut rendered,
                    exporter,
                    types,
                    ty,
                    child_location(&location, index.to_string()),
                    generics,
                    false,
                    context,
                )?;
                items.push(rendered);
            }
            out.push_str(&tuple_with_optional_suffix(&items, required_len));
        }
        Fields::Named(named) => {
            render_named_fields(
                out,
                exporter,
                types,
                &named.fields,
                location,
                generics,
                context,
            )?;
        }
    }
    Ok(())
}

fn tuple_with_optional_suffix(items: &[String], required_len: usize) -> String {
    let variants = (required_len..=items.len())
        .map(|length| format!("Schema.Tuple([{}])", items[..length].join(", ")))
        .collect::<Vec<_>>();
    match variants.as_slice() {
        [variant] => variant.clone(),
        [] => "Schema.Null".to_string(),
        variants => format!("Schema.Union([{}])", variants.join(", ")),
    }
}

fn render_named_fields(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    fields: &[(Cow<'static, str>, Field)],
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    let mut rendered = Vec::new();
    for (name, field) in fields {
        let Some(ty) = field.ty.as_ref() else {
            continue;
        };
        let mut value = String::new();
        datatype(
            &mut value,
            exporter,
            types,
            ty,
            child_location(&location, name.to_string()),
            generics,
            false,
            context,
        )?;
        if field.optional {
            value = format!("Schema.optionalKey({value})");
        }
        rendered.push(format!(
            "{}: {}",
            sanitise_key(name),
            indent_continuations(&value, "\t")
        ));
    }

    if rendered.is_empty() {
        out.push_str("Schema.Struct({})");
    } else {
        write!(out, "Schema.Struct({{\n\t{}\n}})", rendered.join(",\n\t"))?;
    }
    Ok(())
}

fn enum_dt(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    enm: &Enum,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    if enm.attributes.get_as("specta:finite_number") == Some(&true) {
        for (name, variant) in enm.variants.iter().filter(|(_, variant)| !variant.skip) {
            enum_variant_dt(
                exporter,
                types,
                name,
                variant,
                child_location(&location, name.to_string()),
                generics,
                context,
            )?;
        }
        out.push_str("Schema.Finite");
        return Ok(());
    }

    let entries = enm
        .variants
        .iter()
        .filter(|(_, variant)| !variant.skip)
        .collect::<Vec<_>>();
    if entries.is_empty() {
        out.push_str("Schema.Never");
        return Ok(());
    }

    let optional_flatten = enm
        .attributes
        .contains_key("specta_serde:optional_flatten_union");
    let entries = entries
        .into_iter()
        .map(|entry| {
            let fields = optional_flatten.then(|| {
                object_fields_for_fields(&entry.1.fields, types, generics, &mut HashSet::new())
            });
            let open = optional_flatten
                .then(|| fields_contain_map(&entry.1.fields, types, generics, &mut HashSet::new()));
            (entry, fields.flatten(), open.unwrap_or(false))
        })
        .collect::<Vec<_>>();
    let all_keys = entries
        .iter()
        .filter_map(|(_, fields, _)| fields.as_ref())
        .flatten()
        .map(|(name, _)| name.to_string())
        .collect::<HashSet<_>>();
    let has_open_branch = entries.iter().any(|(_, _, open)| *open);

    let mut variants = Vec::with_capacity(entries.len());
    for ((name, variant), fields, open) in entries {
        let variant_location = child_location(&location, name.to_string());
        let rendered = if let Some(mut fields) = fields {
            let present = fields
                .iter()
                .map(|(name, _)| name.to_string())
                .collect::<HashSet<_>>();
            let mut missing = all_keys.difference(&present).cloned().collect::<Vec<_>>();
            missing.sort();
            for key in missing {
                let mut field = Field::new(DataType::Reference(Reference::opaque(opaque::Never)));
                field.optional = true;
                fields.push((key.into(), field));
            }
            let mut rendered = String::new();
            if has_open_branch && !open {
                render_closed_object(
                    &mut rendered,
                    exporter,
                    types,
                    &fields,
                    variant_location,
                    generics,
                    context,
                )?;
            } else {
                render_named_fields(
                    &mut rendered,
                    exporter,
                    types,
                    &fields,
                    variant_location,
                    generics,
                    context,
                )?;
            }
            rendered
        } else {
            enum_variant_dt(
                exporter,
                types,
                name,
                variant,
                variant_location,
                generics,
                context,
            )?
        };
        variants.push(rendered);
    }

    variants.dedup();
    match variants.as_slice() {
        [] => out.push_str("Schema.Never"),
        [variant] => out.push_str(variant),
        variants => write!(out, "Schema.Union([{}])", variants.join(", "))?,
    }
    Ok(())
}

fn enum_variant_dt(
    exporter: &Effect,
    types: &Types,
    name: &str,
    variant: &specta::datatype::Variant,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<String, Error> {
    match &variant.fields {
        Fields::Unit => Ok(format!(
            "Schema.Literal(\"{}\")",
            escape_string_literal(name)
        )),
        Fields::Named(named) => {
            let mut out = String::new();
            render_named_fields(
                &mut out,
                exporter,
                types,
                &named.fields,
                location,
                generics,
                context,
            )?;
            Ok(out)
        }
        Fields::Unnamed(unnamed) => {
            let declared_len = unnamed.fields.len();
            let fields = unnamed
                .fields
                .iter()
                .filter_map(|field| field.ty.as_ref().map(|ty| (field, ty)))
                .collect::<Vec<_>>();
            if declared_len == 1 && fields.len() == 1 {
                let mut out = String::new();
                datatype(
                    &mut out,
                    exporter,
                    types,
                    fields[0].1,
                    location,
                    generics,
                    false,
                    context,
                )?;
                return Ok(out);
            }

            let required_len = fields
                .iter()
                .rposition(|(field, _)| !field.optional)
                .map_or(0, |index| index + 1);
            let mut items = Vec::with_capacity(fields.len());
            for (index, (_, ty)) in fields.iter().enumerate() {
                let mut rendered = String::new();
                datatype(
                    &mut rendered,
                    exporter,
                    types,
                    ty,
                    child_location(&location, index.to_string()),
                    generics,
                    false,
                    context,
                )?;
                items.push(rendered);
            }
            Ok(tuple_with_optional_suffix(&items, required_len))
        }
    }
}

fn object_fields_for_fields(
    fields: &Fields,
    types: &Types,
    generics: &Generics,
    visiting: &mut HashSet<Reference>,
) -> Option<Vec<(Cow<'static, str>, Field)>> {
    match fields {
        Fields::Unit => Some(Vec::new()),
        Fields::Named(named) => Some(
            named
                .fields
                .iter()
                .filter(|(_, field)| field.ty.is_some())
                .cloned()
                .collect(),
        ),
        Fields::Unnamed(unnamed) => {
            let mut fields = unnamed.fields.iter().filter_map(|field| field.ty.as_ref());
            let inner = fields.next()?;
            fields
                .next()
                .is_none()
                .then(|| object_fields(inner, types, generics, visiting))
                .flatten()
        }
    }
}

fn object_fields(
    dt: &DataType,
    types: &Types,
    generics: &Generics,
    visiting: &mut HashSet<Reference>,
) -> Option<Vec<(Cow<'static, str>, Field)>> {
    match dt {
        DataType::Struct(strct) => {
            object_fields_for_fields(&strct.fields, types, generics, visiting)
        }
        DataType::Intersection(parts) => {
            let mut fields = Vec::new();
            for part in parts {
                fields.extend(object_fields(part, types, generics, visiting)?);
            }
            Some(fields)
        }
        DataType::Reference(Reference::Named(reference)) => {
            let key = Reference::Named(reference.clone());
            if !visiting.insert(key.clone()) {
                return None;
            }
            let result = (|| {
                let ty = named_reference_ty(types, reference, &[]).ok()?;
                let reference_generics =
                    rendered_reference_generics(reference, generics, types).ok()?;
                object_fields(ty, types, &reference_generics, visiting)
            })();
            visiting.remove(&key);
            result
        }
        DataType::Generic(generic) => generics
            .iter()
            .find(|(candidate, _)| candidate == generic)
            .filter(|(_, ty)| !matches!(ty, DataType::Generic(candidate) if candidate == generic))
            .and_then(|(_, ty)| object_fields(ty, types, generics, visiting)),
        _ => None,
    }
}

fn fields_contain_map(
    fields: &Fields,
    types: &Types,
    generics: &Generics,
    visiting: &mut HashSet<Reference>,
) -> bool {
    match fields {
        Fields::Unit => false,
        Fields::Unnamed(fields) => fields
            .fields
            .iter()
            .filter_map(|field| field.ty.as_ref())
            .any(|ty| datatype_contains_map(ty, types, generics, visiting)),
        Fields::Named(fields) => fields
            .fields
            .iter()
            .filter_map(|(_, field)| field.ty.as_ref())
            .any(|ty| datatype_contains_map(ty, types, generics, visiting)),
    }
}

fn datatype_contains_map(
    dt: &DataType,
    types: &Types,
    generics: &Generics,
    visiting: &mut HashSet<Reference>,
) -> bool {
    match dt {
        DataType::Map(_) => true,
        DataType::List(list) => datatype_contains_map(&list.ty, types, generics, visiting),
        DataType::Nullable(inner) => datatype_contains_map(inner, types, generics, visiting),
        DataType::Struct(strct) => fields_contain_map(&strct.fields, types, generics, visiting),
        DataType::Enum(enm) => enm
            .variants
            .iter()
            .any(|(_, variant)| fields_contain_map(&variant.fields, types, generics, visiting)),
        DataType::Tuple(tuple) => tuple
            .elements
            .iter()
            .any(|element| datatype_contains_map(element, types, generics, visiting)),
        DataType::Intersection(parts) => parts
            .iter()
            .any(|part| datatype_contains_map(part, types, generics, visiting)),
        DataType::Reference(Reference::Named(reference)) => {
            let generics_at_use = match &reference.inner {
                NamedReferenceType::Reference { generics, .. } => generics.as_slice(),
                NamedReferenceType::Recursive(recursive) => recursive.generics(),
                NamedReferenceType::Inline { dt, .. } => {
                    return datatype_contains_map(dt, types, generics, visiting);
                }
            };
            if generics_at_use
                .iter()
                .any(|(_, ty)| datatype_contains_map(ty, types, generics, visiting))
            {
                return true;
            }
            let key = Reference::Named(reference.clone());
            if !visiting.insert(key.clone()) {
                return false;
            }
            let result = (|| {
                let ty = named_reference_ty(types, reference, &[]).ok()?;
                let reference_generics =
                    rendered_reference_generics(reference, generics, types).ok()?;
                Some(datatype_contains_map(
                    ty,
                    types,
                    &reference_generics,
                    visiting,
                ))
            })();
            visiting.remove(&key);
            result.unwrap_or(false)
        }
        DataType::Generic(generic) => generics
            .iter()
            .find(|(candidate, _)| candidate == generic)
            .filter(|(_, ty)| !matches!(ty, DataType::Generic(candidate) if candidate == generic))
            .is_some_and(|(_, ty)| datatype_contains_map(ty, types, generics, visiting)),
        DataType::Primitive(_) | DataType::Reference(Reference::Opaque(_)) => false,
    }
}

fn render_closed_object(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    fields: &[(Cow<'static, str>, Field)],
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    let mut base = String::new();
    render_named_fields(
        &mut base,
        exporter,
        types,
        fields,
        location.clone(),
        generics,
        context,
    )?;
    let fixed_keys = fields
        .iter()
        .filter(|(_, field)| field.ty.is_some())
        .map(|(name, _)| name.to_string())
        .collect::<Vec<_>>();
    let key = exclude_record_keys("Schema.String", &fixed_keys);
    write!(
        out,
        "Schema.StructWithRest({base}, [Schema.Record({key}, Schema.Never)])"
    )?;
    Ok(())
}

fn intersection_dt(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    parts: &[DataType],
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    if parts.is_empty() {
        out.push_str("Schema.Unknown");
        return Ok(());
    }

    if parts.len() == 1 {
        return datatype(
            out, exporter, types, &parts[0], location, generics, false, context,
        );
    }

    let mut fields = Vec::new();
    let mut records = Vec::new();
    let mut aliases = Vec::new();
    for part in parts {
        collect_object_part(
            part,
            types,
            generics,
            &mut HashSet::new(),
            &mut fields,
            &mut records,
            &mut aliases,
            &location,
        )?;
    }

    if aliases.is_empty() {
        return render_intersection_object(
            out, exporter, types, &fields, &records, location, generics, context,
        );
    }

    let mut combinations = vec![fields];
    for branches in aliases {
        let mut next = Vec::new();
        for combination in &combinations {
            for branch in &branches {
                let mut merged = combination.clone();
                merged.extend(branch.iter().cloned());
                next.push(merged);
                if next.len() > 256 {
                    return Err(Error::alias_combination_limit(location.join("."), 256));
                }
            }
        }
        combinations = next;
    }

    let mut rendered = Vec::with_capacity(combinations.len());
    for fields in combinations {
        let mut schema = String::new();
        render_intersection_object(
            &mut schema,
            exporter,
            types,
            &fields,
            &records,
            location.clone(),
            generics,
            context,
        )?;
        if !rendered.contains(&schema) {
            rendered.push(schema);
        }
    }
    match rendered.as_slice() {
        [] => out.push_str("Schema.Never"),
        [schema] => out.push_str(schema),
        schemas => write!(out, "Schema.Union([{}])", schemas.join(", "))?,
    }
    Ok(())
}

fn render_intersection_object(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    fields: &[(Cow<'static, str>, Field)],
    records: &[DataType],
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    if records.is_empty() {
        return render_named_fields(out, exporter, types, fields, location, generics, context);
    }

    let mut base = String::new();
    render_named_fields(
        &mut base,
        exporter,
        types,
        fields,
        location.clone(),
        generics,
        context,
    )?;
    let fixed_keys = fields
        .iter()
        .filter(|(_, field)| field.ty.is_some())
        .map(|(name, _)| name.to_string())
        .collect::<Vec<_>>();

    let mut rendered_records = Vec::with_capacity(records.len());
    for record in records {
        let DataType::Map(map) = record else {
            unreachable!("object collector only accepts maps as records");
        };
        let mut rendered = String::new();
        map_dt(
            &mut rendered,
            exporter,
            types,
            map,
            location.clone(),
            generics,
            context,
            Some(&fixed_keys),
        )?;
        rendered_records.push(rendered);
    }

    write!(
        out,
        "Schema.StructWithRest({base}, [{}])",
        rendered_records.join(", ")
    )?;
    Ok(())
}

fn collect_object_part(
    dt: &DataType,
    types: &Types,
    generics: &Generics,
    visiting: &mut HashSet<Reference>,
    fields: &mut Vec<(Cow<'static, str>, Field)>,
    records: &mut Vec<DataType>,
    aliases: &mut Vec<Vec<Vec<(Cow<'static, str>, Field)>>>,
    location: &[Cow<'static, str>],
) -> Result<(), Error> {
    match dt {
        DataType::Struct(strct) => match &strct.fields {
            Fields::Named(named) => {
                fields.extend(named.fields.iter().cloned());
                Ok(())
            }
            Fields::Unit => Ok(()),
            Fields::Unnamed(unnamed) => {
                let mut field_types = unnamed.fields.iter().filter_map(|field| field.ty.as_ref());
                let Some(inner) = field_types.next() else {
                    return Ok(());
                };
                if field_types.next().is_some() {
                    return Err(Error::unrepresentable_flattened_generic(location.join(".")));
                }
                collect_object_part(
                    inner, types, generics, visiting, fields, records, aliases, location,
                )
            }
        },
        DataType::Map(map) => {
            records.push(DataType::Map(map.clone()));
            Ok(())
        }
        DataType::Intersection(parts) => {
            for part in parts {
                collect_object_part(
                    part, types, generics, visiting, fields, records, aliases, location,
                )?;
            }
            Ok(())
        }
        DataType::Enum(enm) if enm.attributes.contains_key("specta_serde:alias_union") => {
            let mut branches = Vec::with_capacity(enm.variants.len());
            for (_, variant) in enm.variants.iter().filter(|(_, variant)| !variant.skip) {
                let Fields::Unnamed(fields) = &variant.fields else {
                    return Err(Error::unrepresentable_flattened_generic(location.join(".")));
                };
                let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
                let Some(payload) = fields.next() else {
                    return Err(Error::unrepresentable_flattened_generic(location.join(".")));
                };
                if fields.next().is_some() {
                    return Err(Error::unrepresentable_flattened_generic(location.join(".")));
                }
                branches.push(
                    object_fields(payload, types, generics, &mut HashSet::new()).ok_or_else(
                        || Error::unrepresentable_flattened_generic(location.join(".")),
                    )?,
                );
            }
            aliases.push(branches);
            Ok(())
        }
        DataType::Reference(Reference::Named(reference)) => {
            let key = Reference::Named(reference.clone());
            if !visiting.insert(key.clone()) {
                return Err(Error::unrepresentable_flattened_generic(location.join(".")));
            }
            let result = (|| {
                let ty = named_reference_ty(types, reference, location)?;
                let reference_generics = rendered_reference_generics(reference, generics, types)?;
                collect_object_part(
                    ty,
                    types,
                    &reference_generics,
                    visiting,
                    fields,
                    records,
                    aliases,
                    location,
                )
            })();
            visiting.remove(&key);
            result
        }
        DataType::Generic(generic) => generics
            .iter()
            .find(|(candidate, _)| candidate == generic)
            .filter(|(_, ty)| !matches!(ty, DataType::Generic(candidate) if candidate == generic))
            .map_or_else(
                || Err(Error::unrepresentable_flattened_generic(location.join("."))),
                |(_, ty)| {
                    collect_object_part(
                        ty, types, generics, visiting, fields, records, aliases, location,
                    )
                },
            ),
        _ => Err(Error::unrepresentable_flattened_generic(location.join("."))),
    }
}

fn reference_dt(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    reference: &Reference,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    match reference {
        Reference::Named(reference) => {
            reference_named_dt(out, exporter, types, reference, location, generics, context)
        }
        Reference::Opaque(reference) => reference_opaque_dt(out, reference, location),
    }
}

fn reference_opaque_dt(
    out: &mut String,
    reference: &OpaqueReference,
    location: Vec<Cow<'static, str>>,
) -> Result<(), Error> {
    if let Some(define) = reference.downcast_ref::<opaque::Define>() {
        out.push_str(&define.0);
    } else if reference.downcast_ref::<opaque::Any>().is_some() {
        out.push_str("Schema.Any");
    } else if reference.downcast_ref::<opaque::Unknown>().is_some() {
        out.push_str("Schema.Unknown");
    } else if reference.downcast_ref::<opaque::Never>().is_some() {
        out.push_str("Schema.Never");
    } else if reference.downcast_ref::<opaque::Number>().is_some() {
        out.push_str("Schema.Number");
    } else if reference.downcast_ref::<opaque::BigInt>().is_some() {
        out.push_str("Schema.BigInt");
    } else {
        return Err(Error::unsupported_opaque_reference(reference.clone()));
    }
    let _ = location;
    Ok(())
}

/// A default or recursive call must be able to name the exact schema in a type position.
fn typed_argument(
    exporter: &Effect,
    types: &Types,
    ty: &DataType,
    location: Vec<Cow<'static, str>>,
    position: Position,
    context: &mut RenderContext<'_>,
) -> Result<Argument, Error> {
    if let DataType::Generic(generic) = ty {
        return Ok(context.parameter(generic, position));
    }
    // A helper can capture only the slots its own expression reads. An unrelated sibling may have used slots that are out of scope in this default.
    let outer = std::mem::take(&mut context.used);
    let expression = argument_expression(exporter, types, ty, location, position, context)?;
    let result = context.argument(expression)?;
    context.used.extend(outer);
    Ok(result)
}

fn argument_expression(
    exporter: &Effect,
    types: &Types,
    ty: &DataType,
    location: Vec<Cow<'static, str>>,
    position: Position,
    context: &mut RenderContext<'_>,
) -> Result<String, Error> {
    let mut expression = String::new();
    match position {
        Position::Value => datatype(
            &mut expression,
            exporter,
            types,
            ty,
            location,
            &[],
            false,
            context,
        )?,
        Position::Key => map_key_datatype(&mut expression, types, ty, location, &[], context)?,
    }
    Ok(expression)
}

fn reference_named_dt(
    out: &mut String,
    exporter: &Effect,
    types: &Types,
    reference: &NamedReference,
    location: Vec<Cow<'static, str>>,
    generics: &Generics,
    context: &mut RenderContext<'_>,
) -> Result<(), Error> {
    if let NamedReferenceType::Inline { dt, .. } = &reference.inner {
        return datatype(out, exporter, types, dt, location, generics, false, context);
    }
    let ndt = types.get(reference).ok_or_else(|| {
        Error::dangling_named_reference(format!("{reference:?} at {}", location.join(".")))
    })?;
    crate::references::track_nr(reference);

    let name = referenced_schema_name(exporter, ndt);
    let parameters = Parameter::for_declaration(types, ndt);
    let recursive = if context
        .owner
        .is_some_and(|owner| named_type_reaches(types, ndt, owner, &mut HashSet::new()))
    {
        Some(context.recursive_type(types, ndt, &name, &parameters)?)
    } else {
        None
    };
    let mut arguments = Vec::with_capacity(parameters.len());
    let mut type_arguments = Vec::new();
    // An explicit argument belongs to the caller. Applying the target's bindings again here could turn Pair<U, T> into Pair<U, U>.
    let bindings = instantiated_reference_generics(ndt, reference, generics);
    for parameter in &parameters {
        let Some((generic, ty)) = bindings
            .iter()
            .find(|(generic, _)| *generic == parameter.generic)
        else {
            return Err(Error::dangling_named_reference(format!("{reference:?}")));
        };
        let suffix = if parameter.position == Position::Key {
            " key"
        } else {
            ""
        };
        let path = child_location(&location, format!("<generic {}{suffix}>", generic.name()));
        if recursive.is_some() {
            let argument = typed_argument(exporter, types, ty, path, parameter.position, context)?;
            type_arguments.push(argument.ty);
            arguments.push(argument.expression);
        } else {
            arguments.push(argument_expression(
                exporter,
                types,
                ty,
                path,
                parameter.position,
                context,
            )?);
        }
    }
    out.push_str("Schema.suspend(()");
    if let Some(alias) = recursive {
        write!(
            out,
            ": {alias}{}",
            factory::type_arguments(type_arguments.into_iter())
        )?;
    }
    write!(out, " => {name}")?;
    if !arguments.is_empty() {
        write!(out, "({})", arguments.join(", "))?;
    }
    out.push(')');
    Ok(())
}

/// A suspended reference needs an annotation only if inference can follow it back to this declaration. Inspect use-site arguments before the shared body. Two calls to the same wrapper can close different cycles.
fn named_type_reaches(
    types: &Types,
    from: &NamedDataType,
    target: &NamedDataType,
    visited: &mut HashSet<*const NamedDataType>,
) -> bool {
    if std::ptr::eq(from, target) {
        return true;
    }
    // A framework can hand us an edited copy. Match it only if its exported path has a single owner in this graph.
    if from.name == target.name
        && from.module_path == target.module_path
        && types
            .iter_unsorted()
            .filter(|ndt| ndt.module_path == target.module_path && ndt.name == target.name)
            .nth(1)
            .is_none()
    {
        return true;
    }
    if !visited.insert(std::ptr::from_ref(from)) {
        return false;
    }
    from.ty
        .iter()
        .chain(
            from.generics
                .iter()
                .filter_map(|generic| generic.default.as_ref()),
        )
        .any(|ty| datatype_reaches(types, ty, target, visited))
}

fn datatype_reaches(
    types: &Types,
    dt: &DataType,
    target: &NamedDataType,
    visited: &mut HashSet<*const NamedDataType>,
) -> bool {
    let mut reaches = |child: &DataType| datatype_reaches(types, child, target, visited);
    match dt {
        DataType::Reference(Reference::Named(reference)) => {
            if let NamedReferenceType::Inline { dt, .. } = &reference.inner {
                return reaches(dt);
            }
            reference.generics().iter().any(|(_, ty)| reaches(ty))
                || types.get(reference).is_some_and(|declaration| {
                    named_type_reaches(types, declaration, target, visited)
                })
        }
        DataType::List(list) => reaches(&list.ty),
        DataType::Map(map) => reaches(map.key_ty()) || reaches(map.value_ty()),
        DataType::Nullable(inner) => reaches(inner),
        DataType::Struct(strct) => fields_reach(&strct.fields, reaches),
        DataType::Enum(enm) => enm
            .variants
            .iter()
            .any(|(_, variant)| !variant.skip && fields_reach(&variant.fields, &mut reaches)),
        DataType::Tuple(tuple) => tuple.elements.iter().any(reaches),
        DataType::Intersection(parts) => parts.iter().any(reaches),
        DataType::Primitive(_)
        | DataType::Generic(_)
        | DataType::Reference(Reference::Opaque(_)) => false,
    }
}

fn fields_reach(fields: &Fields, reaches: impl FnMut(&DataType) -> bool) -> bool {
    match fields {
        Fields::Unit => false,
        Fields::Unnamed(fields) => fields
            .fields
            .iter()
            .filter_map(|field| field.ty.as_ref())
            .any(reaches),
        Fields::Named(fields) => fields
            .fields
            .iter()
            .filter_map(|(_, field)| field.ty.as_ref())
            .any(reaches),
    }
}

fn named_reference_ty<'a>(
    types: &'a Types,
    reference: &'a NamedReference,
    location: &[Cow<'static, str>],
) -> Result<&'a DataType, Error> {
    match &reference.inner {
        NamedReferenceType::Reference { .. } => types
            .get(reference)
            .and_then(|ndt| ndt.ty.as_ref())
            .ok_or_else(|| Error::dangling_named_reference(format!("{reference:?}"))),
        NamedReferenceType::Inline { dt, .. } => Ok(dt),
        NamedReferenceType::Recursive(_) => Err(Error::dangling_named_reference(format!(
            "recursive inline named reference {reference:?} at {}",
            location.join(".")
        ))),
    }
}

fn rendered_reference_generics(
    reference: &NamedReference,
    outer_generics: &Generics,
    types: &Types,
) -> Result<Vec<(Generic, DataType)>, Error> {
    if matches!(reference.inner, NamedReferenceType::Inline { .. }) {
        Ok(outer_generics.to_vec())
    } else {
        let ndt = types
            .get(reference)
            .ok_or_else(|| Error::dangling_named_reference(format!("{reference:?}")))?;
        Ok(instantiated_reference_generics(
            ndt,
            reference,
            outer_generics,
        ))
    }
}

fn instantiated_reference_generics(
    ndt: &NamedDataType,
    reference: &NamedReference,
    outer_generics: &Generics,
) -> Vec<(Generic, DataType)> {
    // Effect's inferred factories use Schema.Unknown for an omitted required argument. Supply that fallback before resolving any defaults that refer to it.
    ndt.bind_generics_with(reference.generics(), outer_generics, |_| {
        Some(Reference::opaque(opaque::Unknown).into())
    })
}

pub(crate) fn exported_type_name<'a>(exporter: &Effect, ndt: &'a NamedDataType) -> Cow<'a, str> {
    match exporter.layout {
        Layout::ModulePrefixedName => {
            let mut name = ndt.module_path.split("::").collect::<Vec<_>>().join("_");
            if !name.is_empty() {
                name.push('_');
            }
            name.push_str(&ndt.name);
            Cow::Owned(name)
        }
        _ => ndt.name.clone(),
    }
}

fn referenced_schema_name(exporter: &Effect, ndt: &NamedDataType) -> String {
    let base = exported_type_name(exporter, ndt);
    match exporter.layout {
        Layout::Namespaces => {
            let module_path = crate::effect::namespace_module_path(&ndt.module_path);
            if module_path.is_empty() {
                format!("$s$.{base}Schema")
            } else {
                format!("$s$.{module_path}.{base}Schema")
            }
        }
        Layout::Files => {
            let current = crate::references::current_module_path().unwrap_or_default();
            if ndt.module_path == current {
                format!("{base}Schema")
            } else {
                format!(
                    "{}.{}Schema",
                    crate::effect::module_alias(&ndt.module_path),
                    ndt.name
                )
            }
        }
        Layout::FlatFile | Layout::ModulePrefixedName => format!("{base}Schema"),
    }
}

fn validate_type_name(name: &str, path: String) -> Result<(), Error> {
    if RESERVED_TYPE_NAMES.contains(&name) {
        return Err(Error::forbidden_name(path, name.to_string()));
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(Error::invalid_name(path, String::new()));
    };
    if !(first.is_alphabetic() || first == '_') {
        return Err(Error::invalid_name(path, name.to_string()));
    }
    if chars.any(|ch| !(ch.is_alphanumeric() || ch == '_')) {
        return Err(Error::invalid_name(path, name.to_string()));
    }
    Ok(())
}

fn sanitise_key(name: &str) -> String {
    if is_identifier(name) {
        if name == "__proto__" {
            "[\"__proto__\"]".to_string()
        } else {
            name.to_string()
        }
    } else {
        format!("\"{}\"", escape_string_literal(name))
    }
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '$')
}

fn child_location(
    location: &[Cow<'static, str>],
    child: impl Into<Cow<'static, str>>,
) -> Vec<Cow<'static, str>> {
    let mut location = location.to_vec();
    location.push(child.into());
    location
}

fn rust_type_path(ndt: &NamedDataType) -> String {
    if ndt.module_path.is_empty() {
        ndt.name.to_string()
    } else {
        format!("{}::{}", ndt.module_path, ndt.name)
    }
}

fn map_key_generic_name(generic: &str) -> String {
    ["$key$", generic].concat()
}

fn map_key_generic_value(generic: &str) -> String {
    ["$key$", &generic.to_lowercase()].concat()
}
