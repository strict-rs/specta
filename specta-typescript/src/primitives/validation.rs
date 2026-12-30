//! Checks shared by TypeScript runtime exporters.
//!
//! An object key arrives as a string, even when the same Rust type represents a number in a field. Validate its spelling before checking its range. The generated predicates take a single argument named `value`. The surrounding schema supplies the input type.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fmt,
    ops::Bound,
    ptr,
};

use specta::{
    Types,
    datatype::{
        DataType, Declaration, Fields, Finite, Generic, GenericDefinition, InvalidRefinement,
        LengthUnit, Literal, NamedDataType, NamedReferenceType, OpaqueReference, Primitive,
        Reference, Refinement, RefinementIssue, Struct,
    },
};

use crate::MapKeyError;

/// Where the schema reads the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Position {
    /// A field, array element, or top-level value.
    Value,
    /// A JSON object property name.
    Key,
}

/// Find the parameters that need a property-name validator in addition to their value validator.
///
/// Use the same result for a factory's signature and each call to it. In `Table<K, L = K, M = L>` keyed by `M`, all three slots need key validators. A map in a default such as `U = Table<T>` also needs one for `T`, even when the declaration only stores a value of type `U`.
///
/// This analysis follows the available bodies in the projected graph. Rendering still checks the references and rejects unsupported keys.
pub fn map_key_parameters(declaration: &NamedDataType, types: &Types) -> HashSet<String> {
    parameter_uses(declaration, types, Scope::Signature)
        .into_iter()
        .filter(|(_, position)| *position == Position::Key)
        .map(|(generic, _)| generic.name().to_string())
        .collect()
}

/// Find the validators that a fully applied factory uses to check values and keys.
///
/// A factory for a recursive map can pass both validators for `K` to its children but use only the key validator at every level. Only that validator contributes services to the resulting codec. Conversely, a child can exchange `K` and `V`, so a value validator can first run below the root.
///
/// Use [`map_key_parameters`] to determine the factory's signature. The signature also accounts for defaults that the caller can replace.
pub fn used_schema_parameters(
    declaration: &NamedDataType,
    types: &Types,
) -> HashSet<(Generic, Position)> {
    parameter_uses(declaration, types, Scope::Body)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Signature,
    Body,
}

fn parameter_uses(
    declaration: &NamedDataType,
    types: &Types,
    scope: Scope,
) -> HashSet<(Generic, Position)> {
    if declaration.generics.is_empty() {
        return HashSet::new();
    }
    let mut usage = ParameterUsage {
        types,
        scope,
        declarations: Vec::new(),
        parameters: HashMap::new(),
    };
    let root = usage.register(declaration, Position::Value);
    // A recursive edge can swap two slots. Stopping at the first back edge would miss the second key, while expanding concrete arguments can grow without limit. The set of parameter names per declaration and position is finite.
    loop {
        let mut changed = false;
        let count = usage.declarations.len();
        for index in (0..count).rev() {
            let (owner, position) = usage.declarations[index];
            let mut uses = HashSet::new();
            if let Some(body) = &owner.ty {
                usage.collect(body, position, &mut uses);
            }
            if scope == Scope::Signature {
                // Defaults can only depend on earlier parameters. Walking backward resolves a chain of defaults in one pass.
                for parameter in owner.generics.iter().rev() {
                    if let Some(default) = &parameter.default {
                        usage.collect(default, Position::Value, &mut uses);
                        if uses.contains(&(parameter.reference(), Position::Key)) {
                            usage.collect(default, Position::Key, &mut uses);
                        }
                    }
                }
            }
            let known = usage
                .parameters
                .entry((ptr::from_ref(owner), position))
                .or_default();
            let previous = known.len();
            known.extend(uses);
            changed |= known.len() != previous;
        }
        if !changed && usage.declarations.len() == count {
            break;
        }
    }
    usage.parameters.remove(&root).unwrap_or_default()
}

// A public fragment can supply an edited copy of a declaration. Track the borrowed body for this analysis only, including when its source location matches a registered declaration.
type Use = (*const NamedDataType, Position);

struct ParameterUsage<'a> {
    types: &'a Types,
    scope: Scope,
    declarations: Vec<(&'a NamedDataType, Position)>,
    parameters: HashMap<Use, HashSet<(Generic, Position)>>,
}

impl<'a> ParameterUsage<'a> {
    fn register(&mut self, owner: &'a NamedDataType, position: Position) -> Use {
        let key = (ptr::from_ref(owner), position);
        self.parameters.entry(key).or_insert_with(|| {
            self.declarations.push((owner, position));
            HashSet::new()
        });
        key
    }

    fn fields(
        &mut self,
        fields: &Fields,
        position: Position,
        result: &mut HashSet<(Generic, Position)>,
    ) {
        match fields {
            Fields::Unit => {}
            Fields::Named(fields) => {
                for (_, field) in &fields.fields {
                    if let Some(ty) = &field.ty {
                        self.collect(ty, position, result);
                    }
                }
            }
            Fields::Unnamed(fields) => {
                for field in &fields.fields {
                    if let Some(ty) = &field.ty {
                        self.collect(ty, position, result);
                    }
                }
            }
        }
    }

    fn collect(
        &mut self,
        ty: &DataType,
        position: Position,
        result: &mut HashSet<(Generic, Position)>,
    ) {
        match ty {
            DataType::Generic(generic) => {
                result.insert((generic.clone(), position));
            }
            DataType::Primitive(_) | DataType::Reference(Reference::Opaque(_)) => {}
            DataType::List(list) => self.collect(&list.ty, position, result),
            DataType::Nullable(inner) => self.collect(inner, position, result),
            DataType::Map(map) => {
                self.collect(map.key_ty(), Position::Key, result);
                self.collect(map.value_ty(), Position::Value, result);
            }
            DataType::Struct(record) => self.fields(&record.fields, position, result),
            DataType::Enum(variants) => {
                for (_, variant) in variants
                    .variants
                    .iter()
                    .filter(|(_, variant)| !variant.skip)
                {
                    self.fields(&variant.fields, position, result);
                }
            }
            DataType::Tuple(tuple) => {
                for element in &tuple.elements {
                    self.collect(element, position, result);
                }
            }
            DataType::Intersection(parts) => {
                for part in parts {
                    self.collect(part, position, result);
                }
            }
            DataType::Reference(Reference::Named(reference)) => {
                if let NamedReferenceType::Inline { dt, .. } = &reference.inner {
                    self.collect(dt, position, result);
                } else if let Some(target) = self.types.get(reference)
                    && !target.generics.is_empty()
                {
                    let key = self.register(target, position);
                    // An omitted argument can bring in earlier slots through its default. Explicit arguments are already in the caller's scope.
                    let bound;
                    let arguments = if reference.generics().len() == target.generics.len() {
                        reference.generics()
                    } else {
                        bound = target.bind_generics(reference.generics(), &[]);
                        &bound
                    };
                    for (parameter, argument) in arguments {
                        for role in [Position::Value, Position::Key] {
                            // The caller builds a value argument even for a key-only slot. Only services used by the callee flow into its result.
                            if (self.scope == Scope::Signature && role == Position::Value)
                                || self
                                    .parameters
                                    .get(&key)
                                    .is_some_and(|known| known.contains(&(parameter.clone(), role)))
                            {
                                self.collect(argument, role, result);
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Position {
    /// The TypeScript literal that matches the wire value at this position.
    pub fn literal(self, value: &Literal) -> String {
        match self {
            Self::Value => super::literal(value),
            Self::Key => super::literal(&Literal::String(value.property_name())),
        }
    }

    /// The numeric expression for a value whose syntax and primitive width have already been checked.
    pub const fn number(self) -> &'static str {
        match self {
            Self::Value => "value",
            Self::Key => "Number(value)",
        }
    }

    /// Generate checks for the specified endpoints. The enclosing schema must also require a finite number.
    pub fn bounds(self, min: Bound<Finite>, max: Bound<Finite>) -> impl Iterator<Item = String> {
        [(min, ">=", ">"), (max, "<=", "<")].into_iter().filter_map(
            move |(limit, inclusive, exclusive)| {
                let (operator, value) = match limit {
                    Bound::Included(value) => (inclusive, value),
                    Bound::Excluded(value) => (exclusive, value),
                    Bound::Unbounded => return None,
                };
                Some(format!("{} {operator} {}", self.number(), value.get()))
            },
        )
    }
}

/// A decimal integer key or string requires both a spelling check and a width check.
pub struct Decimal {
    /// A JavaScript regular expression literal for canonical digits and sign.
    pub syntax: &'static str,
    /// A JavaScript expression that checks the magnitude without losing precision.
    pub within_limits: String,
}

impl TryFrom<Primitive> for Decimal {
    type Error = Box<InvalidRefinement>;

    fn try_from(width: Primitive) -> Result<Self, Self::Error> {
        let Some((negative, positive)) = width.integer_limits() else {
            return Err(Box::new(InvalidRefinement {
                rule: Refinement::Decimal(width),
                subject: Primitive::str.into(),
                issue: RefinementIssue::InvalidDecimalWidth,
            }));
        };
        // Even after a regex fails, a validator may run the next check to collect more issues. BigInt(value) could throw there. Equal-length strings of ASCII digits sort in numeric order, even for the magnitude of i128::MIN.
        let comparison = |max: u128, sign: &str| {
            let limit = format!("{sign}{max}");
            let length = limit.len();
            format!(
                "(value.length < {length} || (value.length === {length} && value <= \"{limit}\"))"
            )
        };
        let positive = comparison(positive, "");
        Ok(match negative {
            Some(negative) => Self {
                syntax: "/^(?:0|-?[1-9][0-9]*)$/",
                within_limits: format!(
                    "value.startsWith(\"-\") ? {} : {positive}",
                    comparison(negative, "-")
                ),
            },
            None => Self {
                syntax: "/^(?:0|[1-9][0-9]*)$/",
                within_limits: positive,
            },
        })
    }
}

/// A JavaScript predicate body for an inclusive length range. Pass `None` for a collection, where length counts elements.
pub fn length(unit: Option<LengthUnit>, min: usize, max: Option<usize>) -> String {
    let measure = match unit {
        Some(LengthUnit::Utf8Bytes) => "new TextEncoder().encode(value).length",
        Some(LengthUnit::UnicodeScalars) => "[...value].length",
        Some(LengthUnit::Utf16Units) | None => "value.length",
    };
    let maximum = max.map_or_else(String::new, |limit| format!(" && length <= {limit}"));
    format!("{{ const length = {measure}; return length >= {min}{maximum}; }}")
}

/// A JavaScript predicate for scalar arrays. Call [`specta::datatype::List::validate_scalar_equality`] first. A JavaScript set compares objects by identity.
pub const UNIQUE: &str = "(items) => new Set(items).size === items.length";

/// The native failure of a runtime schema check.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A projected key has no scalar representation.
    InvalidMapKey {
        /// The key's location, including nested variants.
        path: Vec<Cow<'static, str>>,
        /// The rejected key and its cause.
        source: Box<MapKeyError>,
    },
    /// The exporter cannot validate the declared rule on this type.
    InvalidRefinement {
        /// The location of the constrained value.
        path: Vec<Cow<'static, str>>,
        /// The rule, payload, and reason for rejection.
        source: Box<InvalidRefinement>,
    },
    /// A schema factory cannot express the declaration's structural bound.
    UnsupportedBound {
        /// The owning declaration, including its registry identity when available.
        declaration: Box<Declaration>,
        /// The parameter, bound, and default.
        parameter: Box<GenericDefinition>,
    },
}

impl Error {
    /// Attach the location of a rejected constraint without joining segments that may themselves contain dots.
    pub fn refinement(path: &[Cow<'static, str>], source: Box<InvalidRefinement>) -> Self {
        Self::InvalidRefinement {
            path: path.to_vec(),
            source,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMapKey { path, source } => {
                write!(f, "Invalid map key at '{}': {source}", path.join("."))
            }
            Self::InvalidRefinement { path, source } => {
                write!(f, "Invalid refinement at '{}': {source}", path.join("."))
            }
            Self::UnsupportedBound {
                declaration,
                parameter,
            } => write!(
                f,
                "Cannot enforce the bound on {} in {}",
                parameter.name, declaration.datatype.name
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidMapKey { source, .. } => Some(source.as_ref()),
            Self::InvalidRefinement { source, .. } => Some(source.as_ref()),
            Self::UnsupportedBound { .. } => None,
        }
    }
}

/// Validate an object key for a runtime schema and attach its field path.
///
/// # Errors
///
/// Returns the rejected node and the complete path through a generic or enum key.
pub fn key(
    key: &DataType,
    types: &Types,
    mut path: Vec<Cow<'static, str>>,
    accepts_opaque: fn(&OpaqueReference) -> bool,
) -> Result<(), Error> {
    super::validate_json_map_key(key, types, accepts_opaque).map_err(|source| {
        path.extend(source.variants.iter().cloned());
        Error::InvalidMapKey { path, source }
    })
}

/// Read a constraint at its current location after projection.
///
/// # Errors
///
/// Returns the invalid constraint and the path to the rejected payload.
pub fn refinement<'a>(
    st: &'a Struct,
    path: &[Cow<'static, str>],
) -> Result<Option<(&'a Refinement, &'a DataType)>, Error> {
    st.refinement()
        .map_err(|source| Error::refinement(path, source))
}

/// Check a declaration before generating a factory whose parameters accept unrestricted schema arguments.
///
/// # Errors
///
/// Returns the first bound the factory would otherwise silently discard.
pub fn require_unbounded(types: &Types, ndt: &NamedDataType) -> Result<(), Error> {
    if let Some(parameter) = ndt.generics.iter().find(|param| param.bound.is_some()) {
        return Err(Error::UnsupportedBound {
            declaration: Box::new(Declaration::capture(types, ndt)),
            parameter: Box::new(parameter.clone()),
        });
    }
    Ok(())
}
