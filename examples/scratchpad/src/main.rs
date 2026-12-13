//! A minimal entry point for experimenting with directional TypeScript exports.

use specta::Types;

fn main() -> Result<(), specta_typescript::Error> {
    let out = specta_typescript::Typescript::new()
        .export(&Types::default(), specta_serde::PhasesFormat)?;
    println!("{out}");
    Ok(())
}
