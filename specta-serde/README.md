# Specta Serde

[Serde](https://serde.rs) support for [Specta](https://github.com/specta-rs/specta).

This crate applies the Serde attributes on your Rust types to the type graph an exporter reads.

## Using with Specta TypeScript

Choose the graph that describes the values your application sends or receives. The same choice works with other Specta exporters.

- `specta_serde::Format` produces a shared shape for serialization and deserialization.
- `specta_serde::PhasesFormat` separates the two wire shapes when they differ.
- `specta_serde::Phase::Serialize` and `specta_serde::Phase::Deserialize` each select one direction for the entire export.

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

## Export one direction

In the `Filters` example, pass `specta_serde::Phase::Deserialize` to `export` to describe requests that Rust can read. Pass `specta_serde::Phase::Serialize` for responses Rust writes. Both exports keep the name `Filters` and the original declaration handles. A directional container rename still applies. Select the direction before export if a generic parameter has different bounds or defaults on input and output.

| Rust field | Rust serializes | Rust accepts on input |
| --- | --- | --- |
| `value: Option<String>` | A required key with a string or `null` | An omitted key, a string, or `null` |
| `#[serde(skip_serializing_if = "Option::is_none")] value: Option<String>` | An omitted key or a string | An omitted key, a string, or `null` |
| `#[serde(default)] value: String` | A required string | An omitted key or a string |

A schema for the request validates the wire value. Rust still constructs defaults and applies custom decoding logic. For a custom codec, supply its wire type with `#[specta(type = ...)]`. Use `Phased` when the codec reads and writes different types.

To inspect a failure before rendering, call the selected formatter's `resolve_types(&types)`. Match `Error::kind()` and follow `declaration()`, `subject()`, and `path()` on the same error. For incompatible conversions, `conversion(Conversion::Into)`, `conversion(Conversion::From)`, and `conversion(Conversion::TryFrom)` expose the resolved wire targets. Keep the original registry to resolve a rejected handle.

When several rules can cause the same failure, inspect `Error::issue()`. For example, `ProjectionIssue::FieldAliasCollision` identifies the alias and the field that already accepts it. The last `ProjectionStep::Field` identifies the other field by its original Rust name. A key containing a dot still occupies one step. See the [alias and tuple tests](../tests/tests/serde_conversions.rs) for the corresponding Serde inputs and diagnostics.
