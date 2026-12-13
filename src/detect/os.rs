// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

#[cfg(any(target_os = "linux", test))]
use std::collections::BTreeMap;

use crate::detect::{command_output, release_from};
use crate::model::{BuildInfo, LinuxInfo, OsInfo, Release};

/// SheetBot/Deno naming: `macos` is `darwin`.
pub fn os_name() -> String {
    match std::env::consts::OS {
        "macos" => "darwin".to_string(),
        other => other.to_string(),
    }
}

pub fn arch_name() -> String {
    std::env::consts::ARCH.to_string()
}

pub fn build_info() -> BuildInfo {
    let target = env!("CAPABILITIES_TARGET").to_string();
    let vendor = target.split('-').nth(1).unwrap_or("unknown").to_string();
    BuildInfo {
        arch: arch_name(),
        os: os_name(),
        vendor,
        target,
    }
}

pub fn hostname() -> String {
    command_output("hostname", &[])
        .map(|value| value.lines().next().unwrap_or("").trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            std::env::var("COMPUTERNAME")
                .or_else(|_| std::env::var("HOSTNAME"))
                .ok()
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

pub fn os_info() -> OsInfo {
    OsInfo {
        os: os_name(),
        release: release(),
    }
}

fn release() -> Release {
    release_from(&release_string())
}

fn release_string() -> String {
    #[cfg(windows)]
    {
        if let Some(ver) = command_output("cmd", &["/C", "ver"]) {
            // "Microsoft Windows [Version 10.0.22631.4169]"
            if let Some(start) = ver.find("Version ") {
                let rest = &ver[start + "Version ".len()..];
                let version = rest.split(']').next().unwrap_or(rest).trim();
                if !version.is_empty() {
                    return version.to_string();
                }
            }
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(uname) = command_output("uname", &["-r"]) {
            if !uname.is_empty() {
                return uname;
            }
        }
    }

    "unknown".to_string()
}

pub fn linux_info() -> Option<LinuxInfo> {
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/etc/os-release").ok()?;
        let values = parse_os_release(&text);
        let release = values
            .get("VERSION")
            .and_then(|version| first_dotted_version(version))
            .map(|version| release_from(&version));

        Some(LinuxInfo {
            pretty_name: values.get("PRETTY_NAME").cloned(),
            name: values.get("NAME").cloned(),
            version_codename: values.get("VERSION_CODENAME").cloned(),
            version_id: values.get("VERSION_ID").cloned(),
            release,
        })
    }

    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_os_release(text: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        values.insert(key.trim().to_string(), unquote(value.trim()));
    }
    values
}

#[cfg(any(target_os = "linux", test))]
fn unquote(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

/// Find the first `x.y.z` token, mirroring SheetBot's
/// `/(?<versionNum>[0-9]+\.[0-9]+\.[0-9])/` match on `VERSION`.
#[cfg(any(target_os = "linux", test))]
fn first_dotted_version(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let candidate = token.trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
        let parts: Vec<&str> = candidate.split('.').collect();
        if parts.len() >= 3
            && parts[..3]
                .iter()
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        {
            return Some(parts[..3].join("."));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_os_release_quotes_and_comments() {
        let values = parse_os_release(
            r#"
# comment
NAME="Ubuntu"
VERSION="24.04.1 LTS (Noble Numbat)"
VERSION_CODENAME=noble
VERSION_ID="24.04"
"#,
        );
        assert_eq!(values.get("NAME").unwrap(), "Ubuntu");
        assert_eq!(values.get("VERSION_ID").unwrap(), "24.04");
        assert_eq!(values.get("VERSION_CODENAME").unwrap(), "noble");
    }

    #[test]
    fn extracts_first_xyz_version() {
        assert_eq!(
            first_dotted_version("24.04.1 LTS (Noble Numbat)"),
            Some("24.04.1".to_string())
        );
        assert_eq!(first_dotted_version("12 (bookworm)"), None);
    }
}
