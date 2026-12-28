//! Primitives provide building blocks for Specta-based libraries.
//!
//! These functions render an already formatted graph. Use [`Error::render_error`] to inspect the rejected type or reference. Pass the same [`Zod`] configuration when rendering a declaration and its references so the layout, schema names, and [`TypeAnnotations`] agree.

use std::{borrow::Cow, collections::HashSet, fmt::Write as _};

use specta::{
    Types,
    datatype::{
        DataType, Enum, Field, Fields, Generic, List, Map, NamedDataType, NamedFields,
        NamedReference, NamedReferenceType, OpaqueReference, Primitive, Reference, Struct, Tuple,
        Variant,
    },
};
use specta_typescript::{Layout as TypescriptLayout, Typescript};

use crate::{
    Error, Layout, RenderError, TypeAnnotations, Zod, map_keys, opaque,
    reserved_names::RESERVED_TYPE_NAMES,
};

pub(crate) type TypeRenderStack = Vec<(Cow<'static, str>, Cow<'static, str>)>;

fn named_reference_generics(r: &NamedReference) -> Result<&[(Generic, DataType)], RenderError> {
    match &r.inner {
        NamedReferenceType::Reference { generics, .. } => Ok(generics),
        NamedReferenceType::Inline { .. } => Ok(&[]),
        NamedReferenceType::Recursive(_) => Err(RenderError::dangling_named_reference(r.clone())),
    }
}

fn named_reference_ty<'a>(
    types: &'a Types,
    r: &'a NamedReference,
) -> Result<&'a DataType, RenderError> {
    match &r.inner {
        NamedReferenceType::Reference { .. } => types
            .get(r)
            .and_then(|ndt| ndt.ty.as_ref())
            .ok_or_else(|| RenderError::dangling_named_reference(r.clone())),
        NamedReferenceType::Inline { dt, .. } => Ok(dt),
        NamedReferenceType::Recursive(_) => Err(RenderError::dangling_named_reference(r.clone())),
    }
}

/// Render the given TypeScript declarations and Zod schemas with the exporter's naming policy.
///
/// Apply the format to `types` and the declarations first. This helper renders only the supplied declarations. Use [`Zod::export`] to format the graph and check for name collisions across an output scope.
pub fn export<'a>(
    exporter: &dyn AsRef<Zod>,
    types: &Types,
    ndts: impl Iterator<Item = &'a NamedDataType>,
    indent: &str,
) -> Result<String, Error> {
    let mut s = String::new();
    let mut type_render_stack = TypeRenderStack::new();
    export_internal(
        &mut s,
        exporter.as_ref(),
        types,
        ndts,
        indent,
        &mut type_render_stack,
    )?;
    Ok(s)
}

pub(crate) fn export_internal<'a>(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    ndts: impl Iterator<Item = &'a NamedDataType>,
    indent: &str,
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    for (index, ndt) in ndts.enumerate() {
        if index != 0 {
            s.push('\n');
        }
        export_single_internal(s, exporter, types, ndt, indent, type_render_stack)?;
    }

    Ok(())
}

fn export_single_internal(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    ndt: &NamedDataType,
    indent: &str,
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    let base_name = exported_type_name(exporter, ndt);
    let name_path = if ndt.module_path.is_empty() {
        ndt.name.to_string()
    } else {
        format!("{}::{}", ndt.module_path, ndt.name)
    };
    validate_type_name(&base_name, name_path.clone())?;
    let schema_name = schema_name(exporter, ndt, &base_name);

    let Some(ty) = &ndt.ty else {
        return Ok(());
    };

    validate_declaration(exporter, ndt)?;
    type_render_stack.push((ndt.module_path.clone(), ndt.name.clone()));

    let result = (|| {
        let typescript = Typescript::default()
            .layout(match exporter.layout {
                Layout::Namespaces => TypescriptLayout::Namespaces,
                Layout::FlatFile => TypescriptLayout::FlatFile,
                Layout::ModulePrefixedName => TypescriptLayout::ModulePrefixedName,
                Layout::Files => TypescriptLayout::Files,
            })
            .object_declaration(exporter.object_declaration);
        let mut alias_ndt = ndt.clone();
        alias_ndt.generics.to_mut().iter_mut().for_each(|generic| {
            if let Some(default) = &mut generic.default {
                typescript_alias_datatype(default, false, types);
            }
        });
        if let Some(ty) = &mut alias_ndt.ty {
            typescript_alias_datatype(ty, false, types);
        }
        let render_type_alias = || {
            specta_typescript::primitives::export(
                &typescript,
                types,
                std::iter::once(&alias_ndt),
                indent,
            )
        };
        let mut type_alias = if exporter.layout == Layout::Files {
            specta_typescript::with_module_path(&ndt.module_path, render_type_alias)
        } else {
            render_type_alias()
        }?;
        if exporter.layout == Layout::Files {
            let current_alias = if ndt.module_path.is_empty() {
                "$root".to_string()
            } else {
                ndt.module_path.split("::").collect::<Vec<_>>().join("$")
            };
            type_alias = replace_typescript_code(&type_alias, &format!("{current_alias}."), "");
            let sanitized_current_alias = crate::zod::module_alias(&ndt.module_path);
            if current_alias != sanitized_current_alias {
                type_alias = replace_typescript_code(
                    &type_alias,
                    &format!("{sanitized_current_alias}."),
                    "",
                );
            }
            for module_path in types
                .iter_unsorted()
                .map(|ndt| ndt.module_path.as_ref())
                .filter(|path| !path.is_empty() && *path != ndt.module_path.as_ref())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let raw = module_path.split("::").collect::<Vec<_>>().join("$");
                let sanitized = crate::zod::module_alias(module_path);
                if raw != sanitized {
                    type_alias = replace_typescript_code(
                        &type_alias,
                        &format!("{raw}."),
                        &format!("{sanitized}."),
                    );
                }
            }
        } else if exporter.layout == Layout::Namespaces {
            let mut module_paths = types
                .iter_unsorted()
                .map(|ndt| ndt.module_path.as_ref())
                .filter(|path| !path.is_empty())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            module_paths.sort_by_key(|path| std::cmp::Reverse(path.split("::").count()));
            for module_path in module_paths {
                let raw = module_path.split("::").collect::<Vec<_>>().join(".");
                let sanitized = crate::zod::namespace_module_path(module_path);
                if raw != sanitized {
                    type_alias = replace_typescript_code(
                        &type_alias,
                        &format!("$s$.{raw}."),
                        &format!("$s$.{sanitized}."),
                    );
                }
            }
        }
        let alias_prefix = format!("{indent}export type ");
        if type_alias
            .lines()
            .any(|line| line.starts_with(&alias_prefix) && line.ends_with(" = "))
        {
            let had_trailing_newline = type_alias.ends_with('\n');
            type_alias = type_alias
                .lines()
                .map(|line| {
                    if line.starts_with(&alias_prefix) && line.ends_with(" = ") {
                        &line[..line.len() - 1]
                    } else {
                        line
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            if had_trailing_newline {
                type_alias.push('\n');
            }
        }
        s.push_str(&type_alias);

        if ndt.generics.is_empty() {
            let mut schema_expr = String::new();
            datatype(
                &mut schema_expr,
                exporter,
                types,
                ty,
                vec![ndt.name.clone()],
                &[],
                false,
                type_render_stack,
            )?;
            let schema_expr = indent_continuations(&schema_expr, indent);
            let schema_expr = match exporter.type_annotations {
                TypeAnnotations::Inferred => schema_expr,
                TypeAnnotations::Explicit => Cow::Owned(format!("z.lazy(() => {schema_expr})")),
            };

            writeln!(
                s,
                "{indent}export const {schema_name}: z.ZodType<{base_name}> = {schema_expr};"
            )?;
            return Ok(());
        }

        let map_key_generics = named_map_key_parameters(ndt, types);
        let mut generic_params = Vec::with_capacity(ndt.generics.len());
        let mut fn_params = Vec::with_capacity(ndt.generics.len());
        let mut overload_params = Vec::with_capacity(ndt.generics.len());
        let mut first_default = None;
        for (index, generic) in ndt.generics.iter().enumerate() {
            let name = generic.name.as_ref();
            validate_type_name(name, format!("{name_path}.<generic {name}>"))?;

            let mut generic_group = vec![format!("{name} extends z.ZodType")];
            let mut fn_group = Vec::new();
            let mut overload_group = vec![format!("{name}: {name}")];
            if let Some(default) = &generic.default {
                first_default.get_or_insert(index);
                let mut default_schema = String::new();
                datatype(
                    &mut default_schema,
                    exporter,
                    types,
                    default,
                    vec![ndt.name.clone(), format!("<generic {name} default>").into()],
                    &[],
                    false,
                    type_render_stack,
                )?;
                fn_group.push(format!("{name}: z.ZodType = {default_schema}"));
                if map_key_generics.contains(name) {
                    let key_name = map_key_generic_name(name);
                    map_keys::validate_map_key(
                        default,
                        types,
                        format!("{name_path}.<generic {name} default key>"),
                    )?;
                    let mut default_key_schema = String::new();
                    map_key_datatype(
                        &mut default_key_schema,
                        exporter,
                        types,
                        default,
                        vec![
                            ndt.name.clone(),
                            format!("<generic {name} default key>").into(),
                        ],
                        &[],
                        type_render_stack,
                    )?;
                    generic_group.push(format!("{key_name} extends z.ZodType<PropertyKey>"));
                    overload_group.push(format!("{key_name}: {key_name}"));
                    fn_group.push(format!(
                        "{key_name}: z.ZodType<PropertyKey> = {default_key_schema}"
                    ));
                }
            } else {
                fn_group.push(format!("{name}: {name}"));
                if map_key_generics.contains(name) {
                    let key_name = map_key_generic_name(name);
                    generic_group.push(format!("{key_name} extends z.ZodType<PropertyKey>"));
                    overload_group.push(format!("{key_name}: {key_name}"));
                    fn_group.push(format!("{key_name}: {key_name}"));
                }
            }
            generic_params.push(generic_group);
            fn_params.push(fn_group);
            overload_params.push(overload_group);
        }

        let mut schema_expr = String::new();
        datatype(
            &mut schema_expr,
            exporter,
            types,
            ty,
            vec![ndt.name.clone()],
            &[],
            false,
            type_render_stack,
        )?;
        let schema_expr = indent_continuations(&schema_expr, indent);

        if let Some(first_default) = first_default {
            for argument_count in first_default..=ndt.generics.len() {
                let generics = generic_params[..argument_count]
                    .iter()
                    .flatten()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                let params = overload_params[..argument_count]
                    .iter()
                    .flatten()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                let type_arguments = ndt.generics[..argument_count]
                    .iter()
                    .map(|generic| format!("z.output<{}>", generic.name))
                    .collect::<Vec<_>>()
                    .join(", ");
                let type_arguments = if type_arguments.is_empty() {
                    String::new()
                } else {
                    format!("<{type_arguments}>")
                };
                let generics = if generics.is_empty() {
                    String::new()
                } else {
                    format!("<{generics}>")
                };
                writeln!(
                    s,
                    "{indent}export function {schema_name}{generics}({params}): z.ZodType<{base_name}{type_arguments}>;"
                )?;
            }
            let outputs = ndt
                .generics
                .iter()
                .map(|generic| format!("z.output<typeof {}>", generic.name))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                s,
                "{indent}export function {schema_name}({}): z.ZodType<{base_name}<{outputs}>> {{\n{indent}\treturn {schema_expr};\n{indent}}}",
                fn_params
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ")
            )?;
        } else {
            let generic_params = generic_params
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
            let fn_params = fn_params
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                s,
                "{indent}export const {schema_name} = <{generic_params}>({fn_params}) => {schema_expr};"
            )?;
        }

        Ok(())
    })();

    type_render_stack.pop();
    result
}

fn indent_continuations<'a>(value: &'a str, indent: &str) -> Cow<'a, str> {
    if indent.is_empty() || !value.contains('\n') {
        Cow::Borrowed(value)
    } else {
        Cow::Owned(value.replace('\n', &format!("\n{indent}")))
    }
}

fn resolved_typescript_map_key_alias(
    reference: &NamedReference,
    types: &Types,
    visiting: &mut HashSet<NamedReference>,
) -> Option<DataType> {
    if matches!(reference.inner, NamedReferenceType::Recursive(_))
        || !visiting.insert(reference.clone())
    {
        return None;
    }

    let result = (|| {
        let mut resolved = named_reference_ty(types, reference).ok()?.clone();
        substitute_generics(&mut resolved, named_reference_generics(reference).ok()?);

        loop {
            match &resolved {
                DataType::Struct(strct) => {
                    let Fields::Unnamed(fields) = &strct.fields else {
                        break;
                    };
                    let mut live = fields.fields.iter().filter_map(|field| field.ty.as_ref());
                    let Some(inner) = live.next() else {
                        break;
                    };
                    if live.next().is_some() {
                        break;
                    }
                    resolved = inner.clone();
                }
                DataType::Reference(Reference::Named(inner)) => {
                    resolved = resolved_typescript_map_key_alias(inner, types, visiting)?;
                }
                _ => break,
            }
        }

        Some(resolved)
    })();
    visiting.remove(reference);
    result
}

fn typescript_alias_datatype(dt: &mut DataType, map_key: bool, types: &Types) {
    match dt {
        DataType::Primitive(_) => {}
        DataType::Generic(generic) if map_key => {
            *dt = DataType::Reference(specta_typescript::primitives::serialized_generic_key(
                generic,
            ));
        }
        DataType::Generic(_) => {}
        DataType::List(list) => typescript_alias_datatype(&mut list.ty, map_key, types),
        DataType::Map(map) => {
            if contains_zod_define(map.key_ty(), types, &[], &mut Vec::new()) {
                *map.key_ty_mut() = DataType::Reference(specta_typescript::define("string"));
            } else {
                typescript_alias_datatype(map.key_ty_mut(), true, types);
            }
            typescript_alias_datatype(map.value_ty_mut(), false, types);
        }
        DataType::Nullable(inner) => typescript_alias_datatype(inner, map_key, types),
        DataType::Struct(strct) => typescript_alias_fields(&mut strct.fields, types),
        DataType::Enum(enm) => enm
            .variants
            .iter_mut()
            .for_each(|(_, variant)| typescript_alias_fields(&mut variant.fields, types)),
        DataType::Tuple(tuple) => tuple
            .elements
            .iter_mut()
            .for_each(|dt| typescript_alias_datatype(dt, map_key, types)),
        DataType::Intersection(types_) => types_
            .iter_mut()
            .for_each(|dt| typescript_alias_datatype(dt, map_key, types)),
        DataType::Reference(Reference::Named(reference)) => {
            if map_key
                && let Some(mut resolved) =
                    resolved_typescript_map_key_alias(reference, types, &mut HashSet::new())
            {
                typescript_alias_datatype(&mut resolved, true, types);
                *dt = resolved;
                return;
            }

            match &mut reference.inner {
                NamedReferenceType::Inline { dt, .. } => {
                    typescript_alias_datatype(dt, map_key, types)
                }
                NamedReferenceType::Reference { generics, .. } => generics
                    .iter_mut()
                    .for_each(|(_, dt)| typescript_alias_datatype(dt, map_key, types)),
                NamedReferenceType::Recursive(_) => {}
            }
        }
        DataType::Reference(Reference::Opaque(reference)) => {
            let ty = if reference.downcast_ref::<opaque::Any>().is_some() {
                Some("any")
            } else if reference.downcast_ref::<opaque::Never>().is_some() {
                Some("never")
            } else if reference.downcast_ref::<opaque::Unknown>().is_some() {
                Some("unknown")
            } else if reference.downcast_ref::<opaque::Define>().is_some() {
                // A raw Zod expression carries no corresponding TypeScript type metadata.
                // Map keys must still be valid TypeScript property keys, and JSON object
                // keys are strings regardless of the schema used to validate them.
                Some(if map_key { "string" } else { "unknown" })
            } else {
                None
            };
            if let Some(ty) = ty {
                *dt = DataType::Reference(specta_typescript::define(ty));
            }
        }
    }
}

fn alias_exclusion(field: &Field) -> bool {
    field
        .attributes
        .contains_key("specta_serde:alias_exclusion")
}

fn typescript_alias_fields(fields: &mut Fields, types: &Types) {
    match fields {
        Fields::Unit => {}
        Fields::Unnamed(fields) => fields
            .fields
            .iter_mut()
            .filter_map(|field| field.ty.as_mut())
            .for_each(|dt| typescript_alias_datatype(dt, false, types)),
        Fields::Named(fields) => {
            for (_, field) in &mut fields.fields {
                let Some(mut dt) = field.ty.take() else {
                    continue;
                };
                typescript_alias_datatype(&mut dt, false, types);
                // Zod preserves an explicitly supplied undefined on ordinary optional keys.
                // An excluded alias must be absent even when its value would be undefined.
                if field.optional && !alias_exclusion(field) {
                    let mut union = Enum::default();
                    for ty in [dt, specta_typescript::define("undefined").into()] {
                        union
                            .variants
                            .push(("".into(), Variant::unnamed().field(Field::new(ty)).build()));
                    }
                    dt = union.into();
                }
                field.ty = Some(dt);
            }
        }
    }
}

fn contains_zod_define(
    dt: &DataType,
    types: &Types,
    generics: &[(Generic, DataType)],
    stack: &mut Vec<NamedReference>,
) -> bool {
    match dt {
        DataType::Primitive(_) => false,
        DataType::Generic(generic) => generics
            .iter()
            .find(|(candidate, _)| candidate == generic)
            .is_some_and(|(_, dt)| {
                !matches!(dt, DataType::Generic(candidate) if candidate == generic)
                    && contains_zod_define(dt, types, generics, stack)
            }),
        DataType::List(list) => contains_zod_define(&list.ty, types, generics, stack),
        DataType::Map(map) => {
            contains_zod_define(map.key_ty(), types, generics, stack)
                || contains_zod_define(map.value_ty(), types, generics, stack)
        }
        DataType::Nullable(inner) => contains_zod_define(inner, types, generics, stack),
        DataType::Struct(strct) => fields_contain_zod_define(&strct.fields, types, generics, stack),
        DataType::Enum(enm) => enm
            .variants
            .iter()
            .any(|(_, variant)| fields_contain_zod_define(&variant.fields, types, generics, stack)),
        DataType::Tuple(tuple) => tuple
            .elements
            .iter()
            .any(|dt| contains_zod_define(dt, types, generics, stack)),
        DataType::Intersection(types_) => types_
            .iter()
            .any(|dt| contains_zod_define(dt, types, generics, stack)),
        DataType::Reference(Reference::Opaque(reference)) => {
            reference.downcast_ref::<opaque::Define>().is_some()
        }
        DataType::Reference(Reference::Named(reference)) => match &reference.inner {
            NamedReferenceType::Inline { dt, .. } => {
                contains_zod_define(dt, types, generics, stack)
            }
            NamedReferenceType::Reference { .. } => {
                if stack.contains(reference) {
                    return false;
                }
                let Some(ty) = types.get(reference).and_then(|ndt| ndt.ty.as_ref()) else {
                    return false;
                };
                let Ok(reference_generics) = resolved_reference_generics(reference, generics)
                else {
                    return false;
                };
                stack.push(reference.clone());
                let contains = contains_zod_define(ty, types, &reference_generics, stack);
                stack.pop();
                contains
            }
            NamedReferenceType::Recursive(_) => false,
        },
    }
}

fn map_key_generic_name(generic: &str) -> String {
    format!("$key${generic}")
}

fn generic_map_key_parameters(dt: &DataType, types: &Types) -> HashSet<String> {
    fn collect_fields(
        fields: &Fields,
        types: &Types,
        map_key: bool,
        generics: &[(Generic, DataType)],
        stack: &mut Vec<NamedReference>,
        result: &mut HashSet<String>,
    ) {
        match fields {
            Fields::Unit => {}
            Fields::Unnamed(fields) => fields
                .fields
                .iter()
                .filter_map(|field| field.ty.as_ref())
                .for_each(|dt| collect(dt, types, map_key, generics, stack, result)),
            Fields::Named(fields) => fields
                .fields
                .iter()
                .filter_map(|(_, field)| field.ty.as_ref())
                .for_each(|dt| collect(dt, types, map_key, generics, stack, result)),
        }
    }

    fn collect(
        dt: &DataType,
        types: &Types,
        map_key: bool,
        generics: &[(Generic, DataType)],
        stack: &mut Vec<NamedReference>,
        result: &mut HashSet<String>,
    ) {
        match dt {
            DataType::Primitive(_) | DataType::Reference(Reference::Opaque(_)) => {}
            DataType::Generic(generic) => {
                if let Some((_, replacement)) =
                    generics.iter().find(|(candidate, _)| candidate == generic)
                    && !matches!(replacement, DataType::Generic(candidate) if candidate == generic)
                {
                    collect(replacement, types, map_key, generics, stack, result);
                } else if map_key {
                    result.insert(generic.name().to_string());
                }
            }
            DataType::List(list) => collect(&list.ty, types, map_key, generics, stack, result),
            DataType::Map(map) => {
                collect(map.key_ty(), types, true, generics, stack, result);
                collect(map.value_ty(), types, false, generics, stack, result);
            }
            DataType::Nullable(inner) => collect(inner, types, map_key, generics, stack, result),
            DataType::Struct(strct) => {
                collect_fields(&strct.fields, types, map_key, generics, stack, result)
            }
            DataType::Enum(enm) => enm.variants.iter().for_each(|(_, variant)| {
                collect_fields(&variant.fields, types, map_key, generics, stack, result)
            }),
            DataType::Tuple(tuple) => tuple
                .elements
                .iter()
                .for_each(|dt| collect(dt, types, map_key, generics, stack, result)),
            DataType::Intersection(types_) => types_
                .iter()
                .for_each(|dt| collect(dt, types, map_key, generics, stack, result)),
            DataType::Reference(Reference::Named(reference)) => match &reference.inner {
                NamedReferenceType::Inline { dt, .. } => {
                    collect(dt, types, map_key, generics, stack, result)
                }
                NamedReferenceType::Reference { .. } => {
                    if stack.contains(reference) {
                        return;
                    }
                    let Some(ty) = types.get(reference).and_then(|ndt| ndt.ty.as_ref()) else {
                        return;
                    };
                    let Ok(reference_generics) = resolved_reference_generics(reference, generics)
                    else {
                        return;
                    };
                    stack.push(reference.clone());
                    collect(ty, types, map_key, &reference_generics, stack, result);
                    stack.pop();
                }
                NamedReferenceType::Recursive(_) => {}
            },
        }
    }

    let mut result = HashSet::new();
    collect(dt, types, false, &[], &mut Vec::new(), &mut result);
    result
}

fn named_map_key_parameters(ndt: &NamedDataType, types: &Types) -> HashSet<String> {
    fn collect_generic_references(dt: &DataType, result: &mut HashSet<String>) {
        match dt {
            DataType::Primitive(_) | DataType::Reference(Reference::Opaque(_)) => {}
            DataType::Generic(generic) => {
                result.insert(generic.name().to_string());
            }
            DataType::List(list) => collect_generic_references(&list.ty, result),
            DataType::Map(map) => {
                collect_generic_references(map.key_ty(), result);
                collect_generic_references(map.value_ty(), result);
            }
            DataType::Nullable(inner) => collect_generic_references(inner, result),
            DataType::Struct(strct) => collect_field_generic_references(&strct.fields, result),
            DataType::Enum(enm) => enm
                .variants
                .iter()
                .for_each(|(_, variant)| collect_field_generic_references(&variant.fields, result)),
            DataType::Tuple(tuple) => tuple
                .elements
                .iter()
                .for_each(|dt| collect_generic_references(dt, result)),
            DataType::Intersection(types) => types
                .iter()
                .for_each(|dt| collect_generic_references(dt, result)),
            DataType::Reference(Reference::Named(reference)) => match &reference.inner {
                NamedReferenceType::Inline { dt, .. } => collect_generic_references(dt, result),
                NamedReferenceType::Reference { generics, .. } => generics
                    .iter()
                    .for_each(|(_, dt)| collect_generic_references(dt, result)),
                NamedReferenceType::Recursive(_) => {}
            },
        }
    }

    fn collect_field_generic_references(fields: &Fields, result: &mut HashSet<String>) {
        match fields {
            Fields::Unit => {}
            Fields::Unnamed(fields) => fields
                .fields
                .iter()
                .filter_map(|field| field.ty.as_ref())
                .for_each(|dt| collect_generic_references(dt, result)),
            Fields::Named(fields) => fields
                .fields
                .iter()
                .filter_map(|(_, field)| field.ty.as_ref())
                .for_each(|dt| collect_generic_references(dt, result)),
        }
    }

    let mut result = ndt
        .ty
        .as_ref()
        .map(|ty| generic_map_key_parameters(ty, types))
        .unwrap_or_default();
    loop {
        let previous_len = result.len();
        for generic in ndt.generics.iter() {
            if result.contains(generic.name.as_ref())
                && let Some(default) = &generic.default
            {
                collect_generic_references(default, &mut result);
            }
        }
        if result.len() == previous_len {
            break;
        }
    }
    result
}

fn fields_contain_zod_define(
    fields: &Fields,
    types: &Types,
    generics: &[(Generic, DataType)],
    stack: &mut Vec<NamedReference>,
) -> bool {
    match fields {
        Fields::Unit => false,
        Fields::Unnamed(fields) => fields.fields.iter().any(|field| {
            field
                .ty
                .as_ref()
                .is_some_and(|dt| contains_zod_define(dt, types, generics, stack))
        }),
        Fields::Named(fields) => fields.fields.iter().any(|(_, field)| {
            field
                .ty
                .as_ref()
                .is_some_and(|dt| contains_zod_define(dt, types, generics, stack))
        }),
    }
}

fn replace_typescript_code(input: &str, from: &str, to: &str) -> String {
    #[derive(Clone, Copy)]
    enum State {
        Code,
        SingleQuote,
        DoubleQuote,
        Template,
        LineComment,
        BlockComment,
    }

    let bytes = input.as_bytes();
    let mut state = State::Code;
    let mut index = 0;
    let mut copied_to = 0;
    let mut output = String::with_capacity(input.len());

    while index < bytes.len() {
        if matches!(state, State::Code)
            && input.is_char_boundary(index)
            && input[index..].starts_with(from)
            && input[..index]
                .chars()
                .next_back()
                .is_none_or(|ch| !(ch.is_alphanumeric() || matches!(ch, '_' | '$')))
        {
            output.push_str(&input[copied_to..index]);
            output.push_str(to);
            index += from.len();
            copied_to = index;
            continue;
        }

        let byte = bytes[index];
        match state {
            State::Code => match (byte, bytes.get(index + 1).copied()) {
                (b'/', Some(b'/')) => {
                    state = State::LineComment;
                    index += 1;
                }
                (b'/', Some(b'*')) => {
                    state = State::BlockComment;
                    index += 1;
                }
                (b'\'', _) => state = State::SingleQuote,
                (b'"', _) => state = State::DoubleQuote,
                (b'`', _) => state = State::Template,
                _ => {}
            },
            State::SingleQuote | State::DoubleQuote | State::Template => {
                if byte == b'\\' {
                    index += 1;
                } else if matches!(state, State::SingleQuote) && byte == b'\''
                    || matches!(state, State::DoubleQuote) && byte == b'"'
                    || matches!(state, State::Template) && byte == b'`'
                {
                    state = State::Code;
                }
            }
            State::LineComment if byte == b'\n' => state = State::Code,
            State::BlockComment if byte == b'*' && bytes.get(index + 1) == Some(&b'/') => {
                state = State::Code;
                index += 1;
            }
            State::LineComment | State::BlockComment => {}
        }
        index += 1;
    }

    output.push_str(&input[copied_to..]);
    output
}

/// Generate an inline Zod expression for a [`DataType`].
///
/// If you are using a custom format such as `specta_serde::Format`, this helper does not apply
/// datatype mapping automatically. Map both the full [`Types`] graph and any top-level
/// [`DataType`] values before calling this helper.
pub fn inline(exporter: &dyn AsRef<Zod>, types: &Types, dt: &DataType) -> Result<String, Error> {
    let mut s = String::new();
    let mut type_render_stack = TypeRenderStack::new();
    datatype(
        &mut s,
        exporter.as_ref(),
        types,
        dt,
        vec![],
        &[],
        false,
        &mut type_render_stack,
    )?;
    Ok(s)
}

/// Generate a Zod expression for a [`Reference`].
///
/// If you are using a custom format such as `specta_serde::Format`, this helper does not apply
/// datatype mapping automatically.
pub fn reference(exporter: &dyn AsRef<Zod>, types: &Types, r: &Reference) -> Result<String, Error> {
    let mut s = String::new();
    let mut type_render_stack = TypeRenderStack::new();
    reference_dt(
        &mut s,
        exporter.as_ref(),
        types,
        r,
        vec![],
        &[],
        &mut type_render_stack,
    )?;
    Ok(s)
}

pub(crate) fn datatype_with_inline_attr(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    dt: &DataType,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    inline: bool,
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    datatype(
        s,
        exporter,
        types,
        dt,
        location,
        generics,
        inline,
        type_render_stack,
    )
}

fn datatype(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    dt: &DataType,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    force_inline_ref: bool,
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    match dt {
        DataType::Primitive(p) => s.push_str(primitive_dt(p, location)?),
        DataType::List(l) => list_dt(s, exporter, types, l, location, generics, type_render_stack)?,
        DataType::Map(m) => map_dt(s, exporter, types, m, location, generics, type_render_stack)?,
        DataType::Nullable(def) => {
            let mut inner = String::new();
            datatype(
                &mut inner,
                exporter,
                types,
                def,
                location,
                generics,
                force_inline_ref,
                type_render_stack,
            )?;
            write!(s, "{inner}.nullable()")?;
        }
        DataType::Struct(st) => struct_dt(
            s,
            exporter,
            types,
            st,
            location,
            generics,
            type_render_stack,
        )?,
        DataType::Enum(enm) => enum_dt(
            s,
            exporter,
            types,
            enm,
            location,
            generics,
            type_render_stack,
            &[],
        )?,
        DataType::Tuple(tuple) => tuple_dt(
            s,
            exporter,
            types,
            tuple,
            location,
            generics,
            type_render_stack,
        )?,
        DataType::Reference(r) => {
            if force_inline_ref {
                match r {
                    Reference::Named(named) => {
                        if !matches!(named.inner, NamedReferenceType::Inline { .. })
                            && let Some(declaration) = types.get(named)
                        {
                            validate_declaration(exporter, declaration)?;
                        }
                        let ty = named_reference_ty(types, named)?;
                        let reference_generics = named_reference_generics(named)?;
                        datatype(
                            s,
                            exporter,
                            types,
                            ty,
                            location,
                            reference_generics,
                            false,
                            type_render_stack,
                        )?;
                    }
                    _ => {
                        reference_dt(s, exporter, types, r, location, generics, type_render_stack)?
                    }
                }
            } else {
                reference_dt(s, exporter, types, r, location, generics, type_render_stack)?;
            }
        }
        DataType::Generic(g) => generic_dt(s, exporter, g, false)?,
        DataType::Intersection(intersection) => {
            if intersection.is_empty() {
                s.push_str("z.unknown()");
                return Ok(());
            }
            // Zod strips unknown keys while parsing an object. Check the original input against the combined key set before any member strips its siblings' fields.
            // Each spelling is optional here. The member schemas below enforce required fields and reject duplicate spellings of the same field.
            let closed = intersection.iter().any(closes_intersection);
            if closed {
                let mut keys = std::collections::BTreeSet::new();
                for part in intersection {
                    let Some(known) = object_field_keys(part, types, generics, &mut HashSet::new())
                    else {
                        return Err(RenderError::UnsupportedStrictIntersection {
                            path: location,
                            part: Box::new(part.clone()),
                        });
                    };
                    keys.extend(known);
                }
                let mut object = ObjectSchema::default();
                for key in &keys {
                    object.insert(key, "z.unknown().optional()", true)?;
                }
                s.push_str(&object.render(true));
                s.push_str(".pipe(");
            }
            let allowed_object_keys = intersection
                .iter()
                .filter_map(|ty| match ty {
                    DataType::Struct(strct) => match &strct.fields {
                        Fields::Named(named) => Some(named),
                        _ => None,
                    },
                    _ => None,
                })
                .flat_map(|named| {
                    named
                        .fields
                        .iter()
                        .filter(|(_, field)| field.ty.is_some())
                        .map(|(name, _)| name.as_ref())
                })
                .collect::<Vec<_>>();
            let mut parts = Vec::with_capacity(intersection.len());
            for ty in intersection {
                let mut part = String::new();
                let member = intersection_member(ty, types, generics)?;
                if let DataType::Enum(enm) = member.as_ref() {
                    enum_dt(
                        &mut part,
                        exporter,
                        types,
                        enm,
                        location.clone(),
                        generics,
                        type_render_stack,
                        &allowed_object_keys,
                    )?;
                } else {
                    datatype(
                        &mut part,
                        exporter,
                        types,
                        member.as_ref(),
                        location.clone(),
                        generics,
                        false,
                        type_render_stack,
                    )?;
                }
                parts.push(part);
            }
            s.push_str(&parts.join(".and("));
            for _ in 1..parts.len() {
                s.push(')');
            }
            if closed {
                s.push(')');
            }
        }
    }

    Ok(())
}

/// Only the outer record controls unknown keys. When every field has aliases, the alias groups carry that policy in place of a base record.
fn closes_intersection(part: &DataType) -> bool {
    let attributes = match part {
        DataType::Struct(record) => &record.attributes,
        DataType::Enum(group) if group.attributes.contains_key("specta_serde:alias_union") => {
            &group.attributes
        }
        _ => return false,
    };
    attributes.contains_key("serde:container:deny_unknown_fields")
        && !attributes.contains_key("specta_serde:flattened_payload")
}

/// Render a flattened member in the context of its siblings.
///
/// A closed record must accept sibling keys here. Work on a copy so its standalone schema still rejects them. Expanding a named record or enum also brings its type parameters into the caller's scope, so substitute the reference's arguments before rendering.
fn intersection_member<'a>(
    part: &'a DataType,
    types: &Types,
    generics: &[(Generic, DataType)],
) -> Result<Cow<'a, DataType>, RenderError> {
    let reference = match part {
        DataType::Reference(Reference::Named(named))
            if !matches!(named.inner, NamedReferenceType::Recursive(_)) =>
        {
            Some(named)
        }
        _ => None,
    };
    let shape = match reference {
        Some(reference) => named_reference_ty(types, reference)?,
        None => part,
    };
    let mut member = match shape {
        DataType::Struct(record)
            if record
                .attributes
                .contains_key("serde:container:deny_unknown_fields") =>
        {
            let mut record = record.clone();
            record
                .attributes
                .remove("serde:container:deny_unknown_fields");
            DataType::Struct(record)
        }
        DataType::Enum(_) if reference.is_some() => shape.clone(),
        _ => return Ok(Cow::Borrowed(part)),
    };
    if let Some(reference) = reference {
        substitute_generics(
            &mut member,
            &resolved_reference_generics(reference, generics)?,
        );
    }
    Ok(Cow::Owned(member))
}

/// A Rust `String` is always valid UTF-8, so it can never contain a lone
/// UTF-16 surrogate. JavaScript strings can, so both string schemas reject
/// them. With the `u` flag the character class only matches unpaired
/// surrogates, not the halves of a surrogate pair.
const STR_SCHEMA: &str = r"z.string().refine((value) => !/[\uD800-\uDFFF]/u.test(value))";

/// A Rust `char` is one Unicode scalar value, so it is never a lone surrogate
/// and never an empty string. `[...value].length` counts code points, so it
/// alone accepts a single lone surrogate; the extra check rejects it.
const CHAR_SCHEMA: &str =
    r"z.string().refine((value) => [...value].length === 1 && !/[\uD800-\uDFFF]/u.test(value))";

fn primitive_dt(
    p: &Primitive,
    location: Vec<Cow<'static, str>>,
) -> Result<&'static str, RenderError> {
    use Primitive::*;

    Ok(match p {
        i8 => "z.int().min(-128).max(127)",
        i16 => "z.int().min(-32768).max(32767)",
        i32 => "z.int().min(-2147483648).max(2147483647)",
        u8 => "z.int().min(0).max(255)",
        u16 => "z.int().min(0).max(65535)",
        u32 => "z.int().min(0).max(4294967295)",
        // JSON serializers encode non-finite floats as `null`.
        f16 | f32 | f64 => "z.number().nullable()",
        usize | isize | i64 | u64 | i128 | u128 | f128 => {
            return Err(RenderError::bigint_forbidden(*p, location));
        }
        Primitive::bool => "z.boolean()",
        str => STR_SCHEMA,
        char => CHAR_SCHEMA,
    })
}

fn list_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    l: &List,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    let mut dt = String::new();
    datatype(
        &mut dt,
        exporter,
        types,
        &l.ty,
        location,
        generics,
        false,
        type_render_stack,
    )?;

    if let Some(length) = l.length {
        s.push_str("z.tuple([");
        for n in 0..length {
            if n != 0 {
                s.push_str(", ");
            }
            s.push_str(&dt);
        }
        s.push_str("])");
    } else {
        write!(s, "z.array({dt})")?;
    }

    Ok(())
}

fn map_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    m: &Map,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    let mut resolved_key = m.key_ty().clone();
    substitute_generics(&mut resolved_key, generics);
    map_keys::validate_map_key(
        &resolved_key,
        types,
        child_location(&location, "<key>").join("."),
    )?;

    let mut key = String::new();
    map_key_datatype(
        &mut key,
        exporter,
        types,
        m.key_ty(),
        child_location(&location, "<key>"),
        generics,
        type_render_stack,
    )?;
    let mut value = String::new();
    datatype(
        &mut value,
        exporter,
        types,
        m.value_ty(),
        child_location(&location, "<value>"),
        generics,
        false,
        type_render_stack,
    )?;

    let constructor = if map_key_is_finite(m.key_ty(), types, generics) {
        "z.partialRecord"
    } else {
        "z.record"
    };
    write!(s, "{constructor}({key}, {value})")?;
    Ok(())
}

fn map_key_is_finite(dt: &DataType, types: &Types, generics: &[(Generic, DataType)]) -> bool {
    match dt {
        DataType::Primitive(Primitive::bool) => true,
        DataType::Enum(enm) => enm
            .variants
            .iter()
            .filter(|(_, variant)| !variant.skip)
            .all(|(_, variant)| match &variant.fields {
                Fields::Unit => true,
                Fields::Unnamed(fields) => {
                    let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
                    fields
                        .next()
                        .is_some_and(|dt| map_key_is_finite(dt, types, generics))
                        && fields.next().is_none()
                }
                Fields::Named(_) => false,
            }),
        DataType::Struct(strct) => match &strct.fields {
            Fields::Unnamed(fields) => {
                let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
                fields
                    .next()
                    .is_some_and(|dt| map_key_is_finite(dt, types, generics))
                    && fields.next().is_none()
            }
            _ => false,
        },
        DataType::Reference(Reference::Named(reference)) => types
            .get(reference)
            .and_then(|ndt| ndt.ty.as_ref())
            .is_some_and(|dt| {
                resolved_reference_generics(reference, generics)
                    .is_ok_and(|generics| map_key_is_finite(dt, types, &generics))
            }),
        DataType::Generic(generic) => {
            match generics.iter().find(|(candidate, _)| candidate == generic) {
                Some((_, dt)) if !matches!(dt, DataType::Generic(candidate) if candidate == generic) => {
                    map_key_is_finite(dt, types, generics)
                }
                _ => true,
            }
        }
        _ => false,
    }
}

fn map_key_datatype(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    dt: &DataType,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    match dt {
        DataType::Primitive(Primitive::str) => s.push_str(STR_SCHEMA),
        DataType::Primitive(Primitive::char) => s.push_str(CHAR_SCHEMA),
        DataType::Primitive(Primitive::bool) => s.push_str(r#"z.enum(["true", "false"])"#),
        DataType::Primitive(Primitive::i8) => s.push_str(
            r"z.string().regex(/^-?\d+$/).refine((value) => Number(value) >= -128 && Number(value) <= 127)",
        ),
        DataType::Primitive(Primitive::i16) => s.push_str(
            r"z.string().regex(/^-?\d+$/).refine((value) => Number(value) >= -32768 && Number(value) <= 32767)",
        ),
        DataType::Primitive(Primitive::i32) => s.push_str(
            r"z.string().regex(/^-?\d+$/).refine((value) => Number(value) >= -2147483648 && Number(value) <= 2147483647)",
        ),
        DataType::Primitive(p @ (Primitive::isize | Primitive::usize)) => {
            return Err(RenderError::bigint_forbidden(*p, location));
        }
        DataType::Primitive(Primitive::u8) => s.push_str(
            r"z.string().regex(/^\d+$/).refine((value) => Number(value) <= 255)",
        ),
        DataType::Primitive(Primitive::u16) => s.push_str(
            r"z.string().regex(/^\d+$/).refine((value) => Number(value) <= 65535)",
        ),
        DataType::Primitive(Primitive::u32) => s.push_str(
            r"z.string().regex(/^\d+$/).refine((value) => Number(value) <= 4294967295)",
        ),
        DataType::Primitive(Primitive::f16 | Primitive::f32 | Primitive::f64) => {
            s.push_str(
                r"z.string().regex(/^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?$/).refine((value) => Number.isFinite(Number(value)))",
            )
        }
        DataType::Struct(strct) => {
            let Fields::Unnamed(fields) = &strct.fields else {
                return datatype(
                    s,
                    exporter,
                    types,
                    dt,
                    location,
                    generics,
                    false,
                    type_render_stack,
                );
            };
            let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
            let Some(field) = fields.next() else {
                return datatype(
                    s,
                    exporter,
                    types,
                    dt,
                    location,
                    generics,
                    false,
                    type_render_stack,
                );
            };
            if fields.next().is_some() {
                return datatype(
                    s,
                    exporter,
                    types,
                    dt,
                    location,
                    generics,
                    false,
                    type_render_stack,
                );
            }
            map_key_datatype(
                s,
                exporter,
                types,
                field,
                location,
                generics,
                type_render_stack,
            )?;
        }
        DataType::Enum(enm) => {
            let mut variants = Vec::new();
            for (name, variant) in enm.variants.iter().filter(|(_, variant)| !variant.skip) {
                let mut rendered = String::new();
                match &variant.fields {
                    Fields::Unit => write!(rendered, "z.literal(\"{}\")", escape_string(name))?,
                    Fields::Unnamed(fields) => {
                        let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
                        let Some(field) = fields.next() else {
                            continue;
                        };
                        if fields.next().is_some() {
                            return datatype(
                                s,
                                exporter,
                                types,
                                dt,
                                location,
                                generics,
                                false,
                                type_render_stack,
                            );
                        }
                        map_key_datatype(
                            &mut rendered,
                            exporter,
                            types,
                            field,
                            child_location(&location, name.to_string()),
                            generics,
                            type_render_stack,
                        )?;
                    }
                    Fields::Named(_) => {
                        return datatype(
                            s,
                            exporter,
                            types,
                            dt,
                            location,
                            generics,
                            false,
                            type_render_stack,
                        );
                    }
                }
                variants.push(rendered);
            }
            match variants.as_slice() {
                [] => s.push_str("z.never()"),
                [variant] => s.push_str(variant),
                variants => write!(s, "z.union([{}])", variants.join(", "))?,
            }
        }
        DataType::Reference(Reference::Named(reference)) => {
            // Map keys use their serialized shape directly, including named newtypes. Validate a named declaration here without recording a schema import.
            // For example, tracking an inline `String` key in `Layout::Files` would emit a dangling `import * as std$string from "./std/string"`. No file defines that schema.
            if !matches!(reference.inner, NamedReferenceType::Inline { .. })
                && let Some(declaration) = types.get(reference) {
                validate_declaration(exporter, declaration)?;
            }
            let ty = named_reference_ty(types, reference)?;
            let reference_generics = resolved_reference_generics(reference, generics)?;
            map_key_datatype(
                s,
                exporter,
                types,
                ty,
                location,
                &reference_generics,
                type_render_stack,
            )?;
        }
        DataType::Generic(generic) => {
            if let Some((_, dt)) = generics.iter().find(|(candidate, _)| candidate == generic)
                && !matches!(dt, DataType::Generic(candidate) if candidate == generic)
            {
                map_key_datatype(
                    s,
                    exporter,
                    types,
                    dt,
                    location,
                    generics,
                    type_render_stack,
                )?;
            } else {
                generic_dt(s, exporter, generic, true)?;
            }
        }
        _ => datatype(
            s,
            exporter,
            types,
            dt,
            location,
            generics,
            false,
            type_render_stack,
        )?,
    }
    Ok(())
}

fn resolved_reference_generics(
    reference: &NamedReference,
    outer_generics: &[(Generic, DataType)],
) -> Result<Vec<(Generic, DataType)>, RenderError> {
    named_reference_generics(reference).map(|generics| {
        generics
            .iter()
            .map(|(generic, dt)| {
                let mut dt = dt.clone();
                substitute_generics(&mut dt, outer_generics);
                (generic.clone(), dt)
            })
            .collect()
    })
}

fn substitute_generics(dt: &mut DataType, generics: &[(Generic, DataType)]) {
    match dt {
        DataType::Generic(generic) => {
            if let Some((_, replacement)) =
                generics.iter().find(|(candidate, _)| candidate == generic)
                && !matches!(replacement, DataType::Generic(candidate) if candidate == generic)
            {
                *dt = replacement.clone();
            }
        }
        DataType::List(list) => substitute_generics(&mut list.ty, generics),
        DataType::Map(map) => {
            substitute_generics(map.key_ty_mut(), generics);
            substitute_generics(map.value_ty_mut(), generics);
        }
        DataType::Nullable(inner) => substitute_generics(inner, generics),
        DataType::Struct(strct) => substitute_field_generics(&mut strct.fields, generics),
        DataType::Enum(enm) => enm
            .variants
            .iter_mut()
            .for_each(|(_, variant)| substitute_field_generics(&mut variant.fields, generics)),
        DataType::Tuple(tuple) => tuple
            .elements
            .iter_mut()
            .for_each(|dt| substitute_generics(dt, generics)),
        DataType::Intersection(types) => types
            .iter_mut()
            .for_each(|dt| substitute_generics(dt, generics)),
        DataType::Reference(Reference::Named(reference)) => match &mut reference.inner {
            NamedReferenceType::Inline { dt, .. } => substitute_generics(dt, generics),
            NamedReferenceType::Reference {
                generics: reference_generics,
                ..
            } => reference_generics
                .iter_mut()
                .for_each(|(_, dt)| substitute_generics(dt, generics)),
            NamedReferenceType::Recursive(_) => {}
        },
        DataType::Primitive(_) | DataType::Reference(Reference::Opaque(_)) => {}
    }
}

fn substitute_field_generics(fields: &mut Fields, generics: &[(Generic, DataType)]) {
    match fields {
        Fields::Unit => {}
        Fields::Unnamed(fields) => fields
            .fields
            .iter_mut()
            .filter_map(|field| field.ty.as_mut())
            .for_each(|dt| substitute_generics(dt, generics)),
        Fields::Named(fields) => fields
            .fields
            .iter_mut()
            .filter_map(|(_, field)| field.ty.as_mut())
            .for_each(|dt| substitute_generics(dt, generics)),
    }
}

fn tuple_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    t: &Tuple,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    match t.elements.as_slice() {
        [] => s.push_str("z.null()"),
        elements => {
            s.push_str("z.tuple([");
            for (i, dt) in elements.iter().enumerate() {
                if i != 0 {
                    s.push_str(", ");
                }
                datatype(
                    s,
                    exporter,
                    types,
                    dt,
                    child_location(&location, i.to_string()),
                    generics,
                    false,
                    type_render_stack,
                )?;
            }
            s.push_str("])");
        }
    }

    Ok(())
}

fn struct_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    st: &Struct,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    match &st.fields {
        Fields::Unit => s.push_str("z.null()"),
        Fields::Unnamed(unnamed) => {
            let fields = unnamed
                .fields
                .iter()
                .filter_map(|field| field.ty.as_ref().map(|ty| (field, ty)))
                .collect::<Vec<_>>();

            match fields.as_slice() {
                [] => s.push_str("z.tuple([])"),
                [(field, ty)] if unnamed.fields.len() == 1 => {
                    datatype_with_inline_attr(
                        s,
                        exporter,
                        types,
                        ty,
                        location,
                        generics,
                        false,
                        type_render_stack,
                    )?;
                }
                fields => {
                    // serde accepts sequences truncated anywhere inside the
                    // trailing run of defaulted (`optional`) elements; zod
                    // expresses that with trailing `.optional()` elements.
                    let mut optional_from = 0;
                    for (i, (field, _)) in fields.iter().enumerate() {
                        if !field.optional {
                            optional_from = i + 1;
                        }
                    }

                    s.push_str("z.tuple([");
                    for (i, (_field, ty)) in fields.iter().enumerate() {
                        if i != 0 {
                            s.push_str(", ");
                        }
                        datatype_with_inline_attr(
                            s,
                            exporter,
                            types,
                            ty,
                            child_location(&location, i.to_string()),
                            generics,
                            false,
                            type_render_stack,
                        )?;
                        if i >= optional_from {
                            s.push_str(".optional()");
                        }
                    }
                    s.push_str("])");
                }
            }
        }
        Fields::Named(named) => s.push_str(&named_object(
            exporter,
            types,
            named,
            st.attributes
                .contains_key("serde:container:deny_unknown_fields"),
            &location,
            generics,
            type_render_stack,
            &[],
        )?),
    }

    Ok(())
}

/// Collect all declared keys before choosing a temporary name for `__proto__`. A later field or a sibling from a flattened object may already use `$proto`.
#[derive(Default)]
struct ObjectSchema {
    shape: String,
    /// `None` means this object has no `__proto__` field. For an optional field, an absent input must stay absent after the key is restored.
    proto_optional: Option<bool>,
    /// The longest run of leading dollar signs on any declared key. One more dollar sign puts the temporary key outside that set.
    reserved_prefix: usize,
}

impl ObjectSchema {
    fn insert(&mut self, name: &str, schema: &str, optional: bool) -> Result<(), RenderError> {
        if name == "__proto__" {
            self.proto_optional = Some(optional);
        }
        self.reserved_prefix = self
            .reserved_prefix
            .max(name.bytes().take_while(|&c| c == b'$').count());
        write!(self.shape, "\n\t{}: {schema},", sanitise_key(name))?;
        Ok(())
    }

    fn render(mut self, strict: bool) -> String {
        let constructor = if strict { "z.strictObject" } else { "z.object" };
        if !self.shape.is_empty() {
            self.shape.push('\n');
        }
        let shape = self.shape;
        let Some(optional) = self.proto_optional else {
            return format!("{constructor}({{{shape}}})");
        };
        // Zod skips __proto__ even when declared. Choose a slot outside the
        // declared key space and escape any input that could impersonate it.
        let slot = format!("{}proto", "$".repeat(self.reserved_prefix + 1));
        let absent = if optional {
            format!("if (!Object.hasOwn(value, \"{slot}\")) return rest; ")
        } else {
            String::new()
        };
        format!(
            r#"(() => {{
    const {{ ["__proto__"]: $property, ...$shape }} = {{{shape}}};
    return z.preprocess(
        (input) => typeof input === "object" && input !== null && !Array.isArray(input)
            ? Object.fromEntries(Object.entries(input).map(([key, value]) => [key === "__proto__" ? "{slot}" : key.startsWith("{slot}") ? "$" + key : key, value]))
            : input,
        {constructor}({{ ...$shape, {slot}: $property }}),
    ).transform((value) => {{
        const {{ {slot}: property, ...rest }} = value;
        {absent}return {{ ...rest, ["__proto__"]: property }};
    }});
}})()"#
        )
    }
}

fn named_object(
    exporter: &Zod,
    types: &Types,
    named: &NamedFields,
    strict: bool,
    location: &[Cow<'static, str>],
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
    allowed_object_keys: &[&str],
) -> Result<String, RenderError> {
    let mut object = ObjectSchema::default();
    for (name, field) in &named.fields {
        let Some(ty) = field.ty.as_ref() else {
            continue;
        };
        let mut value = String::new();
        datatype_with_inline_attr(
            &mut value,
            exporter,
            types,
            ty,
            child_location(location, name.to_string()),
            generics,
            false,
            type_render_stack,
        )?;
        value.push_str(optional_suffix(field));
        object.insert(name, &value, field.optional)?;
    }
    if strict {
        for &name in allowed_object_keys {
            if !named
                .fields
                .iter()
                .any(|(key, field)| field.ty.is_some() && key == name)
            {
                object.insert(name, "z.unknown().optional()", true)?;
            }
        }
    }
    Ok(object.render(strict))
}

fn object_field_keys(
    dt: &DataType,
    types: &Types,
    generics: &[(Generic, DataType)],
    visiting: &mut HashSet<NamedReference>,
) -> Option<HashSet<String>> {
    match dt {
        DataType::Struct(strct) => {
            object_field_keys_for_fields(&strct.fields, types, generics, visiting)
        }
        DataType::Intersection(parts) => {
            let mut keys = HashSet::new();
            for part in parts {
                keys.extend(object_field_keys(part, types, generics, visiting)?);
            }
            Some(keys)
        }
        DataType::Enum(enm) => {
            let mut keys = HashSet::new();
            for (_, variant) in enm.variants.iter().filter(|(_, variant)| !variant.skip) {
                keys.extend(object_field_keys_for_fields(
                    &variant.fields,
                    types,
                    generics,
                    visiting,
                )?);
            }
            Some(keys)
        }
        DataType::Reference(Reference::Named(reference)) => {
            if matches!(reference.inner, NamedReferenceType::Recursive(_))
                || !visiting.insert(reference.clone())
            {
                return None;
            }
            let result = (|| {
                let ty = named_reference_ty(types, reference).ok()?;
                let reference_generics = resolved_reference_generics(reference, generics).ok()?;
                object_field_keys(ty, types, &reference_generics, visiting)
            })();
            visiting.remove(reference);
            result
        }
        DataType::Generic(generic) => generics
            .iter()
            .find(|(candidate, _)| candidate == generic)
            .and_then(|(_, ty)| {
                (!matches!(ty, DataType::Generic(candidate) if candidate == generic))
                    .then(|| object_field_keys(ty, types, generics, visiting))
                    .flatten()
            }),
        _ => None,
    }
}

fn object_field_keys_for_fields(
    fields: &Fields,
    types: &Types,
    generics: &[(Generic, DataType)],
    visiting: &mut HashSet<NamedReference>,
) -> Option<HashSet<String>> {
    match fields {
        Fields::Named(named) => Some(
            named
                .fields
                .iter()
                .filter(|(_, field)| field.ty.is_some())
                .map(|(name, _)| name.to_string())
                .collect(),
        ),
        Fields::Unnamed(unnamed) => {
            let mut live = unnamed.fields.iter().filter_map(|field| field.ty.as_ref());
            let inner = live.next()?;
            if live.next().is_some() {
                return None;
            }
            object_field_keys(inner, types, generics, visiting)
        }
        Fields::Unit => Some(HashSet::new()),
    }
}

fn enum_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    e: &Enum,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
    allowed_object_keys: &[&str],
) -> Result<(), RenderError> {
    let optional_flatten_union = e
        .attributes
        .contains_key("specta_serde:optional_flatten_union");
    let entries = e
        .variants
        .iter()
        .filter(|(_, variant)| !variant.skip)
        .map(|(name, variant)| {
            let keys = optional_flatten_union.then(|| {
                object_field_keys_for_fields(&variant.fields, types, generics, &mut HashSet::new())
            });
            (name, variant, keys.flatten())
        })
        .collect::<Vec<_>>();
    let all_optional_flatten_keys = entries
        .iter()
        .filter_map(|(_, _, keys)| keys.as_ref())
        .flat_map(|keys| keys.iter().cloned())
        .collect::<HashSet<_>>();

    let variants = entries
        .into_iter()
        .map(
            |(name, variant, keys)| -> Result<Option<String>, RenderError> {
                let strict_object = e
                    .attributes
                    .contains_key("serde:container:deny_unknown_fields")
                    || variant.attributes.contains_key("specta:strict_object");
                let rendered = enum_variant_dt(
                    exporter,
                    types,
                    name.as_ref(),
                    variant,
                    strict_object,
                    child_location(&location, name.to_string()),
                    generics,
                    type_render_stack,
                    allowed_object_keys,
                )?;
                let Some(mut rendered) = rendered else {
                    return Ok(None);
                };

                if let Some(keys) = keys {
                    let mut missing = all_optional_flatten_keys
                        .difference(&keys)
                        .map(String::as_str)
                        .collect::<Vec<_>>();
                    missing.sort_unstable();
                    if !missing.is_empty() {
                        let mut object = ObjectSchema::default();
                        for key in missing {
                            object.insert(key, "z.never().exactOptional()", true)?;
                        }
                        write!(rendered, ".and({})", object.render(false))?;
                    }
                }

                Ok(Some(rendered))
            },
        )
        .collect::<Result<Vec<_>, _>>()?;

    let variants = variants.into_iter().flatten().collect::<Vec<_>>();

    if variants.is_empty() {
        s.push_str("z.never()");
        return Ok(());
    }

    let mut unique_variants = Vec::with_capacity(variants.len());
    for variant in variants {
        if !unique_variants.contains(&variant) {
            unique_variants.push(variant);
        }
    }
    let variants = unique_variants;

    if variants.len() == 1 {
        s.push_str(&variants[0]);
    } else {
        write!(s, "z.union([{}])", variants.join(", "))?;
    }

    Ok(())
}

// An alias exclusion means the key must be absent. With `.optional()`, Zod would accept `{ name: "Ada", display: undefined }` even though both spellings are present. Keep this distinction in sync with `typescript_alias_fields`.
fn optional_suffix(field: &Field) -> &'static str {
    if !field.optional {
        ""
    } else if alias_exclusion(field) {
        ".exactOptional()"
    } else {
        ".optional()"
    }
}

fn enum_variant_dt(
    exporter: &Zod,
    types: &Types,
    name: &str,
    variant: &Variant,
    strict_object: bool,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
    allowed_object_keys: &[&str],
) -> Result<Option<String>, RenderError> {
    match &variant.fields {
        Fields::Unit => Ok(Some(format!("z.literal(\"{}\")", escape_string(name)))),
        Fields::Named(named) => named_object(
            exporter,
            types,
            named,
            strict_object,
            &location,
            generics,
            type_render_stack,
            allowed_object_keys,
        )
        .map(Some),
        Fields::Unnamed(unnamed) => {
            let fields = unnamed
                .fields
                .iter()
                .filter_map(|field| field.ty.as_ref().map(|ty| (field, ty)))
                .collect::<Vec<_>>();

            Ok(match fields.as_slice() {
                [] => {
                    if unnamed.fields.is_empty() {
                        Some("z.tuple([])".to_string())
                    } else {
                        None
                    }
                }
                [(field, ty)] if unnamed.fields.len() == 1 => {
                    let mut out = String::new();
                    datatype_with_inline_attr(
                        &mut out,
                        exporter,
                        types,
                        ty,
                        location,
                        generics,
                        false,
                        type_render_stack,
                    )?;
                    Some(out)
                }
                fields => {
                    let mut optional_from = 0;
                    for (i, (field, _)) in fields.iter().enumerate() {
                        if !field.optional {
                            optional_from = i + 1;
                        }
                    }

                    let mut out = String::from("z.tuple([");
                    for (i, (_field, ty)) in fields.iter().enumerate() {
                        if i != 0 {
                            out.push_str(", ");
                        }
                        let mut item = String::new();
                        datatype_with_inline_attr(
                            &mut item,
                            exporter,
                            types,
                            ty,
                            child_location(&location, i.to_string()),
                            generics,
                            false,
                            type_render_stack,
                        )?;
                        out.push_str(&item);
                        if i >= optional_from {
                            out.push_str(".optional()");
                        }
                    }
                    out.push_str("])");
                    Some(out)
                }
            })
        }
    }
}

fn reference_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    r: &Reference,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    match r {
        Reference::Named(r) => {
            reference_named_dt(s, exporter, types, r, location, generics, type_render_stack)
        }
        Reference::Opaque(r) => reference_opaque_dt(s, r),
    }
}

// Check the target declaration even when rendering only a reference. Concrete arguments at this use site still require the generic factory that explicit mode cannot emit.
fn validate_declaration(exporter: &Zod, declaration: &NamedDataType) -> Result<(), RenderError> {
    if exporter.type_annotations == TypeAnnotations::Explicit && !declaration.generics.is_empty() {
        return Err(RenderError::UnsupportedGeneric(Box::new(
            declaration.clone(),
        )));
    }
    Ok(())
}

fn generic_dt(
    s: &mut String,
    exporter: &Zod,
    g: &Generic,
    map_key: bool,
) -> Result<(), RenderError> {
    if exporter.type_annotations == TypeAnnotations::Explicit {
        return Err(RenderError::UnboundGeneric(g.clone()));
    }
    if map_key {
        s.push_str(&map_key_generic_name(g.name()));
    } else {
        s.push_str(g.name());
    }
    Ok(())
}

fn reference_opaque_dt(s: &mut String, r: &OpaqueReference) -> Result<(), RenderError> {
    if let Some(def) = r.downcast_ref::<opaque::Define>() {
        s.push_str(&def.0);
        return Ok(());
    }
    if r.downcast_ref::<opaque::Any>().is_some() {
        s.push_str("z.any()");
        return Ok(());
    }
    if r.downcast_ref::<opaque::Unknown>().is_some() {
        s.push_str("z.unknown()");
        return Ok(());
    }
    if r.downcast_ref::<opaque::Never>().is_some() {
        s.push_str("z.never()");
        return Ok(());
    }

    Err(RenderError::unsupported_opaque_reference(r.clone()))
}

fn reference_named_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    r: &NamedReference,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), RenderError> {
    let ndt = types
        .get(r)
        .ok_or_else(|| RenderError::dangling_named_reference(r.clone()))?;
    if matches!(r.inner, NamedReferenceType::Inline { .. }) {
        let ty = named_reference_ty(types, r)?;
        let reference_generics = named_reference_generics(r)?;
        return datatype(
            s,
            exporter,
            types,
            ty,
            location,
            reference_generics,
            false,
            type_render_stack,
        );
    }

    // An inline use such as Vec<Tree> already carries its concrete body.
    // Only an emitted declaration would require a generic schema factory.
    validate_declaration(exporter, ndt)?;
    crate::references::track_nr(r);

    let schema_name = match exporter.layout {
        Layout::Namespaces => {
            let mut name = String::from("$s$");
            for segment in crate::zod::namespace_module_path(&ndt.module_path)
                .split('.')
                .filter(|segment| !segment.is_empty())
            {
                name.push('.');
                name.push_str(segment);
            }
            name.push('.');
            name.push_str(&schema_name(exporter, ndt, &ndt.name));
            name
        }
        Layout::FlatFile | Layout::ModulePrefixedName => {
            schema_name(exporter, ndt, &exported_type_name(exporter, ndt))
        }
        Layout::Files => {
            let current_module_path = crate::references::current_module_path().unwrap_or_default();
            let base = schema_name(exporter, ndt, &ndt.name);
            if ndt.module_path == current_module_path {
                base
            } else {
                format!("{}.{}", crate::zod::module_alias(&ndt.module_path), base)
            }
        }
    };

    let mut reference_expr = schema_name;
    let reference_generics = match &r.inner {
        NamedReferenceType::Recursive(recursive) => recursive.generics(),
        _ => named_reference_generics(r)?,
    };
    if !reference_generics.is_empty() {
        let scoped_generics = generics
            .iter()
            .filter(|(parent_generic, _)| {
                !reference_generics
                    .iter()
                    .any(|(child_generic, _)| child_generic == parent_generic)
            })
            .cloned()
            .collect::<Vec<_>>();

        let map_key_generics = named_map_key_parameters(ndt, types);
        let mut schema_arguments = Vec::new();
        for (generic, v) in reference_generics {
            let mut generic_schema = String::new();
            datatype(
                &mut generic_schema,
                exporter,
                types,
                v,
                vec![],
                &scoped_generics,
                false,
                type_render_stack,
            )?;
            schema_arguments.push(generic_schema);
            if map_key_generics.contains(generic.name().as_ref()) {
                let mut resolved_key = v.clone();
                substitute_generics(&mut resolved_key, &scoped_generics);
                map_keys::validate_map_key(
                    &resolved_key,
                    types,
                    format!("{}.<generic {} key>", ndt.name, generic.name()),
                )?;
                let mut key_schema = String::new();
                map_key_datatype(
                    &mut key_schema,
                    exporter,
                    types,
                    v,
                    vec![],
                    &scoped_generics,
                    type_render_stack,
                )?;
                schema_arguments.push(key_schema);
            }
        }
        reference_expr.push('(');
        reference_expr.push_str(&schema_arguments.join(", "));
        reference_expr.push(')');
    }

    // Declarations are sorted, so this reference may target a schema whose
    // initializer has not run yet. Laziness also handles recursive references.
    write!(s, "z.lazy(() => {reference_expr})")?;

    Ok(())
}

/// Use the declaration's parameters to distinguish constants from factories. A reference to `Page<User>` still calls the factory declared for `Page<T>`.
pub(crate) fn schema_name(exporter: &Zod, ndt: &NamedDataType, type_name: &str) -> String {
    if ndt.generics.is_empty() {
        exporter.schema_names.constant(type_name)
    } else {
        exporter.schema_names.function(type_name)
    }
}

pub(crate) fn exported_type_name(exporter: &Zod, ndt: &NamedDataType) -> Cow<'static, str> {
    match exporter.layout {
        Layout::Namespaces | Layout::FlatFile | Layout::Files => ndt.name.clone(),
        Layout::ModulePrefixedName => {
            // `module_path!()` keeps the `r#` prefix of a raw identifier, which
            // is not a valid TypeScript identifier.
            let mut s = ndt
                .module_path
                .split("::")
                .map(|segment| segment.strip_prefix("r#").unwrap_or(segment))
                .collect::<Vec<_>>()
                .join("_");
            if !s.is_empty() {
                s.push('_');
            }
            s.push_str(&ndt.name);
            Cow::Owned(s)
        }
    }
}

fn validate_type_name(name: &str, path: String) -> Result<(), RenderError> {
    if RESERVED_TYPE_NAMES.contains(&name) {
        return Err(RenderError::forbidden_name(path, name.to_string()));
    }

    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(RenderError::invalid_name(path, name.to_string()));
    };

    if !(first.is_alphabetic() || first == '_') {
        return Err(RenderError::invalid_name(path, name.to_string()));
    }
    if chars.any(|ch| !(ch.is_alphanumeric() || ch == '_')) {
        return Err(RenderError::invalid_name(path, name.to_string()));
    }

    Ok(())
}

fn sanitise_key(field_name: &str) -> String {
    if field_name == "__proto__" {
        // `__proto__: value` is prototype-setter syntax in JavaScript object
        // literals, so it must be emitted as a computed own property.
        "[\"__proto__\"]".to_string()
    } else if is_identifier(field_name) {
        field_name.to_string()
    } else {
        format!("\"{}\"", escape_string(field_name))
    }
}

fn child_location(
    location: &[Cow<'static, str>],
    child: impl Into<Cow<'static, str>>,
) -> Vec<Cow<'static, str>> {
    let mut location = location.to_vec();
    location.push(child.into());
    location
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };

    (first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '$')
}

fn escape_string(value: &str) -> Cow<'_, str> {
    if !value.chars().any(|ch| {
        ch == '"' || ch == '\\' || ch == '\u{2028}' || ch == '\u{2029}' || ch.is_control()
    }) {
        return Cow::Borrowed(value);
    }

    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str(r#"\""#),
            '\\' => escaped.push_str(r#"\\"#),
            '\n' => escaped.push_str(r#"\n"#),
            '\r' => escaped.push_str(r#"\r"#),
            '\t' => escaped.push_str(r#"\t"#),
            '\u{2028}' => escaped.push_str(r#"\u2028"#),
            '\u{2029}' => escaped.push_str(r#"\u2029"#),
            ch if ch.is_control() => push_unicode_escape(&mut escaped, ch),
            _ => escaped.push(ch),
        }
    }

    Cow::Owned(escaped)
}

fn push_unicode_escape(s: &mut String, ch: char) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let value = ch as u32;

    s.push_str(r#"\u"#);
    s.push(HEX[((value >> 12) & 0xF) as usize] as char);
    s.push(HEX[((value >> 8) & 0xF) as usize] as char);
    s.push(HEX[((value >> 4) & 0xF) as usize] as char);
    s.push(HEX[(value & 0xF) as usize] as char);
}

#[cfg(test)]
mod tests {
    use super::replace_typescript_code;

    #[test]
    fn typescript_alias_replacement_respects_tokens_and_literals() {
        assert_eq!(
            replace_typescript_code(
                r#"foo.Type | myfoo.Type | "foo.Type" /* foo.Type */"#,
                "foo.",
                "",
            ),
            r#"Type | myfoo.Type | "foo.Type" /* foo.Type */"#
        );
    }
}
