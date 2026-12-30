use std::{borrow::Cow, collections::HashSet, fmt};

use specta::{
    Types,
    datatype::{
        DataType, Declaration, Fields, Generic, InvalidRefinement, NamedDataType, NamedReference,
        NamedReferenceType, OpaqueReference, Primitive, Reference, Refinement,
    },
};

use crate::Error;

/// The key-safe wire shape a validated map key normalises to.
///
/// JSON object property names are always strings, and TypeScript mapped-type
/// keys must satisfy the built-in `PropertyKey` (`string | number | symbol`).
/// A key that is not already a valid `PropertyKey` therefore cannot reuse the
/// value rendering (`number | null`, `bigint`, a bare type parameter) and must
/// render through one of these shapes instead. See [`map_key_shape`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum MapKeyShape {
    /// The sole permitted property name of a literal key.
    Literal(Cow<'static, str>),
    /// The key expression already satisfies `PropertyKey`; render it as-is.
    Property,
    /// Wide integers and this crate's lossless `BigInt` remap. serde_json
    /// stringifies integer map keys, so these render as lexical string keys.
    String,
    /// Floats and this crate's lossless `Number` remap. `NaN`/`Infinity` are
    /// not representable as JSON keys, so the key-safe form drops the `null`
    /// branch and renders plain `number`.
    Number,
    /// A type parameter used (possibly through wrappers) as the key. It is not
    /// constrained to `PropertyKey` at its declaration, so the mapped type
    /// must intersect it locally.
    TypeParameter,
}

/// Classifies a validated map key into the shape it should render as.
///
/// This resolves through inline references, named newtype wrappers and generic
/// arguments so that a wide integer or lossless remap hidden behind a wrapper
/// still renders key-safely, while a concrete wrapper over an already-valid
/// key (`MaybeValidKey<string>`) keeps rendering as its own name.
///
/// Only call this after [`validate_map_key`], which rejects genuinely invalid
/// key shapes (structs, tuples, collections, ...). The returned
/// [`MapKeyShape::Property`] means "render the key expression unchanged".
pub(crate) fn map_key_shape(
    key_ty: &DataType,
    types: &Types,
    generics: &[(Generic, DataType)],
) -> MapKeyShape {
    map_key_shape_inner(key_ty, types, generics, &mut HashSet::new())
}

fn map_key_shape_inner(
    key_ty: &DataType,
    types: &Types,
    generics: &[(Generic, DataType)],
    visiting: &mut HashSet<Reference>,
) -> MapKeyShape {
    match key_ty {
        DataType::Primitive(primitive) => match primitive {
            // `f16`/`f128` are rejected by `primitive_is_valid_key` before a
            // key is ever rendered, but classify them as `Number` defensively
            // so this match stays total over the primitive set.
            Primitive::f16 | Primitive::f32 | Primitive::f64 | Primitive::f128 => {
                MapKeyShape::Number
            }
            Primitive::usize
            | Primitive::isize
            | Primitive::i64
            | Primitive::u64
            | Primitive::i128
            | Primitive::u128 => MapKeyShape::String,
            _ => MapKeyShape::Property,
        },
        DataType::Reference(Reference::Opaque(r)) => {
            if r.downcast_ref::<crate::opaque::BigInt>().is_some() {
                MapKeyShape::String
            } else if r.downcast_ref::<crate::opaque::Number>().is_some() {
                MapKeyShape::Number
            } else {
                MapKeyShape::Property
            }
        }
        DataType::Reference(Reference::Named(r)) => {
            let reference_key = Reference::Named(r.clone());
            if !visiting.insert(reference_key.clone()) {
                return MapKeyShape::Property;
            }

            let shape = match &r.inner {
                NamedReferenceType::Inline { dt, .. } => {
                    map_key_shape_inner(dt, types, generics, visiting)
                }
                NamedReferenceType::Reference {
                    generics: arguments,
                    ..
                } => types
                    .get(r)
                    .and_then(|ndt| key_body(ndt, arguments))
                    .map(|body| map_key_shape_inner(&body, types, generics, visiting))
                    .unwrap_or(MapKeyShape::Property),
                NamedReferenceType::Recursive(_) => MapKeyShape::Property,
            };

            visiting.remove(&reference_key);
            shape
        }
        DataType::Struct(strct) => {
            if let Ok(Some((Refinement::Literal(value), _))) = strct.refinement() {
                return MapKeyShape::Literal(value.property_name());
            }
            // A named struct is only a valid key when it serialises as a
            // newtype, in which case the key is its single live field.
            let Fields::Unnamed(unnamed) = &strct.fields else {
                return MapKeyShape::Property;
            };

            let mut live = unnamed.fields.iter().filter_map(|field| field.ty.as_ref());
            match (live.next(), live.next()) {
                (Some(inner), None) => map_key_shape_inner(inner, types, generics, visiting),
                _ => MapKeyShape::Property,
            }
        }
        DataType::Generic(generic) => {
            // A scoped substitution (e.g. a named reference's generic
            // argument) can bind the parameter to a concrete key shape.
            match generics.iter().find(|(reference, _)| reference == generic) {
                Some((_, substituted)) if !matches!(substituted, DataType::Generic(inner) if inner == generic) => {
                    map_key_shape_inner(substituted, types, generics, visiting)
                }
                _ => MapKeyShape::TypeParameter,
            }
        }
        _ => MapKeyShape::Property,
    }
}

/// The rule that prevents a value from being used as an object key.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum MapKeyIssue {
    /// A rule cannot apply to the projected key.
    InvalidRefinement(Box<InvalidRefinement>),
    /// The wire format has no scalar key representation for this primitive.
    Primitive(Primitive),
    /// An untagged unit serializes as null.
    UntaggedUnit(Cow<'static, str>),
    /// The tag and payload would form an object.
    TaggedPayload(Cow<'static, str>),
    /// A variant has zero or several values.
    VariantArity(Cow<'static, str>),
    /// A variant has named fields.
    StructVariant(Cow<'static, str>),
    /// A record cannot be a scalar key.
    Struct,
    /// A tuple struct has zero or several values.
    StructArity,
    /// A key refers back to itself.
    Recursive(NamedReference),
    /// The registry cannot supply the referenced key.
    Dangling(NamedReference),
    /// The renderer has no key codec for this opaque value.
    Opaque,
    /// A tuple is a sequence on the wire.
    Tuple,
    /// A collection, map, nullable value, or intersection cannot be a scalar key.
    NonScalar,
}

/// A key rejected after resolving references and substituting type arguments.
#[derive(Debug)]
pub struct MapKeyError {
    /// The rejected node after substitution.
    pub key: DataType,
    /// The specific wire or property-key restriction.
    pub issue: MapKeyIssue,
    /// Enum variants followed inside this key, from outermost to innermost.
    pub variants: Vec<Cow<'static, str>>,
    /// Every named use site traversed to reach the rejected node, in order.
    pub references: Vec<NamedReference>,
    /// Each inline declaration and the number of nested variants below it. An unresolved inline body can have no registered declaration.
    pub inline: Vec<(Option<Declaration>, usize)>,
}

impl MapKeyError {
    pub(crate) fn into_export_error(self: Box<Self>, mut path: Vec<Cow<'static, str>>) -> Error {
        let prefix = path.len();
        path.extend(self.variants.iter().cloned());
        let trace = self
            .inline
            .iter()
            .map(|(decl, depth)| {
                let position = path.len().saturating_sub(*depth).max(prefix);
                (
                    decl.as_ref().map(|d| d.datatype.clone()),
                    path.iter()
                        .take(position)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("."),
                )
            })
            .collect::<Vec<_>>();
        let mut error = match &self.issue {
            MapKeyIssue::Dangling(handle) => Error::dangling_named_reference(path, handle.clone()),
            _ => Error::invalid_map_key(path, self),
        };
        for (ndt, path) in trace {
            error = error.with_inline_trace(ndt.as_ref(), path);
        }
        error
    }
}

impl fmt::Display for MapKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.issue {
            MapKeyIssue::InvalidRefinement(source) => source.fmt(f),
            MapKeyIssue::Primitive(p) => f.write_str(invalid_primitive_reason(*p)),
            MapKeyIssue::UntaggedUnit(name) => write!(f, "untagged enum key variant '{name}' does not serialize as a string"),
            MapKeyIssue::TaggedPayload(name) => write!(f, "enum key variant '{name}' uses tagged newtype or tuple serialization, which serde_json rejects"),
            MapKeyIssue::VariantArity(name) => write!(f, "enum key variant '{name}' must serialize as a newtype value"),
            MapKeyIssue::StructVariant(name) => write!(f, "enum key variant '{name}' serializes as a struct variant, which serde_json rejects"),
            MapKeyIssue::Struct => f.write_str("struct keys must serialize as a newtype struct to be valid serde_json map keys"),
            MapKeyIssue::StructArity => f.write_str("newtype struct map keys must have exactly one serializable field"),
            MapKeyIssue::Recursive(reference) => match reference.inner {
                NamedReferenceType::Recursive(_) => write!(f, "recursive inline named map key reference {reference:?}"),
                _ => f.write_str("recursive map key reference cycle detected"),
            },
            MapKeyIssue::Dangling(reference) => write!(f, "dangling named map key reference {reference:?}"),
            MapKeyIssue::Opaque => f.write_str("opaque references cannot be validated as serde_json map keys"),
            MapKeyIssue::Tuple => f.write_str("tuple keys are not supported by serde_json map key serialization"),
            MapKeyIssue::NonScalar => f.write_str("collection, map, and nullable keys are not supported by serde_json map key serialization"),
        }
    }
}

impl std::error::Error for MapKeyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.issue {
            MapKeyIssue::InvalidRefinement(source) => Some(source.as_ref()),
            _ => None,
        }
    }
}

/// Check a projected JSON key for a runtime schema. The caller identifies opaque types that provide their own key validator.
///
/// # Errors
///
/// Returns the rejected node, its resolved arguments, and the rule the key violates.
pub fn validate_json_map_key(
    key: &DataType,
    types: &Types,
    accepts_opaque: fn(&OpaqueReference) -> bool,
) -> Result<(), Box<MapKeyError>> {
    KeyValidator {
        types,
        wire: Some(accepts_opaque),
        visiting: HashSet::new(),
    }
    .check(key)
}

pub(crate) fn validate_map_key(key: &DataType, types: &Types) -> Result<(), Box<MapKeyError>> {
    KeyValidator {
        types,
        wire: None,
        visiting: HashSet::new(),
    }
    .check(key)
}

struct KeyValidator<'a> {
    types: &'a Types,
    // Runtime schemas must check how the key serializes. A TypeScript mapped type only needs a valid PropertyKey.
    wire: Option<fn(&OpaqueReference) -> bool>,
    visiting: HashSet<NamedReference>,
}

impl KeyValidator<'_> {
    fn check(&mut self, key: &DataType) -> Result<(), Box<MapKeyError>> {
        let reject = |issue| {
            Box::new(MapKeyError {
                key: key.clone(),
                issue,
                variants: Vec::new(),
                references: Vec::new(),
                inline: Vec::new(),
            })
        };
        match key {
            DataType::Primitive(p) if !primitive_is_valid_key(*p) => {
                Err(reject(MapKeyIssue::Primitive(*p)))
            }
            DataType::Primitive(_) | DataType::Generic(_) => Ok(()),
            DataType::Enum(enm) => {
                let untagged = enm.attributes.contains_key("serde:container:untagged");
                let rewritten = enm
                    .attributes
                    .contains_key("specta_serde:enum_repr_rewritten");
                for (name, variant) in enm.variants.iter().filter(|(_, v)| !v.skip) {
                    let untagged =
                        untagged || variant.attributes.contains_key("serde:variant:untagged");
                    let fields = if self.wire.is_some() {
                        &variant.fields
                    } else {
                        unwrap_synthetic_variant_fields(name, &variant.fields)
                            .unwrap_or(&variant.fields)
                    };
                    match fields {
                        Fields::Unit if self.wire.is_some() && untagged => {
                            return Err(reject(MapKeyIssue::UntaggedUnit(name.clone())));
                        }
                        Fields::Unit => {}
                        Fields::Unnamed(_) if self.wire.is_some() && !untagged && !rewritten => {
                            return Err(reject(MapKeyIssue::TaggedPayload(name.clone())));
                        }
                        Fields::Unnamed(fields) => {
                            let inner = single_live_field(fields)
                                .ok_or_else(|| reject(MapKeyIssue::VariantArity(name.clone())))?;
                            self.check(inner).map_err(|mut err| {
                                err.variants.insert(0, name.clone());
                                err
                            })?;
                        }
                        Fields::Named(_) => {
                            return Err(reject(MapKeyIssue::StructVariant(name.clone())));
                        }
                    }
                }
                Ok(())
            }
            DataType::Struct(strct) => {
                strct
                    .refinement()
                    .map_err(|err| reject(MapKeyIssue::InvalidRefinement(err)))?;
                let Fields::Unnamed(fields) = &strct.fields else {
                    return Err(reject(MapKeyIssue::Struct));
                };
                self.check(
                    single_live_field(fields).ok_or_else(|| reject(MapKeyIssue::StructArity))?,
                )
            }
            DataType::Reference(Reference::Named(reference)) => {
                if !self.visiting.insert(reference.clone()) {
                    return Err(reject(MapKeyIssue::Recursive(reference.clone())));
                }
                let result = match &reference.inner {
                    NamedReferenceType::Reference { generics, .. } => self
                        .types
                        .get(reference)
                        .and_then(|ndt| key_body(ndt, generics))
                        .ok_or_else(|| reject(MapKeyIssue::Dangling(reference.clone())))
                        .and_then(|ty| self.check(&ty)),
                    NamedReferenceType::Inline { dt, .. } => self.check(dt).map_err(|mut err| {
                        err.inline.push((
                            Declaration::resolve(self.types, reference),
                            err.variants.len(),
                        ));
                        err
                    }),
                    NamedReferenceType::Recursive(_) => {
                        Err(reject(MapKeyIssue::Recursive(reference.clone())))
                    }
                };
                self.visiting.remove(reference);
                result.map_err(|mut err| {
                    err.references.insert(0, reference.clone());
                    err
                })
            }
            DataType::Reference(Reference::Opaque(r)) => {
                // `define(literal)` is the caller's assertion that a verbatim TypeScript expression is a valid key. Rejecting it here would make callers such as taurpc repeat the rewrite from `i64` to `define("number")` that avoids the BigInt guard.
                //
                // `BigInt` and `Number` have their own key representations in `map_key_shape`. A remapped `struct Id(u64)` can still be a lexical string key even when its value type is `bigint`. Other opaque types, including channels and brands, need a key codec. A runtime validator must recognize its own codecs instead of accepting an arbitrary TypeScript expression.
                let accepted = self.wire.map_or_else(
                    || {
                        r.downcast_ref::<crate::opaque::Define>().is_some()
                            || r.downcast_ref::<crate::opaque::BigInt>().is_some()
                            || r.downcast_ref::<crate::opaque::Number>().is_some()
                    },
                    |accept| accept(r),
                );
                accepted
                    .then_some(())
                    .ok_or_else(|| reject(MapKeyIssue::Opaque))
            }
            DataType::Tuple(_) => Err(reject(MapKeyIssue::Tuple)),
            DataType::List(_)
            | DataType::Map(_)
            | DataType::Nullable(_)
            | DataType::Intersection(_) => Err(reject(MapKeyIssue::NonScalar)),
        }
    }
}

fn single_live_field(fields: &specta::datatype::UnnamedFields) -> Option<&DataType> {
    let mut fields = fields.fields.iter().filter_map(|field| field.ty.as_ref());
    match (fields.next(), fields.next()) {
        (Some(inner), None) => Some(inner),
        _ => None,
    }
}

fn unwrap_synthetic_variant_fields<'a>(
    variant_name: &str,
    fields: &'a Fields,
) -> Option<&'a Fields> {
    let Fields::Named(named) = fields else {
        return None;
    };

    let mut live_fields = named
        .fields
        .iter()
        .filter_map(|(name, field)| field.ty.as_ref().map(|ty| (name.as_ref(), ty)));
    let (field_name, DataType::Enum(inner)) = live_fields.next()? else {
        return None;
    };

    if field_name != variant_name || live_fields.next().is_some() {
        return None;
    }

    match inner.variants.as_slice() {
        [(inner_name, inner_variant)] if inner_name == variant_name => Some(&inner_variant.fields),
        _ => None,
    }
}

fn key_body(ndt: &NamedDataType, arguments: &[(Generic, DataType)]) -> Option<DataType> {
    let mut body = ndt.ty.clone()?;
    body.substitute_generics(&ndt.bind_generics(arguments, &[]));
    Some(body)
}

fn primitive_is_valid_key(primitive: Primitive) -> bool {
    matches!(
        primitive,
        Primitive::bool
            | Primitive::i8
            | Primitive::i16
            | Primitive::i32
            | Primitive::i64
            | Primitive::i128
            | Primitive::isize
            | Primitive::u8
            | Primitive::u16
            | Primitive::u32
            | Primitive::u64
            | Primitive::u128
            | Primitive::usize
            | Primitive::f32
            | Primitive::f64
            | Primitive::str
            | Primitive::char
    )
}

fn invalid_primitive_reason(primitive: Primitive) -> &'static str {
    match primitive {
        Primitive::f16 | Primitive::f128 => {
            "f16 and f128 keys are not supported by serde_json map key serialization"
        }
        _ => "unsupported primitive key type for serde_json map key serialization",
    }
}
