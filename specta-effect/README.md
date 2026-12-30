# specta-effect

Generate Effect Schema values for a TypeScript application. Use `specta-effect`, `specta-serde`, and `specta` with the `derive` feature in Rust. Install the latest stable `effect` package in the TypeScript application. The exporter targets that release, and the [compiler and runtime fixture](../tests/effect-typecheck/package.json) pins the exact version it tests.

```rust
use specta::{Type, Types};
use specta_effect::Effect;

#[derive(Type)]
struct User {
    id: u32,
    name: String,
}

fn main() -> Result<(), specta_effect::Error> {
    let types = Types::default().register::<User>();
    Effect::default().export_to("schemas.ts", &types, specta_serde::Format)
}
```

The generated module exports `UserSchema`. Derive the TypeScript type from the schema and decode incoming values with the same definition.

```ts
import { Schema } from 'effect';
import { UserSchema } from './schemas';

type User = Schema.Schema.Type<typeof UserSchema>;
const user: User = Schema.decodeUnknownSync(UserSchema)({ id: 1, name: 'Ada' });
```

Use `Schema.decodeUnknownResult(UserSchema)(input)` when invalid input is an expected outcome. A failed result preserves the schema issue. For example, `id: -1` is an integer outside the range of a Rust `u32`. A record with restricted keys checks the encoded names before Effect can discard a nonmatching property. A flattened record shares its input with the surrounding object's fields.

Generic Rust declarations generate schema factories. For a `Wrapper<User>`, pass `UserSchema` to `WrapperSchema`. See the [exporter documentation](https://docs.rs/specta-effect) for recursive references and generic map keys.

A factory that needs a structural parameter bound returns a typed generation error. Inspect `Error::validation_error()` for the rejected parameter, refinement, or key.

## Use a recursive schema

Take the recursive tree from the [binding generator](../tests/examples/effect_typecheck.rs). Registering `Tree` uses its default label type and exports a factory that also accepts a different codec.

```rust
use specta::{Type, Types};
use specta_effect::Effect;

#[derive(Type)]
struct Tree<Label = String> {
    label: Label,
    children: Vec<Tree<Label>>,
}

fn main() -> Result<(), specta_effect::Error> {
    let types = Types::default().register::<Tree>();
    Effect::default().export_to("trees.ts", &types, specta_serde::Format)
}
```

Call `TreeSchema()` to keep the labels as strings. Pass `Schema.NumberFromString` to work with numbers after decoding and write strings when encoding. The same codec handles every descendant.

```ts
import { Result, Schema } from 'effect';
import { TreeSchema } from './trees';

const tree = TreeSchema(Schema.NumberFromString);
type Tree = Schema.Schema.Type<typeof tree>;
type Wire = Schema.Codec.Encoded<typeof tree>;

function sum(node: Tree): number {
  return node.children.reduce((total, child) => total + sum(child), node.label);
}

const wire: Wire = { label: '1', children: [{ label: '2', children: [] }] };
const decoded = Schema.decodeResult(tree)(wire);
if (Result.isSuccess(decoded)) {
  sum(decoded.success); // 3
  Schema.encodeResult(tree)(decoded.success); // Success with the original string labels
}
```

There are two different cycles to handle. At runtime, `Schema.suspend` lets Effect look up the child schema after the module initializes. At compile time, a private interface lets TypeScript check the child against the inferred schema without needing its full type during initialization. The module exports only `TreeSchema`. No extra model import or assertion is needed to read a child's label.

A child can require a service that the root never calls directly. For example, in [`Alternating<K, V>`](../tests/src/lib.rs) the root reads a value of type `V` and the child reads a value of type `K`. A factory also accepts a separate schema for each parameter used as a record key. Forwarding a schema alone adds no service requirement. A validator used at any depth contributes its decoding and encoding services independently. Use `Schema.decodeUnknownEffect` and `Schema.encodeEffect` to supply those services. The [runtime tests](../tests/effect-typecheck/verify.test.ts) exercise both directions.
