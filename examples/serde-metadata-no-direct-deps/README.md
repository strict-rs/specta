# serde-metadata-no-direct-deps

Run `cargo run -p serde-metadata-no-direct-deps` on its own. The example checks that `#[derive(Type)]` records Serde metadata when the dependency graph omits `specta-serde`.

[The local formatter](src/main.rs) reads the recorded attributes and changes `Demo.hello_world` to `RenamedDemo.helloWorld` in the TypeScript output. Both names are asserted. Running the example separately prevents another workspace member from enabling a feature that could hide [the original regression](https://github.com/specta-rs/specta/issues/590).
