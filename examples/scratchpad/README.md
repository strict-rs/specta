# example-scratchpad

Use [the scratchpad](src/main.rs) to reproduce a TypeScript export issue with a small set of Rust types. Run `cargo run -p example-scratchpad` to print the export from an empty registry.

Derive `specta::Type` on a test struct and add `types.register_mut::<YourType>();` before the export. The example uses `specta_serde::PhasesFormat`, so a field with different serialization and deserialization names can produce separate declarations for the two directions.
