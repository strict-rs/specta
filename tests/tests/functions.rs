use std::fmt;

use specta::{
    Type, Types,
    datatype::{DataType, Function},
    function::{self, fn_datatype},
    specta,
};
use specta_typescript::{Typescript, primitives};
use strict_test_support::{PredicateFailure, ensure_that};

/// Multiline
/// Docs
#[specta]
fn no_arguments() {}

#[specta]
fn one_argument(demo: String) {
    drop(demo);
}

#[specta]
fn ordered_arguments(text: String, count: i32, enabled: bool) {
    drop((text, count, enabled));
}

#[specta]
fn number(demo: String) -> i32 {
    i32::from(demo.is_empty())
}

#[specta]
fn generic<T: fmt::Debug>(window: T) {
    drop(window);
}

// https://github.com/specta-rs/tauri-specta/issues/24
#[specta]
fn mutable(mut demo: String) -> i32 {
    demo.make_ascii_lowercase();
    i32::from(demo == "yes")
}

#[specta]
fn alternate_name(value: String) {
    drop(value);
}

macro_rules! special_string {
    () => {
        String
    };
}

#[specta]
fn macro_type(demo: special_string!()) {
    drop(demo);
}

#[specta]
fn numeric_result() -> Result<i32, f32> {
    Ok(42)
}

#[specta]
fn string_result() -> Result<String, f32> {
    Err(42.0)
}

#[derive(Type)]
#[specta(collect = false)]
struct Demo {
    demo: String,
}

#[specta]
fn destructure(Demo { demo }: Demo, (label, count): (String, u32)) {
    drop((demo, label, count));
}

macro_rules! special_destructure {
    () => {
        Demo { demo }
    };
}

#[specta]
fn macro_pattern(special_destructure!(): Demo) {}

#[specta]
async fn async_fn() {}

/// Testing Doc Comment
#[specta]
fn with_docs() {}

#[specta]
pub(crate) fn public_function() {}

mod nested {
    use super::specta;

    #[specta]
    pub(super) fn nested() {}

    #[specta]
    pub(super) fn typed<T: super::Type>(value: T) -> T {
        value
    }
}

#[specta]
fn raw(r#type: i32) -> i32 {
    r#type
}

// https://github.com/specta-rs/specta/issues/213
#[specta(rename_all = "camelCase")]
fn rename_all_fn(my_arg: i32, another_value: String) {
    drop((my_arg, another_value));
}

#[specta(rename = "totally_custom")]
fn renamed_fn(my_arg: i32) -> i32 {
    my_arg
}

/// A function and the concrete TypeScript output for each of its wire positions.
#[derive(Debug)]
struct Signature {
    function: Function,
    arguments: Vec<String>,
    result: Option<String>,
}

/// Return projection and rendering failures separately from assertion failures.
#[derive(Debug, thiserror::Error)]
enum SignatureFailure {
    /// The captured Rust signature could not be projected.
    #[error(transparent)]
    Projection(#[from] specta_serde::Error),
    /// The projected datatype could not be exported.
    #[error(transparent)]
    Rendering(#[from] specta_typescript::Error),
    /// An exported function disagrees with its source contract.
    #[error(transparent)]
    Signature(#[from] PredicateFailure<Signature>),
}

/// Compare argument ordering, return presence, and metadata through the function API.
fn check_signature(
    export: fn(&mut Types) -> Function,
    name: &'static str,
    arguments: &[&str],
    result: Option<&str>,
) -> Result<Signature, SignatureFailure> {
    let mut types = Types::default();
    let function = export(&mut types);
    let projected = specta_serde::Format.resolve_types(&types)?;
    let exporter = Typescript::default();
    let render = |ty: &DataType| -> Result<String, SignatureFailure> {
        let wire = specta_serde::Format.resolve_type(&projected, ty)?;
        Ok(primitives::reference(&exporter, &projected, &wire)?)
    };
    let observed = Signature {
        arguments: function
            .args()
            .iter()
            .map(|(_, ty)| render(ty))
            .collect::<Result<Vec<_>, _>>()?,
        result: function.result().map(render).transpose()?,
        function,
    };
    Ok(ensure_that(observed, name, |observed| {
        !observed.function.asyncness()
            && observed.function.name() == name
            && observed.arguments == arguments
            && observed.result.as_deref() == result
    })?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trailing_comma() -> Result<(), PredicateFailure<[Vec<Function>; 5]>> {
        let mut types = Types::default();
        let groups = [
            function::collect_functions![no_arguments](&mut types),
            function::collect_functions![no_arguments,](&mut types),
            function::collect_functions![no_arguments, one_argument, ordered_arguments](&mut types),
            function::collect_functions![no_arguments, one_argument, ordered_arguments,](
                &mut types,
            ),
            function::collect_functions![
                no_arguments,
                one_argument,
                ordered_arguments,
                number,
                generic::<i32>,
                mutable,
                alternate_name,
                macro_type,
                numeric_result,
                string_result,
                nested::nested
            ](&mut types),
        ];
        let expected = [
            "no_arguments",
            "one_argument",
            "ordered_arguments",
            "number",
            "generic",
            "mutable",
            "alternate_name",
            "macro_type",
            "numeric_result",
            "string_result",
            "nested",
        ];
        ensure_that(
            groups,
            "trailing commas preserve every function and its order",
            |groups| {
                groups.iter().zip([1, 1, 3, 3, 11]).all(|(group, length)| {
                    group
                        .iter()
                        .map(Function::name)
                        .eq(expected.iter().copied().take(length))
                })
            },
        )
        .map(drop)
    }

    #[test]
    fn test_function_exporting() -> Result<(), SignatureFailure> {
        check_signature(fn_datatype!(no_arguments), "no_arguments", &[], None).map(drop)?;
        check_signature(
            fn_datatype!(one_argument),
            "one_argument",
            &["string"],
            None,
        )
        .map(drop)?;
        check_signature(
            fn_datatype!(ordered_arguments),
            "ordered_arguments",
            &["string", "number", "boolean"],
            None,
        )
        .map(drop)?;
        check_signature(fn_datatype!(number), "number", &["string"], Some("number")).map(drop)?;
        check_signature(fn_datatype!(generic::<bool>), "generic", &["boolean"], None).map(drop)?;
        check_signature(
            fn_datatype!(mutable),
            "mutable",
            &["string"],
            Some("number"),
        )
        .map(drop)?;
        check_signature(
            fn_datatype!(alternate_name),
            "alternate_name",
            &["string"],
            None,
        )
        .map(drop)?;
        check_signature(fn_datatype!(macro_type), "macro_type", &["string"], None).map(drop)?;
        check_signature(
            fn_datatype!(numeric_result),
            "numeric_result",
            &[],
            Some("Result<number, number | null>"),
        )
        .map(drop)?;
        check_signature(
            fn_datatype!(string_result),
            "string_result",
            &[],
            Some("Result<string, number | null>"),
        )
        .map(drop)?;
        check_signature(
            fn_datatype!(destructure),
            "destructure",
            &["Demo", "[string, number]"],
            None,
        )
        .map(drop)?;
        check_signature(
            fn_datatype!(macro_pattern),
            "macro_pattern",
            &["Demo"],
            None,
        )
        .map(drop)?;
        check_signature(fn_datatype!(public_function), "public_function", &[], None).map(drop)
    }

    #[test]
    fn qualified_generics_keep_their_arguments() -> Result<(), SignatureFailure> {
        check_signature(
            fn_datatype!(crate::root_identity::<bool>),
            "root_identity",
            &["boolean"],
            Some("boolean"),
        )
        .map(drop)?;
        check_signature(
            fn_datatype!(nested::typed::<Result<String, u8>>),
            "typed",
            &["Result<string, number>"],
            Some("Result<string, number>"),
        )
        .map(drop)
    }

    #[test]
    fn async_and_documented_functions_retain_metadata()
    -> Result<(), PredicateFailure<[Function; 2]>> {
        let mut types = Types::default();
        let functions = [
            fn_datatype!(async_fn)(&mut types),
            fn_datatype!(with_docs)(&mut types),
        ];
        ensure_that(
            functions,
            "asyncness, documentation, and omitted results",
            |[asynchronous, documented]| {
                asynchronous.asyncness()
                    && asynchronous.name() == "async_fn"
                    && asynchronous.args().is_empty()
                    && asynchronous.result().is_none()
                    && !documented.asyncness
                    && documented.name == "with_docs"
                    && documented.args.is_empty()
                    && documented.result.is_none()
                    && documented.docs == " Testing Doc Comment"
            },
        )
        .map(drop)
    }

    #[test]
    fn function_and_argument_renaming_have_independent_scopes()
    -> Result<(), PredicateFailure<[Function; 3]>> {
        let mut types = Types::default();
        let functions = [
            fn_datatype!(raw)(&mut types),
            fn_datatype!(rename_all_fn)(&mut types),
            fn_datatype!(renamed_fn)(&mut types),
        ];
        ensure_that(
            functions,
            "raw identifiers and explicit names",
            |[raw, all, renamed]| {
                raw.args()
                    .iter()
                    .map(|(name, _)| name.as_ref())
                    .eq(["type"])
                    && all.name == "renameAllFn"
                    && all
                        .args()
                        .iter()
                        .map(|(name, _)| name.as_ref())
                        .eq(["myArg", "anotherValue"])
                    && renamed.name == "totally_custom"
                    && renamed
                        .args()
                        .iter()
                        .map(|(name, _)| name.as_ref())
                        .eq(["my_arg"])
            },
        )
        .map(drop)
    }
}
