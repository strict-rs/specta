use std::{borrow::Cow, error, fmt};

use specta::datatype::{
    DataType, Generic, NamedDataType, NamedReference, OpaqueReference, Primitive,
};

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
        /// Source type path.
        path: String,
        /// The violated key rule.
        reason: Cow<'static, str>,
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
    /// Preserve an unsupported primitive and the path used to reach it.
    pub(crate) const fn bigint_forbidden(
        primitive: Primitive,
        path: Vec<Cow<'static, str>>,
    ) -> Self {
        Self::BigIntForbidden { primitive, path }
    }

    /// Preserve the key's path and the violated rule.
    pub(crate) fn invalid_map_key(
        path: impl Into<String>,
        reason: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::InvalidMapKey {
            path: path.into(),
            reason: reason.into(),
        }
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
            Self::UnsupportedStrictIntersection { path, .. } => write!(
                formatter,
                "Cannot determine the accepted keys of the strict object at '{}'",
                path.join(".")
            ),
            Self::UnsupportedGeneric(declaration) => write!(
                formatter,
                "Explicit generic schema projection is not implemented for {}",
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
                "Attempted to export {:?} but Specta forbids exporting BigInt-style types (usize, isize, i64, u64, i128, u128, f128) to avoid precision loss. Remap them to a Zod schema such as `specta_zod::define(\"z.bigint()\")` to override this.",
                path.join(".")
            ),
            Self::InvalidMapKey { path, reason } => {
                write!(formatter, "Invalid map key at '{path}': {reason}")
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
            Self::TypeScript(source) => Some(source),
            Self::Write(source) => Some(source),
            Self::UnsupportedGeneric(_)
            | Self::UnboundGeneric(_)
            | Self::UnsupportedStrictIntersection { .. }
            | Self::BigIntForbidden { .. }
            | Self::InvalidMapKey { .. }
            | Self::InvalidName { .. }
            | Self::ForbiddenName { .. }
            | Self::UnsupportedOpaqueReference(_)
            | Self::DanglingNamedReference(_) => None,
        }
    }
}
