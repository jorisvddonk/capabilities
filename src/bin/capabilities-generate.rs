// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use capabilities::{Options, WritableCheck, generate_with};

const HELP: &str = "\
capabilities-generate - scan this system and emit a capabilities document

USAGE:
    capabilities-generate [OPTIONS]

OPTIONS:
    -o, --output <FILE>   Write JSON to FILE instead of stdout
        --compact         Emit single-line JSON instead of pretty JSON
        --writable <MODE> How to decide whether paths.* are writable:
                            probe        create and remove a test file (default)
                            permissions  ask the OS, no writes (Unix only)
                            off          omit the field
        --no-write-probe  Alias for --writable off
    -h, --help            Print this help
    -V, --version         Print version";
const USAGE: &str =
    "usage: capabilities-generate [-o FILE] [--compact] [--writable probe|permissions|off]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("capabilities-generate: {error}");
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let mut output: Option<PathBuf> = None;
    let mut compact = false;
    let mut writable = WritableCheck::default();
    let mut args = env::args().skip(1).peekable();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("capabilities-generate {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--compact" => compact = true,
            "--no-write-probe" => writable = WritableCheck::Off,
            "--writable" => {
                let value = args.next().ok_or("missing value for --writable")?;
                writable = value.parse()?;
            }
            "-o" | "--output" => {
                let value = args.next().ok_or("missing value for --output")?;
                output = Some(PathBuf::from(value));
            }
            other => return Err(format!("unexpected argument: {other}")),
        }
    }

    let capabilities = generate_with(Options { writable });
    let json = if compact {
        serde_json::to_string(&capabilities)
    } else {
        serde_json::to_string_pretty(&capabilities)
    }
    .map_err(|error| format!("could not serialize capabilities: {error}"))?;

    match output {
        Some(path) => {
            fs::write(&path, format!("{json}\n"))
                .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        }
        None => println!("{json}"),
    }

    Ok(())
}
