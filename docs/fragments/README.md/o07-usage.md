## Usage

Use Rust `1.100.1` or newer with the `cargo-upgrade` registry configured. Add the core and the Serde formatter, then select TypeScript, Zod, or both.

```toml
[dependencies]
specta = { version = "2.0.1-rc.1", registry = "cargo-upgrade", features = ["derive"] }
specta-serde = { version = "0.1.0", registry = "cargo-upgrade" }
specta-typescript = { version = "0.1.0", registry = "cargo-upgrade" }
specta-zod = { version = "0.1.0", registry = "cargo-upgrade" }
serde = { version = "1", features = ["derive"] }
```

The other exporters are workspace packages. Run the Effect and multi-language examples from the repository with `cargo run -p example-readme --bin effect` and `cargo run -p example-readme --bin multi_language`.
