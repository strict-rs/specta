//! Generate the private types needed to infer a recursive schema or a default argument.
//!
//! TypeScript checks the actual Effect expressions. Inferring a second copy of their shape in Rust would also have to reproduce every change that a codec makes to its input, output, and services.

use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    fmt::{self, Write as _},
    ptr,
};

use specta::{
    Types,
    datatype::{Generic, NamedDataType},
};
use specta_typescript::primitives::validation::{self, Position};

use super::{indent_continuations, map_key_generic_name, map_key_generic_value};

/// A key schema has its own position even when it describes the same Rust parameter as a value schema.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Parameter {
    pub(super) generic: Generic,
    pub(super) position: Position,
}

impl Parameter {
    pub(super) fn for_declaration(types: &Types, declaration: &NamedDataType) -> Vec<Self> {
        let keys = validation::map_key_parameters(declaration, types);
        let mut parameters = Vec::new();
        for generic in declaration.generics.iter() {
            parameters.push(Self {
                generic: generic.reference(),
                position: Position::Value,
            });
            if keys.contains(generic.name.as_ref()) {
                parameters.push(Self {
                    generic: generic.reference(),
                    position: Position::Key,
                });
            }
        }
        parameters
    }

    fn name(&self) -> String {
        match self.position {
            Position::Value => self.generic.name().to_string(),
            Position::Key => map_key_generic_name(self.generic.name()),
        }
    }

    fn binding(&self) -> String {
        match self.position {
            Position::Value => self.generic.name().to_string(),
            Position::Key => map_key_generic_value(self.generic.name()),
        }
    }

    fn constraint(&self) -> &'static str {
        match self.position {
            Position::Value => "Schema.Constraint",
            Position::Key => "Schema.Record.Key",
        }
    }

    fn declaration(&self) -> String {
        format!("{} extends {}", self.name(), self.constraint())
    }
}

pub(super) struct Argument {
    pub(super) expression: String,
    pub(super) ty: String,
}

/// One declaration and its private helpers. An inline expression has no enclosing declaration.
#[derive(Default)]
pub(super) struct RenderContext<'a> {
    pub(super) owner: Option<&'a NamedDataType>,
    schema: &'a str,
    parameters: &'a [Parameter],
    pub(super) used: HashSet<Parameter>,
    helpers: String,
    arguments: HashMap<(String, Vec<Parameter>), String>,
    recursive: HashMap<*const NamedDataType, String>,
}

impl<'a> RenderContext<'a> {
    pub(super) fn new(
        ndt: &'a NamedDataType,
        schema: &'a str,
        parameters: &'a [Parameter],
    ) -> Self {
        Self {
            owner: Some(ndt),
            schema,
            parameters,
            ..Self::default()
        }
    }

    pub(super) fn parameter(&mut self, generic: &Generic, position: Position) -> Argument {
        let parameter = Parameter {
            generic: generic.clone(),
            position,
        };
        let argument = Argument {
            expression: parameter.binding(),
            ty: parameter.name(),
        };
        self.used.insert(parameter);
        argument
    }

    /// A function keeps the expression lazy, including when a default refers to a schema declared later in the file. Its return type includes refinements, transformed values, and both service types.
    pub(super) fn argument(&mut self, expression: String) -> Result<Argument, fmt::Error> {
        let captures = self
            .parameters
            .iter()
            .filter(|parameter| self.used.contains(parameter))
            .cloned()
            .collect::<Vec<_>>();
        // Two positions can construct the same validator. Share the function, but call it separately so the two arguments keep their identities.
        let index = self.arguments.len();
        let entry = self.arguments.entry((expression, captures));
        let (_, captures) = entry.key();
        let bindings = captures.iter().map(Parameter::binding).collect::<Vec<_>>();
        let types = type_arguments(captures.iter().map(Parameter::name));
        let name = match entry {
            Entry::Occupied(slot) => slot.into_mut(),
            Entry::Vacant(slot) => {
                let (expression, captures) = slot.key();
                let name = format!("${}$arg{index}", self.schema);
                writeln!(
                    self.helpers,
                    "function {name}{} {{\n\treturn {};\n}}",
                    signature(captures),
                    indent_continuations(expression, "\t")
                )?;
                slot.insert(name)
            }
        };
        Ok(Argument {
            expression: format!("{name}({})", bindings.join(", ")),
            ty: format!("ReturnType<typeof {name}{types}>"),
        })
    }

    /// TypeScript can defer an interface member until the schema has been inferred. Naming the schema directly in its own callback annotation would make the initializer depend on itself.
    pub(super) fn recursive_type(
        &mut self,
        types: &Types,
        target: &NamedDataType,
        name: &str,
        parameters: &[Parameter],
    ) -> Result<String, fmt::Error> {
        let identity = ptr::from_ref(target);
        if let Some(alias) = self.recursive.get(&identity) {
            return Ok(alias.clone());
        }
        let alias = format!("${}$ref{}", self.schema, self.recursive.len());
        let used = validation::used_schema_parameters(target, types);
        let services = parameters
            .iter()
            .filter(|parameter| used.contains(&(parameter.generic.clone(), parameter.position)))
            .map(Parameter::name)
            .collect::<Vec<_>>();
        let names = parameters.iter().map(Parameter::name).collect::<Vec<_>>();
        let target = if names.is_empty() {
            format!("(typeof {name})")
        } else {
            format!(
                "ReturnType<typeof {name}{}>",
                type_arguments(names.iter().cloned())
            )
        };
        let signature = type_arguments(parameters.iter().map(Parameter::declaration));
        writeln!(
            self.helpers,
            "interface {alias}{signature} extends Schema.Constraint {{"
        )?;
        // `suspend` also forwards the constructor input and Iso. Leaving those at the Constraint defaults would let make() accept malformed descendants even after decode and encode became precise.
        for view in ["Type", "Encoded", "Iso", "~type.make.in", "~type.make"] {
            writeln!(self.helpers, "\treadonly \"{view}\": {target}[\"{view}\"];")?;
        }
        // Reading services from the result would ask TypeScript to evaluate a union through itself. Include each validator actually used by the target or a descendant. A map can pass its value validator around the cycle while using only the key validator.
        for service in ["DecodingServices", "EncodingServices"] {
            let required = if services.is_empty() {
                "never".to_owned()
            } else {
                format!("({})[\"{service}\"]", services.join(" | "))
            };
            writeln!(self.helpers, "\treadonly {service}: {required};")?;
        }
        writeln!(self.helpers, "}}")?;
        self.recursive.insert(identity, alias.clone());
        Ok(alias)
    }

    pub(super) fn declaration(
        self,
        body: &str,
        body_parameters: &HashSet<Parameter>,
        defaults: &[Option<Argument>],
    ) -> Result<String, fmt::Error> {
        let name = self.schema;
        let mut out = self.helpers;
        if self.parameters.is_empty() {
            write!(out, "export const {name} = {body};")?;
            return Ok(out);
        }
        let parameters = self.parameters;
        let body_signature = body_signature(parameters, body_parameters);
        if defaults.iter().all(Option::is_none) {
            write!(out, "export const {name} = {body_signature} => {body};")?;
            return Ok(out);
        }

        let build = format!("${name}$build");
        let factory = format!("${name}$factory");
        writeln!(out, "const {build} = {body_signature} => {body};")?;
        default_signature(&mut out, name, &factory, &build, parameters, defaults)?;
        let inputs = parameters
            .iter()
            .zip(defaults)
            .map(|(parameter, default)| {
                let mut binding = format!("{}: {}", parameter.binding(), parameter.constraint());
                if let Some(argument) = default {
                    binding.push_str(" = ");
                    binding.push_str(&argument.expression);
                }
                binding
            })
            .collect::<Vec<_>>();
        let values = parameters
            .iter()
            .map(Parameter::binding)
            .collect::<Vec<_>>();
        // A concrete record codec can depend on a narrower key than Schema.Record.Key. Only the private dispatcher accepts the full set of keys. The public signature keeps the builder's exact return type.
        writeln!(
            out,
            "function {factory}(\n\t{}\n): Schema.Constraint {{\n\treturn {build}({});\n}}",
            inputs.join(",\n\t"),
            values.join(", ")
        )?;
        write!(out, "export const {name} = {factory};")?;
        Ok(out)
    }
}

/// The caller supplies both schemas for a map key. A tuple pattern leaves the value slot unbound if the body uses only the key.
fn body_signature(parameters: &[Parameter], used: &HashSet<Parameter>) -> String {
    if parameters.iter().all(|param| used.contains(param)) {
        return signature(parameters);
    }
    let bindings = parameters
        .iter()
        .map(|p| {
            if used.contains(p) {
                p.binding()
            } else {
                String::new()
            }
        })
        .collect::<Vec<_>>();
    format!(
        "{}(...[{}]: [{}])",
        type_arguments(parameters.iter().map(Parameter::declaration)),
        bindings.join(", "),
        arguments(parameters)
    )
}

/// Keep the default expression and the result type in the same order as the JavaScript parameter initializers.
fn default_signature(
    out: &mut String,
    name: &str,
    factory: &str,
    build: &str,
    parameters: &[Parameter],
    defaults: &[Option<Argument>],
) -> fmt::Result {
    // Each omitted argument resolves in the scope of the earlier resolved arguments. Keep a supplied undefined distinct from a validator that itself accepts undefined.
    let mut supplied = Vec::new();
    let mut resolved = Vec::new();
    let mut slots = Vec::new();
    let mut required = Vec::new();
    let mut names = Vec::new();
    let mut optional = Vec::new();
    for (index, (parameter, default)) in parameters.iter().zip(defaults).enumerate() {
        let (ty, binding, bound) = (
            parameter.name(),
            parameter.binding(),
            parameter.constraint(),
        );
        if let Some(default) = default {
            let input = format!("$arg{index}");
            supplied.push(format!("{input} extends {bound} | undefined"));
            resolved.push(format!(
                "{ty} extends {bound} = {input} extends {bound} ? {input} : {}",
                default.ty
            ));
            slots.push(format!("{binding}?: {ty}"));
            optional.push(format!("{ty} extends {bound} | undefined = undefined"));
            required.push(format!("(undefined extends {ty} ? never : \"{index}\")"));
        } else {
            supplied.push(parameter.declaration());
            optional.push(parameter.declaration());
            slots.push(format!("{binding}: {ty}"));
        }
        names.push(ty);
    }
    let names = names.join(", ");
    let result = format!("${name}$result");
    writeln!(
        out,
        "type {result}<\n\t{},\n\t{}\n> = ReturnType<typeof {build}<{names}>>;",
        supplied.join(",\n\t"),
        resolved.join(",\n\t")
    )?;
    // A caller can skip an earlier default. An explicit type argument that excludes undefined requires the matching value at its own position.
    writeln!(
        out,
        "function {factory}<\n\t{}\n>(...args: [{}] & Pick<[{names}],\n\t{}\n>): {result}<{names}>;",
        optional.join(",\n\t"),
        slots.join(", "),
        required.join(" |\n\t")
    )
}

pub(super) fn type_arguments(names: impl Iterator<Item = String>) -> String {
    let names = names.collect::<Vec<_>>();
    if names.is_empty() {
        String::new()
    } else {
        format!("<{}>", names.join(", "))
    }
}

fn arguments(parameters: &[Parameter]) -> String {
    parameters
        .iter()
        .map(|parameter| format!("{}: {}", parameter.binding(), parameter.name()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn signature(parameters: &[Parameter]) -> String {
    format!(
        "{}({})",
        type_arguments(parameters.iter().map(Parameter::declaration)),
        arguments(parameters)
    )
}
