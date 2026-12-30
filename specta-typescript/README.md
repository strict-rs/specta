# specta-typescript

Generate TypeScript declarations for the data your Rust application sends. Add `specta-typescript`, `specta-serde`, and `specta` with its `derive` feature.

```rust
use specta::{Type, Types};
use specta_typescript::{ObjectDeclaration, Typescript};

#[derive(Type)]
struct Message {
    body: String,
    tags: Vec<String>,
}

fn main() -> Result<(), specta_typescript::Error> {
    let types = Types::default().register::<Message>();
    Typescript::default()
        .object_declaration(ObjectDeclaration::Interface)
        .export_to("bindings.ts", &types, specta_serde::Format)
}
```

Import `Message` from `./bindings` to type a value with a string body and an array of tags. Omit `object_declaration` to use the default type alias. For declarations in memory, `export` returns the source as a string.

If two Rust modules define a `Message`, the default flat layout cannot use both names. Choose `Layout::Namespaces` for one file with separate namespaces, or `Layout::Files` with an output directory for one file per module.

Inspect `Error::collision()` to identify both declarations. Two invocations of the same macro can produce identical source locations. Use the declaration handles with the registry to tell them apart. For a rejected datatype, `Error::kind()` retains the original cause and `Error::path()` keeps each field name in one segment, even if it contains a dot.

A TypeScript declaration can preserve literal discriminants, structural generic bounds, and distinct brands. It cannot check a string's length, the spelling of a decimal counter, or a numeric range at runtime. For executable checks, choose a schema exporter such as [`specta-zod`](../specta-zod/README.md) and compile the generated module in your application.

Run `cargo run -p example-basic-ts` in the Specta workspace to see how Serde renames appear in the generated types. The [API reference](https://docs.rs/specta-typescript) also covers JSDoc output and custom type mappings.
