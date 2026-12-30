# specta-jsonschema

Generate a schema for a complete JSON value or a set of reusable definitions. Add `specta-jsonschema`, `specta-serde`, and `specta` with its `derive` feature.

To validate a list of tasks, make the list itself the root of the schema.

```rust
use specta::Type;
use specta_jsonschema::JsonSchema;

#[derive(Type)]
struct Task {
    title: String,
    done: bool,
}

fn main() -> Result<(), specta_jsonschema::Error> {
    let schema = JsonSchema::default().export_type::<Vec<Task>>(specta_serde::Format)?;
    println!("{schema}");
    Ok(())
}
```

The document describes an array whose items reference the definition of `Task`. The default draft is 2020-12, which stores definitions under `$defs`. Select `SchemaVersion::Draft7` with `schema_version` for tools that expect `definitions`.

| [Method](https://docs.rs/specta-jsonschema) | Result                                                                                |
| ------------------------------------------- | ------------------------------------------------------------------------------------- |
| `export_type::<T>`                          | A JSON string with `T` as the root constraint                                         |
| `export_type_value::<T>`                    | The same document as a `serde_json::Value`                                            |
| `export` or `export_value`                  | A collection of definitions from a `specta::Types` registry without a root constraint |

Use `specta_serde::Phase::Deserialize` for values Rust will read and `Phase::Serialize` for values Rust writes. For example, a set can read a sequence with repeated elements. Only the serialized set guarantees unique elements. An explicit `Refinement::Unique` requires distinct scalar inputs as well.

JSON Schema measures text length in Unicode code points. Use `LengthUnit::UnicodeScalars` for that rule. A byte limit, a UTF-16 code unit limit, or a numeric comparison applied to a string property name requires a different check. Inspect `Error::InvalidRefinement` for the rejected rule, its payload, and the location that needs a different representation.
