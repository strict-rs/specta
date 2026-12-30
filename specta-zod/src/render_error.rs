use std::{borrow::Cow, error, fmt};

use specta::datatype::{
    DataType, Generic, NamedDataType, NamedReference, OpaqueReference, Primitive,
};

/// The public tuple variants carry the original rejected handle or parameter. Carry the use site separately through the renderer so adding a field path does not change how callers match those variants.
pub(crate) struct Failure {
    pub(crate) source: Box<RenderError>,
    pub(crate) location: Option<Vec<Cow<'static, str>>>,
}

impl Failure {
    pub(crate) fn at(source: RenderError, path: Vec<Cow<'static, str>>) -> Self {
        Self {
            source: Box::new(source),
            location: Some(path),
        }
    }
}

impl From<RenderError> for Failure {
    fn from(source: RenderError) -> Self {
        Self {
            source: Box::new(source),
            location: None,
        }
    }
}

impl From<fmt::Error> for Failure {
    fn from(source: fmt::Error) -> Self {
        RenderError::Write(source).into()
    }
}

/// The reason a checked factory cannot bind a declaration or one of its references.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum GenericIssue {
    /// Two parameters in the declaration have the same name.
    Duplicate(Generic),
    /// A required parameter follows one that has a default.
    RequiredAfterDefault(Generic),
    /// A bound or default refers to itself, a later parameter, or an undeclared name.
    OutOfScope {
        /// The parameter whose metadata contains the reference.
        parameter: Generic,
        /// The unresolved parameter in that bound or default.
        dependency: Generic,
    },
    /// The requested bound needs a runtime predicate that a TypeScript structural constraint cannot prove.
    UnsupportedBound {
        /// The parameter carrying the bound.
        parameter: Generic,
        /// The unsupported requirement.
        bound: Box<DataType>,
    },
    /// The reference omits a required parameter.
    Missing(Generic),
    /// The reference supplies a parameter that the declaration does not have.
    Unexpected(Generic),
    /// The order of arguments disagrees with the order of parameters.
    WrongPosition {
        /// The parameter at the current position.
        expected: Generic,
        /// The supplied parameter.
        actual: Generic,
    },
    /// A concrete argument does not satisfy the declared structural bound.
    Bound {
        /// The parameter whose bound failed.
        parameter: Generic,
        /// The required shape.
        bound: Box<DataType>,
        /// The rejected argument.
        argument: Box<DataType>,
    },
}

impl fmt::Display for GenericIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(parameter) => write!(
                f,
                "the declaration repeats parameter '{}'",
                parameter.name()
            ),
            Self::RequiredAfterDefault(parameter) => write!(
                f,
                "required parameter '{}' follows a default",
                parameter.name()
            ),
            Self::OutOfScope {
                parameter,
                dependency,
            } => write!(
                f,
                "parameter '{}' refers to '{}' before it is in scope",
                parameter.name(),
                dependency.name()
            ),
            Self::UnsupportedBound { parameter, .. } => write!(
                f,
                "a TypeScript output type cannot prove the predicate on '{}'",
                parameter.name()
            ),
            Self::Missing(parameter) => write!(f, "missing argument for '{}'", parameter.name()),
            Self::Unexpected(parameter) => {
                write!(f, "unexpected argument for '{}'", parameter.name())
            }
            Self::WrongPosition { expected, actual } => write!(
                f,
                "expected argument '{}' in the position occupied by '{}'",
                expected.name(),
                actual.name()
            ),
            Self::Bound { parameter, .. } => write!(
                f,
                "the argument for '{}' does not satisfy its structural bound",
                parameter.name()
            ),
        }
    }
}

/// A concrete failure while rendering an already projected type graph.
///
/// The low-level [`primitives`](crate::primitives) functions and [`Zod::export`](crate::Zod::export) return [`Error`](crate::Error). Inspect [`Error::render_error`](crate::Error::render_error) to match a rendering failure while retaining the original error. A failure in the formatter can have a different source. See [`Zod::type_annotations`](crate::Zod::type_annotations) for an example.
///
/// The variants keep the rejected values so callers can distinguish, for example, a reference from another registry from a primitive that needs a different wire representation.
///
/// ```rust
/// use specta::{Types, datatype::{Field, Primitive, Struct}};
/// use specta_zod::{RenderError, Zod, primitives};
///
/// let record = Struct::named()
///     .field("balance", Field::new(Primitive::i128.into()))
///     .build();
/// let error = primitives::inline(&Zod::default(), &Types::default(), &record).unwrap_err();
/// assert!(matches!(error.render_error(), Some(RenderError::BigIntForbidden {
///     primitive: Primitive::i128, path
/// }) if path.as_slice() == ["balance"]));
/// ```
#[derive(Debug)]
pub enum RenderError {
    /// A checked declaration or use site cannot supply a well-typed factory.
    InvalidGeneric {
        /// The complete declaration, including bounds and defaults.
        declaration: Box<NamedDataType>,
        /// The actual reference for an argument error, or `None` for a declaration error.
        reference: Option<Box<NamedReference>>,
        /// The failed binding rule.
        issue: Box<GenericIssue>,
        /// The path to the declaration or use site.
        path: Vec<Cow<'static, str>>,
    },
    /// A raw schema or an unconstrained `any` cannot prove its output in checked mode.
    UnverifiableSchema {
        /// The original opaque expression.
        reference: OpaqueReference,
        /// The field or argument that depends on it.
        path: Vec<Cow<'static, str>>,
    },
    /// A rule cannot be enforced at this point in the projected graph.
    InvalidRefinement {
        /// The complete path to the constrained value.
        path: Vec<Cow<'static, str>>,
        /// The rejected constraint, payload, and reason.
        source: Box<specta::datatype::InvalidRefinement>,
    },
    /// Explicit export reached a generic declaration. The enclosed definition identifies the type that needs a schema factory.
    UnsupportedGeneric(Box<NamedDataType>),
    /// A free parameter cannot be verified without a concrete definition.
    UnboundGeneric(Generic),
    /// The complete key space of a closed intersection could not be determined.
    ///
    /// For example, a map with arbitrary string keys prevents the exporter from checking the original input against a fixed list of keys. Accepting the remaining members alone could discard an unknown key before validation.
    UnsupportedStrictIntersection {
        /// Path of the enclosing object.
        path: Vec<Cow<'static, str>>,
        /// The constituent whose accepted keys could not be enumerated.
        part: Box<DataType>,
    },
    /// The shared TypeScript exporter could not represent the schema's output type.
    TypeScript(specta_typescript::Error),
    /// The primitive cannot be exported as a JavaScript number without precision loss.
    BigIntForbidden {
        /// The native primitive whose wire representation was not selected.
        primitive: Primitive,
        /// Complete named type path leading to the primitive.
        path: Vec<Cow<'static, str>>,
    },
    /// A key would not round-trip through a Zod object.
    InvalidMapKey {
        /// Path segments through the key, including nested enum variants.
        path: Vec<Cow<'static, str>>,
        /// The rejected node, reference chain, and violated key rule.
        reason: Box<crate::MapKeyError>,
    },
    /// An exported name contains unsupported characters.
    InvalidName {
        /// Source type path.
        path: String,
        /// Rejected exported name.
        name: Cow<'static, str>,
    },
    /// An exported name is reserved by the target language.
    ForbiddenName {
        /// Source type path.
        path: String,
        /// Rejected exported name.
        name: Cow<'static, str>,
    },
    /// No renderer owns this opaque type reference.
    UnsupportedOpaqueReference(OpaqueReference),
    /// The complete reference cannot resolve in the supplied type graph.
    DanglingNamedReference(NamedReference),
    /// Writing the rendered source failed.
    Write(fmt::Error),
}

impl RenderError {
    pub(crate) fn path(&self) -> Option<&[Cow<'static, str>]> {
        match self {
            Self::InvalidRefinement { path, .. }
            | Self::BigIntForbidden { path, .. }
            | Self::InvalidMapKey { path, .. }
            | Self::InvalidGeneric { path, .. }
            | Self::UnsupportedStrictIntersection { path, .. }
            | Self::UnverifiableSchema { path, .. } => Some(path),
            Self::TypeScript(error) => error.path(),
            _ => None,
        }
    }

    /// Preserve an unsupported primitive and the path used to reach it.
    pub(crate) const fn bigint_forbidden(
        primitive: Primitive,
        path: Vec<Cow<'static, str>>,
    ) -> Self {
        Self::BigIntForbidden { primitive, path }
    }

    /// Report an invalid exported identifier.
    pub(crate) fn invalid_name(path: String, name: impl Into<Cow<'static, str>>) -> Self {
        Self::InvalidName {
            path,
            name: name.into(),
        }
    }

    /// Report a reserved exported identifier.
    pub(crate) fn forbidden_name(path: String, name: impl Into<Cow<'static, str>>) -> Self {
        Self::ForbiddenName {
            path,
            name: name.into(),
        }
    }

    /// Preserve the opaque reference rejected by the renderer.
    pub(crate) const fn unsupported_opaque_reference(reference: OpaqueReference) -> Self {
        Self::UnsupportedOpaqueReference(reference)
    }

    /// Preserve the named reference that failed to resolve.
    pub(crate) const fn dangling_named_reference(reference: NamedReference) -> Self {
        Self::DanglingNamedReference(reference)
    }
}

impl From<fmt::Error> for RenderError {
    fn from(source: fmt::Error) -> Self {
        Self::Write(source)
    }
}

impl From<specta_typescript::Error> for RenderError {
    fn from(source: specta_typescript::Error) -> Self {
        Self::TypeScript(source)
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGeneric {
                path,
                declaration,
                issue,
                ..
            } => write!(
                formatter,
                "Invalid generic arguments for {} at '{}': {issue}",
                declaration.name,
                path.join(".")
            ),
            Self::UnverifiableSchema { path, reference } => write!(
                formatter,
                "Cannot verify the output of {} at '{}'",
                reference.type_name(),
                path.join(".")
            ),
            Self::InvalidRefinement { path, source } => write!(
                formatter,
                "Invalid refinement at '{}': {source}",
                path.join(".")
            ),
            Self::UnsupportedStrictIntersection { path, .. } => write!(
                formatter,
                "Cannot determine the accepted keys of the strict object at '{}'",
                path.join(".")
            ),
            Self::UnsupportedGeneric(declaration) => write!(
                formatter,
                "Explicit annotations require a concrete declaration for {}. Enable checked_factories(true) to check its generic factory, or use inferred annotations.",
                declaration.name
            ),
            Self::UnboundGeneric(parameter) => write!(
                formatter,
                "Cannot verify the output of the free type parameter '{}'",
                parameter.name()
            ),
            Self::TypeScript(source) => {
                write!(formatter, "Schema output type export failed: {source}")
            }
            Self::BigIntForbidden { path, .. } => write!(
                formatter,
                "Attempted to export {:?} but Specta forbids exporting BigInt-style types (usize, isize, i64, u64, i128, u128, f128) to avoid precision loss. For an integer sent as decimal text, apply Refinement::Decimal to its string wire type. Outside checked generation, a custom schema such as `specta_zod::define(\"z.bigint()\")` can describe a caller-provided bigint.",
                path.join(".")
            ),
            Self::InvalidMapKey { path, reason } => {
                write!(
                    formatter,
                    "Invalid map key at '{}': {reason}",
                    path.join(".")
                )
            }
            Self::InvalidName { path, name } => write!(
                formatter,
                "Attempted to export {path:?} but was unable to due to name {name:?} containing an invalid character. Try renaming it or using `#[specta(rename = \"new_name\")]`"
            ),
            Self::ForbiddenName { path, name } => write!(
                formatter,
                "Attempted to export {path:?} but was unable to due to name {name:?} being a reserved keyword in TypeScript. Try renaming it or using `#[specta(rename = \"new_name\")]`"
            ),
            Self::UnsupportedOpaqueReference(reference) => write!(
                formatter,
                "Found unsupported opaque reference '{}'. It is not supported by the Zod exporter.",
                reference.type_name()
            ),
            Self::DanglingNamedReference(reference) => {
                write!(
                    formatter,
                    "Found dangling named reference {reference:?}. The referenced type is missing from the resolved type collection."
                )
            }
            Self::Write(source) => write!(formatter, "Rendered source write failed: {source}"),
        }
    }
}

impl error::Error for RenderError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::InvalidRefinement { source, .. } => Some(source.as_ref()),
            Self::TypeScript(source) => Some(source),
            Self::InvalidMapKey { reason, .. } => Some(reason.as_ref()),
            Self::Write(source) => Some(source),
            Self::InvalidGeneric { .. }
            | Self::UnverifiableSchema { .. }
            | Self::UnsupportedGeneric(_)
            | Self::UnboundGeneric(_)
            | Self::UnsupportedStrictIntersection { .. }
            | Self::BigIntForbidden { .. }
            | Self::InvalidName { .. }
            | Self::ForbiddenName { .. }
            | Self::UnsupportedOpaqueReference(_)
            | Self::DanglingNamedReference(_) => None,
        }
    }
}
