# specta-csharp

Generate C# records, enums, and class hierarchies for a .NET client. Add `specta-csharp`, `specta-serde`, and `specta` with its `derive` feature. The generated code uses required members from C# 11.

```rust
use specta::{Type, Types};
use specta_csharp::CSharp;

#[derive(Type)]
struct Contact {
    name: String,
    phone: Option<String>,
}

fn main() -> Result<(), specta_csharp::Error> {
    let types = Types::default().register::<Contact>();
    CSharp::default()
        .namespace("Directory.Models")
        .export_to("Models.cs", &types, specta_serde::Format)
}
```

Open `Models.cs` to see the `Contact` record in `Directory.Models` with a nullable phone number. For one file per type, choose `Layout::Files` and pass a directory to `export_to`.

The [C# exporter](https://docs.rs/specta-csharp) writes property names for `System.Text.Json`. For Rust enum variants that carry data, supply a converter that maps the generated class hierarchy to your chosen JSON representation.
