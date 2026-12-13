// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use crate::model::{Fan, FanSpeedInfo};

#[cfg(windows)]
use crate::detect::command_output;

/// Best-effort fan speed detection. Missing fan data is normal on fanless
/// systems and is represented by omitting the `fanspeed` field entirely.
pub fn detect() -> Option<FanSpeedInfo> {
    #[cfg(target_os = "linux")]
    {
        linux_fans()
    }

    #[cfg(target_os = "macos")]
    {
        macos_fans()
    }

    #[cfg(windows)]
    {
        windows_fans()
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        None
    }
}

#[cfg(target_os = "linux")]
fn linux_fans() -> Option<FanSpeedInfo> {
    use std::path::PathBuf;

    let mut dirs: Vec<PathBuf> = std::fs::read_dir("/sys/class/hwmon")
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    dirs.sort();

    let mut fans = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut inputs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("fan") && name.ends_with("_input"))
            })
            .collect();
        inputs.sort();

        for path in inputs {
            let Some(rpm) = read_trim(&path).and_then(|value| value.parse::<u64>().ok()) else {
                continue;
            };
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("fan");
            let label_path = path.with_file_name(file_name.replace("_input", "_label"));
            let name = read_trim(&label_path)
                .filter(|label| !label.is_empty())
                .unwrap_or_else(|| file_name.trim_end_matches("_input").to_string());
            fans.push(Fan { name, rpm });
        }
    }

    if fans.is_empty() {
        None
    } else {
        fans.sort_by(|a, b| a.name.cmp(&b.name).then(a.rpm.cmp(&b.rpm)));
        Some(FanSpeedInfo {
            unit: "rpm".to_string(),
            fans,
        })
    }
}

#[cfg(target_os = "linux")]
fn read_trim(path: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
}

#[cfg(target_os = "macos")]
fn macos_fans() -> Option<FanSpeedInfo> {
    use four_char_code::FourCharCode;

    let smc = smc::SMC::new().ok()?;
    let count = smc.fans_len().ok()?;

    // `SMC::fans()` and `Fan::rpm()` go through the `F{i}ID` key, which some
    // Apple Silicon machines do not expose, and subtract the minimum speed
    // from the current speed. Read the numeric keys directly instead so a
    // machine without fan names still reports speeds.
    let mut fans = Vec::new();
    for index in 0..count {
        let key = |suffix: &str| FourCharCode::from(format!("F{index}{suffix}").as_str());
        let Ok(rpm) = smc.read_key::<f64>(key("Ac")) else {
            continue;
        };
        if !rpm.is_finite() || rpm < 0.0 {
            continue;
        }
        let rpm = rpm.round() as u64;

        // Names come from `F{i}ID`, which is unreadable through this crate
        // without its private fan type, so use stable positional names.
        fans.push(Fan {
            name: format!("fan{}", index + 1),
            rpm,
        });
    }

    if fans.is_empty() {
        None
    } else {
        Some(FanSpeedInfo {
            unit: "rpm".to_string(),
            fans,
        })
    }
}

#[cfg(windows)]
fn windows_fans() -> Option<FanSpeedInfo> {
    // Win32_Fan is a best-effort WMI class; many machines simply do not
    // populate it. PowerShell is available on supported Windows versions.
    let output = command_output(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance -ClassName Win32_Fan | Select-Object -ExpandProperty DesiredSpeed",
        ],
    )?;

    let mut fans = Vec::new();
    for (index, line) in output.lines().enumerate() {
        let Ok(rpm) = line.trim().parse::<u64>() else {
            continue;
        };
        fans.push(Fan {
            name: format!("fan{}", index + 1),
            rpm,
        });
    }

    if fans.is_empty() {
        None
    } else {
        Some(FanSpeedInfo {
            unit: "rpm".to_string(),
            fans,
        })
    }
}
