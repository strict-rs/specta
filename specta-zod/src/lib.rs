//! [Zod](https://zod.dev) language exporter for [Specta](specta).
//!
//! # Usage
//!
//! ```rust,no_run
//! use specta::{Type, Types};
//! use specta_zod::Zod;
//!
//! #[derive(Type)]
//! pub struct User {
//!     pub id: u32,
//!     pub name: String,
//! }
//!
//! let types = Types::default().register::<User>();
//! Zod::default()
//!     .export_to("./schemas.ts", &types, specta_serde::Format)
//!     .unwrap();
//! ```
//!
//! The default [`TypeAnnotations::Inferred`] supports generic schema factories. Call [`Zod::type_annotations`] with [`TypeAnnotations::Explicit`] to emit lazy schemas with a concrete `z.ZodType<T>` output. By default, a declaration that still needs a factory produces [`RenderError::UnsupportedGeneric`]. Inspect it through [`Error::render_error`].
//!
//! Enable [`Zod::checked_factories`] to combine lazy concrete schemas and factories that declare their input and output types. Use [`Zod::export_projected`] to check every name in a graph that a formatter has already projected. When combining fragments from [`primitives`], check names across fragments in the surrounding module.
//!
#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc(
    html_logo_url = "https://github.com/specta-rs/specta/raw/main/.github/logo-128.png",
    html_favicon_url = "https://github.com/specta-rs/specta/raw/main/.github/logo-128.png"
)]

mod error;
mod inputs;
mod opaque;
pub mod primitives;
mod references;
mod render_error;
mod reserved_names;
mod schema_names;
mod types;
mod zod;

pub use error::{Error, ErrorKind};
pub use opaque::define;
pub use references::collect_references;
pub use render_error::{GenericIssue, RenderError};
pub use schema_names::SchemaNames;
pub use specta_typescript::{
    ExportSource, MapKeyError, MapKeyIssue, NameCollision, ObjectDeclaration,
};
pub use types::{Any, Never, Unknown};
pub use zod::{FrameworkExporter, Layout, TypeAnnotations, Zod};
