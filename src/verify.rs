// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

//! JSON Schema verification.
//!
//! `capabilities-verify` treats the provided JSON document as a JSON Schema
//! and validates a capabilities document against it. This is the same
//! direction as SheetBot: the task schema validates the agent's capabilities,
//! not the other way around.

use jsonschema::Validator;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verification {
    pub valid: bool,
    pub errors: Vec<String>,
}

/// Validate `capabilities` against `schema`.
///
/// Returns `Err` when the schema itself is malformed or cannot be compiled;
/// returns `Ok` with `valid == false` for ordinary capability mismatches.
pub fn verify(capabilities: &Value, schema: &Value) -> Result<Verification, String> {
    if let Err(error) = jsonschema::meta::validate(schema) {
        return Err(format!("invalid JSON Schema: {error}"));
    }

    let validator = build_validator(schema)?;
    let mut errors = Vec::new();
    for error in validator.iter_errors(capabilities) {
        errors.push(format!("{}: {error}", error.instance_path()));
    }

    Ok(Verification {
        valid: errors.is_empty(),
        errors,
    })
}

fn build_validator(schema: &Value) -> Result<Validator, String> {
    // Default features are disabled; `resolve-file` keeps local `$ref` support
    // while avoiding an HTTP client in the binary.
    jsonschema::options()
        .build(schema)
        .map_err(|error| format!("could not compile JSON Schema: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn caps() -> Value {
        json!({
            "os": { "os": "linux" },
            "arch": "x86_64",
            "packages": ["git", "clang"],
            "memory": { "available": 4096, "unit": "MB" }
        })
    }

    #[test]
    fn accepts_matching_capabilities() {
        let schema = json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "type": "object",
            "properties": {
                "packages": {
                    "type": "array",
                    "allOf": [{ "contains": { "const": "git" } }]
                }
            },
            "required": ["packages"]
        });
        let result = verify(&caps(), &schema).unwrap();
        assert!(result.valid, "{:?}", result.errors);
    }

    #[test]
    fn reports_missing_requirement() {
        let schema = json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "type": "object",
            "properties": { "hostname": { "type": "string" } },
            "required": ["hostname"]
        });
        let result = verify(&caps(), &schema).unwrap();
        assert!(!result.valid);
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].contains("required property"));
    }

    #[test]
    fn supports_the_nested_os_anyof_workaround() {
        let schema = json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "type": "object",
            "properties": {
                "os": {
                    "anyOf": [
                        { "const": "darwin" },
                        {
                            "type": "object",
                            "properties": { "os": { "const": "darwin" } },
                            "required": ["os"]
                        }
                    ]
                }
            },
            "required": ["os"]
        });
        let result = verify(&json!({ "os": { "os": "darwin" } }), &schema).unwrap();
        assert!(result.valid, "{:?}", result.errors);
    }

    #[test]
    fn rejects_malformed_schema() {
        let schema = json!({ "type": "not-a-type" });
        assert!(verify(&caps(), &schema).is_err());
    }
}
