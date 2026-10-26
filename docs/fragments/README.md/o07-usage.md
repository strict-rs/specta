## Usage

Add the [`specta`](https://docs.rs/specta) crate along with any Specta language exporter crate:

```bash
# Core Specta library
cargo add specta

# Language exporters (choose one or more)
cargo add specta_typescript  # TypeScript (stable)
cargo add specta_swift       # Swift (stable)
cargo add specta_rust        # Rust (experimental)
cargo add specta_openapi     # OpenAPI 3.1 schemas by default, 3.0 opt-in (JSON or YAML)
cargo add specta_java        # Java 17 (experimental)
cargo add specta_go           # Go (experimental)
cargo add specta-python      # Python 3.13 type hints (experimental)
cargo add specta_kotlin       # Kotlin (experimental)
cargo add specta_jsonschema   # JSON Schema (experimental)
cargo add specta_zod          # Zod schemas (experimental)
cargo add specta-valibot      # Valibot schemas (experimental)
cargo add specta-csharp       # C# (experimental)
```

Then you can use Specta like following:
