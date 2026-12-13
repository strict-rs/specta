use std::sync::{Mutex, OnceLock, PoisonError};

use crate::{Type, Types};

/// A deferred type registration keeps type resolution out of global constructors.
type Registration = fn(&mut Types);

/// Registrations collected before the first export.
static TYPES: OnceLock<Mutex<Vec<Registration>>> = OnceLock::new();

/// Get the global type store containing all automatically collected types.
///
/// All types with the [`Type`](macro@crate::Type) macro will automatically be registered here unless they have been explicitly disabled with `#[specta(collect = false)]`.
///
/// The `collect` feature registers callbacks during startup. The callbacks build
/// their type definitions when this function runs.
///
/// # Example
///
/// Enable the `derive` and `collect` features to register types at startup.
///
/// ```
/// # #[cfg(not(feature = "derive"))]
/// # use specta_macros::Type;
/// use specta::Type;
///
/// #[derive(Type)]
/// pub struct User {
///     id: String,
///     name: String,
/// }
///
/// #[derive(Type)]
/// pub struct Post {
///     id: String,
///     author: User,
///     comments: Vec<Comment>,
/// }
///
/// #[derive(Type)]
/// pub struct Comment {
///     body: String,
/// }
///
/// // This type can still derive `Type`, but it is left out of `specta::collect()`.
/// #[derive(Type)]
/// #[specta(collect = false)]
/// pub struct InternalMetrics {
///     latency_ms: u64,
/// }
///
/// # fn main() -> Result<(), strict_test_support::PredicateFailure<specta::Types>> {
/// let types = specta::collect();
/// # strict_test_support::ensure_that(types, "collect public types and omit internal metrics", |types| {
/// #     let names = types.into_unsorted_iter().map(|ty| ty.name.as_ref()).collect::<std::collections::BTreeSet<_>>();
/// #     ["User", "Post", "Comment"].iter().all(|name| names.contains(*name))
/// #         && !names.contains("InternalMetrics")
/// # }).map(drop)
/// # }
/// ```
pub fn collect() -> Types {
    let types = TYPES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);

    let mut map = Types::default();
    for export in types.iter() {
        export(&mut map);
    }
    map
}

#[doc(hidden)]
pub mod internal {
    use super::*;

    // Called within ctor functions to register a type.
    pub fn register<T: Type>() {
        TYPES
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Types::register_root::<T>);
    }

    // We expose this for the macros
    #[cfg(feature = "collect")]
    pub use small_ctor;
}
