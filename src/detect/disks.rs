// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use crate::model::DiskInfo;

#[cfg(any(target_os = "macos", target_os = "linux", test))]
const KIB_PER_MIB: u64 = 1024;

#[cfg(any(windows, test))]
const BYTES_PER_MIB: u64 = 1024 * 1024;

/// Local filesystems and their capacity.
///
/// Only mounts backed by a local block device are listed: pseudo filesystems,
/// network shares, and read-only loopback images are skipped because they
/// either report no meaningful capacity or would double-count the disk they
/// live on.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn detect() -> Option<Vec<DiskInfo>> {
    let output = crate::detect::command_output("df", &["-kP"])?;
    let disks = parse_df(&output);
    (!disks.is_empty()).then_some(disks)
}

#[cfg(windows)]
pub fn detect() -> Option<Vec<DiskInfo>> {
    let script = "Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | \
Select-Object DeviceID,Size,FreeSpace | ConvertTo-Json -Compress";

    let output = crate::detect::command_output(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )?;

    let disks = parse_windows_disks(&output);
    (!disks.is_empty()).then_some(disks)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn detect() -> Option<Vec<DiskInfo>> {
    None
}

// ---------------------------------------------------------------------------
// macOS / Linux: parse `df -kP`, which is POSIX output in 1024-byte blocks.
// ---------------------------------------------------------------------------

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn parse_df(text: &str) -> Vec<DiskInfo> {
    use std::collections::BTreeSet;

    let mut disks = Vec::new();
    let mut seen = BTreeSet::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("Filesystem") {
            continue;
        }

        // Filesystem 1024-blocks Used Available Capacity Mounted on
        let fields: Vec<&str> = line.split_whitespace().collect();
        let Some((total_kb, used_kb, free_kb)) = df_space_kib(&fields) else {
            continue;
        };

        let device = fields[0];
        // The mount point is last and may itself contain spaces.
        let mount = fields[5..].join(" ");

        if total_kb == 0 || !is_local_storage(device, &mount) || !seen.insert(device) {
            continue;
        }

        disks.push(DiskInfo {
            mount,
            device: Some(device.to_string()),
            total: total_kb / KIB_PER_MIB,
            used: used_kb / KIB_PER_MIB,
            free: free_kb / KIB_PER_MIB,
            unit: "MB".to_string(),
        });
    }

    disks
}

/// Total, used, and free KiB from a `df -kP` row's whitespace-split fields.
#[cfg(any(target_os = "macos", target_os = "linux", test))]
pub(super) fn df_space_kib(fields: &[&str]) -> Option<(u64, u64, u64)> {
    if fields.len() < 6 {
        return None;
    }

    Some((
        fields[1].parse().ok()?,
        fields[2].parse().ok()?,
        fields[3].parse().ok()?,
    ))
}

/// Whether a `df` row describes writable local storage.
#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn is_local_storage(device: &str, mount: &str) -> bool {
    // One APFS container is surfaced through several synthetic helper volumes
    // (Preboot, VM, Update, ...) that all report the same free space.
    if mount.starts_with("/System/Volumes/") {
        return false;
    }

    // Loopback devices (snap packages, mounted ISOs) are read-only images that
    // consume space already counted by the filesystem holding them.
    if device.starts_with("/dev/loop") {
        return false;
    }

    // Excludes `tmpfs`, `devfs`, `overlay`, `map auto_home`, and network
    // mounts such as `//server/share` or `server:/export`.
    device.starts_with("/dev/")
}

// ---------------------------------------------------------------------------
// Windows: local fixed drives via CIM.
// ---------------------------------------------------------------------------

#[cfg(any(windows, test))]
fn parse_windows_disks(text: &str) -> Vec<DiskInfo> {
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
            let id = item
                .get("DeviceID")
                .and_then(serde_json::Value::as_str)?
                .trim();
            if id.is_empty() {
                return None;
            }

            let total = item
                .get("Size")
                .and_then(serde_json::Value::as_u64)
                .filter(|bytes| *bytes > 0)?;
            let free = item
                .get("FreeSpace")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
                .min(total);

            Some(DiskInfo {
                mount: format!("{id}\\"),
                device: Some(id.to_string()),
                total: total / BYTES_PER_MIB,
                used: (total - free) / BYTES_PER_MIB,
                free: free / BYTES_PER_MIB,
                unit: "MB".to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_local_mounts_and_skips_synthetic_ones() {
        let text = "\
Filesystem     1024-blocks      Used Available Capacity  Mounted on
/dev/disk1s1      1000000    400000    600000      40%    /
devfs                 200       200         0     100%    /dev
/dev/disk1s2      1000000    400000    600000      40%    /System/Volumes/Data
/dev/disk2s1         8000      4000      4000      50%    /Volumes/External Disk
/dev/disk1s1      1000000    400000    600000      40%    /
";

        let disks = parse_df(text);
        assert_eq!(disks.len(), 2);

        assert_eq!(disks[0].mount, "/");
        assert_eq!(disks[0].device.as_deref(), Some("/dev/disk1s1"));
        assert_eq!(
            (disks[0].total, disks[0].used, disks[0].free),
            (976, 390, 585)
        );
        assert_eq!(disks[0].unit, "MB");

        // Mount points with spaces survive intact.
        assert_eq!(disks[1].mount, "/Volumes/External Disk");
        assert_eq!(disks[1].total, 7);
    }

    #[test]
    fn skips_pseudo_and_loop_filesystems() {
        let text = "\
Filesystem     1024-blocks  Used Available Capacity Mounted on
tmpfs               100000  1000     99000       1% /run
/dev/loop3            2048  2048         0     100% /snap/thing/1
//server/share       50000  1000     49000       2% /mnt/share
/dev/sda1          2000000     0   2000000       0% /boot
";
        let disks = parse_df(text);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].mount, "/boot");
    }

    #[test]
    fn ignores_rows_with_unusable_numbers() {
        let text = "\
Filesystem     1024-blocks  Used Available Capacity Mounted on
/dev/sda1                0     0         0       0% /
/dev/sdb1       not-a-number ...
";
        assert!(parse_df(text).is_empty());
    }

    #[test]
    fn parses_windows_logical_disks() {
        let single = r#"{"DeviceID":"C:","Size":536870912000,"FreeSpace":268435456000}"#;
        let disks = parse_windows_disks(single);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].mount, "C:\\");
        assert_eq!(disks[0].device.as_deref(), Some("C:"));
        assert_eq!(
            (disks[0].total, disks[0].used, disks[0].free),
            (512000, 256000, 256000)
        );

        let array = r#"[{"DeviceID":"D:","Size":0,"FreeSpace":0},{"DeviceID":"E:","Size":1048576,"FreeSpace":null}]"#;
        let disks = parse_windows_disks(array);
        assert_eq!(disks.len(), 1, "zero-sized drives are skipped");
        assert_eq!(disks[0].mount, "E:\\");
        assert_eq!((disks[0].total, disks[0].used, disks[0].free), (1, 1, 0));
    }
}
