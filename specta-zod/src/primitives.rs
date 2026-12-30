//! Primitives provide building blocks for Specta-based libraries.
//!
//! These functions render an already formatted graph. Use [`Error::render_error`] to inspect the rejected type or reference. Pass the same [`Zod`] configuration when rendering a declaration and its references so the layout, schema names, and [`TypeAnnotations`] agree.

use std::{borrow::Cow, collections::HashSet, fmt::Write as _};

use specta::{
    Types,
    datatype::{
        DataType, Enum, Field, Fields, Generic, GenericDefinition, List, Map, NamedDataType,
        NamedFields, NamedReference, NamedReferenceType, OpaqueReference, Primitive, Reference,
        Refinement, Struct, Tuple, Variant,
    },
};
use specta_typescript::{
    Layout as TypescriptLayout, Typescript,
    primitives::{
        escape_typescript_string_literal as escape_string,
        validation::{self, Decimal, Position},
    },
};

use crate::{
    Error, GenericIssue, Layout, RenderError, TypeAnnotations, Zod,
    inputs::{self, InputTypes},
    opaque,
    render_error::Failure,
    reserved_names::RESERVED_TYPE_NAMES,
};

// Only earlier parameters are in scope while rendering a default. Add each parameter after its own bound and default, then restore the outer scope even if a later expression fails.
pub(crate) type TypeRenderStack = Vec<GenericDefinition>;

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
        &InputTypes::new(exporter.as_ref(), types),
        ndts,
        indent,
        &mut type_render_stack,
    )?;
    Ok(s)
}

pub(crate) fn export_internal<'a>(
    s: &mut String,
    exporter: &Zod,
    inputs: &InputTypes<'_>,
    ndts: impl Iterator<Item = &'a NamedDataType>,
    indent: &str,
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), Error> {
    for (index, ndt) in ndts.enumerate() {
        if index != 0 {
            s.push('\n');
        }
        export_single_internal(s, exporter, inputs, ndt, indent, type_render_stack)
            .map_err(|source| Error::rendering(inputs.source, ndt, source))?;
    }

    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Input,
    Output,
}

/// Both sides use the same TypeScript renderer. Only their view of the type graph and the treatment of validation metadata differ.
struct Companion<'a> {
    exporter: &'a Zod,
    types: &'a Types,
    side: Side,
}

impl Companion<'_> {
    fn parameters(&self, ndt: &mut NamedDataType) {
        for ty in ndt
            .generics
            .to_mut()
            .iter_mut()
            .flat_map(GenericDefinition::datatypes_mut)
        {
            self.datatype(ty, false);
        }
    }

    fn emit(
        &self,
        s: &mut String,
        typescript: &Typescript,
        ndt: &NamedDataType,
        indent: &str,
    ) -> Result<(), RenderError> {
        let types = self.types;
        let exporter = self.exporter;
        let mut alias_ndt = ndt.clone();
        self.parameters(&mut alias_ndt);
        if let Some(ty) = &mut alias_ndt.ty {
            self.datatype(ty, false);
        }
        let render_type_alias = || {
            specta_typescript::primitives::export(
                typescript,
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
        Ok(())
    }
}

/// A root namespace alias repeats its bounds and defaults. Use the same input or output view as the declaration, including Zod's symbol-based brand.
pub(crate) fn namespace_aliases(
    out: &mut String,
    exporter: &Zod,
    inputs: &InputTypes<'_>,
    ndt: &NamedDataType,
) -> Result<(), Error> {
    let mut emit = |side, types: &Types, declaration: &NamedDataType| {
        let mut alias = Cow::Borrowed(declaration);
        if declaration
            .generics
            .iter()
            .any(|p| p.datatypes().next().is_some())
        {
            Companion {
                exporter,
                types,
                side,
            }
            .parameters(alias.to_mut());
        }
        let rendered = specta_typescript::primitives::namespace_type_alias(types, &alias)
            .map_err(|err| Error::rendering(inputs.source, ndt, RenderError::from(err).into()))?;
        out.push_str(&rendered);
        Ok::<_, Error>(())
    };
    emit(Side::Output, inputs.source, ndt)?;
    if let Some(input) = inputs.input(ndt) {
        emit(Side::Input, &inputs.graph, &input)?;
    }
    Ok(())
}

fn export_single_internal(
    s: &mut String,
    exporter: &Zod,
    inputs: &InputTypes<'_>,
    ndt: &NamedDataType,
    indent: &str,
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), Failure> {
    let types = inputs.source;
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

    validate_declaration(exporter, types, ndt)?;
    let scope_start = type_render_stack.len();
    let result = (|| {
        let typescript = Typescript::default()
            .layout(match exporter.layout {
                Layout::Namespaces => TypescriptLayout::Namespaces,
                Layout::FlatFile => TypescriptLayout::FlatFile,
                Layout::ModulePrefixedName => TypescriptLayout::ModulePrefixedName,
                Layout::Files => TypescriptLayout::Files,
            })
            .object_declaration(exporter.object_declaration);
        Companion {
            exporter,
            types,
            side: Side::Output,
        }
        .emit(s, &typescript, ndt, indent)?;
        let input = inputs.input(ndt);
        if let Some(declaration) = input.as_deref() {
            Companion {
                exporter,
                types: &inputs.graph,
                side: Side::Input,
            }
            .emit(s, &typescript, declaration, indent)?;
        }
        let input_name = input
            .as_deref()
            .map(|declaration| exported_type_name(exporter, declaration))
            .unwrap_or_else(|| base_name.clone());
        let annotation = |parameters: &[GenericDefinition], source| {
            schema_type(
                &base_name,
                exporter.checked_factories.then_some(input_name.as_ref()),
                parameters,
                source,
            )
        };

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

            let output = annotation(&[], ParameterSource::Type);
            writeln!(
                s,
                "{indent}export const {schema_name}: {output} = {schema_expr};"
            )?;
            return Ok(());
        }

        let map_key_generics = validation::map_key_parameters(ndt, types);
        let has_defaults = ndt
            .generics
            .iter()
            .any(|parameter| parameter.default.is_some());
        let mut generic_params = Vec::with_capacity(ndt.generics.len());
        let mut fn_params = Vec::with_capacity(ndt.generics.len());
        let mut overload_params = Vec::with_capacity(ndt.generics.len());
        let mut first_default = None;
        for (index, generic) in ndt.generics.iter().enumerate() {
            let name = generic.name.as_ref();
            validate_type_name(name, format!("{name_path}.<generic {name}>"))?;

            let render_bound = |bound: &DataType,
                                source: ParameterSource|
             -> Result<String, RenderError> {
                let mut bound = bound.clone();
                // Bounds refer to earlier decoded values. For an overload implementation, only the value parameters are in scope.
                let bindings = type_render_stack
                    .iter()
                    .map(|parameter| {
                        (
                            parameter.reference(),
                            specta_typescript::define(source.projection(Side::Output, parameter))
                                .into(),
                        )
                    })
                    .collect::<Vec<_>>();
                bound.substitute_generics(&bindings);
                Companion {
                    exporter,
                    types,
                    side: Side::Output,
                }
                .datatype(&mut bound, false);
                Ok(specta_typescript::primitives::inline(
                    &typescript,
                    types,
                    &bound,
                )?)
            };
            // TypeScript cannot prove a dependent bound such as U extends T through two conditional z.output types. Infer a bounded output and its independent input directly from the supplied validator.
            let (mut generic_group, signature_type) = match generic.bound.as_deref() {
                Some(bound) => {
                    let bound = render_bound(bound, ParameterSource::Type)?;
                    let input = ParameterSource::Type.projection(Side::Input, generic);
                    (
                        vec![format!("{name} extends {bound}"), input.clone()],
                        format!("z.ZodType<{name}, {input}>"),
                    )
                }
                None => (vec![format!("{name} extends z.ZodType")], name.to_string()),
            };
            let parameter_type = match (has_defaults, generic.bound.as_deref()) {
                (true, Some(bound)) => format!(
                    "z.ZodType<{}>",
                    render_bound(bound, ParameterSource::Value)?
                ),
                (true, None) => "z.ZodType".to_owned(),
                (false, _) => signature_type.clone(),
            };
            let mut parameter = format!("{name}: {parameter_type}");
            let mut overload_group = vec![format!("{name}: {signature_type}")];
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
                write!(parameter, " = {default_schema}")?;
            }
            let mut fn_group = vec![parameter];
            if map_key_generics.contains(name) {
                let key_name = map_key_generic_name(name);
                // The key schema reads property names. Its input and output must agree with the corresponding sides of the value validator, even when it transforms a key.
                let key_constraint = if exporter.checked_factories {
                    let key_type = |side| {
                        specta_typescript::primitives::serialized_key_type(
                            &ParameterSource::Type.projection(side, generic),
                        )
                    };
                    format!(
                        "z.ZodType<{}, {}>",
                        key_type(Side::Output),
                        key_type(Side::Input)
                    )
                } else {
                    "z.ZodType<PropertyKey>".to_string()
                };
                generic_group.push(format!("{key_name} extends {key_constraint}"));
                overload_group.push(format!("{key_name}: {key_name}"));
                let key_type = match (has_defaults, exporter.checked_factories) {
                    (false, _) => key_name.as_str(),
                    (true, true) => "z.ZodType<string, string>",
                    (true, false) => "z.ZodType<PropertyKey>",
                };
                let mut key_parameter = format!("{key_name}: {key_type}");
                if let Some(default) = &generic.default {
                    validate_map_key(
                        default,
                        types,
                        vec![
                            name_path.clone().into(),
                            format!("<generic {name} default key>").into(),
                        ],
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
                    write!(key_parameter, " = {default_key_schema}")?;
                }
                fn_group.push(key_parameter);
            }
            generic_params.push(generic_group);
            fn_params.push(fn_group);
            overload_params.push(overload_group);
            type_render_stack.push(generic.clone());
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
                let output = annotation(&ndt.generics[..argument_count], ParameterSource::Type);
                let generics = if generics.is_empty() {
                    String::new()
                } else {
                    format!("<{generics}>")
                };
                writeln!(
                    s,
                    "{indent}export function {schema_name}{generics}({params}): {output};"
                )?;
            }
            let output = annotation(&ndt.generics, ParameterSource::Value);
            writeln!(
                s,
                "{indent}export function {schema_name}({}): {output} {{\n{indent}\treturn {schema_expr};\n{indent}}}",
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
            let annotation = if exporter.checked_factories {
                let output = annotation(&ndt.generics, ParameterSource::Type);
                format!(": {output}")
            } else {
                String::new()
            };
            writeln!(
                s,
                "{indent}export const {schema_name} = <{generic_params}>({fn_params}){annotation} => {schema_expr};"
            )?;
        }

        Ok(())
    })();

    type_render_stack.truncate(scope_start);
    result
}

/// Overload signatures can name each schema type. The implementation receives values with defaults and has to refer to their types through `typeof`.
#[derive(Clone, Copy)]
enum ParameterSource {
    Type,
    Value,
}

impl ParameterSource {
    fn projection(self, side: Side, parameter: &GenericDefinition) -> String {
        let name = &parameter.name;
        if matches!(self, Self::Type) && parameter.bound.is_some() {
            return match side {
                Side::Input => format!("$input${name}"),
                Side::Output => name.to_string(),
            };
        }
        let prefix = match self {
            Self::Type => "",
            Self::Value => "typeof ",
        };
        let projection = match side {
            Side::Input => "input",
            Side::Output => "output",
        };
        format!("z.{projection}<{prefix}{name}>")
    }
}

fn schema_type(
    output: &str,
    input: Option<&str>,
    parameters: &[GenericDefinition],
    source: ParameterSource,
) -> String {
    let specialize = |name: &str, side| {
        if parameters.is_empty() {
            return name.to_owned();
        }
        let arguments = parameters
            .iter()
            .map(|parameter| source.projection(side, parameter))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{name}<{arguments}>")
    };
    let output = specialize(output, Side::Output);
    match input {
        Some(name) => format!("z.ZodType<{output}, {}>", specialize(name, Side::Input)),
        None => format!("z.ZodType<{output}>"),
    }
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
        resolved.substitute_generics(&resolved_reference_generics(types, reference, &[]).ok()?);

        loop {
            match &resolved {
                DataType::Struct(strct) => {
                    if !matches!(strct.refinement(), Ok(None)) {
                        break;
                    }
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

impl Companion<'_> {
    fn datatype(&self, dt: &mut DataType, map_key: bool) {
        let types = self.types;
        match dt {
            DataType::Primitive(_) => {}
            DataType::Generic(generic) if map_key => {
                *dt = DataType::Reference(specta_typescript::primitives::serialized_generic_key(
                    generic,
                ));
            }
            DataType::Generic(_) => {}
            DataType::List(list) => self.datatype(&mut list.ty, map_key),
            DataType::Map(map) => {
                if contains_zod_define(map.key_ty(), types, &[], &mut Vec::new()) {
                    *map.key_ty_mut() = DataType::Reference(specta_typescript::define("string"));
                } else {
                    self.datatype(map.key_ty_mut(), true);
                }
                self.datatype(map.value_ty_mut(), false);
            }
            DataType::Nullable(inner) => self.datatype(inner, map_key),
            DataType::Struct(strct) => {
                if let Ok(Some((Refinement::Brand(label), payload))) = strct.refinement() {
                    // Zod brands use a unique symbol. A structural `__brand` property would claim a different type from the one returned by .brand().
                    let mut payload = payload.clone();
                    self.datatype(&mut payload, map_key);
                    if self.side == Side::Input {
                        *dt = payload;
                        return;
                    }
                    let brand = specta_typescript::define(format!(
                        "z.$brand<\"{}\">",
                        escape_string(label)
                    ));
                    *dt = DataType::Intersection(vec![payload, brand.into()]);
                } else {
                    self.fields(&mut strct.fields);
                }
            }
            DataType::Enum(enm) => enm
                .variants
                .iter_mut()
                .for_each(|(_, variant)| self.fields(&mut variant.fields)),
            DataType::Tuple(tuple) => tuple
                .elements
                .iter_mut()
                .for_each(|dt| self.datatype(dt, map_key)),
            DataType::Intersection(types_) => {
                types_.iter_mut().for_each(|dt| self.datatype(dt, map_key))
            }
            DataType::Reference(Reference::Named(reference)) => {
                if map_key
                    && let Some(mut resolved) =
                        resolved_typescript_map_key_alias(reference, types, &mut HashSet::new())
                {
                    self.datatype(&mut resolved, true);
                    *dt = resolved;
                    return;
                }

                if let NamedReferenceType::Inline { dt, .. } = &mut reference.inner {
                    self.datatype(dt, map_key);
                } else {
                    // A named recursive schema can close the cycle lazily. Its companion needs the same named reference and concrete arguments. Keep the original diagnostic cycle when there is no exportable declaration.
                    if self.exporter.checked_factories
                        && matches!(reference.inner, NamedReferenceType::Recursive(_))
                        && types
                            .get(reference)
                            .is_some_and(|target| target.ty.is_some())
                    {
                        *reference = reference.with_generics(reference.generics().to_vec());
                    }
                    for argument in reference.arguments_mut() {
                        self.datatype(argument, map_key);
                    }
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
}

fn alias_exclusion(field: &Field) -> bool {
    field
        .attributes
        .contains_key("specta_serde:alias_exclusion")
}

// A parameter can be required here and optional elsewhere in the same declaration. Follow transparent wrappers, but stop at the first container that provides its own presence check. Array elements and object fields have independent omission rules.
fn required_parameter<'a>(
    exporter: &Zod,
    field: &Field,
    mut ty: &'a DataType,
) -> Option<(&'a Generic, bool)> {
    if !exporter.checked_factories || field.optional {
        return None;
    }
    let mut nullable = false;
    loop {
        match ty {
            DataType::Generic(parameter) => return Some((parameter, nullable)),
            DataType::Nullable(inner) => {
                nullable = true;
                ty = inner;
            }
            DataType::Struct(st)
                if let Fields::Unnamed(fields) = &st.fields
                    && let [inner] = fields.fields.as_slice() =>
            {
                ty = inner.ty.as_ref()?
            }
            DataType::Reference(Reference::Named(r))
                if let NamedReferenceType::Inline { dt, .. } = &r.inner =>
            {
                ty = dt
            }
            _ => return None,
        }
    }
}

impl Companion<'_> {
    fn fields(&self, fields: &mut Fields) {
        match fields {
            Fields::Unit => {}
            Fields::Unnamed(fields) => fields
                .fields
                .iter_mut()
                .filter_map(|field| field.ty.as_mut())
                .for_each(|dt| self.datatype(dt, false)),
            Fields::Named(fields) => {
                for (_, field) in &mut fields.fields {
                    let Some(mut dt) = field.ty.take() else {
                        continue;
                    };
                    if let Some((parameter, _)) = required_parameter(self.exporter, field, &dt) {
                        let present = specta_typescript::define(format!(
                            "Exclude<{}, undefined>",
                            parameter.name()
                        ));
                        let binding = (parameter.clone(), present.into());
                        dt.substitute_generics(&[binding]);
                    }
                    self.datatype(&mut dt, false);
                    // Zod preserves an explicitly supplied undefined on ordinary optional keys.
                    // An excluded alias must be absent even when its value would be undefined.
                    if field.optional && !alias_exclusion(field) {
                        let mut union = Enum::default();
                        for ty in [dt, specta_typescript::define("undefined").into()] {
                            union.variants.push((
                                "".into(),
                                Variant::unnamed().field(Field::new(ty)).build(),
                            ));
                        }
                        dt = union.into();
                    }
                    field.ty = Some(dt);
                }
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
                    && contains_zod_define(dt, types, &[], stack)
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
                let Ok(reference_generics) =
                    resolved_reference_generics(types, reference, generics)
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

fn datatype_with_inline_attr(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    dt: &DataType,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    inline: bool,
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), Failure> {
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
) -> Result<(), Failure> {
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
                child_location(&location, "<nullable>"),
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
                        validate_reference(exporter, types, named, type_render_stack, &location)?;
                        let mut ty = named_reference_ty(types, named)?.clone();
                        ty.substitute_generics(&resolved_reference_generics(
                            types, named, generics,
                        )?);
                        datatype(
                            s,
                            exporter,
                            types,
                            &ty,
                            location,
                            &[],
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
        DataType::Generic(g) => generic_dt(s, exporter, g, false, type_render_stack, location)?,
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
                        }
                        .into());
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
        member.substitute_generics(&resolved_reference_generics(types, reference, generics)?);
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
        f16 => "z.number().min(-65504).max(65504).nullable()",
        f32 => "z.number().min(-3.4028235e38).max(3.4028235e38).nullable()",
        f64 => "z.number().nullable()",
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
) -> Result<(), Failure> {
    l.validate_scalar_equality()
        .map_err(|source| RenderError::InvalidRefinement {
            path: location.clone(),
            source,
        })?;
    let mut dt = String::new();
    datatype(
        &mut dt,
        exporter,
        types,
        &l.ty,
        child_location(&location, "<list_item>"),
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
    if l.unique {
        write!(s, ".refine({})", validation::UNIQUE)?;
    }

    Ok(())
}

fn validate_map_key(
    key: &DataType,
    types: &Types,
    mut path: Vec<Cow<'static, str>>,
) -> Result<(), Failure> {
    specta_typescript::primitives::validate_json_map_key(key, types, |r| {
        r.downcast_ref::<opaque::Define>().is_some()
    })
    .map_err(|reason| {
        path.extend(reason.variants.iter().cloned());
        if let crate::MapKeyIssue::Dangling(reference) = &reason.issue {
            return Failure::at(RenderError::DanglingNamedReference(reference.clone()), path);
        }
        RenderError::InvalidMapKey { path, reason }.into()
    })
}

fn map_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    m: &Map,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), Failure> {
    let mut resolved_key = m.key_ty().clone();
    resolved_key.substitute_generics(generics);
    validate_map_key(&resolved_key, types, child_location(&location, "<key>"))?;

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
        DataType::Struct(strct)
            if matches!(strct.refinement(), Ok(Some((Refinement::Literal(_), _)))) =>
        {
            true
        }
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
                resolved_reference_generics(types, reference, generics)
                    .is_ok_and(|generics| map_key_is_finite(dt, types, &generics))
            }),
        DataType::Generic(generic) => {
            match generics.iter().find(|(candidate, _)| candidate == generic) {
                Some((_, dt)) if !matches!(dt, DataType::Generic(candidate) if candidate == generic) => {
                    map_key_is_finite(dt, types, &[])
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
) -> Result<(), Failure> {
    match dt {
        DataType::Primitive(Primitive::str) => s.push_str(STR_SCHEMA),
        DataType::Primitive(Primitive::char) => s.push_str(CHAR_SCHEMA),
        DataType::Primitive(Primitive::bool) => s.push_str(r#"z.enum(["true", "false"])"#),
        DataType::Primitive(p) if p.integer_limits().is_some() => {
            decimal_schema(s, *p, &location, exporter.checked_factories)?;
        }
        DataType::Primitive(p @ (Primitive::isize | Primitive::usize)) => {
            return Err(RenderError::bigint_forbidden(*p, location).into());
        }
        DataType::Primitive(Primitive::f16 | Primitive::f32 | Primitive::f64) => {
            s.push_str(
                r"z.string().regex(/^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?$/).refine((value) => Number.isFinite(Number(value)))",
            )
        }
        DataType::Struct(strct) => {
            if let Some((rule, payload)) = refined_payload(strct, &location)? {
                return render_refinement(s, rule, payload, &location, Position::Key, |s| {
                    map_key_datatype(s, exporter, types, payload, location.clone(), generics, type_render_stack)
                });
            }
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
            validate_reference(exporter, types, reference, type_render_stack, &location)?;
            let ty = named_reference_ty(types, reference)?;
            let reference_generics = resolved_reference_generics(types, reference, generics)?;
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
                    &[],
                    type_render_stack,
                )?;
            } else {
                generic_dt(s, exporter, generic, true, type_render_stack, location)?;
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
    types: &Types,
    reference: &NamedReference,
    outer_generics: &[(Generic, DataType)],
) -> Result<Vec<(Generic, DataType)>, RenderError> {
    if matches!(reference.inner, NamedReferenceType::Inline { .. }) {
        return Ok(outer_generics.to_vec());
    }
    let declaration = types
        .get(reference)
        .ok_or_else(|| RenderError::dangling_named_reference(reference.clone()))?;
    Ok(declaration.bind_generics(reference.generics(), outer_generics))
}

fn tuple_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    t: &Tuple,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), Failure> {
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

fn refined_payload<'a>(
    st: &'a Struct,
    path: &[Cow<'static, str>],
) -> Result<Option<(&'a Refinement, &'a DataType)>, RenderError> {
    st.refinement()
        .map_err(|source| RenderError::InvalidRefinement {
            path: path.to_vec(),
            source,
        })
}

/// Keep the syntax and width checks separate so a Zod issue identifies the failed condition.
fn decimal_schema(
    s: &mut String,
    width: Primitive,
    path: &[Cow<'static, str>],
    numeric_key: bool,
) -> Result<(), RenderError> {
    let Decimal {
        syntax,
        within_limits,
    } = Decimal::try_from(width).map_err(|source| RenderError::InvalidRefinement {
        path: path.to_vec(),
        source,
    })?;
    if numeric_key
        && width
            .integer_limits()
            .is_some_and(|(_, max)| u32::try_from(max).is_ok())
    {
        // The factory promises a key of type `${number}`. A string regex alone would infer every string. Keep wide integers and decimal string values lexical throughout.
        write!(
            s,
            "z.templateLiteral([z.int()]).refine((value) => {syntax}.test(value))"
        )?;
    } else {
        write!(s, "z.string().regex({syntax})")?;
    }
    write!(s, ".refine((value) => {within_limits})")?;
    Ok(())
}

/// Render the payload at its use site. For example, the same `NonZeroU16` validates a number in an array and a decimal property name in a record.
fn render_refinement(
    s: &mut String,
    rule: &Refinement,
    payload: &DataType,
    path: &[Cow<'static, str>],
    position: Position,
    render_payload: impl FnOnce(&mut String) -> Result<(), Failure>,
) -> Result<(), Failure> {
    match rule {
        Refinement::Literal(value) => {
            let literal = position.literal(value);
            write!(s, "z.literal({literal})")?;
        }
        Refinement::Decimal(width) => {
            if matches!(payload, DataType::Primitive(Primitive::str)) {
                decimal_schema(s, *width, path, false)?;
            } else {
                // A text length or another inner rule still applies to the digits.
                s.push_str("z.intersection(");
                render_payload(s)?;
                s.push_str(", ");
                decimal_schema(s, *width, path, false)?;
                s.push(')');
            }
        }
        Refinement::NonZero => {
            render_payload(s)?;
            write!(s, ".refine((value) => {} !== 0)", position.number())?;
        }
        Refinement::Number { min, max } => {
            if position == Position::Value
                && !matches!(payload, DataType::Primitive(p) if p.integer_limits().is_some())
            {
                // A JSON float permits a null sentinel even through a newtype. Check for a finite number before comparisons can coerce null to zero. Keep the original width limits and any nested predicates.
                s.push_str("z.intersection(z.number(), ");
                render_payload(s)?;
                s.push(')');
            } else {
                render_payload(s)?;
            }
            for condition in position.bounds(*min, *max) {
                write!(s, ".refine((value) => {condition})")?;
            }
        }
        Refinement::Text { min, max, .. } | Refinement::Cardinality { min, max } => {
            render_payload(s)?;
            let unit = match rule {
                Refinement::Text { unit, .. } => Some(*unit),
                _ => None,
            };
            write!(
                s,
                ".refine((value) => {})",
                validation::length(unit, *min, *max)
            )?;
        }
        Refinement::Unique => {
            render_payload(s)?;
            if !matches!(payload, DataType::List(list) if list.unique) {
                write!(s, ".refine({})", validation::UNIQUE)?;
            }
        }
        Refinement::Brand(label) => {
            render_payload(s)?;
            write!(s, ".brand<\"{}\">()", escape_string(label))?;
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
) -> Result<(), Failure> {
    if let Some((rule, payload)) = refined_payload(st, &location)? {
        return render_refinement(s, rule, payload, &location, Position::Value, |s| {
            datatype(
                s,
                exporter,
                types,
                payload,
                location.clone(),
                generics,
                false,
                type_render_stack,
            )
        });
    }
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
) -> Result<String, Failure> {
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
        if let Some((parameter, accepts_null)) = required_parameter(exporter, field, ty) {
            // `.nonoptional()` checks the result of the inner schema. A default or transform can turn an absent input into a valid result before that check. Reject the absent input first, then run the caller's validator exactly once.
            let nullable = if accepts_null { " | null" } else { "" };
            value = format!(
                "z.preprocess((input: Exclude<z.input<typeof {}>, undefined>{nullable}, ctx) => {{ if (input === undefined) {{ ctx.addIssue({{ code: \"custom\", message: \"Required field\" }}); return z.NEVER; }} return input; }}, {value}).nonoptional()",
                parameter.name()
            );
        } else {
            value.push_str(optional_suffix(field));
        }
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
                let reference_generics =
                    resolved_reference_generics(types, reference, generics).ok()?;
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
                    .then(|| object_field_keys(ty, types, &[], visiting))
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
) -> Result<(), Failure> {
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

    // The semantic renderer and the validator must choose the same branch. Only plain objects can expose Zod's discriminator metadata. Intersections, alias exclusion checks, and overlapping untagged shapes keep their ordered union.
    let discriminator = if exporter.checked_factories && !optional_flatten_union && entries.iter().all(|(_, variant, _)| {
        matches!(&variant.fields, Fields::Named(fields) if fields.fields.iter().all(|(key, _)| key != "__proto__"))
    }) {
        specta_typescript::semantic::discriminator(entries.iter().map(|(_, variant, _)| *variant))
    } else {
        None
    };
    let variants = entries
        .into_iter()
        .map(|(name, variant, keys)| -> Result<Option<String>, Failure> {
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
        })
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

    if let [variant] = variants.as_slice() {
        s.push_str(variant);
    } else if let Some((key, _)) = discriminator {
        write!(
            s,
            "z.discriminatedUnion(\"{}\", [{}])",
            escape_string(&key),
            variants.join(", ")
        )?;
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
) -> Result<Option<String>, Failure> {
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
) -> Result<(), Failure> {
    match r {
        Reference::Named(r) => {
            reference_named_dt(s, exporter, types, r, location, generics, type_render_stack)
        }
        Reference::Opaque(r) => reference_opaque_dt(s, exporter, r, location),
    }
}

// Check the target declaration even when rendering only a reference. Supplying all arguments at this use site still requires a factory in the module that owns the declaration.
fn validate_declaration(
    exporter: &Zod,
    types: &Types,
    declaration: &NamedDataType,
) -> Result<(), RenderError> {
    if exporter.checked_factories {
        return validate_parameters(types, declaration);
    }
    if exporter.type_annotations == TypeAnnotations::Explicit && !declaration.generics.is_empty() {
        return Err(RenderError::UnsupportedGeneric(Box::new(
            declaration.clone(),
        )));
    }
    Ok(())
}

fn validate_parameters(types: &Types, declaration: &NamedDataType) -> Result<(), RenderError> {
    let mut seen = HashSet::new();
    let mut has_default = false;
    for (index, parameter) in declaration.generics.iter().enumerate() {
        let reject = |issue| RenderError::InvalidGeneric {
            declaration: Box::new(declaration.clone()),
            reference: None,
            issue: Box::new(issue),
            path: vec![declaration.name.clone(), parameter.name.clone()],
        };
        if seen.contains(&parameter.name) {
            return Err(reject(GenericIssue::Duplicate(parameter.reference())));
        }
        if has_default && parameter.default.is_none() {
            return Err(reject(GenericIssue::RequiredAfterDefault(
                parameter.reference(),
            )));
        }
        for ty in parameter.datatypes() {
            let mut missing = None;
            inputs::visit(ty, &mut |node| {
                if let DataType::Generic(generic) = node
                    && !seen.contains(generic.name())
                {
                    missing.get_or_insert_with(|| generic.clone());
                }
            });
            if let Some(dependency) = missing {
                return Err(reject(GenericIssue::OutOfScope {
                    parameter: parameter.reference(),
                    dependency,
                }));
            }
        }
        if let Some(bound) = &parameter.bound {
            // A structural bound checks what a schema returns. TypeScript can prove a literal or brand, but `number` provides no evidence that a validator excludes zero.
            if !structural_bound(types, bound) {
                return Err(reject(GenericIssue::UnsupportedBound {
                    parameter: parameter.reference(),
                    bound: bound.clone(),
                }));
            }
            if let Some(default) = &parameter.default
                && !satisfies_bound(
                    types,
                    &declaration.generics[..index],
                    bound,
                    default,
                    &mut HashSet::new(),
                )
            {
                return Err(reject(GenericIssue::Bound {
                    parameter: parameter.reference(),
                    bound: bound.clone(),
                    argument: Box::new(default.clone()),
                }));
            }
        }
        has_default |= parameter.default.is_some();
        seen.insert(&parameter.name);
    }
    Ok(())
}

// A referenced newtype may be the only place a bound carries a predicate. Inspect each declaration once, including the argument expressions at its use sites. Walking the bodies iteratively also terminates for mutually recursive records.
fn structural_bound<'a>(types: &'a Types, bound: &'a DataType) -> bool {
    let mut pending = vec![bound];
    let mut visited = HashSet::new();
    while let Some(ty) = pending.pop() {
        let mut valid = true;
        inputs::visit(ty, &mut |node| match node {
            DataType::Struct(st) => {
                valid &= matches!(
                    st.refinement(),
                    Ok(None | Some((Refinement::Literal(_) | Refinement::Brand(_), _)))
                );
            }
            DataType::List(list) => valid &= !list.unique,
            DataType::Reference(Reference::Opaque(_)) => valid = false,
            DataType::Reference(Reference::Named(handle))
                if !matches!(handle.inner, NamedReferenceType::Inline { .. })
                    && visited.insert(handle.with_generics(Vec::new()))
                    && let Some(body) = types.get(handle).and_then(|ndt| ndt.ty.as_ref()) =>
            {
                pending.push(body);
            }
            _ => {}
        });
        if !valid {
            return false;
        }
    }
    true
}

/// An inline use such as `Vec<Tree>` already carries its concrete body. All other uses, including map keys, must agree with the declaration even if this fragment never emits the factory.
fn validate_reference<'a>(
    exporter: &Zod,
    types: &'a Types,
    reference: &NamedReference,
    scope: &[GenericDefinition],
    path: &[Cow<'static, str>],
) -> Result<&'a NamedDataType, Failure> {
    let declaration = types.get(reference).ok_or_else(|| {
        Failure::at(
            RenderError::dangling_named_reference(reference.clone()),
            path.to_vec(),
        )
    })?;
    if !matches!(reference.inner, NamedReferenceType::Inline { .. }) {
        validate_declaration(exporter, types, declaration)
            .map_err(|source| Failure::at(source, path.to_vec()))?;
        if exporter.checked_factories {
            validate_arguments(
                types,
                declaration,
                reference,
                reference.generics(),
                scope,
                path,
            )?;
        }
    }
    Ok(declaration)
}

/// A factory is positional even if two supplied schemas have the same output. Do not zip past a missing argument, or silently turn an unknown slot into a TypeScript `unknown`.
fn validate_arguments(
    types: &Types,
    declaration: &NamedDataType,
    reference: &NamedReference,
    arguments: &[(Generic, DataType)],
    scope: &[GenericDefinition],
    path: &[Cow<'static, str>],
) -> Result<(), RenderError> {
    let reject = |issue| RenderError::InvalidGeneric {
        declaration: Box::new(declaration.clone()),
        reference: Some(Box::new(reference.clone())),
        issue: Box::new(issue),
        path: path.to_vec(),
    };
    let mut bindings = Vec::new();
    for (index, parameter) in declaration.generics.iter().enumerate() {
        let value = match arguments.get(index) {
            Some((actual, _)) if actual.name() != &parameter.name => {
                return Err(reject(GenericIssue::WrongPosition {
                    expected: parameter.reference(),
                    actual: actual.clone(),
                }));
            }
            Some((_, value)) => value.clone(),
            None => {
                let Some(mut default) = parameter.default.clone() else {
                    return Err(reject(GenericIssue::Missing(parameter.reference())));
                };
                default.substitute_generics(&bindings);
                default
            }
        };
        if let Some(mut bound) = parameter.bound.clone() {
            bound.substitute_generics(&bindings);
            if !satisfies_bound(types, scope, &bound, &value, &mut HashSet::new()) {
                return Err(reject(GenericIssue::Bound {
                    parameter: parameter.reference(),
                    bound,
                    argument: Box::new(value),
                }));
            }
        }
        bindings.push((parameter.reference(), value));
    }
    if let Some((extra, _)) = arguments.get(declaration.generics.len()) {
        return Err(reject(GenericIssue::Unexpected(extra.clone())));
    }
    Ok(())
}

// Bounds describe the minimum output shape. A record can carry more fields, while an optional field cannot satisfy a required one. Do not infer a structural bound from the name of a Rust trait or type parameter.
fn satisfies_bound(
    types: &Types,
    scope: &[GenericDefinition],
    bound: &DataType,
    value: &DataType,
    active: &mut HashSet<NamedReference>,
) -> bool {
    if bound == value {
        return true;
    }
    let mut resolve = |reference: &NamedReference, target: &DataType, is_bound: bool| {
        let key = reference.with_generics(Vec::new());
        if !active.insert(key.clone()) {
            return false;
        }
        let result = named_reference_ty(types, reference).is_ok_and(|body| {
            let mut body = body.clone();
            let Ok(bindings) = resolved_reference_generics(types, reference, &[]) else {
                return false;
            };
            body.substitute_generics(&bindings);
            if is_bound {
                satisfies_bound(types, scope, &body, target, active)
            } else {
                satisfies_bound(types, scope, target, &body, active)
            }
        });
        active.remove(&key);
        result
    };
    match (bound, value) {
        (DataType::Reference(Reference::Named(r)), _) => resolve(r, value, true),
        (_, DataType::Reference(Reference::Named(r))) => resolve(r, bound, false),
        (_, DataType::Generic(g)) => scope
            .iter()
            .enumerate()
            .find(|(_, parameter)| &parameter.name == g.name())
            .is_some_and(|(index, parameter)| {
                parameter.bound.as_deref().is_some_and(|ty| {
                    satisfies_bound(
                        types,
                        scope.get(..index).unwrap_or_default(),
                        bound,
                        ty,
                        active,
                    )
                })
            }),
        (_, DataType::Struct(st)) if let Ok(Some((_, inner))) = st.refinement() => {
            satisfies_bound(types, scope, bound, inner, active)
        }
        (DataType::Struct(expected), DataType::Struct(actual)) => {
            let (Fields::Named(required), Fields::Named(supplied)) =
                (&expected.fields, &actual.fields)
            else {
                return false;
            };
            required.fields.iter().all(|(key, field)| {
                let Some(expected) = &field.ty else {
                    return true;
                };
                let Some((_, actual)) = supplied.fields.iter().find(|(name, _)| name == key) else {
                    return field.optional;
                };
                (field.optional || !actual.optional)
                    && actual
                        .ty
                        .as_ref()
                        .is_some_and(|ty| satisfies_bound(types, scope, expected, ty, active))
            })
        }
        (DataType::List(expected), DataType::List(actual)) => {
            (expected.length.is_none() || expected.length == actual.length)
                && (!expected.unique || actual.unique)
                && satisfies_bound(types, scope, &expected.ty, &actual.ty, active)
        }
        (DataType::Nullable(expected), DataType::Nullable(actual)) => {
            satisfies_bound(types, scope, expected, actual, active)
        }
        (DataType::Nullable(expected), _) => satisfies_bound(types, scope, expected, value, active),
        _ => false,
    }
}

fn generic_dt(
    s: &mut String,
    exporter: &Zod,
    g: &Generic,
    map_key: bool,
    scope: &[GenericDefinition],
    path: Vec<Cow<'static, str>>,
) -> Result<(), Failure> {
    if (exporter.checked_factories && !scope.iter().any(|parameter| parameter.name == *g.name()))
        || (!exporter.checked_factories && exporter.type_annotations == TypeAnnotations::Explicit)
    {
        return Err(Failure::at(RenderError::UnboundGeneric(g.clone()), path));
    }
    if map_key {
        s.push_str(&map_key_generic_name(g.name()));
    } else {
        s.push_str(g.name());
    }
    Ok(())
}

fn reference_opaque_dt(
    s: &mut String,
    exporter: &Zod,
    r: &OpaqueReference,
    location: Vec<Cow<'static, str>>,
) -> Result<(), Failure> {
    if exporter.checked_factories
        && (r.downcast_ref::<opaque::Define>().is_some()
            || r.downcast_ref::<opaque::Any>().is_some())
    {
        return Err(RenderError::UnverifiableSchema {
            reference: r.clone(),
            path: location,
        }
        .into());
    }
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

    Err(Failure::at(
        RenderError::unsupported_opaque_reference(r.clone()),
        location,
    ))
}

fn reference_named_dt(
    s: &mut String,
    exporter: &Zod,
    types: &Types,
    r: &NamedReference,
    location: Vec<Cow<'static, str>>,
    generics: &[(Generic, DataType)],
    type_render_stack: &mut TypeRenderStack,
) -> Result<(), Failure> {
    let ndt = validate_reference(exporter, types, r, type_render_stack, &location)?;
    if matches!(r.inner, NamedReferenceType::Inline { .. }) {
        let ty = named_reference_ty(types, r)?;
        return datatype(
            s,
            exporter,
            types,
            ty,
            location,
            generics,
            false,
            type_render_stack,
        );
    }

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
    let reference_generics = r.generics();
    if !reference_generics.is_empty() || !ndt.generics.is_empty() {
        let scoped_generics = generics
            .iter()
            .filter(|(parent_generic, _)| {
                !reference_generics
                    .iter()
                    .any(|(child_generic, _)| child_generic == parent_generic)
            })
            .cloned()
            .collect::<Vec<_>>();

        let map_key_generics = validation::map_key_parameters(ndt, types);
        let mut schema_arguments = Vec::new();
        for (generic, v) in reference_generics {
            let mut generic_schema = String::new();
            datatype(
                &mut generic_schema,
                exporter,
                types,
                v,
                child_location(&location, format!("<generic {}>", generic.name())),
                &scoped_generics,
                false,
                type_render_stack,
            )?;
            schema_arguments.push(generic_schema);
            if map_key_generics.contains(generic.name().as_ref()) {
                let mut resolved_key = v.clone();
                resolved_key.substitute_generics(&scoped_generics);
                validate_map_key(
                    &resolved_key,
                    types,
                    child_location(&location, format!("<generic {} key>", generic.name())),
                )?;
                let mut key_schema = String::new();
                map_key_datatype(
                    &mut key_schema,
                    exporter,
                    types,
                    v,
                    child_location(&location, format!("<generic {} key>", generic.name())),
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
