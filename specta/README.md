# specta

Describe Rust types once and reuse them across language bindings, runtime validators, and API schemas. Enable the `derive` feature on `specta` to derive `Type` for your own structs and enums.

```rust
use specta::{Type, Types};

#[derive(Type)]
struct Author {
    name: String,
}

#[derive(Type)]
struct Post {
    title: String,
    author: Author,
}

fn main() {
    let types = Types::default().register::<Post>();
    for ty in types.iter_sorted() {
        println!("{}", ty.name);
    }
}
```

This prints `Author` and `Post`. Registering `Post` follows its fields, so the registry also contains the declaration for `Author`. Pass the same registry to each exporter you need.

| To produce              | Use                                                      |
| ----------------------- | -------------------------------------------------------- |
| TypeScript declarations | [`specta-typescript`](https://docs.rs/specta-typescript) |
| Swift declarations      | [`specta-swift`](https://docs.rs/specta-swift)           |
| A JSON Schema document  | [`specta-jsonschema`](https://docs.rs/specta-jsonschema) |

For an API that uses Serde, pass [`specta_serde::Format`](https://docs.rs/specta-serde) to the exporter to apply rules such as field renames. To register types automatically, enable `collect` and call `specta::collect()`. Register concrete generic types explicitly.

See the [feature list](src/docs.md#feature-flags) for third-party types. Match each adapter to the dependency version, such as `chrono04`, `uuid1`, `smallvec1`, or `smallvec2`.
