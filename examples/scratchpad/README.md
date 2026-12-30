# example-scratchpad

Use [the scratchpad](src/main.rs) to reproduce a TypeScript export issue with a small set of Rust types. Run `cargo run -p example-scratchpad` to print the export from an empty registry.

Run `cargo run -p example-scratchpad -- --sample` to register `Note`. Compare `Note_Serialize` and `Note_Deserialize` in the output. Rust writes `body` and accepts either `body` or its alias `text` on input. A missing title illustrates a different rule. Rust omits `title` when it is `None`, but accepts both an omitted key and an explicit `null` on input.

For your own case, derive `specta::Type` on a test struct and add `types.register_mut::<YourType>();` before the export. Keep the Serde derives when using `#[serde(...)]` attributes. The example uses `specta_serde::PhasesFormat`, so a field with different serialization and deserialization names can produce separate declarations for the two directions.
