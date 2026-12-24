## Using with Specta TypeScript

Pass a formatter to the exporter to choose how it represents Serde's two directions.

- Use `specta_serde::Format` for a single shape that covers both directions.
- Use `specta_serde::PhasesFormat` to preserve separate serialization and deserialization shapes.
