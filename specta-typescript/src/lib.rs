//! [TypeScript](https://www.typescriptlang.org) language exporter.
//!
//! # Usage
//!
//! Add `specta`, `specta-serde`, and `specta-typescript` to your project. This example also derives `serde::Serialize` so you can see how a Rust field name becomes a TypeScript property.
//!
//! Set `REGISTRY` to the Cargo registry alias that provides all three Specta packages. Cargo treats copies of `specta` from different registries as distinct crates, so a `Types` value from one cannot be passed to an exporter built with the other.
//!
//! ```bash
//! cargo add specta@=2.0.0-rc.30 --registry "$REGISTRY" --features derive
//! cargo add specta-serde@=0.1.0 specta-typescript@=0.1.0 --registry "$REGISTRY"
//! cargo add serde --features derive
//! ```
//!
//! In `main.rs`, register the root type and export the registry with the same naming rules the serializer uses.
//!
//! ```rust
//! use serde::Serialize;
//! use specta::{Type, Types};
//! use specta_typescript::{ObjectDeclaration, Typescript};
//!
//! #[derive(Type, Serialize)]
//! pub struct MyType {
//!     pub field: MyOtherType,
//! }
//!
//! #[derive(Type, Serialize)]
//! #[serde(rename_all = "camelCase")]
//! pub struct MyOtherType {
//!     pub other_field: String,
//! }
//!
//! fn main() -> Result<(), specta_typescript::Error> {
//!     // Registering MyType also discovers MyOtherType through its field.
//!     let types = Types::default().register::<MyType>();
//!     Typescript::default()
//!         .object_declaration(ObjectDeclaration::Interface)
//!         .export_to("./bindings.ts", &types, specta_serde::Format)
//! }
//! ```
//!
//! Run `cargo run` and open `bindings.ts`. Both named records appear as interfaces. The default is a type alias, which also works for shapes such as unions. Serde writes `other_field` as `otherField`, so TypeScript reads that same property.
//!
//! ```ts
//! import type { MyType } from "./bindings";
//!
//! const example: MyType = { field: { otherField: "hello" } };
//! ```
//!
//! Removing the rename rule restores `other_field` on the wire and in the generated declaration. If you prefer automatic registration, the `collect` feature enables [`specta::collect`]. Explicit registration needs only `derive` and the default features.
//!
#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc(
    html_logo_url = "https://github.com/specta-rs/specta/raw/main/.github/logo-128.png",
    html_favicon_url = "https://github.com/specta-rs/specta/raw/main/.github/logo-128.png"
)]

mod branded;
mod error;
mod exporter;
mod jsdoc;
mod map_keys;
mod opaque;
pub mod primitives;
mod references;
pub(crate) mod reserved_names;
pub mod semantic;
mod types;
mod typescript;

#[doc(hidden)]
pub use branded::BRAND_ATTRIBUTE;
pub use branded::Branded;
pub use error::{Error, ErrorKind, ErrorTraceFrame, ExportSource, NameCollision};
pub use exporter::{BrandedTypeExporter, Exporter, FrameworkExporter, Layout, ObjectDeclaration};
pub use jsdoc::JSDoc;
pub use map_keys::{MapKeyError, MapKeyIssue};
pub use opaque::define;
pub use references::{collect_references, with_module_path};
pub use types::{Any, BigInt, Never, Number, Unknown};
pub use typescript::Typescript;
