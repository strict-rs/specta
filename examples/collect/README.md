# example-collect

Run `cargo run -p example-collect` to print the TypeScript declarations discovered by `specta::collect()`.

The output includes `User`, `Post`, and `Comment`. In [the example](src/main.rs), `InternalMetrics` opts out with `#[specta(collect = false)]`. The generic declarations `DisplayValue<T>` and `ConstValue<N>` need explicit registration with concrete arguments.
