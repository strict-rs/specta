# Specta Serde

[Serde](https://serde.rs) support for [Specta](https://github.com/specta-rs/specta).

This applies Serde macro attributes on your types to the Specta generated types.

## Using with Specta TypeScript

`specta-serde` exposes two format implementations for usage with any of the exporter crates, like `specta-typescript`:

- `specta_serde::Format` produces a shared shape for serialization and deserialization.
- `specta_serde::PhasesFormat` separates the two wire shapes when they differ.

## `Format` (unified shape)

Use `Format` when Serde behavior is symmetric and only a single TypeScript type is needed.

An asymmetric attribute such as `#[serde(rename(serialize = "a", deserialize = "b"))]` requires separate wire shapes.

```rust
use specta::Types;
use specta_typescript::Typescript;

#[derive(specta::Type, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    user_id: u32,
}

let types = Types::default().register::<User>();

let output = Typescript::default()
    .export(&types, specta_serde::Format)
    .unwrap();

assert!(output.contains("export type User"));
assert!(output.contains("userId: number"));
```

## `PhasesFormat` (split by direction)

Use `PhasesFormat` when serialization and deserialization can differ. For a split declaration, the exporter writes `TypeName_Serialize`, `TypeName_Deserialize`, and their union `TypeName`.

Here `PreferMany` writes even a single tag as an array. Deserialization accepts either a string or an array, so the `Phased` override describes those directions separately.

```rust
use serde::{Deserialize, Serialize};
use serde_with::{OneOrMany, formats::PreferMany, serde_as};
use specta::{Type, Types};
use specta_typescript::Typescript;

#[derive(Type, Serialize, Deserialize)]
#[serde(untagged)]
enum OneOrManyString {
    One(String),
    Many(Vec<String>),
}

#[serde_as]
#[derive(Type, Serialize, Deserialize)]
struct Filters {
    #[serde_as(as = "OneOrMany<_, PreferMany>")]
    #[specta(type = specta_serde::Phased<Vec<String>, OneOrManyString>)]
    tags: Vec<String>,
}

let types = Types::default().register::<Filters>();

let output = Typescript::default()
    .export(&types, specta_serde::PhasesFormat)
    .unwrap();

assert!(output.contains("Filters_Serialize"));
assert!(output.contains("Filters_Deserialize"));
assert!(output.contains("OneOrManyString"));
```
