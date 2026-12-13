//! Export mutually recursive records as a single ReScript declaration group.

use specta::{Type, Types};

/// A parent in a mutually recursive relationship.
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct Parent {
    child: Option<Box<Child>>,
}

/// A child in a mutually recursive relationship.
#[derive(Type, serde::Serialize, serde::Deserialize)]
struct Child {
    parent: Option<Box<Parent>>,
}

/// Build the named declarations shared by the executable and its export test.
fn types() -> Types {
    Types::default().register::<Parent>()
}

#[cfg(test)]
mod tests;

/// The generated declarations checked by the ReScript compiler.
const OUTPUT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/generated/Recursive.res"
);

/// Use the same exporter for generation and comparison.
fn exporter() -> specta_rescript::ReScript {
    specta_rescript::ReScript::default().without_serde()
}

#[cfg(not(test))]
fn main() -> Result<(), specta_rescript::Error> {
    exporter().export_to(OUTPUT, &types())?;
    Ok(())
}
