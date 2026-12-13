// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

#[cfg(any(target_os = "macos", test))]
use crate::model::BatteryInfo;
use crate::model::{PowerInfo, PowerUsage};

#[cfg(target_os = "macos")]
use crate::detect::command_output;

/// Best-effort power source and battery detection.
pub fn detect() -> Option<PowerInfo> {
    #[cfg(target_os = "macos")]
    {
        macos_power()
    }

    #[cfg(target_os = "linux")]
    {
        linux_power()
    }

    #[cfg(windows)]
    {
        windows_power()
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        None
    }
}

#[cfg(target_os = "macos")]
fn macos_power() -> Option<PowerInfo> {
    let mut info = parse_pmset(&command_output("pmset", &["-g", "batt"])?)?;
    info.usage = macos_usage();
    Some(info)
}

/// Reads live power draw from the SMC. `PSTR` is total system power and is
/// preferred; `PDTR` is DC-in (adapter) power and is the fallback.
#[cfg(target_os = "macos")]
fn macos_usage() -> Option<PowerUsage> {
    use four_char_code::FourCharCode;

    let smc = smc::SMC::new().ok()?;
    let read = |key: &str| -> Option<f64> { smc.read_key::<f64>(FourCharCode::from(key)).ok() };

    read("PSTR")
        .and_then(|watts| usage_from_watts(watts, "system"))
        .or_else(|| read("PDTR").and_then(|watts| usage_from_watts(watts, "adapter")))
}

/// Builds a `usage` entry, rounding to 0.1 W and rejecting nonsense values.
fn usage_from_watts(watts: f64, scope: &str) -> Option<PowerUsage> {
    if !watts.is_finite() || watts <= 0.0 || watts > 100_000.0 {
        return None;
    }
    Some(PowerUsage {
        watts: (watts * 10.0).round() / 10.0,
        scope: scope.to_string(),
    })
}

#[cfg(any(target_os = "macos", test))]
fn parse_pmset(text: &str) -> Option<PowerInfo> {
    let source = if text.contains("'AC Power'") {
        "ac"
    } else if text.contains("'Battery Power'") {
        "battery"
    } else {
        "unknown"
    };

    let battery = text
        .lines()
        .find(|line| line.contains('%'))
        .and_then(parse_pmset_battery);

    if source == "unknown" && battery.is_none() {
        None
    } else {
        Some(PowerInfo {
            source: source.to_string(),
            battery,
            usage: None,
        })
    }
}

#[cfg(any(target_os = "macos", test))]
fn parse_pmset_battery(line: &str) -> Option<BatteryInfo> {
    let (before, after) = line.split_once('%')?;
    let percent = before
        .split_whitespace()
        .last()?
        .parse::<u8>()
        .ok()
        .map(|value| value.min(100));

    let mut parts = after
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty());
    let raw_state = parts.next().unwrap_or("unknown").to_ascii_lowercase();
    let state = match raw_state.as_str() {
        "charging" => "charging",
        "discharging" => "discharging",
        "charged" | "full" => "full",
        "finishing charge" => "charging",
        "not charging" => "not_charging",
        _ => "unknown",
    };

    let minutes = parts
        .flat_map(|part| part.split_whitespace())
        .find_map(parse_hh_mm);

    let minutes_remaining = if state == "discharging" {
        minutes.filter(|minutes| *minutes > 0)
    } else {
        None
    };

    Some(BatteryInfo {
        percent,
        state: state.to_string(),
        minutes_remaining,
    })
}

#[cfg(any(target_os = "macos", test))]
fn parse_hh_mm(token: &str) -> Option<u64> {
    let (hours, minutes) = token.split_once(':')?;
    let hours = hours.parse::<u64>().ok()?;
    let minutes = minutes.parse::<u64>().ok()?;
    Some(hours * 60 + minutes)
}

#[cfg(target_os = "linux")]
fn linux_power() -> Option<PowerInfo> {
    use std::path::PathBuf;

    let entries: Vec<PathBuf> = std::fs::read_dir("/sys/class/power_supply")
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    if entries.is_empty() {
        return None;
    }

    let mut ac_online = false;
    let mut have_ac = false;
    let mut ac_path: Option<PathBuf> = None;
    let mut battery_path: Option<PathBuf> = None;

    for path in &entries {
        let kind = read_trim(path.join("type")).unwrap_or_default();
        if kind == "Battery" {
            if battery_path.is_none() {
                battery_path = Some(path.clone());
            }
        } else if matches!(kind.as_str(), "Mains" | "AC" | "USB" | "USB_C" | "USB_PD") {
            have_ac = true;
            if ac_path.is_none() {
                ac_path = Some(path.clone());
            }
            if read_trim(path.join("online")).as_deref() == Some("1") {
                ac_online = true;
            }
        }
    }

    let battery = battery_path.as_ref().and_then(|path| linux_battery(path));
    if !have_ac && battery.is_none() {
        return None;
    }

    let usage = battery_path
        .as_ref()
        .filter(|_| {
            battery
                .as_ref()
                .is_some_and(|battery| battery.state == "discharging")
        })
        .and_then(|path| read_u64(path.join("power_now")))
        .and_then(|uw| usage_from_microwatts(uw, "battery"))
        .or_else(|| {
            ac_path
                .as_ref()
                .and_then(|path| read_u64(path.join("power_now")))
                .and_then(|uw| usage_from_microwatts(uw, "adapter"))
        });

    let source = if ac_online {
        "ac"
    } else if battery
        .as_ref()
        .map(|battery| battery.state == "charging" || battery.state == "full")
        .unwrap_or(false)
    {
        "ac"
    } else if battery.is_some() {
        "battery"
    } else {
        "unknown"
    };

    Some(PowerInfo {
        source: source.to_string(),
        battery,
        usage,
    })
}

#[cfg(target_os = "linux")]
fn usage_from_microwatts(microwatts: u64, scope: &str) -> Option<PowerUsage> {
    usage_from_watts(microwatts as f64 / 1_000_000.0, scope)
}

#[cfg(target_os = "linux")]
fn linux_battery(path: &std::path::Path) -> Option<crate::model::BatteryInfo> {
    let percent = read_trim(path.join("capacity"))
        .and_then(|value| value.parse::<u8>().ok())
        .map(|value| value.min(100));

    let raw_state = read_trim(path.join("status")).unwrap_or_default();
    let state = match raw_state.to_ascii_lowercase().as_str() {
        "charging" => "charging",
        "discharging" => "discharging",
        "full" => "full",
        "not charging" => "not_charging",
        _ => "unknown",
    };

    let minutes_remaining = if state == "discharging" {
        read_u64(path.join("time_to_empty_now"))
            .filter(|seconds| *seconds > 0)
            .map(|seconds| seconds / 60)
            .or_else(|| {
                let energy = read_u64(path.join("energy_now"))?;
                let power = read_u64(path.join("power_now")).filter(|value| *value > 0)?;
                Some(energy.saturating_mul(60) / power)
            })
            .or_else(|| {
                let charge = read_u64(path.join("charge_now"))?;
                let current = read_u64(path.join("current_now")).filter(|value| *value > 0)?;
                Some(charge.saturating_mul(60) / current)
            })
    } else {
        None
    };

    Some(crate::model::BatteryInfo {
        percent,
        state: state.to_string(),
        minutes_remaining,
    })
}

#[cfg(target_os = "linux")]
fn read_trim(path: impl AsRef<std::path::Path>) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
}

#[cfg(target_os = "linux")]
fn read_u64(path: impl AsRef<std::path::Path>) -> Option<u64> {
    read_trim(path)?.parse().ok()
}

#[cfg(windows)]
fn windows_power() -> Option<PowerInfo> {
    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    unsafe extern "system" {
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    }

    let mut status: SystemPowerStatus = unsafe { std::mem::zeroed() };
    // SAFETY: the struct matches the documented SYSTEM_POWER_STATUS layout.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }

    let source = match status.ac_line_status {
        1 => "ac",
        0 => "battery",
        _ => "unknown",
    };

    let has_battery = status.battery_flag != 255
        && (status.battery_flag & 128) == 0
        && status.battery_life_percent != 255;

    let battery = if has_battery {
        let state = if status.battery_flag & 8 != 0 {
            "charging"
        } else if status.ac_line_status == 0 {
            "discharging"
        } else if status.battery_life_percent == 100 {
            "full"
        } else {
            "unknown"
        };

        let minutes_remaining = if state == "discharging"
            && status.battery_life_time != u32::MAX
            && status.battery_life_time > 0
        {
            Some(u64::from(status.battery_life_time) / 60)
        } else {
            None
        };

        Some(crate::model::BatteryInfo {
            percent: (status.battery_life_percent <= 100).then_some(status.battery_life_percent),
            state: state.to_string(),
            minutes_remaining,
        })
    } else {
        None
    };

    if source == "unknown" && battery.is_none() {
        None
    } else {
        Some(PowerInfo {
            source: source.to_string(),
            battery,
            usage: windows_usage(),
        })
    }
}

/// Reads battery charge/discharge rate from the WMI `BatteryStatus` class.
/// There is no Win32 API that reports instantaneous system wattage, so this
/// is battery power only and is frequently unavailable.
#[cfg(windows)]
fn windows_usage() -> Option<PowerUsage> {
    let output = crate::detect::command_output(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance -Namespace root/wmi -ClassName BatteryStatus \
             | Select-Object -First 1 -Property DischargeRate,ChargeRate \
             | ConvertTo-Json -Compress",
        ],
    )?;

    let value: serde_json::Value = serde_json::from_str(output.trim()).ok()?;
    let milliwatts = |name: &str| value.get(name).and_then(serde_json::Value::as_u64);

    milliwatts("DischargeRate")
        .filter(|rate| *rate > 0)
        .or_else(|| milliwatts("ChargeRate").filter(|rate| *rate > 0))
        .and_then(|rate| usage_from_watts(rate as f64 / 1000.0, "battery"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ac_without_battery() {
        let info = parse_pmset("Now drawing from 'AC Power'\n").unwrap();
        assert_eq!(info.source, "ac");
        assert!(info.battery.is_none());
    }

    #[test]
    fn parses_discharging_battery() {
        let info = parse_pmset(
            "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t82%; discharging; 3:25 remaining present: true\n",
        )
        .unwrap();
        assert_eq!(info.source, "battery");
        let battery = info.battery.unwrap();
        assert_eq!(battery.percent, Some(82));
        assert_eq!(battery.state, "discharging");
        assert_eq!(battery.minutes_remaining, Some(205));
    }

    #[test]
    fn parses_charged_battery() {
        let info = parse_pmset(
            "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged; 0:00 remaining present: true\n",
        )
        .unwrap();
        assert_eq!(info.source, "ac");
        let battery = info.battery.unwrap();
        assert_eq!(battery.percent, Some(100));
        assert_eq!(battery.state, "full");
        assert_eq!(battery.minutes_remaining, None);
        assert!(info.usage.is_none());
    }

    #[test]
    fn rounds_and_rejects_watt_values() {
        let usage = usage_from_watts(5.174_667, "system").unwrap();
        assert_eq!(usage.watts, 5.2);
        assert_eq!(usage.scope, "system");

        assert!(usage_from_watts(f64::NAN, "system").is_none());
        assert!(usage_from_watts(f64::INFINITY, "system").is_none());
        assert!(usage_from_watts(-1.0, "system").is_none());
        assert!(usage_from_watts(0.0, "system").is_none());
        assert!(usage_from_watts(100_001.0, "system").is_none());
    }
}
