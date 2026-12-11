//! Keeps the written reference in step with the code.

extern crate alloc;
use alloc::{format, string::String, vec::Vec};

const ERRORS_DOC: &str = include_str!("../../../../docs/errors.md");
const REPO_ERRORS: &str = include_str!("../errors.rs");
const ADAPTER_ERRORS: &str = include_str!("../../../price-adapter/src/errors.rs");
const EVENTS_DOC: &str = include_str!("../../../../docs/events.md");
const REPO_EVENTS: &str = include_str!("../events.rs");
const ADAPTER_EVENTS: &str = include_str!("../../../price-adapter/src/events.rs");

/// The `(number, Name)` pairs declared in an errors.rs file, such as `Paused = 2,`.
fn declared(source: &str) -> Vec<(u32, String)> {
    source
        .lines()
        .filter_map(|line| {
            let (name, number) = line.trim().strip_suffix(',')?.split_once(" = ")?;
            let number = number.parse().ok()?;
            name.chars()
                .all(|c| c.is_ascii_alphanumeric())
                .then(|| (number, name.into()))
        })
        .collect()
}

#[test]
fn every_error_code_is_in_the_error_reference() {
    for (source, label) in [(REPO_ERRORS, "RepoError"), (ADAPTER_ERRORS, "PriceError")] {
        let codes = declared(source);
        assert!(
            codes.len() > 10,
            "found no {label} codes: the parser needs updating"
        );
        for (number, name) in codes {
            let row = format!("| {number} | `{name}` |");
            assert!(
                ERRORS_DOC.contains(&row),
                "docs/errors.md is missing {label}::{name} = {number}; add the row `{row} … |`"
            );
        }
    }
}

/// The snake_case name of every `pub struct` in an events.rs file.
fn event_names(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub struct "))
        .map(|rest| {
            let name = rest.trim_end_matches(" {");
            let mut snake = String::new();
            for (i, c) in name.chars().enumerate() {
                if c.is_ascii_uppercase() && i > 0 {
                    snake.push('_');
                }
                snake.push(c.to_ascii_lowercase());
            }
            snake
        })
        .collect()
}

#[test]
fn every_event_is_in_the_events_reference() {
    for (source, label) in [
        (REPO_EVENTS, "repo agreement"),
        (ADAPTER_EVENTS, "price adapter"),
    ] {
        let names = event_names(source);
        assert!(
            names.len() >= 6,
            "found no {label} events: the parser needs updating"
        );
        for name in names {
            let row = format!("| `{name}` |");
            assert!(
                EVENTS_DOC.contains(&row),
                "docs/events.md is missing the {label} event `{name}`"
            );
        }
    }
}

extern crate std;

/// Every `[text](path)` link in a Markdown file that points inside the repository.
fn relative_links(markdown: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = markdown;
    while let Some(start) = rest.find("](") {
        rest = &rest[start + 2..];
        let Some(end) = rest.find(')') else { break };
        let target = rest[..end].split('#').next().unwrap_or("");
        let external = target.contains("://") || target.starts_with("mailto:");
        if !target.is_empty() && !external {
            links.push(target.into());
        }
        rest = &rest[end..];
    }
    links
}

#[test]
fn relative_links_in_the_markdown_files_resolve() {
    use std::path::{Path, PathBuf};

    // contracts/repo-agreement -> the repository root.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<PathBuf> = [
        "README.md",
        "CONTRIBUTING.md",
        "SECURITY.md",
        "scripts/testnet/README.md",
    ]
    .iter()
    .map(|f| root.join(f))
    .collect();
    for entry in std::fs::read_dir(root.join("docs")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "md") {
            files.push(path);
        }
    }

    let mut checked = 0;
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for link in relative_links(&text) {
            let target = file.parent().unwrap().join(&link);
            assert!(
                target.exists(),
                "{} links to {link}, which does not exist",
                file.display()
            );
            checked += 1;
        }
    }
    assert!(
        checked > 10,
        "found only {checked} links: the parser needs updating"
    );
}
