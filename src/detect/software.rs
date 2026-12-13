// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use std::collections::BTreeMap;

use crate::detect::{command_output, version_from};
use crate::model::SoftwareVersion;

/// Detect the same tool set as SheetBot's `capabilities.ts`.
///
/// The list is intentionally kept in sync with upstream rather than guessed at
/// canonical tool names. Canonicalization may add `rustc`/`cargo` later.
pub fn detect() -> BTreeMap<String, SoftwareVersion> {
    let mut software = BTreeMap::new();

    insert(
        &mut software,
        "git",
        tool_version("git", &["--version"], last_token),
    );
    insert(
        &mut software,
        "virtualbox",
        tool_version("vboxmanage", &["--version"], last_token),
    );
    insert(
        &mut software,
        "clang",
        tool_version("clang", &["--version"], token_after_version),
    );
    insert(
        &mut software,
        "cmake",
        tool_version("cmake", &["--version"], last_token),
    );
    insert(
        &mut software,
        "node",
        tool_version("node", &["--version"], last_token),
    );
    insert(
        &mut software,
        "uv",
        tool_version("uv", &["--version"], second_token),
    );
    insert(
        &mut software,
        "deno",
        tool_version("deno", &["--version"], second_token),
    );
    insert(
        &mut software,
        "scons",
        tool_version("scons", &["--version"], scons_version),
    );

    software
}

fn insert(
    software: &mut BTreeMap<String, SoftwareVersion>,
    name: &str,
    version: Option<SoftwareVersion>,
) {
    if let Some(version) = version {
        software.insert(name.to_string(), version);
    }
}

fn tool_version(
    command: &str,
    args: &[&str],
    parser: fn(&str) -> Option<String>,
) -> Option<SoftwareVersion> {
    // Some tools emit useful text only if invoked through a working directory
    // or with stderr; requiring success keeps this equivalent to SheetBot's
    // `$`-based command helper, which throws on non-zero exits.
    let output = command_output(command, args)?;
    parser(&output).map(|raw| version_from(&raw))
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or(text).trim()
}

fn last_token(text: &str) -> Option<String> {
    first_line(text)
        .split_whitespace()
        .last()
        .map(|s| s.trim().to_string())
}

fn second_token(text: &str) -> Option<String> {
    first_line(text)
        .split_whitespace()
        .nth(1)
        .map(str::to_string)
}

/// `clang --version` / `Apple clang version 15.0.0 (...)`
fn token_after_version(text: &str) -> Option<String> {
    let line = first_line(text);
    let mut words = line.split_whitespace();
    while let Some(word) = words.next() {
        if word.eq_ignore_ascii_case("version") {
            return words.next().map(str::to_string);
        }
    }
    None
}

/// `SCons: v4.8.1...` lives on a later line in some SCons versions.
fn scons_version(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(pos) = line.find("SCons: v") {
            return line[pos + "SCons: v".len()..]
                .split_whitespace()
                .next()
                .map(|value| value.trim_end_matches([',', ';']).to_string());
        }
    }
    last_token(text)
}
