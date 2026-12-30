use std::{borrow::Cow, error};

use crate::{
    Types,
    datatype::{self, DataType, Declaration, Generic},
};

/// Error type returned by [`Format`] callbacks.
pub type FormatError = Box<dyn error::Error + Send + Sync + 'static>;

/// The entry in the graph where a failed formatting walk started.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum FormatRoot {
    /// A registered root. Two registrations of the same type still have distinct positions.
    Explicit {
        /// Zero-based position in the root list.
        index: usize,
        /// The root as returned by [`Format::map_types`], including concrete type arguments.
        datatype: Box<DataType>,
        /// The declaration targeted by a named root, when it resolves.
        declaration: Option<Box<Declaration>>,
    },
    /// The canonical definition of a registered type, including its bounds and defaults.
    Declaration(Box<Declaration>),
}

/// One structural step from a [`FormatRoot`] to a rejected node.
///
/// Names are kept intact. A field named `a.b` contributes a single step even though the diagnostic uses dots to separate fields.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FormatStep {
    /// A named field in a struct or variant.
    Field(String),
    /// A variant in an enum.
    Variant(String),
    /// A zero-based tuple or unnamed field position.
    Index(usize),
    /// The element type of a list.
    ListItem,
    /// The key type of a map.
    MapKey,
    /// The value type of a map.
    MapValue,
    /// The payload of a nullable type.
    Nullable,
    /// A constituent of an intersection.
    Intersection(usize),
    /// The body of a reference expanded at the use site.
    Inline,
    /// An argument supplied for a named parameter.
    Argument(Generic),
    /// A structural bound on a parameter.
    Bound(Generic),
    /// The default type of a parameter.
    Default(Generic),
}

/// The failure of [`Format::map_type`] at a specific node in [`Types::format`].
///
/// Downcast the returned [`FormatError`] to this type to inspect the node and its path. The original callback error remains available through [`Self::source`]. A failure in [`Format::map_types`] precedes the node walk and passes through unchanged.
#[derive(Debug)]
#[non_exhaustive]
pub struct FormatContext {
    /// The root or declaration that owns the rejected node.
    pub root: FormatRoot,
    /// Steps from the root to the rejected node, in traversal order.
    pub path: Vec<FormatStep>,
    /// The exact input the callback rejected.
    pub subject: DataType,
    /// The callback's own error, available for downcasting.
    pub source: FormatError,
}

impl std::fmt::Display for FormatContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "while formatting ")?;
        match &self.root {
            FormatRoot::Explicit {
                declaration: Some(declaration),
                ..
            }
            | FormatRoot::Declaration(declaration) => {
                f.write_str(&datatype::named_type_path(&declaration.datatype))?
            }
            FormatRoot::Explicit { index, .. } => write!(f, "root type #{index}")?,
        }
        for step in &self.path {
            match step {
                FormatStep::Field(name) | FormatStep::Variant(name) => write!(f, ".{name}")?,
                FormatStep::Index(index) => write!(f, ".{index}")?,
                FormatStep::ListItem => f.write_str(".<list_item>")?,
                FormatStep::MapKey => f.write_str(".<map_key>")?,
                FormatStep::MapValue => f.write_str(".<map_value>")?,
                FormatStep::Bound(generic) => write!(f, "<{}> bound", generic.name())?,
                FormatStep::Default(generic) => write!(f, "<{}> default", generic.name())?,
                // These steps identify a node in the graph without adding a field to the wire path.
                FormatStep::Inline
                | FormatStep::Nullable
                | FormatStep::Intersection(_)
                | FormatStep::Argument(_) => {}
            }
        }
        write!(f, ": {}", self.source)
    }
}

impl error::Error for FormatContext {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

/// Describes how a serialization format changes the reflected graph before export.
///
/// A formatter can rewrite declarations and individual datatypes to apply format-specific attributes. [`Types::format`] defines how the two operations compose.
///
/// For [Serde](https://serde.rs), use [`specta-serde`](https://docs.rs/specta-serde) to select a shared shape, a single direction, or both directions.
///
pub trait Format {
    /// Apply a map function to the full [`Types`] collection.
    ///
    /// Returns [`Cow::Borrowed`] when no changes are needed, or
    /// [`Cow::Owned`] when the formatter produces a transformed collection.
    fn map_types<'a>(
        &'a self,
        types: &'a Types,
    ) -> std::result::Result<Cow<'a, Types>, FormatError>;

    /// Map an individual [`DataType`] with access to the surrounding [`Types`].
    ///
    /// `types` must belong to the same formatting run as `dt`: either the
    /// collection returned by [`map_types`](Format::map_types), or a graph
    /// [`Types::format`] produced from that result. Exporters that format a
    /// single datatype without walking a whole graph pass the latter. Formats
    /// may rely on this to skip work `map_types` already did, such as
    /// validating the declarations `dt` references, so passing a collection
    /// from anywhere else can silently accept datatypes the format would
    /// reject.
    ///
    /// Returns [`Cow::Borrowed`] when no changes are needed, or
    /// [`Cow::Owned`] when the formatter produces a transformed datatype.
    ///
    /// [`Types::format`] then descends into the children of a result equal to
    /// `dt`, borrowed or owned. A result that differs from `dt`, borrowed or
    /// owned, ends the walk at that node: the formatter owns that subtree, so a
    /// formatter that rewrites a struct's fields never sees the nodes inside
    /// it, and the children of a replacement it returns are not formatted.
    fn map_type<'a>(
        &'a self,
        types: &'a Types,
        dt: &'a DataType,
    ) -> std::result::Result<Cow<'a, DataType>, FormatError>;

    /// Whether [`map_types`](Format::map_types) returns every declaration body, generic bound, and default in its final shape.
    ///
    /// By default [`Types::format`] offers every node of every declaration to
    /// [`map_type`](Format::map_type) after `map_types` has run, so a format
    /// that only implements `map_type` still reaches nested datatypes. A format
    /// whose `map_types` already rewrites the whole graph would only repeat that
    /// work, so it can return `true` to skip the walk. Roots are still formatted
    /// with `map_type`, and exporters still call it for datatypes that are not
    /// part of the graph.
    fn map_types_formats_declarations(&self) -> bool {
        false
    }
}

impl<T: Format + ?Sized> Format for &T {
    fn map_types<'a>(
        &'a self,
        types: &'a Types,
    ) -> std::result::Result<Cow<'a, Types>, FormatError> {
        (**self).map_types(types)
    }

    fn map_type<'a>(
        &'a self,
        types: &'a Types,
        dt: &'a DataType,
    ) -> std::result::Result<Cow<'a, DataType>, FormatError> {
        (**self).map_type(types, dt)
    }

    fn map_types_formats_declarations(&self) -> bool {
        (**self).map_types_formats_declarations()
    }
}

impl<T: Format + ?Sized> Format for Box<T> {
    fn map_types<'a>(
        &'a self,
        types: &'a Types,
    ) -> std::result::Result<Cow<'a, Types>, FormatError> {
        (**self).map_types(types)
    }

    fn map_type<'a>(
        &'a self,
        types: &'a Types,
        dt: &'a DataType,
    ) -> std::result::Result<Cow<'a, DataType>, FormatError> {
        (**self).map_type(types, dt)
    }

    fn map_types_formats_declarations(&self) -> bool {
        (**self).map_types_formats_declarations()
    }
}

// Assert dyn-safety
const _: Option<&dyn Format> = None;
