use std::{borrow::Cow, error, fmt, io, path::PathBuf};

use specta::{
    Types,
    datatype::{Declaration, NamedDataType},
};

use crate::{Layout, NameCollision, RenderError, render_error::Failure};

/// The error type for the Zod exporter.
///
/// Use [`std::error::Error::source`] to inspect the failing step. A formatter can return its own error before rendering begins. A schema rendering failure has a [`RenderError`] source. If the companion TypeScript declaration failed, [`RenderError::TypeScript`] in turn exposes the original `specta_typescript::Error`.
#[non_exhaustive]
pub struct Error {
    kind: ErrorKind,
}

type FrameworkSource = Box<dyn error::Error + Send + Sync + 'static>;

/// The operation that failed, together with its original inputs and source.
#[derive(Debug)]
#[non_exhaustive]
pub enum ErrorKind {
    /// A schema or its companion type could not be rendered.
    Render {
        /// The original renderer failure.
        source: Box<RenderError>,
        /// The declaration being exported. Inline expressions can have no enclosing declaration.
        declaration: Option<Box<Declaration>>,
        /// The use site for a failure whose native variant holds only the rejected value. Use [`Error::path`] for the path across all renderers.
        location: Option<Vec<Cow<'static, str>>>,
    },
    /// Two type names coincide in the selected layout.
    DuplicateTypeName(NameCollision),
    /// Two namespace exports would bind the same name.
    DuplicateExportName(NameCollision),
    /// Two types in one scope get the same schema name from the configured
    /// `SchemaNames`.
    DuplicateSchemaName(NameCollision),
    /// An I/O operation failed.
    Io(io::Error),
    /// An output directory could not be read.
    ReadDir {
        /// The directory being read.
        path: PathBuf,
        /// The filesystem error.
        source: io::Error,
    },
    /// The exporter could not inspect a path.
    Metadata {
        /// The entry being inspected.
        path: PathBuf,
        /// The filesystem error.
        source: io::Error,
    },
    /// The files layout requires a directory, but the output path is an
    /// ordinary file. That file is left untouched rather than deleted.
    ExpectedDirectory {
        /// The occupied output path.
        path: PathBuf,
    },
    /// The exporter could not delete a stale output.
    RemoveFile {
        /// The stale file.
        path: PathBuf,
        /// The filesystem error.
        source: io::Error,
    },
    /// The exporter could not delete an empty directory.
    RemoveDir {
        /// The empty directory.
        path: PathBuf,
        /// The filesystem error.
        source: io::Error,
    },
    /// A framework callback reported a failure.
    Framework {
        /// The callback's description.
        message: Cow<'static, str>,
        /// The error returned by the callback.
        source: FrameworkSource,
    },
    /// A formatter rejected a graph or value before rendering.
    Format {
        /// The formatting operation.
        message: Cow<'static, str>,
        /// The native formatter error.
        source: specta::FormatError,
    },
    /// The selected layout requires file output.
    UnableToExport(Layout),
}

impl Error {
    /// Inspect the failed operation and its inputs.
    pub const fn kind(&self) -> &ErrorKind {
        &self.kind
    }

    /// Return both origins of a conflicting type, schema, or namespace binding.
    pub const fn collision(&self) -> Option<&NameCollision> {
        match &self.kind {
            ErrorKind::DuplicateTypeName(collision)
            | ErrorKind::DuplicateSchemaName(collision)
            | ErrorKind::DuplicateExportName(collision) => Some(collision),
            _ => None,
        }
    }

    /// The original declaration whose rendering failed, before adapting its TypeScript alias.
    pub fn declaration(&self) -> Option<&Declaration> {
        match &self.kind {
            ErrorKind::Render { declaration, .. } => declaration.as_deref(),
            _ => None,
        }
    }

    /// The path to a rejected value, including a failure in its companion TypeScript declaration.
    ///
    /// An empty slice identifies the root of a fragment. A field named `a.b` occupies a single segment. A failure outside a value walk, such as a duplicate name, has no field path.
    pub fn path(&self) -> Option<&[Cow<'static, str>]> {
        match &self.kind {
            ErrorKind::Render {
                source, location, ..
            } => source.path().or(location.as_deref()),
            _ => None,
        }
    }

    pub(crate) fn rendering(types: &Types, ndt: &NamedDataType, failure: Failure) -> Self {
        Self {
            kind: ErrorKind::Render {
                declaration: Some(Box::new(Declaration::capture(types, ndt))),
                source: failure.source,
                location: failure.location,
            },
        }
    }

    /// Borrow the failure raised while rendering a schema or its companion TypeScript declaration.
    ///
    /// Both [`crate::primitives`] and [`crate::Zod::export`] preserve the same [`RenderError`] available through [`std::error::Error::source`]. A format, framework, layout, naming collision, or filesystem error returns `None`. In that case the original error still describes the failed operation.
    ///
    /// See [`RenderError`] for an example that inspects the primitive and field path without consuming this error.
    #[must_use]
    pub const fn render_error(&self) -> Option<&RenderError> {
        match &self.kind {
            ErrorKind::Render { source, .. } => Some(source),
            _ => None,
        }
    }

    /// Construct an error for framework-specific logic.
    pub fn framework(
        message: impl Into<Cow<'static, str>>,
        source: impl Into<Box<dyn std::error::Error + Send + Sync>>,
    ) -> Self {
        Self {
            kind: ErrorKind::Framework {
                message: message.into(),
                source: source.into(),
            },
        }
    }

    pub(crate) fn duplicate_type_name(collision: NameCollision) -> Self {
        Self {
            kind: ErrorKind::DuplicateTypeName(collision),
        }
    }

    pub(crate) fn duplicate_export_name(collision: NameCollision) -> Self {
        Self {
            kind: ErrorKind::DuplicateExportName(collision),
        }
    }

    pub(crate) fn duplicate_schema_name(collision: NameCollision) -> Self {
        Self {
            kind: ErrorKind::DuplicateSchemaName(collision),
        }
    }

    pub(crate) fn read_dir(path: PathBuf, source: io::Error) -> Self {
        Self {
            kind: ErrorKind::ReadDir { path, source },
        }
    }

    pub(crate) fn metadata(path: PathBuf, source: io::Error) -> Self {
        Self {
            kind: ErrorKind::Metadata { path, source },
        }
    }

    pub(crate) fn expected_directory(path: PathBuf) -> Self {
        Self {
            kind: ErrorKind::ExpectedDirectory { path },
        }
    }

    pub(crate) fn remove_file(path: PathBuf, source: io::Error) -> Self {
        Self {
            kind: ErrorKind::RemoveFile { path, source },
        }
    }

    pub(crate) fn remove_dir(path: PathBuf, source: io::Error) -> Self {
        Self {
            kind: ErrorKind::RemoveDir { path, source },
        }
    }

    pub(crate) fn unable_to_export(layout: Layout) -> Self {
        Self {
            kind: ErrorKind::UnableToExport(layout),
        }
    }

    pub(crate) fn format(
        message: impl Into<Cow<'static, str>>,
        source: specta::FormatError,
    ) -> Self {
        Self {
            kind: ErrorKind::Format {
                message: message.into(),
                source,
            },
        }
    }
}

impl From<RenderError> for Error {
    fn from(error: RenderError) -> Self {
        Failure::from(error).into()
    }
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self {
            kind: ErrorKind::Render {
                source: failure.source,
                declaration: None,
                location: failure.location,
            },
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self {
            kind: ErrorKind::Io(error),
        }
    }
}

impl From<std::fmt::Error> for Error {
    fn from(source: std::fmt::Error) -> Self {
        Self {
            kind: ErrorKind::Framework {
                message: Cow::Borrowed("Formatting error"),
                source: Box::new(source),
            },
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Render { source, .. } => fmt::Display::fmt(source, f),
            ErrorKind::DuplicateTypeName(NameCollision {
                name,
                first,
                second,
            }) => write!(
                f,
                "Detected multiple types with the same name: {name:?} at {first} and {second}"
            ),
            ErrorKind::DuplicateExportName(NameCollision { name, .. }) => write!(
                f,
                "Detected multiple namespace exports with the name {name:?}"
            ),
            ErrorKind::DuplicateSchemaName(NameCollision {
                name,
                first,
                second,
            }) => write!(
                f,
                "Detected multiple types whose schema has the same name: {name:?} at {first} and {second}"
            ),
            ErrorKind::Io(err) => write!(f, "IO error: {err}"),
            ErrorKind::ReadDir { path, source } => {
                write!(f, "Failed to read directory '{}': {source}", path.display())
            }
            ErrorKind::Metadata { path, source } => {
                write!(
                    f,
                    "Failed to read metadata for '{}': {source}",
                    path.display()
                )
            }
            ErrorKind::ExpectedDirectory { path } => write!(
                f,
                "The files layout requires '{}' to be a directory, but it is an existing file. Refusing to delete it.",
                path.display()
            ),
            ErrorKind::RemoveFile { path, source } => {
                write!(f, "Failed to remove file '{}': {source}", path.display())
            }
            ErrorKind::RemoveDir { path, source } => {
                write!(
                    f,
                    "Failed to remove directory '{}': {source}",
                    path.display()
                )
            }
            ErrorKind::Format { message, source } => write!(f, "Format error: {message}: {source}"),
            ErrorKind::Framework { message, source } => {
                let source = source.to_string();
                if message.is_empty() && source.is_empty() {
                    write!(f, "Framework error")
                } else if source.is_empty() {
                    write!(f, "Framework error: {message}")
                } else {
                    write!(f, "Framework error: {message}: {source}")
                }
            }
            ErrorKind::UnableToExport(layout) => {
                write!(
                    f,
                    "Unable to export layout {layout} with `Zod::export`. Use `Zod::export_to` or change layout."
                )
            }
        }
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl error::Error for Error {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match &self.kind {
            ErrorKind::Render { source, .. } => Some(source.as_ref()),
            ErrorKind::Io(error) => Some(error),
            ErrorKind::ReadDir { source, .. }
            | ErrorKind::Metadata { source, .. }
            | ErrorKind::RemoveFile { source, .. }
            | ErrorKind::RemoveDir { source, .. } => Some(source),
            ErrorKind::Format { source, .. } | ErrorKind::Framework { source, .. } => {
                Some(source.as_ref())
            }
            _ => None,
        }
    }
}
