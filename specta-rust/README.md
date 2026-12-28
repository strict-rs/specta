# specta-rust

Generate Rust declarations from a Specta type registry. Add `specta-rust` and enable `derive` on `specta`. Use `Identity` when the generated code should follow the original Rust declarations.

```rust
use specta::{Type, Types};
use specta_rust::{Identity, Rust};

#[derive(Type)]
struct Point {
    x: i32,
    y: i32,
}

fn main() -> Result<(), specta_rust::Error> {
    let types = Types::default().register::<Point>();
    let source = Rust::default().export(&types, Identity)?;
    println!("{source}");
    Ok(())
}
```

The output contains a `pub struct Point` with two coordinates. Select `Layout::Modules` to preserve module boundaries when different modules declare types with the same name.

To inspect the serialized shape, pass `specta_serde::Format` from `specta-serde`. Applying Serde rules can turn a flattened field into an intersection. The [exporter](https://docs.rs/specta-rust) returns an error when that shape has no Rust representation.
