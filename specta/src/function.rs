//! Support for collecting Rust function signatures.
//!
//! Specta does not export callable functions by itself. Instead, it records the
//! names, arguments, return types, docs, and deprecation metadata needed by
//! framework crates to generate bindings for their own function or command
//! systems.
//!
//! # Reflecting a command
//!
//! Enable `function` and `derive` on `specta`. The attribute records the source names and documentation. [`fn_datatype!`] returns a function that resolves the Rust types when you pass it a [`Types`](crate::Types) registry. Reflection never calls the command or polls its future.
//!
//! A framework can supply arguments such as request state itself. Implement [`FunctionArg`] for that state and return `None` to leave it out of the client signature. Other arguments keep their own names and positions relative to each other.
//!
//! ```rust
//! # #[cfg(feature = "derive")]
//! # {
//! use specta::{Types, datatype::{DataType, Primitive}, function::{FunctionArg, fn_datatype}};
//!
//! struct RequestState;
//!
//! impl FunctionArg for RequestState {
//!     fn to_datatype(_: &mut Types) -> Option<DataType> {
//!         None
//!     }
//! }
//!
//! #[specta::specta(rename = "lookup", rename_all = "camelCase")]
//! async fn load_user(_state: RequestState, user_id: u32) -> bool {
//!     user_id != 0
//! }
//!
//! let mut types = Types::default();
//! let command = fn_datatype!(load_user)(&mut types);
//! assert_eq!(command.name(), "lookup");
//! assert_eq!(command.args(), &[("userId".into(), DataType::Primitive(Primitive::u32))]);
//! assert!(command.asyncness());
//! assert_eq!(command.result(), Some(&DataType::Primitive(Primitive::bool)));
//! # }
//! ```
//!
//! Keep `types` alongside the returned [`Function`](crate::datatype::Function). A named argument or result can refer to a declaration in that registry. Use [`collect_functions!`] to resolve several commands into the same registry in the order you list them.

/// Reflected and injected arguments.
mod arg;
/// Synchronous values and asynchronous results.
mod result;

pub use arg::FunctionArg;
pub use result::FunctionResult;

/// Reflect a function annotated with `#[specta::specta]`. Enable `function` and `derive` to apply the attribute.
///
/// # Examples
///
/// ```rust
/// # #[cfg(feature = "derive")]
/// # {
/// use specta::Types;
/// use specta::datatype::{DataType, Primitive};
/// use specta::function::fn_datatype;
///
/// #[specta::specta]
/// fn contains(start: i32, end: i32) -> bool {
///     start <= end
/// }
///
/// let signature = fn_datatype!(contains)(&mut Types::default());
/// assert_eq!(signature.name(), "contains");
/// assert_eq!(signature.args().len(), 2);
/// assert_eq!(signature.result(), Some(&DataType::Primitive(Primitive::bool)));
/// # }
/// ```
///
/// Module-qualified paths and explicit generic arguments such as
/// `fn_datatype!(api::get::<String>)` are supported.
///
/// Use the original Rust path even when `#[specta::specta(rename = "...")]` changes the exported name. Supply concrete arguments for generic functions so Rust can determine the signature from the function pointer.
#[doc(inline)]
pub use specta_macros::fn_datatype;

/// Collect function signatures in order and register their arguments and results in the supplied [`Types`](crate::Types).
///
/// The macro returns a function that takes `&mut Types`. Each entry must name an annotated function. An empty list returns a collector that leaves the registry untouched.
///
/// # Examples
///
/// ```rust
/// # #[cfg(feature = "derive")]
/// # {
/// use specta::{Types, function::collect_functions};
///
/// #[specta::specta]
/// fn set_count(count: u32) {}
///
/// let functions = collect_functions![set_count](&mut Types::default());
/// assert_eq!(functions[0].name(), "set_count");
/// assert_eq!(functions[0].result(), None);
/// # }
/// ```
#[doc(inline)]
pub use specta_macros::collect_functions;
