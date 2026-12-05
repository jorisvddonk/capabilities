use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A generated capability document.
///
/// This is the SheetBot dynamic-capabilities shape, plus the `arch` field the
/// agent runners add at the top level. Field order here is also the JSON field
/// order, which keeps generated documents stable and diffable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    pub hostname: String,
    pub software: BTreeMap<String, SoftwareVersion>,
    pub packages: Vec<String>,
    pub build: BuildInfo,
    pub os: OsInfo,
    /// Top-level architecture, as reported by SheetBot agent runners.
    pub arch: String,
    pub memory: MemoryInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loadavg: Option<LoadAvg>,
    /// Linux distribution details. Only present on Linux.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linux: Option<LinuxInfo>,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadAvg {
    #[serde(rename = "1min")]
    pub one: f64,
    #[serde(rename = "5min")]
    pub five: f64,
    #[serde(rename = "15min")]
    pub fifteen: f64,
}
