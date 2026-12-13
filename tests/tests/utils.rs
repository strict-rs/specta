use std::{
    borrow::Cow,
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::Duration,
};

/// Isolate generated files and symlink targets, including concurrent invocations.
pub(crate) fn export_workspace() -> std::io::Result<tempfile::TempDir> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&directory)?;
    tempfile::tempdir_in(directory)
}

/// The native result of rendering a recursive declaration graph.
type RecursiveExport = Result<String, specta_typescript::Error>;

/// A bounded export can fail at thread creation, during the wait, or in the renderer.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ExportTimeout {
    /// The worker could not start.
    #[error(transparent)]
    Spawn(#[from] std::io::Error),
    /// The worker timed out or terminated before returning the export.
    #[error(transparent)]
    Receive(#[from] mpsc::RecvTimeoutError),
    /// A graph that should render failed.
    #[error(transparent)]
    Export(#[from] specta_typescript::Error),
    /// A rejected graph returned a different outcome.
    #[error(transparent)]
    Outcome(#[from] strict_test_support::PredicateFailure<RecursiveExport>),
}

/// Bound the wait for recursive exports while preserving the complete renderer outcome.
pub(crate) fn with_timeout(
    timeout: Duration,
    export: impl FnOnce() -> RecursiveExport + Send + 'static,
) -> Result<RecursiveExport, ExportTimeout> {
    let (sender, receiver) = mpsc::channel();
    let worker = thread::Builder::new().spawn(move || sender.send(export()))?;
    // A nonterminating recursion must not hold up the test process during shutdown.
    drop(worker);
    receiver.recv_timeout(timeout).map_err(Into::into)
}

/// Get a `String` representation of the filesystem.
/// This is used for snapshot testing multi-file exports.
pub fn fs_to_string(path: &Path) -> Result<String, std::io::Error> {
    let mut output = String::new();

    // Handle single file case
    if path.is_file() {
        let contents = fs::read(path)?;
        let name = path.file_name().unwrap().to_string_lossy();

        match String::from_utf8(contents) {
            Ok(text) => {
                let normalized = normalize_newlines(&text);
                output.push_str(&format!("{} ({} bytes)\n", name, normalized.len()));
                output.push_str("────────────────────────────────────────\n");

                for line in normalized.lines() {
                    output.push_str(&format!("{}\n", line));
                }
            }
            Err(err) => {
                output.push_str(&format!("{} ({} bytes)\n", name, err.as_bytes().len()));
                output.push_str("────────────────────────────────────────\n");
                output.push_str("[Binary file]\n");
            }
        }

        output.push_str("════════════════════════════════════════\n");
    } else {
        fs_to_string_impl(path, &mut output, "")?;
    }

    Ok(output)
}

fn fs_to_string_impl(
    current: &Path,
    output: &mut String,
    indent: &str,
) -> Result<(), std::io::Error> {
    let mut entries: Vec<PathBuf> = fs::read_dir(current)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();

    // Sort entries: directories first, then files, both alphabetically
    entries.sort_by(|a, b| {
        let a_is_dir = a.is_dir();
        let b_is_dir = b.is_dir();

        match (a_is_dir, b_is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.file_name().cmp(&b.file_name()),
        }
    });

    for entry in entries {
        let name = entry.file_name().unwrap().to_string_lossy();

        if entry.is_dir() {
            output.push_str(&format!("{}{}/\n", indent, name));
            fs_to_string_impl(&entry, output, &format!("{}  ", indent))?;
        } else {
            let contents = fs::read(&entry)?;

            // Try to read as UTF-8, otherwise show as binary
            match String::from_utf8(contents) {
                Ok(text) => {
                    let normalized = normalize_newlines(&text);
                    output.push_str(&format!(
                        "{}{} ({} bytes)\n",
                        indent,
                        name,
                        normalized.len()
                    ));
                    output.push_str(&format!(
                        "{}────────────────────────────────────────\n",
                        indent
                    ));

                    for line in normalized.lines() {
                        output.push_str(&format!("{}{}\n", indent, line));
                    }
                }
                Err(err) => {
                    output.push_str(&format!(
                        "{}{} ({} bytes)\n",
                        indent,
                        name,
                        err.as_bytes().len()
                    ));
                    output.push_str(&format!(
                        "{}────────────────────────────────────────\n",
                        indent
                    ));
                    output.push_str(&format!("{}[Binary file]\n", indent));
                }
            }

            output.push_str(&format!(
                "{}════════════════════════════════════════\n\n",
                indent
            ));
        }
    }

    Ok(())
}

fn normalize_newlines(text: &str) -> Cow<'_, str> {
    if text.contains("\r\n") {
        Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(text)
    }
}
