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
