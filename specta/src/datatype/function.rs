use std::borrow::Cow;

use super::{DataType, Deprecated};

/// Runtime type information for a function annotated with `#[specta]`.
///
/// Values are produced by [`fn_datatype!`](crate::function::fn_datatype) and
/// [`collect_functions!`](crate::function::collect_functions). Function metadata
/// is intentionally separate from [`Types`](crate::Types): the function's
/// argument and result datatypes reference entries collected into the `Types`
/// value passed to those macros.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Function {
    /// Whether the declaration uses `async fn`. A synchronous function returning a future still has `asyncness == false`.
    pub asyncness: bool,
    /// Exported name after applying `rename` or `rename_all`. The Rust path used to look up the function stays the same.
    pub name: Cow<'static, str>,
    /// Client-visible arguments in declaration order. A [`FunctionArg`](crate::function::FunctionArg) can omit an injected argument.
    pub args: Vec<(Cow<'static, str>, DataType)>,
    /// The declared result, or the output of the future for an asynchronous function. See [`Self::result()`] for the distinction between implicit and explicit unit.
    pub result: Option<DataType>,
    /// The function's documentation. Detects both `///` and `#[doc = ...]` style documentation.
    pub docs: Cow<'static, str>,
    /// The deprecated status of the function.
    pub deprecated: Option<Deprecated>,
}

impl Function {
    /// Describe a synchronous function with no arguments and no return annotation.
    ///
    /// A framework can fill in the arguments and result from its own signature. Use the same [`Types`](crate::Types) registry for all of them so named references resolve together. To reflect an annotated Rust function directly, use [`fn_datatype!`](crate::function::fn_datatype).
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self {
            asyncness: false,
            name: name.into(),
            args: Vec::new(),
            result: None,
            docs: Cow::Borrowed(""),
            deprecated: None,
        }
    }

    #[must_use]
    /// Whether the function is async.
    pub const fn asyncness(&self) -> bool {
        self.asyncness
    }

    #[must_use]
    /// The function's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    /// The name and type of each of the function's arguments.
    pub fn args(&self) -> &[(Cow<'static, str>, DataType)] {
        &self.args
    }

    #[must_use]
    /// Returns `None` when the declaration omits its return type. An explicit `-> ()` produces `Some` with an empty tuple. Bindings can use this distinction to decide whether to emit a result at all.
    pub const fn result(&self) -> Option<&DataType> {
        self.result.as_ref()
    }
}
