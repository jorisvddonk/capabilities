// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use crate::model::{GpuDevice, GpuInfo, VramInfo};

#[cfg(any(target_os = "linux", windows))]
use crate::detect::command_output;

const BYTES_PER_MB: u64 = 1024 * 1024;

/// Best-effort GPU detection. `vram.used`/`vram.free` are only present when the
/// platform can report them; `vram.total` alone is still useful for scheduling.
pub fn detect() -> Option<GpuInfo> {
    let devices = platform_gpus().unwrap_or_default();
    if devices.is_empty() {
        None
    } else {
        Some(GpuInfo { devices })
    }
}

#[cfg(target_os = "macos")]
fn platform_gpus() -> Option<Vec<GpuDevice>> {
    use crate::detect::command_output;

    let output = command_output("ioreg", &["-rc", "IOAccelerator", "-d", "1", "-w", "0"])?;
    let system_bytes = command_output("sysctl", &["-n", "hw.memsize"])
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0);

    Some(parse_ioreg_accelerators(&output, system_bytes))
}

#[cfg(target_os = "linux")]
fn platform_gpus() -> Option<Vec<GpuDevice>> {
    let mut devices = Vec::new();

    let nvidia = nvidia_smi_gpus().unwrap_or_default();
    let have_nvidia = !nvidia.is_empty();
    devices.extend(nvidia);

    // NVIDIA cards already came from nvidia-smi (sysfs has no VRAM counters
    // for the proprietary driver), so skip them here to avoid duplicates.
    devices.extend(sysfs_gpus(have_nvidia));

    Some(devices)
}

#[cfg(windows)]
fn platform_gpus() -> Option<Vec<GpuDevice>> {
    if let Some(devices) = nvidia_smi_gpus() {
        if !devices.is_empty() {
            return Some(devices);
        }
    }

    // Win32_VideoController.AdapterRAM is a uint32 and cannot express >4 GiB;
    // the registry's qwMemorySize is the reliable total when present.
    let script = "\
$root='HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}'; \
$sizes=@{}; \
Get-ChildItem $root -ErrorAction SilentlyContinue | ForEach-Object { \
$p=Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue; \
if ($p.DriverDesc) { $sizes[$p.DriverDesc]=$p.'HardwareInformation.qwMemorySize' } }; \
Get-CimInstance Win32_VideoController | ForEach-Object { \
[PSCustomObject]@{ name=$_.Name; ram=$_.AdapterRAM; reg=$sizes[$_.Name] } } \
| ConvertTo-Json -Compress";

    let output = command_output(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )?;

    let devices = parse_windows_gpus(&output);
    (!devices.is_empty()).then_some(devices)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn platform_gpus() -> Option<Vec<GpuDevice>> {
    None
}

// ---------------------------------------------------------------------------
// macOS: parse `ioreg -rc IOAccelerator` blocks.
// ---------------------------------------------------------------------------

#[cfg(any(target_os = "macos", test))]
#[derive(Default)]
struct PendingGpu {
    class: String,
    model: Option<String>,
    cores: Option<u32>,
    vendor: Option<String>,
    stats: Option<String>,
}

#[cfg(any(target_os = "macos", test))]
impl PendingGpu {
    fn finish(self, system_bytes: u64) -> GpuDevice {
        let name = self.model.unwrap_or(self.class);
        let vram = self
            .stats
            .as_deref()
            .and_then(|stats| vram_from_accelerator_stats(stats, system_bytes));

        GpuDevice {
            name,
            vendor: self.vendor,
            cores: self.cores,
            vram,
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn parse_ioreg_accelerators(text: &str, system_bytes: u64) -> Vec<GpuDevice> {
    let mut devices = Vec::new();
    let mut current: Option<PendingGpu> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(header) = trimmed.strip_prefix("+-o ") {
            if let Some(pending) = current.take() {
                devices.push(pending.finish(system_bytes));
            }

            let class = header.split_whitespace().next().unwrap_or("");
            if class.contains("Accelerator") {
                current = Some(PendingGpu {
                    class: class.to_string(),
                    ..PendingGpu::default()
                });
            }
            continue;
        }

        let Some(gpu) = current.as_mut() else {
            continue;
        };

        if trimmed.starts_with("\"PerformanceStatistics\"") {
            gpu.stats = Some(trimmed.to_string());
        } else if let Some(value) = quoted_string(trimmed, "model") {
            gpu.model = Some(value);
        } else if let Some(value) = quoted_number(trimmed, "gpu-core-count") {
            gpu.cores = Some(value as u32);
        } else if let Some(value) = quoted_hex(trimmed, "vendor-id") {
            gpu.vendor = vendor_name(value);
        }
    }

    if let Some(pending) = current {
        devices.push(pending.finish(system_bytes));
    }

    devices
}

#[cfg(any(target_os = "macos", test))]
fn vram_from_accelerator_stats(stats: &str, system_bytes: u64) -> Option<VramInfo> {
    // Discreet GPUs (Intel Macs) report dedicated VRAM totals/usage. Apple
    // Silicon has none, so the unified RAM pool is the total and only resident
    // GPU memory is known.
    let dedicated = stat_value(stats, "vramTotalBytes");
    let total_bytes = dedicated.or((system_bytes > 0).then_some(system_bytes))?;
    let used_bytes =
        stat_value(stats, "vramUsedBytes").or_else(|| stat_value(stats, "In use system memory"));
    let free_bytes = stat_value(stats, "vramFreeBytes");

    let total = total_bytes / BYTES_PER_MB;
    let used = used_bytes.map(|bytes| (bytes / BYTES_PER_MB).min(total));
    let free = match (free_bytes, used) {
        (Some(free), _) => Some((free / BYTES_PER_MB).min(total)),
        (None, Some(used)) => Some(total.saturating_sub(used)),
        (None, None) => None,
    };

    Some(VramInfo {
        total,
        used,
        free,
        unit: "MB".to_string(),
        shared: dedicated.is_none(),
    })
}

/// Reads `"key" = "value"` from an ioreg line.
#[cfg(any(target_os = "macos", test))]
fn quoted_string(line: &str, key: &str) -> Option<String> {
    let prefix = format!("\"{key}\" = \"");
    let rest = line.strip_prefix(&prefix)?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Reads `"key" = 123` from an ioreg line.
#[cfg(any(target_os = "macos", test))]
fn quoted_number(line: &str, key: &str) -> Option<u64> {
    let prefix = format!("\"{key}\" = ");
    let rest = line.strip_prefix(&prefix)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Reads `"key" = <6b100000>` as a little-endian integer.
#[cfg(any(target_os = "macos", test))]
fn quoted_hex(line: &str, key: &str) -> Option<u64> {
    let prefix = format!("\"{key}\" = <");
    let rest = line.strip_prefix(&prefix)?;
    let hex = rest.split('>').next()?;
    if hex.len() != 8 {
        return None;
    }

    let mut bytes = [0u8; 4];
    for (index, chunk) in hex.as_bytes().chunks(2).enumerate() {
        let chunk = std::str::from_utf8(chunk).ok()?;
        bytes[index] = u8::from_str_radix(chunk, 16).ok()?;
    }
    Some(u64::from(u32::from_le_bytes(bytes)))
}

/// Reads `"key"=123` from inside the flattened `PerformanceStatistics` dict.
#[cfg(any(target_os = "macos", test))]
fn stat_value(stats: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"=");
    let start = stats.find(&needle)? + needle.len();
    let digits: String = stats[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

// ---------------------------------------------------------------------------
// Linux: DRM sysfs plus nvidia-smi.
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
fn sysfs_gpus(skip_nvidia: bool) -> Vec<GpuDevice> {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };

    let mut cards: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.strip_prefix("card")
                .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect();
    cards.sort_by_key(|entry| entry.file_name());

    let mut devices = Vec::new();
    for entry in cards {
        let device_dir = entry.path().join("device");
        let vendor_id = read_u64_hex(device_dir.join("vendor"));

        if skip_nvidia && vendor_id == Some(0x10de) {
            continue;
        }

        let card_name = entry.file_name().to_string_lossy().to_string();
        let name = read_trim(device_dir.join("product_name"))
            .filter(|name| !name.is_empty())
            .unwrap_or(card_name);

        devices.push(GpuDevice {
            name,
            vendor: vendor_id.and_then(vendor_name),
            cores: None,
            vram: vram_from_sysfs(&device_dir),
        });
    }

    devices
}

#[cfg(target_os = "linux")]
fn vram_from_sysfs(device_dir: &std::path::Path) -> Option<VramInfo> {
    for (total_file, used_file) in [
        ("mem_info_vram_total", "mem_info_vram_used"),
        ("mem_info_vis_vram_total", "mem_info_vis_vram_used"),
    ] {
        let Some(total_bytes) = read_u64(device_dir.join(total_file)) else {
            continue;
        };
        if total_bytes == 0 {
            continue;
        }

        let total = total_bytes / BYTES_PER_MB;
        let used =
            read_u64(device_dir.join(used_file)).map(|bytes| (bytes / BYTES_PER_MB).min(total));

        return Some(VramInfo {
            total,
            used,
            free: used.map(|used| total.saturating_sub(used)),
            unit: "MB".to_string(),
            // `mem_info_vis_vram_*` is the shared aperture on APUs.
            shared: total_file.starts_with("mem_info_vis"),
        });
    }

    None
}

#[cfg(target_os = "linux")]
fn read_trim(path: std::path::PathBuf) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
}

#[cfg(target_os = "linux")]
fn read_u64(path: std::path::PathBuf) -> Option<u64> {
    read_trim(path)?.parse().ok()
}

#[cfg(target_os = "linux")]
fn read_u64_hex(path: std::path::PathBuf) -> Option<u64> {
    let value = read_trim(path)?;
    let value = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(&value);
    u64::from_str_radix(value, 16).ok()
}

// ---------------------------------------------------------------------------
// Shared: nvidia-smi (Linux/Windows) and Windows WMI.
// ---------------------------------------------------------------------------

#[cfg(any(target_os = "linux", windows))]
fn nvidia_smi_gpus() -> Option<Vec<GpuDevice>> {
    let output = command_output(
        "nvidia-smi",
        &[
            "--query-gpu=name,memory.total,memory.used,memory.free",
            "--format=csv,noheader,nounits",
        ],
    )?;

    let devices = parse_nvidia_smi(&output);
    (!devices.is_empty()).then_some(devices)
}

#[cfg(any(target_os = "linux", windows, test))]
fn parse_nvidia_smi(text: &str) -> Vec<GpuDevice> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split(',').map(str::trim);
            let name = parts.next()?;
            if name.is_empty() {
                return None;
            }

            let total = parts.next().and_then(parse_megabytes);
            let used = parts.next().and_then(parse_megabytes);
            let free = parts.next().and_then(parse_megabytes);

            let vram = total.map(|total| VramInfo {
                total,
                used: used.map(|used| used.min(total)),
                free: free
                    .map(|free| free.min(total))
                    .or_else(|| used.map(|used| total.saturating_sub(used.min(total)))),
                unit: "MB".to_string(),
                shared: false,
            });

            Some(GpuDevice {
                name: name.to_string(),
                vendor: Some("nvidia".to_string()),
                cores: None,
                vram,
            })
        })
        .collect()
}

#[cfg(any(target_os = "linux", windows, test))]
fn parse_megabytes(value: &str) -> Option<u64> {
    value.parse::<u64>().ok().filter(|value| *value > 0)
}

#[cfg(any(windows, test))]
fn parse_windows_gpus(text: &str) -> Vec<GpuDevice> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };

    let items: Vec<&serde_json::Value> = match &value {
        serde_json::Value::Array(items) => items.iter().collect(),
        serde_json::Value::Object(_) => vec![&value],
        _ => return Vec::new(),
    };

    items
        .into_iter()
        .filter_map(|item| {
            let name = item.get("name").and_then(serde_json::Value::as_str)?.trim();
            if name.is_empty() || name.to_lowercase().contains("microsoft basic display") {
                return None;
            }

            let registry_bytes = item
                .get("reg")
                .and_then(serde_json::Value::as_u64)
                .filter(|bytes| *bytes > 0);
            // AdapterRAM is a uint32, so `u32::MAX` means "too large to report".
            let adapter_bytes = item
                .get("ram")
                .and_then(serde_json::Value::as_u64)
                .filter(|bytes| *bytes > 0 && *bytes != u64::from(u32::MAX));

            let vram = registry_bytes.or(adapter_bytes).map(|bytes| VramInfo {
                total: bytes / BYTES_PER_MB,
                used: None,
                free: None,
                unit: "MB".to_string(),
                shared: false,
            });

            Some(GpuDevice {
                name: name.to_string(),
                vendor: vendor_from_name(name),
                cores: None,
                vram,
            })
        })
        .collect()
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn vendor_name(id: u64) -> Option<String> {
    Some(
        match id {
            0x106b => "apple",
            0x10de => "nvidia",
            0x1002 => "amd",
            0x8086 => "intel",
            other => return Some(format!("0x{other:04x}")),
        }
        .to_string(),
    )
}

#[cfg(any(windows, test))]
fn vendor_from_name(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    if lower.contains("nvidia") {
        Some("nvidia".to_string())
    } else if lower.contains("intel") {
        Some("intel".to_string())
    } else if lower.contains("amd") || lower.contains("radeon") {
        Some("amd".to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apple_silicon_accelerator() {
        let text = r#"+-o AGXAcceleratorG16X  <class AGXAcceleratorG16X, id 0x1, registered>
    {
      "PerformanceStatistics" = {"In use system memory (driver)"=0,"Alloc system memory"=15435055104,"In use system memory"=433127424}
      "model" = "Apple M4 Pro"
      "gpu-core-count" = 16
      "vendor-id" = <6b100000>
    }
"#;

        let devices = parse_ioreg_accelerators(text, 24 * 1024 * 1024 * 1024);
        assert_eq!(devices.len(), 1);

        let device = &devices[0];
        assert_eq!(device.name, "Apple M4 Pro");
        assert_eq!(device.vendor.as_deref(), Some("apple"));
        assert_eq!(device.cores, Some(16));

        let vram = device.vram.as_ref().unwrap();
        assert_eq!(vram.total, 24576);
        assert_eq!(vram.used, Some(413));
        assert_eq!(vram.free, Some(24163));
        assert!(vram.shared, "Apple Silicon shares system memory");
    }

    #[test]
    fn uses_dedicated_vram_when_reported() {
        let stats = r#""PerformanceStatistics" = {"vramTotalBytes"=8589934592,"vramUsedBytes"=1073741824,"vramFreeBytes"=7516192768}"#;
        let vram = vram_from_accelerator_stats(stats, 64 * 1024 * 1024 * 1024).unwrap();
        assert_eq!(
            (vram.total, vram.used, vram.free),
            (8192, Some(1024), Some(7168))
        );
        assert!(!vram.shared);
    }

    #[test]
    fn parses_nvidia_smi_csv() {
        let devices = parse_nvidia_smi("NVIDIA GeForce RTX 4090, 24564, 1234, 23330\n");
        assert_eq!(devices.len(), 1);
        let vram = devices[0].vram.as_ref().unwrap();
        assert_eq!(
            (vram.total, vram.used, vram.free),
            (24564, Some(1234), Some(23330))
        );
    }

    #[test]
    fn parses_windows_gpu_json_object_and_array() {
        let single = r#"{"name":"NVIDIA GeForce RTX 3080","ram":4294967295,"reg":10737418240}"#;
        let devices = parse_windows_gpus(single);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].vendor.as_deref(), Some("nvidia"));
        assert_eq!(devices[0].vram.as_ref().unwrap().total, 10240);

        let array = r#"[{"name":"Intel(R) UHD Graphics 630","ram":1073741824,"reg":null},{"name":"Microsoft Basic Display Adapter","ram":0,"reg":null}]"#;
        let devices = parse_windows_gpus(array);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "Intel(R) UHD Graphics 630");
        assert_eq!(devices[0].vram.as_ref().unwrap().total, 1024);
    }

    #[test]
    fn maps_vendor_ids() {
        assert_eq!(vendor_name(0x106b).as_deref(), Some("apple"));
        assert_eq!(vendor_name(0x10de).as_deref(), Some("nvidia"));
        assert_eq!(vendor_name(0x1234).as_deref(), Some("0x1234"));
    }
}
