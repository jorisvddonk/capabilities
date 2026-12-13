// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use std::env;
use std::fs;
use std::io::Read;
use std::process::ExitCode;

use capabilities::verify::verify as verify_capabilities;
use capabilities::{Options, WritableCheck, generate_with};
use serde_json::Value;

const HELP: &str = "\
capabilities-verify - validate a capabilities document against a JSON Schema

The provided JSON document is treated as a JSON Schema (the same direction as
SheetBot task `capabilitiesSchema`). With no --capabilities file, this scans
the current system first.

USAGE:
    capabilities-verify [OPTIONS] <SCHEMA>

ARGS:
    <SCHEMA>                  JSON Schema file, or `-` to read stdin

OPTIONS:
    -c, --capabilities <FILE> Validate this capabilities JSON instead of scanning
        --json                Emit a machine-readable result object
        --writable <MODE>     How to decide if paths.* are writable when
                              scanning: probe (default), permissions, or off
        --no-write-probe      Alias for --writable off
    -h, --help                Print this help
    -V, --version             Print version

EXIT CODES:
    0  capabilities match the schema
    1  capabilities do not match the schema
    2  usage, I/O, JSON, or schema error";
const USAGE: &str =
    "usage: capabilities-verify [-c FILE] [--json] [--writable probe|permissions|off] <SCHEMA>";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("capabilities-verify: {error}");
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let mut schema_path: Option<String> = None;
    let mut capabilities_path: Option<String> = None;
    let mut json_output = false;
    let mut writable = WritableCheck::default();
    let mut args = env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(ExitCode::SUCCESS);
            }
            "-V" | "--version" => {
                println!("capabilities-verify {}", env!("CARGO_PKG_VERSION"));
                return Ok(ExitCode::SUCCESS);
            }
            "--json" => json_output = true,
            "--no-write-probe" => writable = WritableCheck::Off,
            "--writable" => {
                let value = args.next().ok_or("missing value for --writable")?;
                writable = value.parse()?;
            }
            "-c" | "--capabilities" => {
                let value = args.next().ok_or("missing value for --capabilities")?;
                capabilities_path = Some(value);
            }
            other if other.starts_with('-') && other != "-" => {
                return Err(format!("unexpected argument: {other}"));
            }
            other => {
                if schema_path.replace(other.to_string()).is_some() {
                    return Err("expected exactly one <SCHEMA> argument".to_string());
                }
            }
        }
    }

    let schema_path = schema_path.ok_or("missing <SCHEMA> argument")?;
    let schema = read_json(&schema_path, "schema")?;

    let capabilities_value = match capabilities_path {
        Some(path) => read_json(&path, "capabilities")?,
        None => serde_json::to_value(generate_with(Options { writable }))
            .map_err(|error| format!("could not serialize capabilities: {error}"))?,
    };

    let result = verify_capabilities(&capabilities_value, &schema)?;

    if json_output {
        let output = serde_json::json!({
            "valid": result.valid,
            "errors": result.errors,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&output)
                .map_err(|error| format!("could not serialize result: {error}"))?
        );
    } else if result.valid {
        println!("valid: capabilities match schema");
    } else {
        for error in &result.errors {
            eprintln!("error: {error}");
        }
        eprintln!(
            "invalid: capabilities do not match schema ({} error{})",
            result.errors.len(),
            if result.errors.len() == 1 { "" } else { "s" }
        );
    }

    Ok(if result.valid {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn read_json(path: &str, what: &str) -> Result<Value, String> {
    let text = if path == "-" {
        let mut buffer = String::new();
        std::io::stdin()
            .read_to_string(&mut buffer)
            .map_err(|error| format!("could not read {what} from stdin: {error}"))?;
        buffer
    } else {
        fs::read_to_string(path)
            .map_err(|error| format!("could not read {what} {path}: {error}"))?
    };

    serde_json::from_str(&text).map_err(|error| format!("invalid JSON in {what} {path}: {error}"))
}
