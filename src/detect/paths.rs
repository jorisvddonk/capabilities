// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

use std::path::{Path, PathBuf};

use crate::detect::Options;
use crate::model::{DiskInfo, PathInfo, PathsInfo, SpaceInfo};

/// The directories a task usually writes to, with their writability and the
/// space available on the filesystem that backs them.
///
/// This answers the two questions a scheduler actually asks about a path at
/// once: may this process write here, and is there room to do it? Mount
/// information is reported separately in `disks`.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn detect(options: Options, _disks: Option<&[DiskInfo]>) -> Option<PathsInfo> {
    build(options, df_space)
}

#[cfg(windows)]
pub fn detect(options: Options, disks: Option<&[DiskInfo]>) -> Option<PathsInfo> {
    let disks = disks.unwrap_or(&[]);
    build(options, |path| drive_space(path, disks))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn detect(_options: Options, _disks: Option<&[DiskInfo]>) -> Option<PathsInfo> {
    None
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn build(
    options: Options,
    space: impl Fn(&Path) -> Option<(String, SpaceInfo)>,
) -> Option<PathsInfo> {
    let info = PathsInfo {
        home: home_dir().map(|path| inspect(&path, options, &space)),
        // `temp_dir` honours TMPDIR/TEMP, so this is the directory temporary
        // files actually land in rather than a hardcoded `/tmp`.
        tmp: Some(inspect(&normalized(std::env::temp_dir()), options, &space)),
        cwd: std::env::current_dir()
            .ok()
            .filter(|path| path.is_dir())
            .map(|path| inspect(&path, options, &space)),
    };

    if info.home.is_none() && info.cwd.is_none() {
        None
    } else {
        Some(info)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn inspect(
    dir: &Path,
    options: Options,
    space: impl Fn(&Path) -> Option<(String, SpaceInfo)>,
) -> PathInfo {
    let (device, space) = match space(dir) {
        Some((device, space)) => (Some(device), Some(space)),
        None => (None, None),
    };

    PathInfo {
        path: dir.display().to_string(),
        writable: options.write_probe.then(|| probe_write(dir)),
        device,
        space,
    }
}

/// Drops a trailing separator so `$TMPDIR`'s `/var/folders/.../T/` prints as a
/// plain directory path.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn normalized(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    let trimmed = text.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed.len() == text.len() {
        path
    } else {
        PathBuf::from(trimmed)
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
}

/// Whether this process can create a file in `dir`.
///
/// Permissions alone are not enough: a read-only mount, a full filesystem, a
/// quota, or a sticky-bit rule can all reject an otherwise permitted write, so
/// the check creates a uniquely named probe file, writes one byte, and removes
/// it. The byte is what catches a full filesystem, which a zero-length create
/// would not.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
fn probe_write(dir: &Path) -> bool {
    use std::io::Write;

    if !dir.is_dir() {
        return false;
    }

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let candidate = dir.join(format!(
        ".capabilities-write-probe-{}-{nanos}",
        std::process::id()
    ));

    let Ok(mut file) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&candidate)
    else {
        return false;
    };

    let wrote = file.write_all(b"x").is_ok();
    drop(file);
    let _ = std::fs::remove_file(&candidate);
    wrote
}

// ---------------------------------------------------------------------------
// macOS / Linux: ask `df` about the filesystem containing the directory.
// ---------------------------------------------------------------------------

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn df_space(path: &Path) -> Option<(String, SpaceInfo)> {
    let output = crate::detect::command_output("df", &["-kP", &path.to_string_lossy()])?;

    // Header first, then one row for the filesystem behind the path.
    let line = output
        .lines()
        .skip(1)
        .find(|line| !line.trim().is_empty())?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    let (total_kb, _, free_kb) = super::disks::df_space_kib(&fields)?;

    Some((
        fields[0].to_string(),
        SpaceInfo {
            total: total_kb / 1024,
            free: free_kb / 1024,
            unit: "MB".to_string(),
        },
    ))
}

// ---------------------------------------------------------------------------
// Windows: match the path's drive letter against the logical disks.
// ---------------------------------------------------------------------------

#[cfg(any(windows, test))]
fn drive_space(path: &Path, disks: &[DiskInfo]) -> Option<(String, SpaceInfo)> {
    let text = path.to_string_lossy();
    let mut chars = text.chars();
    let drive = match (chars.next(), chars.next()) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
            format!("{}:", letter.to_ascii_uppercase())
        }
        // UNC paths and relative paths have no local drive to report.
        _ => return None,
    };

    let disk = disks.iter().find(|disk| {
        disk.device
            .as_deref()
            .is_some_and(|device| device.eq_ignore_ascii_case(&drive))
    })?;

    Some((
        drive,
        SpaceInfo {
            total: disk.total,
            free: disk.free,
            unit: disk.unit.clone(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_space(_: &Path) -> Option<(String, SpaceInfo)> {
        Some((
            "/dev/disk1s1".to_string(),
            SpaceInfo {
                total: 512000,
                free: 307200,
                unit: "MB".to_string(),
            },
        ))
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("capabilities-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn probes_writable_directories_without_leaving_files() {
        let dir = scratch("writable");
        assert!(probe_write(&dir), "a fresh directory should accept a probe");

        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains("probe"))
            .collect();
        assert!(leftovers.is_empty(), "probe left {leftovers:?}");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reports_missing_directories_as_unwritable() {
        let dir = std::env::temp_dir().join("capabilities-does-not-exist");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!probe_write(&dir));
    }

    #[test]
    fn path_entries_carry_space_and_writability() {
        let dir = scratch("shape");

        let info = inspect(&dir, Options::default(), synthetic_space);
        assert_eq!(info.path, dir.display().to_string());
        assert_eq!(info.writable, Some(true));
        assert_eq!(info.device.as_deref(), Some("/dev/disk1s1"));

        let space = info.space.unwrap();
        assert_eq!((space.total, space.free), (512000, 307200));
        assert_eq!(space.unit, "MB");

        // With probing disabled the field is absent rather than `false`.
        let info = inspect(&dir, Options { write_probe: false }, synthetic_space);
        assert_eq!(info.writable, None);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn omits_space_when_the_filesystem_is_unknown() {
        let dir = scratch("nogspace");

        let info = inspect(&dir, Options::default(), |_| None);
        assert!(info.device.is_none());
        assert!(info.space.is_none());
        assert_eq!(info.writable, Some(true));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn maps_windows_paths_to_their_drive() {
        let disks = vec![DiskInfo {
            mount: "C:\\".to_string(),
            device: Some("C:".to_string()),
            total: 512000,
            used: 256000,
            free: 256000,
            unit: "MB".to_string(),
        }];

        let (drive, space) = drive_space(Path::new("c:\\Users\\example"), &disks).unwrap();
        assert_eq!(drive, "C:");
        assert_eq!((space.total, space.free), (512000, 256000));

        assert!(drive_space(Path::new("\\\\server\\share\\x"), &disks).is_none());
        assert!(drive_space(Path::new("D:\\data"), &disks).is_none());
    }
}
