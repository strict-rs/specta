# specta-util

Use `selection!` to return a subset of a struct's fields without declaring a separate response struct. Enable the `serde` feature on `specta-util`.

```rust
use specta_util::selection;

struct User {
    name: String,
    email: String,
}

fn main() {
    let user = User {
        name: "Ada".into(),
        email: "ada@example.com".into(),
    };
    let profile = selection!(user, { name } as Profile);
    println!("{}", profile.name);
}
```

The selected value implements `serde::Serialize` and `specta::Type`. Its only field is `name`, so serializing it leaves out the email address. Use `selection!(users, [{ name }])` to select the same field from every element of a list.

For changes to an entire type registry, see [`Remapper`](https://docs.rs/specta-util/latest/specta_util/struct.Remapper.html). The standalone `selection-no-direct-deps` example exercises nested selections with only `specta-util` in its dependency list.
