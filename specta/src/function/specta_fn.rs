use std::borrow::Cow;

use crate::{
    Types,
    datatype::{DataType, Deprecated, Function},
};

use super::{FunctionArg, FunctionResult};

/// Implemented by functions that can be annotated with [`specta`](crate::specta).
///
/// This trait is sealed as it won't need to be used externally.
pub trait SpectaFn<TMarker> {
    /// Gets the type of a function as a [`Function`](crate::datatype::Function).
    fn to_datatype(
        asyncness: bool,
        name: Cow<'static, str>,
        types: &mut Types,
        fields: &[Cow<'static, str>],
        docs: Cow<'static, str>,
        deprecated: Option<Deprecated>,
        no_return_type: bool,
    ) -> Function;
}

/// A resolver may omit an injected argument from the exported signature.
type ArgumentResolver = fn(&mut Types) -> Option<DataType>;

/// Pair argument names with their type resolvers for each supported arity.
macro_rules! impl_typed_command {
    ( @impl $($arg:ident),* ) => {
            impl<
                TResult,
                TResultMarker,
                $($arg: FunctionArg),*
            > SpectaFn<TResultMarker> for fn($($arg),*) -> TResult
            where
                TResult: FunctionResult<TResultMarker>,
            {
                fn to_datatype(
                    asyncness: bool,
                    name: Cow<'static, str>,
                    types: &mut Types,
                    fields: &[Cow<'static, str>],
                    docs: Cow<'static, str>,
                    deprecated: Option<Deprecated>,
                    no_return_type: bool,
                ) -> Function {
                    let resolvers: &[ArgumentResolver] = &[$($arg::to_datatype),*];

                    Function {
                        asyncness,
                        name,
                        docs,
                        deprecated,
                        args: fields.iter().zip(resolvers)
                            .filter_map(|(field, resolve)| resolve(types).map(|ty| (field.clone(), ty)))
                            .collect(),
                        result: (!no_return_type).then(|| TResult::to_datatype(types)),
                    }
                }
            }
    };
    ( $head:ident $(, $rest:ident)* ) => {
        impl_typed_command!(@impl $head $(, $rest)*);
        impl_typed_command!($($rest),*);
    };
    () => { impl_typed_command!(@impl); };
}

impl_typed_command!(T1, T2, T3, T4, T5, T6, T7, T8, T9, T10);
