# specta-openapi

Build an OpenAPI document with reusable schemas for your Rust request and response types. Use `specta-openapi`, `specta-serde`, and `specta` with the `derive` feature.

```rust
use specta::{Type, Types};
use specta_openapi::OpenApi;

#[derive(Type)]
struct Ticket {
    id: u32,
    subject: String,
}

fn main() -> Result<(), specta_openapi::Error> {
    let types = Types::default().register::<Ticket>();
    let document = OpenApi::default()
        .title("Support API")
        .version("1.0.0")
        .export(&types, specta_serde::Format)?;
    println!("{document}");
    Ok(())
}
```

Look for `Ticket` in `components.schemas`. The `version` setting identifies the API release. The [exporter](https://docs.rs/specta-openapi) targets OpenAPI 3.1 by default. Use `.oas_version(OasVersion::V3_0)` for a consumer that requires OpenAPI 3.0.

For an operation whose request and response differ under Serde, pass `specta_serde::PhasesFormat`. Request bodies and parameters then use the deserialization shape, and responses use the serialization shape.
