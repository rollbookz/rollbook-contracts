//! Keeps the written reference in step with the code.

extern crate alloc;
use alloc::{format, string::String, vec::Vec};

const ERRORS_DOC: &str = include_str!("../../../../docs/errors.md");
const REPO_ERRORS: &str = include_str!("../errors.rs");
const ADAPTER_ERRORS: &str = include_str!("../../../price-adapter/src/errors.rs");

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
