//! Rule files that include each other.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of tests are not in `#[test]` functions"
)]

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use hark::{Compiler, Error};

/// Writes files into a directory of their own, and returns the directory.
fn files(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

#[test]
fn paths_are_relative_and_repeats_have_no_effect() {
    let root = files(
        "include_relative",
        &[
            (
                "main.hark",
                "include \"lib/a.hark\" include \"lib/b.hark\" rule m { condition: a and b }",
            ),
            ("lib/a.hark", "include \"b.hark\" rule a { condition: b }"),
            // A cycle back to the start is a repeat too.
            (
                "lib/b.hark",
                "include \"../main.hark\" rule b { condition: true }",
            ),
        ],
    );
    let rules = Compiler::new()
        .compile_file(root.join("main.hark"))
        .unwrap();
    assert_eq!(rules.names().collect::<Vec<_>>(), ["b", "a", "m"]);
}

#[test]
fn depth_is_limited() {
    let chain: Vec<(String, String)> = (0..=17)
        .map(|n| (format!("{n}.hark"), format!("include \"{}.hark\"", n + 1)))
        .collect();
    let mut chain: Vec<(&str, &str)> = chain
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    chain.push(("18.hark", ""));
    let root = files("include_depth", &chain);
    // From here there are 16 files below, and from one file earlier there are 17.
    assert!(Compiler::new().compile_file(root.join("2.hark")).is_ok());
    let Err(Error::Rejected(rejected)) = Compiler::new().compile_file(root.join("1.hark")) else {
        panic!("expected the rules to be rejected");
    };
    assert!(rejected.to_string().contains("16.hark:") || rejected.to_string().contains("17.hark:"));
    assert!(rejected.to_string().contains("more than 16 deep"));
}

#[test]
fn errors_name_the_included_file() {
    let root = files(
        "include_errors",
        &[
            ("main.hark", "include \"bad.hark\""),
            ("bad.hark", "\nrule r { condition: nope }"),
        ],
    );
    let error = Compiler::new()
        .compile_file(root.join("main.hark"))
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("bad.hark:2:21: error: unknown name `nope`")
    );
}

#[test]
fn a_host_can_supply_the_files() {
    let load = |path: &str| match path {
        "lib/a.hark" => Ok("include \"./b.hark\" rule a { condition: b }".to_owned()),
        // These two lead back to files that are already in.
        "lib/b.hark" => Ok(
            "include \"../main.hark\" include \"../lib/a.hark\" rule b { condition: true }"
                .to_owned(),
        ),
        _ => Err(ErrorKind::NotFound.into()),
    };
    // `Cargo.toml` is on disk, and MUST NOT be read from there.
    let compile = |text: &str| Compiler::new().compile_with("main.hark", text, load);
    let rules = compile("include \"lib/a.hark\" rule m { condition: a and b }").unwrap();
    assert_eq!(rules.names().collect::<Vec<_>>(), ["b", "a", "m"]);
    let rejected = compile("include \"Cargo.toml\"").unwrap_err().to_string();
    assert!(
        rejected.starts_with("main.hark:1:9: error: cannot read Cargo.toml: "),
        "{rejected}"
    );
}
