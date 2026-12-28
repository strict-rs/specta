use crate::{Type, Types, datatype::DataType};

/// Describes one argument of a reflected function.
///
/// Every [`Type`] automatically contributes its datatype. For an argument supplied by the framework, use a separate type without a [`Type`] implementation and implement this trait directly. See the [request state example](crate::function#reflecting-a-command).
pub trait FunctionArg {
    /// Return `Some` with the client's argument type, registering any named dependencies in `types`. Return `None` to omit both the argument and its label from the signature.
    fn to_datatype(types: &mut Types) -> Option<DataType>;
}

impl<T: Type> FunctionArg for T {
    fn to_datatype(types: &mut Types) -> Option<DataType> {
        Some(types.define::<T>())
    }
}
