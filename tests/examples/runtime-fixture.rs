//! Generate both annotation modes from one wire projection for the executable Zod contracts.

use std::{collections::BTreeMap, fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use specta::{Type, Types};
use specta_zod::{TypeAnnotations, Zod, primitives};

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IntegerDomains {
    signed8: i8,
    signed16: i16,
    signed32: i32,
    unsigned8: u8,
    unsigned16: u16,
    unsigned32: u32,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TextDomains {
    text: String,
    scalar: char,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TextKeys {
    words: BTreeMap<String, u8>,
    scalars: BTreeMap<char, u8>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictRecord {
    value: String,
    maybe: Option<String>,
}

#[derive(Type, Serialize, Deserialize)]
struct LooseRecord {
    value: String,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StrictAliases {
    #[serde(alias = "displayName")]
    name: String,
    id: u32,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AliasGroups {
    #[serde(alias = "firstName", alias = "given")]
    first: String,
    #[serde(alias = "lastName")]
    last: String,
    #[serde(default, alias = "ageYears")]
    age: u8,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClosedOuter {
    id: u32,
    #[serde(flatten)]
    inner: LooseRecord,
}

#[derive(Type, Serialize, Deserialize)]
struct OpenOuter {
    id: u32,
    #[serde(flatten)]
    inner: StrictRecord,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FirstRecord {
    later: LastRecord,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LastRecord {
    value: String,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecursiveRecord {
    value: u8,
    children: Vec<RecursiveRecord>,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum StrictTagged {
    Value { value: String },
    Empty,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum TaggedAliases {
    Entry {
        #[serde(alias = "label")]
        value: String,
    },
    Flattened {
        #[serde(flatten)]
        inner: LooseRecord,
    },
}

#[derive(Type, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", deny_unknown_fields)]
enum StrictAdjacent {
    Value { value: String },
    Empty,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum StrictExternal {
    Value { value: String },
    Empty,
}

#[derive(Type, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum StrictUntagged {
    Text { value: String },
    Count { count: u8 },
}

#[derive(Debug, thiserror::Error)]
enum FixtureFailure {
    #[error("runtime fixture export failed: {0}")]
    Export(#[from] specta_zod::RenderError),
    #[error("runtime fixture projection failed: {0}")]
    Projection(#[from] specta_serde::Error),
    #[error("runtime fixture directory creation failed at {path}: {source}")]
    Directory {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("runtime fixture write failed at {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
}

fn main() -> Result<(), FixtureFailure> {
    let types = Types::default()
        .register::<IntegerDomains>()
        .register::<TextDomains>()
        .register::<TextKeys>()
        .register::<StrictRecord>()
        .register::<LooseRecord>()
        .register::<StrictAliases>()
        .register::<AliasGroups>()
        .register::<ClosedOuter>()
        .register::<OpenOuter>()
        .register::<FirstRecord>()
        .register::<RecursiveRecord>()
        .register::<StrictTagged>()
        .register::<TaggedAliases>()
        .register::<StrictAdjacent>()
        .register::<StrictExternal>()
        .register::<StrictUntagged>();
    let resolved = specta_serde::PhasesFormat.resolve_types(&types)?;
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.runtime-fixtures");
    fs::create_dir_all(&directory).map_err(|source| FixtureFailure::Directory {
        path: directory.clone(),
        source,
    })?;
    for (filename, annotations) in [
        ("schemas.ts", TypeAnnotations::Explicit),
        ("inferred.ts", TypeAnnotations::Inferred),
    ] {
        let declarations = primitives::export(
            &Zod::default().type_annotations(annotations),
            &resolved,
            resolved.into_sorted_iter(),
            "",
        )?;
        let source = format!("import {{ z }} from 'zod';\n{declarations}");
        let path = directory.join(filename);
        fs::write(&path, source).map_err(|source| FixtureFailure::Write { path, source })?;
    }
    Ok(())
}
