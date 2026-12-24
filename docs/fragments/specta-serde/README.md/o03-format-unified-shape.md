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
