# specta-zod

Generate Zod schemas from Rust and use them to check values crossing an API boundary. Add `specta-zod`, `specta-serde`, and `specta` with its `derive` feature. Install Zod 4 in the TypeScript project.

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

## Choose when schemas initialize

Use [`TypeAnnotations`](src/zod.rs) with `Zod::type_annotations` to select how concrete schemas initialize. Named references are lazy in both modes, so a record can refer to a schema declared later in the file.

| Mode | Concrete schema | Generic declaration by default |
| --- | --- | --- |
| `Inferred` (default) | Initializes a `z.ZodType<T>` directly | Emits a schema factory |
| `Explicit` | Defers the initializer of a `z.ZodType<T>` with `z.lazy` | Returns `RenderError::UnsupportedGeneric` with the declaration |

## Check a factory's input and output

Enable `checked_factories(true)` in either mode to check the relationship between schema arguments and the generated type. Registering `Page<String>` still produces a generic declaration `Page<T>`. A concrete reference such as `Catalog.page` supplies its argument at the use site.

```rust
use specta::{Type, Types};
use specta_zod::{TypeAnnotations, Zod};

#[derive(Type)]
struct Page<T> {
    entries: Vec<T>,
}

#[derive(Type)]
struct Catalog {
    page: Page<String>,
}

fn main() -> Result<(), specta_zod::Error> {
    let types = Types::default().register::<Catalog>();
    Zod::default()
        .type_annotations(TypeAnnotations::Explicit)
        .checked_factories(true)
        .export_to("catalog.ts", &types, specta_serde::Format)
}
```

The factory accepts a validator that transforms each input. The result below has `string[]` on input and `number[]` on output. A recursive page keeps the same distinction at every level.

```ts
import { z } from 'zod';
import { PageSchema } from './catalog';

const lengths = PageSchema(z.string().transform((text) => text.length));
const page: z.input<typeof lengths> = { entries: ['one', 'four'] };
const result = lengths.safeParse(page);
if (result.success) {
  const counts: number[] = result.data.entries; // [3, 4]
}
```

For a required field of type `T`, the generated validator rejects an absent key before a default or transform can supply a value. A field marked optional and an element in `Vec<T>` keep their own rules. A map parameter also needs a validator for its serialized keys. For example, a boolean key takes `z.boolean()` as its value validator and `z.enum(['true', 'false'])` as its property-name validator.

Use `GenericDefinition::with_bound` to require a structural output, such as a record containing `code: string`. A validator may construct that record from a different input. The exporter generates a separate input type, for example `Reply_Input`, when a bound or a brand distinguishes those two shapes. A constraint such as nonzero cannot be proved by a TypeScript `number` bound. Put the predicate on the wire datatype and supply a validator that enforces it.

## Compose a module and inspect failures

Use `export` or `export_to` to apply a formatter and check names in each emitted scope. If you already called `specta_serde::Format.resolve_types(&types)`, pass that graph to `export_projected` and supply the Zod import and module header yourself. Use `primitives::export` for a subset. The surrounding module owns collisions between separately generated fragments.

Inspect `Error::collision()` for the origins of a duplicate name. For a rejected expression, use `Error::render_error()`, `Error::path()`, and `Error::declaration()`. A companion TypeScript declaration can fail first. In that case `RenderError::TypeScript` contains the original TypeScript error. A raw expression from `define` provides no proof of its output, so checked generation refuses it. Keep the projected registry to look up the original references.

The [exporter API](https://docs.rs/specta-zod) documents published versions. For the APIs in this checkout, use the local Rustdoc and the [compiler and runtime fixtures](../tests/README.md).
