//! [Effect Schema](https://effect.website/docs/schema/introduction/) exporter for [Specta](specta).
//!
//! This exporter exposes only Effect Schema values and factories. Derive TypeScript types from those schemas. The generated module keeps the types it needs for recursion and generic defaults private. It emits no JSDoc bindings.
//!
//! # Usage
//!
//! ```rust,no_run
//! use specta::{Type, Types};
//! use specta_effect::Effect;
//!
//! #[derive(Type)]
//! pub struct User {
//!     pub id: u32,
//!     pub name: String,
//! }
//!
//! let types = Types::default().register::<User>();
//! Effect::default()
//!     .export_to("./schemas.ts", &types, specta_serde::Format)
//!     .unwrap();
//! ```
//!
//! The generated file imports Schema from `effect` and exports a schema for
//! every registered Rust type. Generic Rust types become schema factories, so a
//! reference such as `Wrapper<User>` is emitted as `WrapperSchema(UserSchema)`.
//! Generic map keys receive an additional `$key$T` schema parameter because
//! Effect records validate encoded property keys.
//!
//! The exporter targets the latest stable `effect` release. The compiler and runtime fixture pins the exact version in `tests/effect-typecheck/package.json`.
//!
//! # Recursive schemas
//!
//! `Schema.suspend` defers the lookup of a schema until Effect needs it. A private interface lets TypeScript infer the schema before inspecting the types of its children. For `TreeSchema(Schema.NumberFromString)`, every label in `Schema.Schema.Type<typeof tree>` is a number and every label in `Schema.Codec.Encoded<typeof tree>` is a string.
//!
//! A factory also retains the decoding and encoding services required by its descendants. Use `Schema.decodeUnknownEffect` and `Schema.encodeEffect` when supplying services. A parameter used only for map keys contributes the key validator's services even if the factory also accepts a value validator.
//!
//! # Wire representations
//!
//! Serde field alias groups expand into schema unions, up to 256 combinations. The exporter rejects wide integer primitives by default to avoid silent JSON precision loss. Use [`define`] or a [`Format`](specta::Format) to remap them explicitly.
#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc(
    html_logo_url = "https://github.com/specta-rs/specta/raw/main/.github/logo-128.png",
    html_favicon_url = "https://github.com/specta-rs/specta/raw/main/.github/logo-128.png"
)]

mod effect;
mod error;
mod opaque;
pub mod primitives;
mod references;
mod reserved_names;
mod types;

pub use effect::{Effect, FrameworkExporter, Layout};
pub use error::Error;
pub use opaque::define;
pub use references::collect_references;
pub use types::{Any, BigInt, Never, Number, Unknown};
