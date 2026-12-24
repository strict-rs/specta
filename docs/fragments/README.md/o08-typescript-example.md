### TypeScript example

`export` takes the formatter to apply. Use `specta_serde::Format` when the
types derive Serde, so renames and other Serde behaviour reach the output.

~~~rust
use serde::Serialize;
use specta::{Type, Types};
use specta_typescript::Typescript;

#[derive(Type, Serialize)]
pub struct TypeOne {
    pub a: String,
    pub b: GenericType<i32>,
    #[serde(rename = "cccccc")]
    pub c: MyEnum,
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // GenericType and MyEnum do not need registering: resolving TypeOne
    // registers every named type it references.
    let types = Types::default().register::<TypeOne>();

    Typescript::default()
        .export_to("./bindings.ts", &types, specta_serde::Format)?;

    Ok(())
}
~~~
