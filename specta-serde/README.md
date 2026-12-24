<!-- Do not edit; generated file. -->

# Specta Serde

[Serde](https://serde.rs) support for [Specta](https://github.com/specta-rs/specta).

This applies Serde macro attributes on your types to the Specta generated types.

## Using with Specta TypeScript

Pass a formatter to the exporter to choose how it represents Serde's two directions.

- Use `specta_serde::Format` for a single shape that covers both directions.
- Use `specta_serde::PhasesFormat` to preserve separate serialization and deserialization shapes.

## Export a shared shape with `Format`

When Serde uses the same field name in both directions, the exporter can use that name in a single TypeScript type. Here, `user_id` becomes `userId`.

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

`Format` can widen a shared shape, for example by marking a conditionally serialized field as optional. It returns an error when it cannot safely combine the two directions. Use `PhasesFormat` when callers need the exact shape in each direction.

## Export each direction with `PhasesFormat`

`PhasesFormat` splits definitions whose wire shapes differ and keeps unchanged definitions shared. In this example, `Filters_Serialize` emits a list of tags, while `Filters_Deserialize` accepts either a single string or a list.

Use `#[specta(type = specta_serde::Phased<SerializeTy, DeserializeTy>)]` to describe how a custom codec transforms the field. Directional Serde attributes include `serialize_with`, `deserialize_with`, `from`, `into`, and `try_from`.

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
