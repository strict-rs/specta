# selection-no-direct-deps

Run `cargo run -p selection-no-direct-deps` to exercise `specta_util::selection!` in a crate whose only dependency is `specta-util` with the `serde` feature.

The [example](src/main.rs) checks the generated values, nested lists, and trait implementations. Its fields named `serde` and `specta` also test name resolution in the macro expansion. Adding either crate as a direct dependency could hide an incorrect reference in the generated code.
