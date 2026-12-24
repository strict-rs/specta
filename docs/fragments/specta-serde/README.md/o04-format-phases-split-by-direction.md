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
