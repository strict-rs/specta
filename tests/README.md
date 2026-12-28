# specta-tests

This crate exercises the derive macros, type registry, formatters, and exporters together. The integration test target starts at [`tests/mod.rs`](tests/mod.rs).

The public commands in [`src/lib.rs`](src/lib.rs) live in a separate crate from their [reflection tests](tests/functions.rs). Keeping them separate catches helpers that are visible only inside the crate that defines the commands.

## Run the Rust tests

Use the workspace Rust toolchain and put Bun on `PATH`. Install the TypeScript compiler from the test project's lockfile before running the suite from the workspace root.

```sh
(cd tests/typescript-typecheck && bun install --frozen-lockfile)
cargo test --all-features
```

The TypeScript and JSDoc compiler fixtures run both `tsc` and `bun check`. If the compiler is missing, check the install in `tests/typescript-typecheck`. For a snapshot failure, compare the generated declaration with the Rust input before accepting a change.

## Exercise generated TypeScript

In the relevant project directory, run `bun install --frozen-lockfile`, then `bun run test`. Each project generates fresh bindings from a Rust example before checking them.

| Directory                                      | What the project checks                               |
| ---------------------------------------------- | ----------------------------------------------------- |
| [`typescript-typecheck`](typescript-typecheck) | TypeScript declarations with `bun check`              |
| [`effect-typecheck`](effect-typecheck)         | Effect schemas, decoding, and encoding                |
| [`valibot-typecheck`](valibot-typecheck)       | Valibot schemas and runtime validation                |
| [`zod-typecheck`](zod-typecheck)               | Zod schemas, integer ranges, and serialization phases |

For the Kotlin compiler and JSON round-trip tests, follow the [Kotlin test instructions](kotlin-typecheck/README.md).
