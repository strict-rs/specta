use std::{borrow::Cow, error, fmt, io, panic::Location, path::PathBuf};

use crate::{Layout, RenderError};

/// The error type for the Zod exporter.
///
/// Use [`std::error::Error::source`] to inspect the failing step. A formatter can return its own error before rendering begins. A schema rendering failure has a [`RenderError`] source. If the companion TypeScript declaration failed, [`RenderError::TypeScript`] in turn exposes the original `specta_typescript::Error`.
#[non_exhaustive]
pub struct Error {
    kind: ErrorKind,
}

type FrameworkSource = Box<dyn error::Error + Send + Sync + 'static>;

enum ErrorKind {
    Render(RenderError),
    DuplicateTypeName {
        name: Cow<'static, str>,
        first: String,
        second: String,
    },
    DuplicateExportName(String),
    /// Two types in one scope get the same schema name from the configured
    /// `SchemaNames`.
    DuplicateSchemaName {
        name: String,
        first: String,
        second: String,
    },
    Io(io::Error),
    ReadDir {
        path: PathBuf,
        source: io::Error,
    },
    Metadata {
        path: PathBuf,
        source: io::Error,
    },
    /// The files layout requires a directory, but the output path is an
    /// ordinary file. That file is left untouched rather than deleted.
    ExpectedDirectory {
        path: PathBuf,
    },
    RemoveFile {
        path: PathBuf,
        source: io::Error,
    },
    RemoveDir {
        path: PathBuf,
        source: io::Error,
    },
    Framework {
        message: Cow<'static, str>,
        source: FrameworkSource,
    },
    UnableToExport(Layout),
}

impl Error {
    /// Borrow the failure raised while rendering a schema or its companion TypeScript declaration.
    ///
    /// Both [`crate::primitives`] and [`crate::Zod::export`] preserve the same [`RenderError`] available through [`std::error::Error::source`]. A format, framework, layout, naming collision, or filesystem error returns `None`. In that case the original error still describes the failed operation.
    ///
    /// See [`RenderError`] for an example that inspects the primitive and field path without consuming this error.
    #[must_use]
    pub const fn render_error(&self) -> Option<&RenderError> {
        match &self.kind {
            ErrorKind::Render(error) => Some(error),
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

    pub(crate) fn duplicate_type_name(
        name: Cow<'static, str>,
        first: Location<'static>,
        second: Location<'static>,
    ) -> Self {
        Self {
            kind: ErrorKind::DuplicateTypeName {
                name,
                first: format_location(first),
                second: format_location(second),
            },
        }
    }

    pub(crate) fn duplicate_export_name(name: String) -> Self {
        Self {
            kind: ErrorKind::DuplicateExportName(name),
        }
    }

    pub(crate) fn duplicate_schema_name(
        name: String,
        first: Location<'static>,
        second: Location<'static>,
    ) -> Self {
        Self {
            kind: ErrorKind::DuplicateSchemaName {
                name,
                first: format_location(first),
                second: format_location(second),
            },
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
            kind: ErrorKind::Framework {
                message: message.into(),
                source,
            },
        }
    }
}

impl From<RenderError> for Error {
    fn from(error: RenderError) -> Self {
        Self {
            kind: ErrorKind::Render(error),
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
            ErrorKind::Render(error) => fmt::Display::fmt(error, f),
            ErrorKind::DuplicateTypeName {
                name,
                first,
                second,
            } => write!(
                f,
                "Detected multiple types with the same name: {name:?} at {first} and {second}"
            ),
            ErrorKind::DuplicateExportName(name) => write!(
                f,
                "Detected multiple namespace exports with the name {name:?}"
            ),
            ErrorKind::DuplicateSchemaName {
                name,
                first,
                second,
            } => write!(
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
            ErrorKind::Render(error) => Some(error),
            ErrorKind::Io(error) => Some(error),
            ErrorKind::ReadDir { source, .. }
            | ErrorKind::Metadata { source, .. }
            | ErrorKind::RemoveFile { source, .. }
            | ErrorKind::RemoveDir { source, .. } => Some(source),
            ErrorKind::Framework { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

fn format_location(location: Location<'static>) -> String {
    format!(
        "{}:{}:{}",
        location.file(),
        location.line(),
        location.column()
    )
}
