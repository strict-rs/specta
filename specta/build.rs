//! Build script for configuring nightly-only cfg flags.
//!
//! This build script enables the `is_nightly` cfg when running on a nightly
//! compiler (or when `RUSTC_BOOTSTRAP` is set) so crate code can conditionally
//! compile nightly-specific behavior.

use std::{
    env,
    io::{self, Write as _},
};

use rustc_version::{Channel, version_meta};

fn main() -> io::Result<()> {
    let mut directives = io::stdout().lock();
    writeln!(directives, "cargo::rustc-check-cfg=cfg(is_nightly)")?;
    let is_nightly = env::var("RUSTC_BOOTSTRAP").is_ok()
        || version_meta().is_ok_and(|metadata| metadata.channel == Channel::Nightly);

    if is_nightly {
        writeln!(directives, "cargo::rustc-cfg=is_nightly")?;
    }
    directives.flush()
}
