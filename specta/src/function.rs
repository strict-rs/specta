//! Support for collecting Rust function signatures.
//!
//! Specta does not export callable functions by itself. Instead, it records the
//! names, arguments, return types, docs, and deprecation metadata needed by
//! framework crates to generate bindings for their own function or command
//! systems.

mod arg;
mod result;
mod specta_fn;

pub use arg::FunctionArg;
pub use result::FunctionResult;
#[doc(hidden)]
pub use result::{FunctionFutureMarker, FunctionValueMarker};
pub(crate) use specta_fn::SpectaFn;

/// Returns a [`Function`](crate::datatype::Function) for a given function that has been annotated with
/// the `#[specta]` attribute.
///
/// # Examples
///
/// ```rust
/// use specta::{*, datatype::*, function::fn_datatype};
///
/// #[specta]
/// fn some_function(name: String, age: i32) -> bool {
///     true
/// }
///
/// fn main() {
///     let typ = fn_datatype!(some_function)(&mut Types::default());
///
///     assert_eq!(typ.name(), "some_function");
///     assert_eq!(typ.args().len(), 2);
///     assert_eq!(typ.result(), Some(&DataType::Primitive(Primitive::Bool)));
/// }
/// ```
///
/// Module-qualified paths and explicit generic arguments such as
/// `fn_datatype!(api::get::<String>)` are supported.
///
#[doc(hidden)]
#[macro_export]
macro_rules! _fn_datatype {
    () => {{
        compile_error!("fn_datatype must be provided a function path as an argument");
    }};
    ($($function:tt)+) => {
        $crate::function::_fn_datatype_internal!($($function)+)
    };
}

/// Collects function types into a [`Vec`],
/// and all downstream types into a [`Types`](crate::Types) instance.
///
/// Specifying a `types` argument allows a custom [`Types`](crate::Types) to be used.
///
/// # Examples
///
/// ```rust
/// use specta::*;
///
/// #[specta]
/// fn some_function(name: String, age: i32) -> bool {
///     true
/// }
///
/// fn main() {
///     let functions = function::collect_functions![some_function](&mut Types::default());
/// }
/// ````
#[doc(hidden)]
#[macro_export]
macro_rules! _collect_functions {
    ($(,)?) => {{
        fn export(_: &mut $crate::Types) -> Vec<$crate::datatype::Function> {
            vec![]
        }

        export
    }};
    ($($b:tt $(:: $($p:ident)? $(<$($g:path),*>)? )* ),* $(,)?) => {{
        fn export(types: &mut $crate::Types) -> Vec<$crate::datatype::Function> {
            vec![
                $($crate::function::fn_datatype!($b $($(::$p)? $(::<$($g),*>)? )* )(types)),*
            ]
        }

        export
    }};
}

#[doc(inline)]
pub use _collect_functions as collect_functions;
#[doc(inline)]
pub use _fn_datatype as fn_datatype;
#[doc(hidden)]
pub use specta_macros::function_datatype as _fn_datatype_internal;
