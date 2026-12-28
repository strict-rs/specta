use parking_lot::Mutex;

use crate::{Type, Types};

// Constructors only enqueue callbacks. Calling user-defined `Type::definition` from a constructor could panic before `main` runs. Resolve the types when the application calls `collect`.
type Registration = fn(&mut Types);
static TYPES: Mutex<Vec<Registration>> = Mutex::new(Vec::new());

/// Get the global type store containing all automatically collected types.
///
/// All non-generic types with the [`Type`](macro@crate::Type) macro will automatically be registered here unless they have been explicitly disabled with `#[specta(collect = false)]`.
///
/// Generic declarations are not collected automatically: there is no single
/// concrete instantiation to register, and choosing one would invent bounds the
/// Rust type may not satisfy. Register each instantiation you export with
/// [`Types::register`](crate::Types::register) instead.
///
/// Each call builds a fresh registry from the registrations present at the start of the call. If a [`Type::definition`] registers another type during collection, that registration takes effect on the next call.
///
/// # Example
///
/// ```
/// use specta::Type;
///
/// #[derive(Type)]
/// pub struct User {
///     id: u32,
///     name: &'static str,
/// }
///
/// #[derive(Type)]
/// pub struct Post {
///     id: u32,
///     author: User,
///     comments: &'static [Comment],
/// }
///
/// #[derive(Type)]
/// pub struct Comment {
///     body: &'static str,
/// }
///
/// // This type can still derive `Type`, but it is left out of `specta::collect()`.
/// #[derive(Type)]
/// #[specta(collect = false)]
/// pub struct InternalMetrics {
///     latency_ms: u64,
/// }
///
/// let types = specta::collect();
/// let names = types.iter_unsorted().map(|ty| ty.name.as_ref()).collect::<Vec<_>>();
/// assert!(["User", "Post", "Comment"].iter().all(|name| names.contains(name)));
/// assert!(!names.contains(&"InternalMetrics"));
///
/// // Pass the same registry to an exporter. The excluded type contributes no declaration.
/// let output = specta_typescript::Typescript::default().export(&types, specta_serde::Format)?;
/// assert!(output.contains("export type Post"));
/// assert!(!output.contains("InternalMetrics"));
/// # Ok::<(), specta_typescript::Error>(())
/// ```
pub fn collect() -> Types {
    // Snapshot the registrations and release the lock before running any
    // `Type::definition`. A definition may legitimately register another type,
    // and holding the lock across arbitrary user code would deadlock if it
    // called back into `collect`.
    let exports = TYPES.lock().clone();

    let mut map = Types::default();
    for export in exports {
        export(&mut map);
    }
    map
}

#[doc(hidden)]
pub mod internal {
    use super::*;

    // Called within ctor functions to register a type.
    pub fn register<T: Type>() {
        TYPES.lock().push(|types| {
            types.register_mut::<T>();
        });
    }

    // We expose this for the macros
    #[cfg(feature = "collect")]
    pub use small_ctor;
}

#[cfg(test)]
mod tests {
    use std::sync::Once;

    use super::{Type, Types, collect, internal::register};
    use crate::datatype::{DataType, Primitive};

    #[test]
    fn registrations_during_collection_are_visible_on_the_next_call() {
        struct Parent;

        impl Type for Parent {
            fn definition(_: &mut Types) -> DataType {
                static CHILD: Once = Once::new();
                CHILD.call_once(register::<u32>);
                Primitive::u8.into()
            }
        }

        let original = collect();
        register::<Parent>();
        let first = collect();
        let second = collect();
        assert!(
            first
                .roots()
                .eq(original.roots().chain([&Primitive::u8.into()]))
        );
        assert!(
            second
                .roots()
                .eq(first.roots().chain([&Primitive::u32.into()]))
        );
    }
}
