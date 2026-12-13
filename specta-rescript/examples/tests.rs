//! Each example runs this contract with its own types, configuration, and output file.

use std::{fs, io};

use strict_test_support::{ComparisonFailure, ensure_eq};

/// Retain the native failure or the full pair of differing declarations.
#[derive(Debug, thiserror::Error)]
enum ExampleError {
    /// An example could not be rendered.
    #[error(transparent)]
    Export(#[from] specta_rescript::Error),
    /// The committed ReScript program could not be read.
    #[error(transparent)]
    Read(#[from] io::Error),
    /// The normalized declarations differ from the committed program.
    #[error(transparent)]
    Output(#[from] ComparisonFailure<String, String>),
}

#[test]
fn exported_declarations_match_the_compiled_example() -> Result<(), ExampleError> {
    let actual = super::exporter().export(&super::types())?;
    let expected = fs::read_to_string(super::OUTPUT)?;
    ensure_eq(
        actual.replace("\r\n", "\n"),
        expected.replace("\r\n", "\n"),
        "the example must emit the checked ReScript declarations",
    )
    .map(drop)
    .map_err(Into::into)
}
