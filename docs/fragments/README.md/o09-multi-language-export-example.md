### Effect Schema example

~~~rust
use serde::Serialize;
use specta::{Type, Types};
use specta_effect::Effect;

#[derive(Type, Serialize)]
pub struct User {
    pub id: u32,
    pub name: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let types = Types::default().register::<User>();
    Effect::default()
        .export_to("./schemas.ts", &types, specta_serde::Format)?;

    Ok(())
}
~~~

This emits Effect Schema values such as `UserSchema`, without generating a
separate set of TypeScript type declarations. Infer the TypeScript type with
`Schema.Schema.Type<typeof UserSchema>` when needed.

### Export the same types to several languages

~~~rust
use serde::Serialize;
use specta::{Type, Types};
use specta_swift::Swift;
use specta_typescript::Typescript;

#[derive(Type, Serialize)]
pub struct User {
    pub id: u32,
    pub name: String,
    pub email: Option<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let types = Types::default().register::<User>();

    Typescript::default()
        .export_to("./types.ts", &types, specta_serde::Format)?;

    Swift::default()
        .export_to("./Types.swift", &types, specta_serde::Format)?;

    Ok(())
}
~~~

### Export every derived type

Enable the `collect` feature and use `specta::collect()`. Collection is
opt-out per type with `#[specta(collect = false)]`. It only sees
non-generic declarations that are linked into the binary, so libraries should
register the instantiations they export instead.

```toml
specta = { version = "2.0.1-rc.1", registry = "cargo-upgrade", features = ["derive", "collect"] }
```

~~~rust
use serde::Serialize;
use specta::Type;
use specta_typescript::Typescript;

#[derive(Type, Serialize)]
pub enum MyEither<L, R> {
    Left(L),
    Right(R),
}

#[derive(Type, Serialize)]
pub struct GenericType<A> {
    pub my_field: String,
    pub generic: A,
}

#[derive(Type, Serialize)]
pub enum MyEnum {
    A,
    B,
    C,
}

#[derive(Type, Serialize)]
#[specta(collect = false)]
pub struct DontExportMe {
    field: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let types = specta::collect();
    Typescript::default()
        .export_to("./bindings.ts", &types, specta_serde::Format)?;

    Ok(())
}
~~~

