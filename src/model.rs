// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A generated capability document.
///
/// This is the SheetBot dynamic-capabilities shape, plus the `arch` field the
/// agent runners add at the top level. Field order here is also the JSON field
/// order, which keeps generated documents stable and diffable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    /// Metadata about the scan itself (duration, and later maybe version).
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<Meta>,
    pub hostname: String,
    pub software: BTreeMap<String, SoftwareVersion>,
    pub packages: Vec<String>,
    pub build: BuildInfo,
    pub os: OsInfo,
    /// Top-level architecture, as reported by SheetBot agent runners.
    pub arch: String,
    /// CPU model, core counts, and clocks (compiled with the `cpu` feature).
    #[cfg(feature = "cpu")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<CpuInfo>,
    /// GPU devices and VRAM (compiled with the `gpu` feature).
    #[cfg(feature = "gpu")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuInfo>,
    /// Power source and battery details (compiled with the `power` feature).
    #[cfg(feature = "power")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power: Option<PowerInfo>,
    /// Fan speeds (compiled with the `fanspeed` feature).
    #[cfg(feature = "fanspeed")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fanspeed: Option<FanSpeedInfo>,
    pub memory: MemoryInfo,
    /// Local filesystems with their capacity (compiled with the `disks` feature).
    #[cfg(feature = "disks")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disks: Option<Vec<DiskInfo>>,
    /// Home, temp, and working directories with writability and free space.
    #[cfg(feature = "disks")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paths: Option<PathsInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loadavg: Option<LoadAvg>,
    /// Linux distribution details. Only present on Linux.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linux: Option<LinuxInfo>,
}

/// Metadata about the scan, emitted as `_meta`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    /// Wall-clock time the whole scan took, in milliseconds.
    pub generated_in_ms: f64,
    /// How `paths.*.writable` was determined: `"probe"`, `"permissions"`, or
    /// `"off"`. Absent when the `disks` feature is disabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writable_check: Option<String>,
}

#[cfg(feature = "cpu")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpuInfo {
    /// CPU model name, as reported by the OS.
    #[serde(rename = "type")]
    pub type_name: String,
    /// Physical cores, where the OS distinguishes them from logical CPUs.
    pub cores: u32,
    /// Logical CPUs (hardware threads).
    pub logical_cores: u32,
    /// Maximum clock, when the platform exposes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_mhz: Option<u64>,
    /// Current clock, when the platform exposes it without extra privileges.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_mhz: Option<u64>,
}

#[cfg(feature = "gpu")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuInfo {
    pub devices: Vec<GpuDevice>,
}

#[cfg(feature = "gpu")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuDevice {
    /// Adapter model name, or a stable placeholder like `card0`.
    pub name: String,
    /// `"apple"`, `"nvidia"`, `"amd"`, `"intel"`, or a raw vendor id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    /// GPU cores/shader units, when reported (currently macOS only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cores: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vram: Option<VramInfo>,
}

#[cfg(feature = "gpu")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VramInfo {
    /// Total VRAM in mebibytes.
    pub total: u64,
    /// In-use VRAM in mebibytes, when the platform exposes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used: Option<u64>,
    /// Free VRAM in mebibytes, when it can be derived.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free: Option<u64>,
    /// Always `"MB"` for now, matching `memory`.
    pub unit: String,
    /// True when the GPU draws from system RAM (Apple Silicon, integrated GPUs).
    pub shared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftwareVersion {
    pub version: String,
    /// Null when the version string does not contain that component.
    pub major_version: Option<u64>,
    /// Null when the version string does not contain that component.
    pub minor_version: Option<u64>,
    /// Null when the version string does not contain that component.
    pub patch_version: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildInfo {
    pub target: String,
    pub arch: String,
    pub os: String,
    pub vendor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsInfo {
    pub os: String,
    pub release: Release,
}

/// Version-shaped value with SheetBot's conventional components.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub major_version: Option<u64>,
    pub minor_version: Option<u64>,
    pub patch_version: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinuxInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pretty_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "versionCodename", skip_serializing_if = "Option::is_none")]
    pub version_codename: Option<String>,
    #[serde(rename = "versionId", skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    /// `VERSION`'s first `x.y.z` token, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<Release>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryInfo {
    /// Megabytes.
    pub total: u64,
    /// Megabytes.
    pub free: u64,
    /// Megabytes.
    pub available: u64,
    pub unit: String,
}

/// The directories tasks typically write to.
#[cfg(feature = "disks")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathsInfo {
    /// The user's home directory, when the environment names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<PathInfo>,
    /// The OS temporary directory (`$TMPDIR`, else `/tmp`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tmp: Option<PathInfo>,
    /// The directory the scan was started from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathInfo>,
}

/// A specific directory, its writability, and the space behind it.
#[cfg(feature = "disks")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathInfo {
    /// Absolute path, as the OS reports it.
    pub path: String,
    /// Whether this process can create and write a file here. Absent when
    /// write probing was disabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writable: Option<bool>,
    /// Backing device or share for the filesystem holding the path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Capacity and free space of the filesystem holding the path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<SpaceInfo>,
}

#[cfg(feature = "disks")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceInfo {
    /// Capacity in mebibytes.
    pub total: u64,
    /// Space available to unprivileged users, in mebibytes.
    pub free: u64,
    /// Always `"MB"` for now, matching `memory` and `disks`.
    pub unit: String,
}

#[cfg(feature = "disks")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskInfo {
    /// Mount point, e.g. `/` or `C:\`.
    pub mount: String,
    /// Backing device, e.g. `/dev/sda1` or `C:`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Capacity in mebibytes.
    pub total: u64,
    /// Space in mebibytes that is not reported as free.
    pub used: u64,
    /// Space in mebibytes available to unprivileged users.
    pub free: u64,
    /// Always `"MB"` for now, matching `memory`.
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadAvg {
    #[serde(rename = "1min")]
    pub one: f64,
    #[serde(rename = "5min")]
    pub five: f64,
    #[serde(rename = "15min")]
    pub fifteen: f64,
}

#[cfg(feature = "power")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerInfo {
    /// `"ac"`, `"battery"`, or `"unknown"`.
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery: Option<BatteryInfo>,
    /// Instantaneous power draw, when the platform exposes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<PowerUsage>,
}

#[cfg(feature = "power")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerUsage {
    /// Watts, rounded to one decimal place.
    pub watts: f64,
    /// What `watts` measures: `"system"`, `"battery"`, or `"adapter"`.
    pub scope: String,
}

#[cfg(feature = "power")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    /// `"charging"`, `"discharging"`, `"full"`, `"not_charging"`, or `"unknown"`.
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes_remaining: Option<u64>,
}

#[cfg(feature = "fanspeed")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FanSpeedInfo {
    /// Always `"rpm"` for now.
    pub unit: String,
    pub fans: Vec<Fan>,
}

#[cfg(feature = "fanspeed")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fan {
    pub name: String,
    pub rpm: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn document(extra: serde_json::Value) -> serde_json::Value {
        let mut value = json!({
            "hostname": "host",
            "software": {},
            "packages": [],
            "build": { "target": "x", "arch": "x", "os": "x", "vendor": "x" },
            "os": {
                "os": "linux",
                "release": { "version": "1.0.0", "major_version": 1, "minor_version": 0, "patch_version": 0 }
            },
            "arch": "x86_64",
            "memory": { "total": 1, "free": 1, "available": 1, "unit": "MB" }
        });
        if let (Some(object), Some(extra)) = (value.as_object_mut(), extra.as_object()) {
            for (key, value) in extra {
                object.insert(key.clone(), value.clone());
            }
        }
        value
    }

    #[test]
    fn meta_round_trips_as_underscore_meta() {
        let caps: Capabilities =
            serde_json::from_value(document(json!({ "_meta": { "generated_in_ms": 12.3 } })))
                .unwrap();
        assert_eq!(caps.meta.as_ref().unwrap().generated_in_ms, 12.3);

        let value = serde_json::to_value(&caps).unwrap();
        assert_eq!(
            value["_meta"]["generated_in_ms"].as_f64(),
            Some(12.3),
            "meta must serialize under `_meta`"
        );
    }

    #[test]
    fn documents_without_meta_still_deserialize() {
        let caps: Capabilities = serde_json::from_value(document(json!({}))).unwrap();
        assert!(caps.meta.is_none());

        let value = serde_json::to_value(&caps).unwrap();
        assert!(value.get("_meta").is_none());
    }
}
