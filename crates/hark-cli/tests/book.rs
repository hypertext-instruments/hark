//! Checks the examples in the book: what it says about a rule or a command MUST be true.
//!
//! The language of a code block says how it is checked:
//!
//! - `hark`: a rule file without errors or warnings.
//! - `hark,recipe`: the same, and each rule that is not private matches in `cookbook.har` where a
//!   `comment` has its name, and nowhere else. The comment is on the entry, the page or the log.
//! - `hark,file`: one of the book's example files, which are all checked.
//! - `hark,conditions`: conditions of an entry rule, one on each line that is not indented.
//! - `hark,patterns`: the patterns of a rule.
//! - `hark,error`, `hark,warning`: a rule file, named `rule.hark`. The next block has the output
//!   of `hark check`.
//! - `console`: commands after `$`, each with its output. They run among the book's examples.
//!   With `| jq`, the output is compared as JSON.
//!
//! Other blocks are not checked.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of tests are not in `#[test]` functions"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Deserializer, Value};

struct Block {
    /// The page and the line, for a message.
    place: String,

    language: String,

    text: String,
}

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../book/src")
}

/// The pages of the book that are its own.
fn pages() -> Vec<PathBuf> {
    let summary = fs::read_to_string(source().join("SUMMARY.md")).unwrap();
    let pages: Vec<_> = links(&summary).map(|link| source().join(link)).collect();
    assert!(pages.len() > 10, "{pages:?}");
    pages
        .into_iter()
        .filter(|page| !page.ends_with("specification.md"))
        .collect()
}

/// The targets of the links in a Markdown text.
fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split("](").skip(1).filter_map(|rest| {
        let (link, _) = rest.split_once(')')?;
        Some(link)
    })
}

/// A page, with what it includes.
fn read(page: &Path) -> String {
    let text =
        fs::read_to_string(page).unwrap_or_else(|error| panic!("{}: {error}", page.display()));
    let mut parts = text.split("{{#include ");
    let mut whole = parts.next().unwrap().to_owned();
    for part in parts {
        let (path, rest) = part.split_once("}}").unwrap();
        let path = page.parent().unwrap().join(path);
        let included = fs::read_to_string(&path).unwrap_or_else(|_| panic!("{}", path.display()));
        whole.push_str(included.trim_end());
        whole.push_str(rest);
    }
    whole
}

fn blocks() -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    for page in pages() {
        let mut is_open = false;
        for (index, line) in read(&page).lines().enumerate() {
            if let Some(language) = line.strip_prefix("```") {
                is_open = !is_open;
                if is_open {
                    blocks.push(Block {
                        place: format!("{}, line {}", page.display(), index + 1),
                        language: language.to_owned(),
                        text: String::new(),
                    });
                }
            } else if is_open {
                let block = blocks.last_mut().unwrap();
                block.text.push_str(line);
                block.text.push('\n');
            }
        }
        assert!(!is_open, "{}", page.display());
    }
    blocks
}

/// Runs `hark`, and returns all it writes.
fn hark(folder: &Path, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hark"));
    let output = command.args(args).current_dir(folder).output().unwrap();
    let mut text = String::from_utf8(output.stdout).unwrap();
    text.push_str(&String::from_utf8(output.stderr).unwrap());
    text.trim_end().to_owned()
}

/// Runs `hark` with rules in a file `rule.hark`. Each test needs its own `folder`, since they run at
/// once.
fn hark_with(folder: &str, rules: &str, args: &[&str]) -> String {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(folder);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("rule.hark"), rules).unwrap();
    hark(&folder, args)
}

fn check(folder: &str, rules: &str) -> String {
    hark_with(folder, rules, &["check", "rule.hark"])
}

/// The conditions in a block, of which each starts on a line that is not indented.
fn conditions(text: &str) -> Vec<String> {
    let mut conditions: Vec<String> = Vec::new();
    for line in text.lines() {
        match conditions.last_mut() {
            Some(last) if line.starts_with([' ', ')']) => {
                last.push('\n');
                last.push_str(line);
            }
            _ => conditions.push(line.to_owned()),
        }
    }
    conditions
}

fn json(text: &str) -> Vec<Value> {
    let values = Deserializer::from_str(text).into_iter();
    values.collect::<Result<_, _>>().unwrap()
}

#[test]
fn rules_are_valid_and_formatted() {
    let mut count = 0;
    for block in blocks() {
        let Block { place, text, .. } = &block;
        let rules = match block.language.as_str() {
            "hark" | "hark,recipe" => {
                let formatted = hark::format("rule.hark", text).unwrap();
                assert_eq!(*text, formatted, "{place}");
                vec![text.clone()]
            }
            "hark,patterns" => vec![format!(
                "rule t {{\npatterns:\n{text}condition: any of them }}"
            )],
            "hark,conditions" => {
                let rule = |condition| format!("rule t {{ condition:\n{condition}\n}}");
                conditions(text).into_iter().map(rule).collect()
            }
            _ => continue,
        };
        for rules in rules {
            assert_eq!(check("book-rules", &rules), "", "{place}");
            count += 1;
        }
    }
    assert!(count > 50, "{count}");
}

/// Where in the cookbook's recording each rule matches, by its comments.
fn expected_matches(har: &Value) -> BTreeMap<String, BTreeSet<String>> {
    let mut expected: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut add = |item: &Value, place: String| {
        for rule in item["comment"].as_str().unwrap_or_default().split(' ') {
            if !rule.is_empty() {
                let places = expected.entry(rule.to_owned()).or_default();
                places.insert(place.clone());
            }
        }
    };
    let log = &har["log"];
    add(log, "log".to_owned());
    for page in log["pages"].as_array().unwrap() {
        add(page, format!("page {}", page["id"]));
    }
    for (index, entry) in log["entries"].as_array().unwrap().iter().enumerate() {
        add(entry, format!("entry {index}"));
    }
    expected
}

#[test]
fn recipes_match_what_they_should() {
    let har = source().join("examples/cookbook.har");
    let expected = expected_matches(&json(&fs::read_to_string(&har).unwrap())[0]);
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for block in blocks() {
        if block.language != "hark,recipe" {
            continue;
        }
        let args = ["scan", "rule.hark", har.to_str().unwrap()];
        let output = hark_with("book-recipes", &block.text, &args);
        for line in block.text.lines() {
            let Some(rest) = line.strip_prefix("rule ") else {
                continue;
            };
            let name = rest.split(' ').next().unwrap().to_owned();
            assert!(!found.contains_key(&name), "{}: {name}", block.place);
            found.insert(name, BTreeSet::new());
        }
        for result in json(&output) {
            let place = match result["scope"].as_str().unwrap() {
                "entry" => format!("entry {}", result["entries"][0]),
                "page" => format!("page {}", result["page"]),
                _ => "log".to_owned(),
            };
            let places = found.get_mut(result["rule"].as_str().unwrap()).unwrap();
            places.insert(place);
        }
    }
    assert!(found.len() > 30, "{found:?}");
    assert_eq!(found, expected);
}

#[test]
fn errors_and_warnings_are_as_shown() {
    let blocks = blocks();
    let mut count = 0;
    for pair in blocks.windows(2) {
        let [rules, shown] = pair else { continue };
        let Some(kind) = rules.language.strip_prefix("hark,") else {
            continue;
        };
        if kind != "error" && kind != "warning" {
            continue;
        }
        let output = check("book-errors", &rules.text);
        assert_eq!(shown.language, "text", "{}", shown.place);
        assert_eq!(shown.text.trim_end(), output, "{}", rules.place);
        let is_first = output
            .lines()
            .next()
            .unwrap()
            .contains(&format!(" {kind}: "));
        assert!(is_first, "{}: {output}", rules.place);
        count += 1;
    }
    assert!(count > 10, "{count}");
}

#[test]
fn commands_print_what_is_shown() {
    let mut count = 0;
    for block in blocks().iter().filter(|block| block.language == "console") {
        let text = block.text.strip_prefix("$ hark ").unwrap();
        for run in text.split("\n$ hark ") {
            let (command, shown) = run.split_once('\n').unwrap();
            let (args, is_json) = match command.strip_suffix(" | jq") {
                Some(args) => (args, true),
                None => (command, false),
            };
            let args: Vec<_> = args.split_whitespace().collect();
            let output = hark(&source().join("examples"), &args);
            if is_json {
                assert_eq!(json(shown), json(&output), "{}", block.place);
            } else {
                assert_eq!(shown.trim_end(), output, "{}", block.place);
            }
            count += 1;
        }
    }
    assert!(count > 3, "{count}");
}

#[test]
fn example_files_are_valid_and_formatted() {
    let mut count = 0;
    for folder in ["examples", "examples/rules"] {
        let folder = source().join(folder);
        for file in fs::read_dir(&folder).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".hark") {
                assert_eq!(hark(&folder, &["check", &name]), "", "{name}");
                assert_eq!(hark(&folder, &["fmt", "--check", &name]), "", "{name}");
                count += 1;
            }
        }
    }
    assert!(count > 5, "{count}");
}

/// The name that mdBook gives a heading, to link to it.
fn anchor(heading: &str) -> String {
    let heading = heading.trim_start_matches('#').trim().to_lowercase();
    let kept = heading.chars().filter_map(|c| match c {
        ' ' => Some('-'),
        c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
        _ => None,
    });
    kept.collect()
}

#[test]
fn links_lead_somewhere() {
    let mut count = 0;
    for page in pages() {
        let text = read(&page);
        for link in links(&text).filter(|link| !link.contains("://")) {
            let (file, wanted) = link.split_once('#').unwrap_or((link, ""));
            let target = match file {
                "" => page.clone(),
                file => page.parent().unwrap().join(file),
            };
            assert!(target.is_file(), "{}: {link}", page.display());
            if !wanted.is_empty() {
                let target = read(&target);
                let mut headings = target.lines().filter(|line| line.starts_with('#'));
                let is_there = headings.any(|heading| anchor(heading) == wanted);
                assert!(is_there, "{}: {link}", page.display());
            }
            count += 1;
        }
    }
    assert!(count > 30, "{count}");
}
