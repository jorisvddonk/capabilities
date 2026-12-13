// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

#[cfg(target_os = "macos")]
use crate::detect::command_output;
use crate::model::LoadAvg;

/// Detect 1/5/15 minute load averages where the platform exposes them.
///
/// SheetBot's dynamic library calls `Deno.loadavg()`, which is unavailable on
/// Windows. Rather than failing the whole scan there, this returns `None` and
/// the `loadavg` key is omitted.
pub fn detect() -> Option<LoadAvg> {
    #[cfg(target_os = "linux")]
    {
        linux_loadavg()
    }

    #[cfg(target_os = "macos")]
    {
        macos_loadavg()
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "linux")]
fn linux_loadavg() -> Option<LoadAvg> {
    let text = std::fs::read_to_string("/proc/loadavg").ok()?;
    let mut values = text
        .split_whitespace()
        .filter_map(|v| v.parse::<f64>().ok());
    Some(LoadAvg {
        one: values.next()?,
        five: values.next()?,
        fifteen: values.next()?,
    })
}

#[cfg(target_os = "macos")]
fn macos_loadavg() -> Option<LoadAvg> {
    // `sysctl -n vm.loadavg` => "{ 1.23 4.56 7.89 }"
    let text = command_output("sysctl", &["-n", "vm.loadavg"])?;
    let mut values = text
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter(|v| !v.is_empty())
        .filter_map(|v| v.parse::<f64>().ok());
    Some(LoadAvg {
        one: values.next()?,
        five: values.next()?,
        fifteen: values.next()?,
    })
}
