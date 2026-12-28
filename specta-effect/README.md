# specta-effect

Generate Effect Schema values for a TypeScript application. Use `specta-effect`, `specta-serde`, and `specta` with the `derive` feature in Rust. Install `effect` in the TypeScript application.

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

Generic Rust declarations generate schema factories. For a `Wrapper<User>`, pass `UserSchema` to `WrapperSchema`. See the [exporter documentation](https://docs.rs/specta-effect) for recursive references and generic map keys.
