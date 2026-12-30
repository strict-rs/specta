# specta-tests

This crate exercises the derive macros, type registry, formatters, and exporters together. The integration test target starts at [`tests/mod.rs`](tests/mod.rs).

The public commands in [`src/lib.rs`](src/lib.rs) live in a separate crate from their [reflection tests](tests/functions.rs). Keeping them separate catches helpers that are visible only inside the crate that defines the commands. The same crate supplies wire records to several binding generators so each runtime validates the same Rust declaration.

## Run the Rust tests

Use the workspace Rust toolchain and put Bun on `PATH`. Install the TypeScript compiler from the test project's lockfile before running the suite from the workspace root.

```sh
(cd tests/typescript-typecheck && bun install --frozen-lockfile)
cargo test --all-features
```

The [TypeScript and JSDoc compiler fixtures](tests/typescript_check.rs) run both `tsc` and `bun check` on the same temporary project. If the compiler is missing, check the install in `tests/typescript-typecheck` or set `SPECTA_TSC` to the compiler executable. For a snapshot failure, compare the generated declaration with the Rust input before accepting a change. The [native failure tests](tests/native_outcomes.rs) check the rejected datatype and its path even when two failures print alike.

## Exercise generated TypeScript

In the relevant project directory, run `bun install --frozen-lockfile`, then `bun run test`. Each project generates fresh bindings from a Rust example before checking them.

| Directory | Compiler checks | Runtime checks |
| --- | --- | --- |
| [`typescript-typecheck`](typescript-typecheck) | `bun check` and `tsc` check declarations, map keys, and rejected assignments. | Compile only. The declarations in `verify.ts` have no runtime implementation. |
| [`effect-typecheck`](effect-typecheck) | `bun check` and `tsc` check all four layouts against the [pinned Effect release](effect-typecheck/package.json), including recursive types and service requirements. | Decode and encode recursive values, check record keys, and run transformations with separate read and write services. |
| [`valibot-typecheck`](valibot-typecheck) | `bun check` checks the generated schemas, helpers, and inferred types. | Validate records, flattened fields, and transforming schema arguments. |
| [`zod-typecheck`](zod-typecheck) | `bun check` checks all four layouts, generic bounds, and the compile-only [alias assignments](zod-typecheck/serde-aliases.test.ts). | Validate both wire directions, integer ranges, Unicode, recursive factories, transformed outputs, and issue paths. |

After the four generators have run, use `bun check`, `bun lint`, and `bun test` at the workspace root. The root commands reuse generated bindings. Run the affected package's `bun run test` again after changing a Rust exporter. The test configuration repeats each runtime case three times, so the execution count includes repetitions.

The Effect exporter targets the latest stable release. In `tests/effect-typecheck`, compare `bun pm view effect@latest version` with the version in `package.json`, `bun.lock`, and the installed package. When the release advances, run `bun add --dev --exact effect@latest` and `bun run test`. Keep the manifest and lockfile together so a fresh install tests the same API. The [tree fixture](examples/effect_typecheck.rs) must preserve numeric labels after decoding and string labels after encoding, including on grandchildren. A runtime round trip alone cannot detect a lost TypeScript type.

For a failure involving a constraint, start with [`WireConstraints`](src/lib.rs) and its [wire values](wire-cases.ts). A `NonZeroU16` is a number in `port` and a string property name in `keys`. Check that the decoder preserves the valid record and rejects each invalid variation. Silently stripping a key can otherwise make a malformed record look valid. For directional behavior, compare the [Rust projection tests](tests/serde_phase_provenance.rs) with the modules produced by the [Zod generator](examples/zod_typecheck.rs).

For the Kotlin compiler and JSON round-trip tests, follow the [Kotlin test instructions](kotlin-typecheck/README.md).
