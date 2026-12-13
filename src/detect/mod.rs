// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

//! System detection.
//!
//! Detection is intentionally shell-light: a handful of well-known commands
//! (`--version`, `uname`, `sysctl`, ...) plus `/proc` and `/etc/os-release`
//! parsing. Every detector degrades to an omitted value instead of failing the
//! whole scan.

#[cfg(feature = "cpu")]
mod cpu;
#[cfg(feature = "disks")]
mod disks;
#[cfg(feature = "fanspeed")]
mod fanspeed;
#[cfg(feature = "gpu")]
mod gpu;
mod load;
mod memory;
mod os;
#[cfg(feature = "disks")]
mod paths;
#[cfg(feature = "power")]
mod power;
mod software;

use crate::model::{Capabilities, Meta};

/// How `paths.*.writable` is determined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WritableCheck {
    /// Create and remove a throwaway file. Exact, but writes one byte.
    #[default]
    Probe,
    /// Ask the OS whether a write would be permitted, without writing.
    ///
    /// Implemented on Unix via `access(2)`, which accounts for mode bits,
    /// ACLs, read-only mounts, and mandatory access control. It cannot see
    /// quotas or free space, and is not implemented on Windows, so `writable`
    /// is omitted there.
    Permissions,
    /// Omit `writable` entirely.
    Off,
}

impl WritableCheck {
    /// The name used in `_meta.writable_check`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Probe => "probe",
            Self::Permissions => "permissions",
            Self::Off => "off",
        }
    }
}

impl std::str::FromStr for WritableCheck {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "probe" => Ok(Self::Probe),
            "permissions" => Ok(Self::Permissions),
            "off" | "none" => Ok(Self::Off),
            other => Err(format!(
                "unknown writable check {other:?} (expected probe, permissions, or off)"
            )),
        }
    }
}

/// Knobs for [`generate_with`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    /// How to determine whether `paths.*` are writable.
    pub writable: WritableCheck,
}

/// Scan the current system and produce a capabilities document.
pub fn generate() -> Capabilities {
    generate_with(Options::default())
}

/// Scan the current system using explicit [`Options`].
pub fn generate_with(options: Options) -> Capabilities {
    let started = std::time::Instant::now();

    let software = software::detect();
    let packages: Vec<String> = software.keys().cloned().collect();

    #[cfg(feature = "power")]
    let power = power::detect();
    #[cfg(feature = "fanspeed")]
    let fanspeed = fanspeed::detect();
    #[cfg(feature = "cpu")]
    let cpu = cpu::detect();
    #[cfg(feature = "gpu")]
    let gpu = gpu::detect();
    #[cfg(feature = "disks")]
    let disks = disks::detect();
    #[cfg(feature = "disks")]
    let paths = paths::detect(options, disks.as_deref());

    let hostname = os::hostname();
    let build = os::build_info();
    let os = os::os_info();
    let arch = os::arch_name();
    let memory = memory::detect();
    let loadavg = load::detect();
    let linux = os::linux_info();

    // Measured after every detector has run, so `_meta` does not include the
    // time spent serializing the document it describes.
    let generated_in_ms = (started.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;

    #[cfg(feature = "disks")]
    let writable_check = Some(options.writable.as_str().to_string());
    #[cfg(not(feature = "disks"))]
    let writable_check = None;

    Capabilities {
        meta: Some(Meta {
            generated_in_ms,
            writable_check,
        }),
        hostname,
        software,
        packages,
        build,
        os,
        arch,
        #[cfg(feature = "cpu")]
        cpu,
        #[cfg(feature = "gpu")]
        gpu,
        #[cfg(feature = "power")]
        power,
        #[cfg(feature = "fanspeed")]
        fanspeed,
        memory,
        #[cfg(feature = "disks")]
        disks,
        #[cfg(feature = "disks")]
        paths,
        loadavg,
        linux,
    }
}

fn command_output(command: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(command)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Parse the leading decimal digits of `text` (`"20r163906" -> 20`).
/// Mirrors JavaScript's `parseInt`, including stopping at the first non-digit.
pub(crate) fn leading_u64(text: &str) -> Option<u64> {
    let digits: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

/// Build a [`crate::model::SoftwareVersion`] from a raw version string.
pub(crate) fn version_from(raw: &str) -> crate::model::SoftwareVersion {
    let version = raw.trim().trim_start_matches('v').to_string();
    crate::model::SoftwareVersion {
        major_version: version.split('.').next().and_then(leading_u64),
        minor_version: version.split('.').nth(1).and_then(leading_u64),
        patch_version: version
            .split('.')
            .nth(2)
            .and_then(|patch| patch.split(['-', 'r']).next())
            .and_then(leading_u64),
        version,
    }
}

/// Build a version-shaped value for an OS/kernel release string.
pub(crate) fn release_from(raw: &str) -> crate::model::Release {
    let version = raw.trim().to_string();
    crate::model::Release {
        major_version: version.split('.').next().and_then(leading_u64),
        minor_version: version.split('.').nth(1).and_then(leading_u64),
        patch_version: version
            .split('.')
            .nth(2)
            .and_then(|patch| patch.split(['-', 'r']).next())
            .and_then(leading_u64),
        version,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_leading_components_like_parse_int() {
        assert_eq!(leading_u64("20r163906"), Some(20));
        assert_eq!(leading_u64("0-45-generic"), Some(0));
        assert_eq!(leading_u64("abc"), None);
    }

    #[test]
    fn parses_full_versions() {
        let v = version_from("2.39.5");
        assert_eq!(v.version, "2.39.5");
        assert_eq!(v.major_version, Some(2));
        assert_eq!(v.minor_version, Some(39));
        assert_eq!(v.patch_version, Some(5));
    }

    #[test]
    fn parses_vbox_revision_versions() {
        let v = version_from("7.0.20r163906");
        assert_eq!(v.version, "7.0.20r163906");
        assert_eq!(v.major_version, Some(7));
        assert_eq!(v.minor_version, Some(0));
        assert_eq!(v.patch_version, Some(20));
    }

    #[test]
    fn missing_components_are_null() {
        let v = version_from("2.39");
        assert_eq!(v.major_version, Some(2));
        assert_eq!(v.minor_version, Some(39));
        assert_eq!(v.patch_version, None);

        let r = release_from("6.11.0-45-generic");
        assert_eq!(r.major_version, Some(6));
        assert_eq!(r.minor_version, Some(11));
        assert_eq!(r.patch_version, Some(0));
    }
}
