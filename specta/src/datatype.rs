//! Types related to working with [`DataType`]. Exposed for advanced users.

mod attributes;
mod r#enum;
mod fields;
#[cfg(feature = "function")]
mod function;
mod generic;
mod list;
mod map;
mod named;
mod primitive;
mod reference;
mod refinement;
mod r#struct;
mod tuple;

pub use attributes::Attributes;
pub use r#enum::{Enum, Variant, VariantBuilder};
pub use fields::{Field, Fields, NamedFields, StructBuilder, UnnamedFields};
#[cfg(feature = "function")]
#[cfg_attr(docsrs, doc(cfg(feature = "function")))]
pub use function::Function;
pub use generic::{Generic, GenericDefinition};
pub use list::List;
pub use map::Map;
pub(crate) use named::named_type_path;
pub use named::{Declaration, Deprecated, NamedDataType, inline};
pub use primitive::Primitive;
pub use reference::{
    NamedReference, NamedReferenceType, OpaqueReference, RecursiveInlineType, Reference,
};
pub use refinement::{
    Finite, InvalidRefinement, LengthUnit, Literal, NonFinite, Refinement, RefinementIssue,
};

pub(crate) use reference::RecursiveInlineFrame;
pub use r#struct::Struct;
pub use tuple::Tuple;

pub(crate) use reference::NamedId;

/// Runtime type-erased representation of a Rust type.
///
/// A language exporter takes this general format and converts it into a language specific syntax.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DataType {
    /// A primitive scalar type like integers, floats, booleans, chars, or strings.
    Primitive(Primitive),
    /// A sequential collection type.
    List(List),
    /// A map/dictionary type.
    Map(Map),
    /// A struct type with named, unnamed, or unit fields.
    Struct(Struct),
    /// An enum type.
    Enum(Enum),
    /// A tuple type.
    Tuple(Tuple),
    /// A nullable wrapper around another type.
    Nullable(Box<DataType>),
    /// A structural intersection of multiple object-like types.
    Intersection(Vec<DataType>),
    /// A placeholder for a generic type defined on the parent [`NamedDataType`].
    /// Rendered as `T` in a declaration body, a bound, or a default. [`Type::definition`](crate::Type::definition) returns an instantiated type. See [`Generic`] for the scope of each parameter.
    Generic(Generic),
    /// A reference to another named or opaque type.
    Reference(Reference),
}
