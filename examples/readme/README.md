# example-readme

These binaries exercise the examples in the [Specta README](../../README.md). Run each from the workspace root to execute the example and any assertions it contains.

| Command | Expected result |
| --- | --- |
| `cargo run -p example-readme --bin typescript` | Checks that the Serde field rename appears in TypeScript. |
| `cargo run -p example-readme --bin collect` | Checks that collection includes `MyEnum` and excludes `DontExportMe`. |
| `cargo run -p example-readme --bin multi_language` | Checks the optional email field in TypeScript and the public `User` struct in Swift. |
| `cargo run -p example-readme --bin effect` | Writes an Effect schema for `User` to `schemas.ts` in the current directory. |

The three assertion-based binaries exit silently on success. Run the `effect` example in a directory where it can write `schemas.ts`.
