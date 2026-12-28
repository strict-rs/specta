use specta::{
    Type, Types,
    datatype::{DataType, Primitive},
    function::{FunctionArg, collect_functions, fn_datatype},
};
use specta_typescript::{Typescript, primitives};

struct Injected;

impl FunctionArg for Injected {
    fn to_datatype(_: &mut Types) -> Option<DataType> {
        None
    }
}

/// First line
#[doc = "Second line"]
#[specta::specta(rename_all = "camelCase")]
async fn load_record(mut first_value: String, state: Injected, r#type: u8) -> String {
    first_value.push_str(&r#type.to_string());
    first_value
}

#[specta::specta(rename = "save", rename_all = "SCREAMING_SNAKE_CASE")]
fn save_record(user_name: String) {}

#[specta::specta]
fn explicit_unit() -> () {}

#[specta::specta]
fn identity<T: Type>(value: T) -> T {
    value
}

mod nested {
    #[specta::specta]
    pub(super) fn typed<T>(item: T) -> T {
        item
    }
}

#[test]
fn public_functions_with_the_same_name_keep_their_own_signatures()
-> Result<(), Box<dyn std::error::Error>> {
    use specta_tests::{accounts, messages};

    let mut types = Types::default();
    let functions = collect_functions![accounts::get, messages::get::<String>](&mut types);
    let [account, message] = functions.as_slice() else {
        return Err("expected both public functions".into());
    };
    assert_eq!(account.name(), "account");
    assert!(!account.asyncness());
    assert_eq!(account.args(), &[("id".into(), Primitive::u32.into())]);
    assert_eq!(account.result(), Some(&Primitive::bool.into()));
    assert_eq!(message.name(), "message");
    assert!(message.asyncness());
    let body = String::definition(&mut types);
    assert_eq!(message.args(), &[("body".into(), body.clone())]);
    assert_eq!(message.result(), Some(&body));

    let direct = fn_datatype!(messages::get::<bool>)(&mut types);
    assert_eq!(direct.name(), message.name());
    assert_eq!(direct.args(), &[("body".into(), Primitive::bool.into())]);
    assert_eq!(direct.result(), Some(&Primitive::bool.into()));
    Ok(())
}

/// Keep the injected argument between two visible ones. Dropping it before pairing types with names would label the final `u8` argument `state`.
#[test]
fn arguments_results_and_metadata_preserve_the_signature() -> Result<(), Box<dyn std::error::Error>>
{
    let mut types = Types::default();
    let functions = collect_functions![load_record, save_record, explicit_unit,](&mut types);
    let [load, save, unit] = functions.as_slice() else {
        return Err("expected three ordered functions".into());
    };
    assert_eq!(load.name(), "loadRecord");
    assert!(load.asyncness());
    assert_eq!(load.docs, " First line\nSecond line");
    assert_eq!(
        load.args(),
        &[
            ("firstValue".into(), String::definition(&mut types)),
            ("type".into(), Primitive::u8.into()),
        ]
    );
    assert_eq!(load.result(), Some(&String::definition(&mut types)));
    assert_eq!(save.name(), "save");
    assert!(!save.asyncness());
    assert!(
        save.args()
            .iter()
            .map(|(name, _)| name.as_ref())
            .eq(["USER_NAME"])
    );
    assert_eq!(save.result(), None);
    assert_eq!(unit.result(), Some(&<()>::definition(&mut types)));
    assert!(collect_functions![](&mut types).is_empty());
    Ok(())
}

#[test]
fn qualified_and_generic_calls_project_concrete_arguments_and_results()
-> Result<(), Box<dyn std::error::Error>> {
    let mut types = Types::default();
    let functions =
        collect_functions![identity::<bool>, nested::typed::<Result<String, u8>>](&mut types);
    let qualified = fn_datatype!(crate::functions::identity::<bool>)(&mut types);
    let [first, _] = functions.as_slice() else {
        return Err("expected both generic functions".into());
    };
    assert_eq!(qualified.args(), first.args());
    assert_eq!(qualified.result(), Some(&Primitive::bool.into()));
    let graph = specta_serde::Format.resolve_types(&types)?;
    let ts = Typescript::default();
    for (function, expected) in functions.iter().zip(["boolean", "Result<string, number>"]) {
        let [(_, argument)] = function.args() else {
            return Err("expected one argument".into());
        };
        assert_eq!(function.result(), Some(argument));
        let projected = specta_serde::Format.resolve_type(&graph, argument)?;
        assert_eq!(primitives::reference(&ts, &graph, &projected)?, expected);
    }
    Ok(())
}

#[test]
fn primitive_variants_match_rust_type_names_in_patterns_and_diagnostics() {
    let mut types = Types::default();
    // Import the variant as a downstream match would. An associated constant with the same spelling would fail the import.
    {
        use specta::datatype::Primitive::u32;
        let ty = types.define::<std::primitive::u32>();
        assert!(matches!(ty, DataType::Primitive(u32)));
    }
    for (ty, variant, spelling) in [
        (u8::definition(&mut types), Primitive::u8, "u8"),
        (u32::definition(&mut types), Primitive::u32, "u32"),
        (str::definition(&mut types), Primitive::str, "str"),
    ] {
        assert_eq!(ty, DataType::Primitive(variant));
        assert_eq!(variant.to_string(), spelling);
        assert_eq!(format!("{variant:?}"), spelling);
    }
}
