//! We register a single entrypoint so all tests are compiled into a single binary.
#![cfg(test)]
#![allow(unused_parens, unused_variables, dead_code, unused_mut)]

macro_rules! register {
    ($types:expr, $dts:expr; $($ty:ty),* $(,)?) => {{
        $(
            {
                let ty = <$ty as specta::Type>::definition(&mut $types);
                $dts.push((stringify!($ty), ty));
            }
        )*
    }};
}

/// Exercise all integral types too wide for lossless JavaScript numbers.
macro_rules! for_bigint_types {
    ($alias:ident -> $check:expr) => {
        for_bigint_types!($alias, $check; usize, isize, i64, u64, i128, u128);
    };
    ($alias:ident, $check:expr; $($integer:ty),+) => {{
        $({
            type $alias = $integer;
            $check(stringify!($integer));
        })+
    }};
}

/// Export and validation modes applicable to a Serde wire contract.
const SERDE_FORMATS: [(&str, &dyn specta::Format); 2] = [
    ("unified", &specta_serde::Format),
    ("phases", &specta_serde::PhasesFormat),
];

/// Each check receives the failure report and the type it is exercising.
type BigIntCheck = fn(&mut Vec<String>, &str);

mod bound;
mod bound_nested;
mod builtin_wire_mappings;
mod core_type_impls;
mod csharp;
mod errors;
mod functions;
mod go;
mod java;
mod jsdoc;
mod jsonschema;
mod kotlin;
mod layouts;
mod legacy_impls;
mod macro_doc_attrs;
mod macro_generic_variant_override;
mod macro_repr_transparent_enum;
mod macro_structured_deprecated;
mod macro_thiserror_attrs;
mod markers;
mod maybe_undefined;
mod openapi;
mod python;
mod references;
mod rust;
mod semantic;
mod serde_container_rename;
mod serde_conversions;
mod serde_default_phases;
mod serde_empty_payloads;
mod serde_enum_rewrite;
mod serde_enum_variant_flatten;
mod serde_flatten_option;
mod serde_identifiers;
mod serde_internal_tag_payloads;
mod serde_other;
mod serde_unified_asymmetry;
mod serde_unknown_attrs;
mod serde_untagged_unit;
mod serde_validate_coverage;
mod serde_validate_recursion;
mod swift;
mod types;
mod typescript;
mod typescript_precedence;
mod utils;
mod valibot;
mod zod;

pub use types::{types, types_phased};
pub use utils::fs_to_string;

/// Public functions at the crate root must be callable through the same macro
/// path as nested functions without colliding with their exported wrappers.
#[specta::specta]
pub fn root_identity<T: specta::Type>(input: T) -> T {
    input
}

#[test]
fn compile_errors() -> Result<(), trybuild::TryBuildError> {
    let mut cases = trybuild::TestCases::new();
    cases.compile_fail("tests/macro/associated_items.rs");
    cases.compile_fail("tests/macro/compile_error.rs");
    cases.run()
}
