# specta-kotlin

Generate Kotlin 1.9 or newer declarations using `specta-kotlin`, `specta-serde`, and the `derive` feature of `specta`.

```rust
use specta::{Type, Types};
use specta_kotlin::{Kotlin, Serialization};

#[derive(Type)]
struct Book {
    title: String,
    subtitle: Option<String>,
}

fn main() -> Result<(), specta_kotlin::Error> {
    let types = Types::default().register::<Book>();
    let source = Kotlin::default()
        .package("library.models")
        .serialization(Serialization::Kotlinx)
        .export(&types, specta_serde::Format)?;
    println!("{source}");
    Ok(())
}
```

The generated `Book` data class has a nullable `subtitle`. Choose the [serialization mode](https://docs.rs/specta-kotlin) according to how the Kotlin application uses the class.

| Mode | Kotlin setup |
| --- | --- |
| `Serialization::None` (default) | Use plain declarations without a serialization plugin. |
| `Serialization::Kotlinx` | Enable the serialization compiler plugin and include `kotlinx-serialization-core` and `kotlinx-serialization-json`. Generated enum serializers operate on JSON trees. |
