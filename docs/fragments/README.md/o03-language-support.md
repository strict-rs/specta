## Language Support

| Language        | Status              | Exporter                                                          | Features                                          |
| --------------- | ------------------- | ----------------------------------------------------------------- | ------------------------------------------------- |
| **TypeScript**  | ✅ **Stable**       | [`specta-typescript`](https://crates.io/crates/specta-typescript) | Full type support, generics, unions               |
| **Swift**       | ✅ **Stable**       | [`specta-swift`](https://crates.io/crates/specta-swift)           | Idiomatic Swift, custom Codable, Duration support |
| **Elm**         | 🧪 **Experimental** | [`specta-elm`](https://crates.io/crates/specta-elm)               | Single-file modules, structs and Serde enums; no generics or recursion |
| **Rust**        | 🧪 **Experimental** | [`specta-rust`](https://crates.io/crates/specta-rust)             | Rust source, modules, generics; structural wire-only shapes error |
| **OpenAPI**     | 🧪 **Experimental** | [`specta-openapi`](https://crates.io/crates/specta-openapi)       | OpenAPI 3.1 schemas by default (3.0 opt-in), generics, JSON and YAML |
| **Go**          | 🧪 **Experimental** | [`specta-go`](https://crates.io/crates/specta-go)                 | Structs, generics, string enums, layouts, Serde   |
| **Kotlin**      | 🧪 **Experimental** | [`specta-kotlin`](https://crates.io/crates/specta-kotlin)         | Data/sealed classes, generics, optional Kotlinx   |
| **JSON Schema** | 🧪 **Experimental** | [`specta-jsonschema`](https://crates.io/crates/specta-jsonschema) | Draft 7/2019-09/2020-12, generics, Serde          |
| **Zod**         | 🧪 **Experimental** | [`specta-zod`](https://crates.io/crates/specta-zod)               | Zod 4 schemas, inferred types, generics, layouts  |
| **Valibot**     | 🧪 **Experimental** | [`specta-valibot`](https://crates.io/crates/specta-valibot)       | Valibot schemas, inferred types, generics, layouts |
| **Effect**      | 🧪 **Experimental** | [`specta-effect`](https://crates.io/crates/specta-effect)         | Effect 4.1 Schema values, generics, Serde, layouts  |
| **Python**      | 🧪 **Experimental** | [`specta-python`](./specta-python)                                | Python 3.13 TypedDicts and type hints             |
| **C#**          | 🧪 **Experimental** | `specta-csharp`                                                   | Records, enums, generics, namespaces, file layouts |
| **Java**        | 🧪 **Experimental** | `specta-java`                                                     | Java 17 records, enums, and sealed interfaces     |
