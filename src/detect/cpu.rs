// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use crate::model::CpuInfo;

#[cfg(any(target_os = "macos", windows))]
use crate::detect::command_output;

/// Best-effort CPU identification. Clock speeds are reported only where the
/// OS exposes them without extra privileges.
pub fn detect() -> Option<CpuInfo> {
    #[cfg(target_os = "macos")]
    {
        macos_cpu()
    }

    #[cfg(target_os = "linux")]
    {
        linux_cpu()
    }

    #[cfg(windows)]
    {
        windows_cpu()
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        None
    }
}

#[cfg(target_os = "macos")]
fn macos_cpu() -> Option<CpuInfo> {
    let type_name = sysctl("machdep.cpu.brand_string").or_else(|| sysctl("hw.model"))?;
    let cores = sysctl_u32("hw.physicalcpu")
        .or_else(|| sysctl_u32("hw.logicalcpu"))
        .unwrap_or(0);
    let logical_cores = sysctl_u32("hw.logicalcpu").unwrap_or(cores);

    Some(CpuInfo {
        type_name,
        cores,
        logical_cores,
        // Intel Macs expose `hw.cpufrequency_max`; Apple Silicon does not, and
        // its live clock is only available from privileged `powermetrics` or
        // private IOReport channels.
        max_mhz: sysctl_u64("hw.cpufrequency_max").and_then(hz_to_mhz),
        current_mhz: None,
    })
}

#[cfg(target_os = "macos")]
fn sysctl(key: &str) -> Option<String> {
    let value = command_output("sysctl", &["-n", key])?;
    (!value.is_empty()).then_some(value)
}

#[cfg(target_os = "macos")]
fn sysctl_u32(key: &str) -> Option<u32> {
    sysctl(key)?.parse().ok()
}

#[cfg(target_os = "macos")]
fn sysctl_u64(key: &str) -> Option<u64> {
    sysctl(key)?.parse().ok()
}

/// Converts a hertz value to whole megahertz, rejecting implausible values.
#[cfg(any(target_os = "macos", test))]
fn hz_to_mhz(hz: u64) -> Option<u64> {
    (hz >= 1_000_000).then(|| (hz + 500_000) / 1_000_000)
}

#[cfg(target_os = "linux")]
fn linux_cpu() -> Option<CpuInfo> {
    let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let type_name = cpuinfo_model(&text).or_else(device_tree_model)?;
    let (cores, logical_cores, average_mhz) = cpuinfo_topology(&text);

    Some(CpuInfo {
        type_name,
        cores: cores.max(1),
        logical_cores: logical_cores.max(cores).max(1),
        max_mhz: cpufreq_mhz("cpuinfo_max_freq"),
        // Prefer the kernel's clock, falling back to /proc/cpuinfo's snapshot.
        current_mhz: cpufreq_mhz("scaling_cur_freq")
            .or_else(|| cpufreq_mhz("cpuinfo_cur_freq"))
            .or(average_mhz),
    })
}

/// The human-readable CPU name from `/proc/cpuinfo`.
#[cfg(any(target_os = "linux", test))]
fn cpuinfo_model(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        let value = value.trim();
        // `Hardware` is the platform fallback on many ARM boards.
        matches!(key.trim(), "model name" | "Hardware")
            .then_some(value)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

/// Counts physical/logical CPUs and averages the reported clocks.
#[cfg(any(target_os = "linux", test))]
fn cpuinfo_topology(text: &str) -> (u32, u32, Option<u64>) {
    use std::collections::BTreeSet;

    let mut logical = 0u32;
    let mut core_pairs = BTreeSet::new();
    let mut sockets = BTreeSet::new();
    let mut per_socket_cores = 0u32;
    let mut mhz = Vec::new();

    for block in text.split("\n\n") {
        let mut has_processor = false;
        let mut physical_id = None;
        let mut core_id = None;

        for line in block.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "processor" => has_processor = true,
                "cpu MHz" => {
                    if let Ok(value) = value.parse::<f64>() {
                        if value > 0.0 {
                            mhz.push(value);
                        }
                    }
                }
                "physical id" => physical_id = Some(value.to_string()),
                "core id" => core_id = Some(value.to_string()),
                "cpu cores" => {
                    if let Ok(value) = value.parse::<u32>() {
                        per_socket_cores = per_socket_cores.max(value);
                    }
                }
                _ => {}
            }
        }

        if has_processor {
            logical += 1;
        }
        if let Some(physical_id) = physical_id.as_ref() {
            sockets.insert(physical_id.clone());
        }
        if let (Some(physical_id), Some(core_id)) = (physical_id, core_id) {
            core_pairs.insert((physical_id, core_id));
        }
    }

    let cores = if !core_pairs.is_empty() {
        core_pairs.len() as u32
    } else if per_socket_cores > 0 {
        per_socket_cores * sockets.len().max(1) as u32
    } else {
        logical
    };

    let average_mhz = (!mhz.is_empty()).then(|| {
        let sum: f64 = mhz.iter().sum();
        (sum / mhz.len() as f64).round() as u64
    });

    (cores, logical, average_mhz)
}

#[cfg(target_os = "linux")]
fn device_tree_model() -> Option<String> {
    [
        "/sys/firmware/devicetree/base/model",
        "/proc/device-tree/model",
    ]
    .into_iter()
    .find_map(|path| {
        let text = std::fs::read_to_string(path).ok()?;
        let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
        (!text.is_empty()).then(|| text.to_string())
    })
}

/// Highest reported clock across all CPU policies, in MHz.
#[cfg(target_os = "linux")]
fn cpufreq_mhz(file: &str) -> Option<u64> {
    let entries = std::fs::read_dir("/sys/devices/system/cpu").ok()?;
    let mut best: Option<u64> = None;

    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(rest) = name.strip_prefix("cpu") else {
            continue;
        };
        if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }

        let path = entry.path().join("cpufreq").join(file);
        let Some(khz) = std::fs::read_to_string(path)
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|khz| *khz > 0)
        else {
            continue;
        };

        let mhz = (khz + 500) / 1000;
        best = Some(best.map_or(mhz, |best| best.max(mhz)));
    }

    best
}

#[cfg(windows)]
fn windows_cpu() -> Option<CpuInfo> {
    let output = command_output(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance Win32_Processor | Select-Object -First 1 \
             Name,NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed,CurrentClockSpeed \
             | ConvertTo-Json -Compress",
        ],
    )?;

    parse_windows_cpu(&output)
}

#[cfg(any(windows, test))]
fn parse_windows_cpu(text: &str) -> Option<CpuInfo> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let object = match &value {
        serde_json::Value::Array(items) => items.first()?,
        other => other,
    };

    let number = |name: &str| object.get(name).and_then(serde_json::Value::as_u64);

    let type_name = object.get("Name").and_then(serde_json::Value::as_str)?;
    let cores = number("NumberOfCores").unwrap_or(0) as u32;
    let logical_cores = number("NumberOfLogicalProcessors").unwrap_or(u64::from(cores)) as u32;

    Some(CpuInfo {
        type_name: type_name.trim().to_string(),
        cores,
        logical_cores: logical_cores.max(cores),
        max_mhz: number("MaxClockSpeed").filter(|value| *value > 0),
        current_mhz: number("CurrentClockSpeed").filter(|value| *value > 0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_hertz_to_megahertz() {
        assert_eq!(hz_to_mhz(4_512_000_000), Some(4512));
        assert_eq!(hz_to_mhz(999_999), None);
    }

    #[test]
    fn parses_x86_cpuinfo() {
        let text = "\
processor\t: 0
model name\t: Intel(R) Core(TM) i7-8650U CPU @ 1.90GHz
physical id\t: 0
core id\t\t: 0
cpu cores\t: 2
cpu MHz\t\t: 2100.000
siblings\t: 4

processor\t: 1
model name\t: Intel(R) Core(TM) i7-8650U CPU @ 1.90GHz
physical id\t: 0
core id\t\t: 1
cpu cores\t: 2
cpu MHz\t\t: 1900.000
siblings\t: 4
";
        assert_eq!(
            cpuinfo_model(text).as_deref(),
            Some("Intel(R) Core(TM) i7-8650U CPU @ 1.90GHz")
        );

        let (cores, logical, average) = cpuinfo_topology(text);
        assert_eq!((cores, logical, average), (2, 2, Some(2000)));
    }

    #[test]
    fn falls_back_when_core_ids_are_absent() {
        // Typical arm64 /proc/cpuinfo: no core ids, no cpu MHz.
        let text = "\
processor\t: 0
Hardware\t: BCM2835

processor\t: 1
Hardware\t: BCM2835
";
        assert_eq!(cpuinfo_model(text).as_deref(), Some("BCM2835"));
        assert_eq!(cpuinfo_topology(text), (2, 2, None));
    }

    #[test]
    fn parses_windows_processor_json() {
        let info = parse_windows_cpu(
            r#"{"Name":"AMD Ryzen 9 5900X 12-Core Processor","NumberOfCores":12,"NumberOfLogicalProcessors":24,"MaxClockSpeed":3700,"CurrentClockSpeed":3600}"#,
        )
        .unwrap();
        assert_eq!(info.type_name, "AMD Ryzen 9 5900X 12-Core Processor");
        assert_eq!((info.cores, info.logical_cores), (12, 24));
        assert_eq!((info.max_mhz, info.current_mhz), (Some(3700), Some(3600)));
    }
}
