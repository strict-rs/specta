use std::{borrow::Cow, error, fmt, io, panic::Location, path::PathBuf};

use crate::{Layout, RenderError};

/// The error type for the Zod exporter.
#[non_exhaustive]
pub struct Error {
    kind: ErrorKind,
}

/// Keep user-defined formatter and framework errors downcastable.
type FrameworkSource = Box<dyn error::Error + Send + Sync + 'static>;

/// Distinguish schema rendering from file operations and framework callbacks.
enum ErrorKind {
    Render(RenderError),
    DuplicateTypeName {
        name: Cow<'static, str>,
        first: String,
        second: String,
    },
    DuplicateExportName(String),
    Io(io::Error),
    ReadDir {
        path: PathBuf,
        source: io::Error,
    },
    Metadata {
        path: PathBuf,
        source: io::Error,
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
    /// Construct an error for framework-specific logic.
    pub fn framework(
        message: impl Into<Cow<'static, str>>,
        source: impl Into<Box<dyn error::Error + Send + Sync>>,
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

    pub(crate) const fn duplicate_export_name(name: String) -> Self {
        Self {
            kind: ErrorKind::DuplicateExportName(name),
        }
    }

    pub(crate) const fn read_dir(path: PathBuf, source: io::Error) -> Self {
        Self {
            kind: ErrorKind::ReadDir { path, source },
        }
    }

    pub(crate) const fn metadata(path: PathBuf, source: io::Error) -> Self {
        Self {
            kind: ErrorKind::Metadata { path, source },
        }
    }

    pub(crate) const fn remove_file(path: PathBuf, source: io::Error) -> Self {
        Self {
            kind: ErrorKind::RemoveFile { path, source },
        }
    }

    pub(crate) const fn remove_dir(path: PathBuf, source: io::Error) -> Self {
        Self {
            kind: ErrorKind::RemoveDir { path, source },
        }
    }

    pub(crate) const fn unable_to_export(layout: Layout) -> Self {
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

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self {
            kind: ErrorKind::Io(error),
        }
    }
}

impl From<RenderError> for Error {
    fn from(source: RenderError) -> Self {
        Self {
            kind: ErrorKind::Render(source),
        }
    }
}

impl From<fmt::Error> for Error {
    fn from(source: fmt::Error) -> Self {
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
            ErrorKind::Render(source) => fmt::Display::fmt(source, f),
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
