## Releasing

Publish `specta-macros` and `specta` at matching versions on `cargo-upgrade`, in that order. After the core is available, publish `specta-serde` and `specta-typescript`, then `specta-zod`. Select each package explicitly with `cargo publish --registry cargo-upgrade -p <package>`. Keep the private runner, tests, examples, and other exporters out of the release set.

Keep development edges from the core to the exporters, TypeScript to Serde, and Zod to the utility crate local and versionless. Run the complete workspace tests with those paths. Check the published runtime edges in an independent consumer.
