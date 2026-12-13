# Exported decoder runtime tests

- Exercise the TypeScript emitted by the Rust fixture generator through Bun and Zod. Keep fixture contracts synthetic and defined in Rust.
- Cover accepted values and rejected boundary violations by decoding values; generated-source substring matches do not establish decoder behavior.
- Use `bun run test:runtime` from the repository root to regenerate fixture modules and execute the suite. Generated fixture modules belong in the ignored `.runtime-fixtures/` directory.
