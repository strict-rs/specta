# specta-zod

Generate Zod schemas from Rust and use them to check values crossing an API boundary. Add `specta-zod`, `specta-serde`, and `specta` with its `derive` feature. Install `zod` in the TypeScript project.

```rust
use specta::{Type, Types};
use specta_zod::Zod;

#[derive(Type)]
struct Page {
    number: u8,
}

fn main() -> Result<(), specta_zod::Error> {
    let types = Types::default().register::<Page>();
    Zod::default().export_to("pages.ts", &types, specta_serde::Format)
}
```

The generated schema checks the range of the Rust integer. Both inputs below are JavaScript numbers, but only the first fits in a `u8`.

```ts
import { PageSchema } from './pages';

PageSchema.safeParse({ number: 255 }).success; // true
PageSchema.safeParse({ number: 256 }).success; // false
```

Choose [`TypeAnnotations`](https://docs.rs/specta-zod) with `Zod::type_annotations` when exporting a larger graph.

| Mode                 | Behavior                                                                                                   |
| -------------------- | ---------------------------------------------------------------------------------------------------------- |
| `Inferred` (default) | Supports generic schema factories.                                                                         |
| `Explicit`           | Emits lazy schemas with `z.ZodType<T>` annotations. Unresolved generic parameters produce an export error. |
