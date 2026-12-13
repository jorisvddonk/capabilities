// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use crate::model::MemoryInfo;

#[cfg(any(target_os = "macos", windows))]
const BYTES_PER_MB: u64 = 1024 * 1024;

/// Report total/free/available memory in MiB, matching SheetBot's
/// `Deno.systemMemoryInfo()`-derived shape.
///
/// `free` and `available` are best-effort OS approximations. `available` is
/// what task schemas should normally use.
pub fn detect() -> MemoryInfo {
    let (total, free, available) = platform_memory().unwrap_or((0, 0, 0));
    MemoryInfo {
        total,
        free,
        available,
        unit: "MB".to_string(),
    }
}

#[cfg(target_os = "linux")]
fn platform_memory() -> Option<(u64, u64, u64)> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let mut total_kb = None;
    let mut free_kb = None;
    let mut available_kb = None;

    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let kb = value
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<u64>().ok());
        match key {
            "MemTotal" => total_kb = kb,
            "MemFree" => free_kb = kb,
            "MemAvailable" => available_kb = kb,
            _ => {}
        }
    }

    let total = total_kb?;
    let free = free_kb.unwrap_or(0);
    let available = available_kb.unwrap_or(free);
    Some((total / 1024, free / 1024, available / 1024))
}

#[cfg(target_os = "macos")]
fn platform_memory() -> Option<(u64, u64, u64)> {
    let total_bytes = super::command_output("sysctl", &["-n", "hw.memsize"])?
        .trim()
        .parse::<u64>()
        .ok()?;

    let vm_stat = super::command_output("vm_stat", &[])?;
    let page_size = vm_stat
        .lines()
        .find_map(|line| {
            let start = line.find("page size of ")? + "page size of ".len();
            let rest = &line[start..];
            rest.split_whitespace().next()?.parse::<u64>().ok()
        })
        .unwrap_or(4096);

    let pages = |label: &str| -> Option<u64> {
        vm_stat.lines().find_map(|line| {
            let rest = line.strip_prefix(label)?;
            rest.split_whitespace()
                .next()?
                .trim_end_matches('.')
                .parse::<u64>()
                .ok()
        })
    };

    let free = pages("Pages free:")?;
    let inactive = pages("Pages inactive:").unwrap_or(0);
    let speculative = pages("Pages speculative:").unwrap_or(0);

    // A pragmatic approximation of "available": pages the OS can hand out
    // without swapping. This is deliberately not presented as exact.
    let available_pages = free + inactive + speculative;

    Some((
        total_bytes / BYTES_PER_MB,
        free * page_size / BYTES_PER_MB,
        available_pages * page_size / BYTES_PER_MB,
    ))
}

#[cfg(windows)]
fn platform_memory() -> Option<(u64, u64, u64)> {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    unsafe extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }

    let mut status = MemoryStatusEx {
        length: std::mem::size_of::<MemoryStatusEx>() as u32,
        memory_load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };

    // SAFETY: `status` is a properly sized, zero-initialized struct and the
    // Win32 API writes at most `length` bytes into it.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return None;
    }

    // GlobalMemoryStatusEx does not expose a separate "free" value; available
    // physical memory is the closest equivalent.
    Some((
        status.total_phys / BYTES_PER_MB,
        status.avail_phys / BYTES_PER_MB,
        status.avail_phys / BYTES_PER_MB,
    ))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn platform_memory() -> Option<(u64, u64, u64)> {
    None
}
