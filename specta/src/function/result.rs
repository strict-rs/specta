use std::future::Future;

use crate::{Type, Types, datatype::DataType};

/// Resolves a function's return type without calling the function.
///
/// An ordinary [`Type`] contributes its own definition. For an asynchronous function the caller receives the future's [`Output`](Future::Output), so Specta records that type. The marker keeps these implementations distinct even though a type can implement both traits.
///
/// The return type alone cannot distinguish `fn save()` from `fn save() -> ()`. The attribute records whether the declaration has a return arrow. See [`Function::result`](crate::datatype::Function::result).
pub trait FunctionResult<TMarker> {
    /// Gets the function return type as a [`DataType`].
    fn to_datatype(types: &mut Types) -> DataType;
}

// Rust must be able to infer these types in a downstream call. Keep their names in this private module. Neither implementation needs a marker value.
pub enum FunctionValueMarker {}

impl<T: Type> FunctionResult<FunctionValueMarker> for T {
    fn to_datatype(types: &mut Types) -> DataType {
        types.define::<T>()
    }
}

pub enum FunctionFutureMarker {}

impl<F> FunctionResult<FunctionFutureMarker> for F
where
    F: Future,
    F::Output: Type,
{
    fn to_datatype(types: &mut Types) -> DataType {
        types.define::<F::Output>()
    }
}
