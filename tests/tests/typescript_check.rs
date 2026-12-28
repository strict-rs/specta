//! Typecheck one exported fixture with both TypeScript and Bun.
//!
//! The fixture includes the consumer's assignments as well as the generated declarations. A misplaced parenthesis can leave the declarations valid while admitting a value the consumer must reject. Both compilers must check the same assignments, including the cases marked with `@ts-expect-error`.

use std::{env, fs, path::Path, process::Command, sync::LazyLock};

use tempfile::TempDir;

/// `SPECTA_TSC` selects the TypeScript command only. Its value is split on whitespace, so use a wrapper if an argument contains spaces. An empty override is an error.
///
/// Without an override, try the compiler installed in `tests/typescript-typecheck` first to match the project's lockfile. Fall back to `tsc` on `PATH`, `bunx tsc`, and finally `npx`. A missing compiler fails the check. Bun must also be available on `PATH` for `bun check`.
fn locate_tsc() -> Option<Vec<String>> {
    if let Ok(command) = env::var("SPECTA_TSC") {
        let parts: Vec<_> = command.split_whitespace().map(str::to_owned).collect();
        assert!(
            !parts.is_empty(),
            "SPECTA_TSC is set but does not resolve to a command"
        );
        return Some(parts);
    }

    let local = if cfg!(windows) {
        "typescript-typecheck/node_modules/.bin/tsc.cmd"
    } else {
        "typescript-typecheck/node_modules/.bin/tsc"
    };
    [
        &[local][..],
        &["tsc"],
        &["bunx", "tsc"],
        &["npx", "--yes", "--package", "typescript", "tsc"],
    ]
    .into_iter()
    .find(|candidate| {
        Command::new(candidate[0])
            .args(&candidate[1..])
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    })
    .map(|candidate| candidate.iter().map(|arg| (*arg).to_owned()).collect())
}

/// Each project lives in `tests/.temp/<unique>/`, three levels below `tsconfig.strict.json`. Keeping each fixture in its own project prevents declarations from another test from satisfying a missing reference.
///
/// An empty `types` list keeps ambient packages out of the fixture. Enable `checkJs` so a JSDoc type error in a JavaScript file also fails the test.
pub(super) fn typecheck(filename: &str, source: &str) {
    static TSC: LazyLock<Option<Vec<String>>> = LazyLock::new(locate_tsc);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(".temp");
    fs::create_dir_all(&root).expect("create the fixture directory");
    let temp = TempDir::new_in(root).expect("create a TypeScript project");
    fs::write(temp.path().join(filename), source).expect("write generated bindings");
    let project = temp.path().join("tsconfig.json");
    fs::write(
        &project,
        r#"{
  "extends": "../../../tsconfig.strict.json",
  "compilerOptions": {
    "types": [],
    "allowJs": true,
    "checkJs": true
  }
}"#,
    )
    .expect("write the shared compiler options");

    let run = |name: &str, command: &mut Command| {
        eprintln!("checking {filename} with {name}");
        command.arg("--project").arg(&project).output()
    };
    // Run both before evaluating either result so a rejection cannot hide the other checker's diagnostics.
    let tsc = TSC
        .as_deref()
        .and_then(|args| args.split_first())
        .map(|(program, args)| run("tsc", Command::new(program).args(args)));
    let bun = run(
        "bun check",
        Command::new("bun").args(["check", "--no-script"]),
    );
    let outcomes = [("tsc", tsc), ("bun check", Some(bun))];
    for (name, outcome) in &outcomes {
        match outcome {
            None => eprintln!(
                "could not locate tsc for {filename}. Install the dependencies in tests/typescript-typecheck or set SPECTA_TSC."
            ),
            Some(Ok(output)) if output.status.success() => {
                eprintln!("{name} passed for {filename}")
            }
            Some(Ok(output)) => eprintln!(
                "{name} failed for {filename} ({})\n{}\n{}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            ),
            Some(Err(error)) => eprintln!("failed to run {name} for {filename}: {error}"),
        }
    }
    assert!(
        outcomes
            .iter()
            .all(|(_, result)| matches!(result, Some(Ok(output)) if output.status.success())),
        "typechecking {filename} failed\n{source}",
    );
}
