//! A playground for reproducing an issue with a small type graph.
//!
//! Register a type below to inspect both Serde directions, or pass `--sample` to see how a field alias and a missing title affect the result. A projection or export failure reaches the command with its original diagnostic.

use serde::{Deserialize, Serialize};
use specta::{Type, Types};

#[derive(Type, Serialize, Deserialize)]
#[specta(collect = false)]
struct Note {
    #[serde(alias = "text")]
    body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
}

fn main() -> Result<(), specta_typescript::Error> {
    let mut types = Types::default();
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--sample")
    {
        types.register_mut::<Note>();
    }
    let out = specta_typescript::Typescript::new().export(&types, specta_serde::PhasesFormat)?;
    println!("{out}");
    Ok(())
}
