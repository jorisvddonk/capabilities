# capabilities

Two small CLI tools that answer one question about a machine, in machine-readable
form: *what can this computer actually do right now?*

- **`capabilities-generate`** inspects the machine it runs on (macOS, Linux,
  Windows) and writes a JSON document describing its CPU, GPU and VRAM, RAM,
  disks, writable directories, power state, fans, OS, architecture, and
  installed toolchain versions.
- **`capabilities-verify`** checks such a document against a JSON Schema, so a
  scheduler can decide whether a host is eligible for a job with a single
  command and a meaningful exit code.

Everything is a single static binary. There is no daemon, no agent, no network
access, and no configuration file: run it, get JSON, act on it.

## Why

Scheduling a task onto a machine usually means asking "does it have enough free
VRAM, sufficient disk space, the right OS, and this toolchain installed?". The
answer is normally spread across `sysctl`, `/proc`, `ioreg`, WMI, a dozen
`--version` calls, and each platform's own idea of units. This project collects
that into one deterministic document, so the same schema can gate macOS laptops,
Linux build servers, and Windows desktops without per-platform glue.

```bash
capabilities-verify schema.json && run-the-task
```

## The document

A generated document has these top-level fields:

| Field | Contents |
|---|---|
| `_meta.generated_in_ms` | wall-clock duration of the scan |
| `hostname` | machine hostname |
| `software` | version details for each detected developer tool |
| `packages` | sorted names of the detected tools |
| `build` | target triple of the binary that performed the scan, split into `arch`/`os`/`vendor` |
| `os` | OS name and its release version |
| `arch` | CPU architecture (`x86_64`, `aarch64`, ...) |
| `cpu` | model, physical/logical core counts, optional clocks |
| `gpu` | adapter list with vendor, GPU cores, and VRAM totals/usage |
| `power` | power source, battery charge/state, optional wattage |
| `fanspeed` | per-fan RPM |
| `memory` | total, free, and available RAM |
| `disks` | local filesystems with capacity, used, and free space |
| `paths` | home/temp/working directories: writable, capacity, and free space |
| `loadavg` | 1/5/15-minute load averages |
| `linux` | distribution details from `/etc/os-release` (Linux only) |

Version-shaped values (`software.*`, `os.release`, `linux.release`) all carry the
same four fields: `version` as the raw string, plus optional `major_version`,
`minor_version`, and `patch_version` integers. A component that is missing from
the raw string is `null` rather than a broken number.

Contract details worth relying on:

- **Omitted beats wrong.** A field that cannot be detected is left out entirely,
  never emitted as `null` and never filled with a default. Fanless machines have
  no `fanspeed`; desktops have no `power.usage`.
- **Deterministic.** Key order comes from the document struct plus `BTreeMap`,
  so two scans of the same machine diff cleanly.
- **No failure cascade.** A detector that cannot run (missing `nvidia-smi`,
  no `powershell.exe`, unsupported platform) removes its own field and leaves
  the rest of the document intact.
- **Units are in the names.** Memory, VRAM, and disk capacity are integer
  mebibytes labelled `MB`; clocks are MHz; fans are RPM; wattage is a float
  rounded to 0.1.

## Install

Prebuilt archives are attached to
[GitHub releases](https://github.com/jorisvddonk/capabilities/releases):
macOS (Apple Silicon), Linux (x86_64, aarch64, armv7; GNU and static musl), and
Windows (x86_64). Each archive contains `capabilities-generate`,
`capabilities-verify`, the README, and the license.

The macOS binaries are not signed or notarized. Gatekeeper may quarantine a
downloaded copy; clearing it is a one-liner:

```bash
xattr -d com.apple.quarantine capabilities-generate capabilities-verify
```

## Build

```bash
cargo build --release
# binaries: target/release/capabilities-generate
#           target/release/capabilities-verify
```

Always use `--release` (or `cargo run --release`). Both `[profile.dev]` and
`[profile.release]` disable debug info and strip symbols so accidental debug
artifacts stay small, but release binaries are still smaller and faster.

### Build features

Hardware detection is optional per group, all enabled by default:

| Feature | Adds | Extra dependencies |
|---|---|---|
| `cpu` | `cpu` field (model, cores, clocks) | none |
| `gpu` | `gpu` field (devices, VRAM) | none |
| `disks` | `disks` and `paths` fields (filesystems and writable directories) | `libc` on Unix (permission check only) |
| `power` | `power` field (source, battery, wattage) | `smc` + `four-char-code` on macOS only |
| `fanspeed` | `fanspeed` field (fan RPM) | `smc` + `four-char-code` on macOS only |

```bash
cargo build --release                              # all five (default)
cargo build --release --no-default-features        # none
cargo build --release --no-default-features --features cpu,gpu
cargo build --release --no-default-features --features power,fanspeed
```

A disabled feature omits its field from the output entirely; it is not emitted
as `null`. The field is also omitted when detection yields nothing (fanless
machines, desktops without a battery, unsupported platforms).

## Generate

```bash
capabilities-generate                     # pretty JSON on stdout
capabilities-generate --compact           # single-line JSON
capabilities-generate -o caps.json        # write to a file
capabilities-generate --writable permissions   # decide writability without writing
capabilities-generate --writable off           # omit writability entirely
```

Example shape (values vary by machine):

```json
{
  "_meta": {
    "generated_in_ms": 190.8
  },
  "hostname": "myhost",
  "software": {
    "git": {
      "version": "2.39.5",
      "major_version": 2,
      "minor_version": 39,
      "patch_version": 5
    }
  },
  "packages": ["git"],
  "build": {
    "target": "aarch64-apple-darwin",
    "arch": "aarch64",
    "os": "darwin",
    "vendor": "apple"
  },
  "os": {
    "os": "darwin",
    "release": {
      "version": "24.0.0",
      "major_version": 24,
      "minor_version": 0,
      "patch_version": 0
    }
  },
  "arch": "aarch64",
  "cpu": {
    "type": "Apple M1",
    "cores": 8,
    "logical_cores": 8
  },
  "gpu": {
    "devices": [
      {
        "name": "Apple M1",
        "vendor": "apple",
        "cores": 8,
        "vram": {
          "total": 16384,
          "used": 1024,
          "free": 15360,
          "unit": "MB",
          "shared": true
        }
      }
    ]
  },
  "power": {
    "source": "battery",
    "battery": {
      "percent": 82,
      "state": "discharging",
      "minutes_remaining": 205
    },
    "usage": {
      "watts": 12.7,
      "scope": "battery"
    }
  },
  "fanspeed": {
    "unit": "rpm",
    "fans": [{ "name": "fan1", "rpm": 1000 }]
  },
  "memory": {
    "total": 16384,
    "free": 2048,
    "available": 8192,
    "unit": "MB"
  },
  "disks": [
    {
      "mount": "/",
      "device": "/dev/disk1s1",
      "total": 512000,
      "used": 204800,
      "free": 307200,
      "unit": "MB"
    },
    {
      "mount": "/Volumes/Work",
      "device": "/dev/disk2s1",
      "total": 1024000,
      "used": 716800,
      "free": 307200,
      "unit": "MB"
    }
  ],
  "paths": {
    "home": {
      "path": "/Users/example",
      "writable": true,
      "device": "/dev/disk1s1",
      "space": { "total": 512000, "free": 307200, "unit": "MB" }
    },
    "tmp": {
      "path": "/tmp",
      "writable": true,
      "device": "/dev/disk1s1",
      "space": { "total": 512000, "free": 307200, "unit": "MB" }
    },
    "cwd": {
      "path": "/Users/example/project",
      "writable": true,
      "device": "/dev/disk1s1",
      "space": { "total": 512000, "free": 307200, "unit": "MB" }
    }
  },
  "loadavg": {
    "1min": 1.23,
    "5min": 1.45,
    "15min": 1.67
  },
  "linux": {
    "pretty_name": "Ubuntu 24.04.1 LTS",
    "name": "Ubuntu",
    "versionCodename": "noble",
    "versionId": "24.04",
    "release": {
      "version": "24.04.1",
      "major_version": 24,
      "minor_version": 4,
      "patch_version": 1
    }
  }
}
```

`software` covers a fixed set of developer tools — `git`, `virtualbox`, `clang`,
`cmake`, `node`, `uv`, `deno`, `scons` — and includes only the ones that were
found. `packages` is the sorted list of those same names. `linux` appears only
on Linux; `loadavg` appears where the OS exposes it (Linux and macOS) and is
omitted on Windows.

`disks` lists one entry per writable local filesystem. `mount` is where it is
attached, `device` is the backing block device (drive letter on Windows), and
`total`/`used`/`free` are mebibytes. `free` is the space the OS will hand to
unprivileged processes, which is not always `total - used`: filesystems may
reserve blocks for privileged use, and quota-limited mounts can report less.
Pseudo filesystems (`tmpfs`, `devfs`, `overlay`), network mounts, and read-only
loopback images are skipped, as are macOS's synthetic APFS helper volumes under
`/System/Volumes`, so the list answers "where can this machine write, and how
much room is there?" rather than enumerating every mount.

`paths` reports the directories tasks actually write to: `home`, `tmp` (the OS
temporary directory, so `$TMPDIR` is honoured rather than assuming `/tmp`), and
`cwd` (where the scan was started). Each entry carries `writable` and the
`space` of the filesystem behind it, so one schema can require "temp is
writable and has room" without correlating against `disks`.

`writable` comes from one of three checks, selected with `--writable` and
recorded in `_meta.writable_check`:

| Mode | How | Sees | Misses |
|---|---|---|---|
| `probe` (default) | create a uniquely named file, write one byte, remove it | mode bits, ACLs, read-only mounts, full filesystems, quotas, immutable flags | — |
| `permissions` | `access(2)` on the directory | mode bits, ACLs, read-only mounts, SELinux/AppArmor | quotas and a full filesystem; Unix only |
| `off` | nothing | — | everything; the field is omitted |

`permissions` is the no-write answer: it asks the kernel the same question a
write would ask, so a directory with `drwxrwxrwx` permissions but a deny-write
ACL correctly reports `false`. What it cannot know is whether there is actually
room, which is what `space.free` is for — a schema that needs both should
require `writable` *and* a `space.free` minimum. Windows has no dependency-free
equivalent for this check (ACL evaluation needs the security-descriptor APIs),
so `writable` is omitted there in `permissions` mode; `probe` still works.

Only `probe` touches the filesystem. Probe files are named
`.capabilities-write-probe-<pid>-<nanos>` and are removed immediately.

`_meta.generated_in_ms` is how long detection took, measured immediately before
serialization (so it excludes writing the document) and rounded to 0.1 ms. It is
always present in generated documents but optional when deserializing, so
documents without it still load. `_meta.writable_check` records how
`paths.*.writable` was determined (`probe`, `permissions`, or `off`), so a
consumer can tell a measured value from an inferred one.

`cpu` reports `type` (the OS's model string), physical `cores`, and
`logical_cores` (hardware threads). `max_mhz` and `current_mhz` are optional:
`max_mhz` is the highest clock the platform advertises, and `current_mhz` is a
live reading (on Linux, the fastest core sampled from `cpufreq`; on Windows, the
CIM `CurrentClockSpeed`). Apple Silicon exposes neither without root or private
APIs, so both are omitted there; Intel Macs report `max_mhz` from
`hw.cpufrequency_max`.

`gpu.devices` is a list because machines can have several adapters. `cores` and
`vendor` are best-effort. `vram` is in mebibytes, labelled `MB` for consistency
with `memory`: `total` is always present, while `used`/`free` are only present
when the platform can report them. `shared: true` means the adapter draws from
system RAM (Apple Silicon, integrated GPUs), in which case `total` is the
installed memory and `used` is resident GPU memory.

`power.source` is one of `ac`, `battery`, or `unknown`; `battery.state` is one of
`charging`, `discharging`, `full`, `not_charging`, or `unknown`, and
`minutes_remaining` is only reported while discharging. `power.usage` is an
instantaneous draw in watts, rounded to 0.1, with a `scope` saying what it
measures: `system` (whole-machine draw), `battery` (power through the battery),
or `adapter` (DC input). `fanspeed.unit` is always `rpm` for now, and
`fans[].rpm` is a rounded integer.

## Verify

`capabilities-verify` interprets the file you give it as a JSON Schema and
validates the capabilities document against it:

```bash
capabilities-verify schema.json                  # scan this system, then verify
capabilities-verify -c caps.json schema.json     # verify an existing document
capabilities-verify --json schema.json           # machine-readable result
capabilities-verify --writable permissions schema.json  # verify without writing
cat schema.json | capabilities-verify -          # schema from stdin
```

Exit codes:

| Code | Meaning |
|------|---------|
| `0`  | capabilities match the schema |
| `1`  | capabilities do not match the schema |
| `2`  | usage, I/O, JSON, or schema-compilation error |

Example schemas:

```json
{
  "$schema": "http://json-schema.org/draft-07/schema#",
  "type": "object",
  "properties": {
    "packages": {
      "type": "array",
      "allOf": [{ "contains": { "const": "git" } }]
    }
  },
  "required": ["packages"]
}
```

```json
{
  "$schema": "http://json-schema.org/draft-07/schema#",
  "type": "object",
  "properties": {
    "gpu": {
      "type": "object",
      "properties": {
        "devices": {
          "type": "array",
          "contains": {
            "type": "object",
            "properties": {
              "vram": {
                "type": "object",
                "properties": { "free": { "type": "number", "minimum": 8192 } },
                "required": ["free"]
              }
            },
            "required": ["vram"]
          }
        }
      },
      "required": ["devices"]
    }
  },
  "required": ["gpu"]
}
```

```json
{
  "$schema": "http://json-schema.org/draft-07/schema#",
  "type": "object",
  "properties": {
    "paths": {
      "type": "object",
      "properties": {
        "tmp": {
          "type": "object",
          "properties": {
            "writable": { "const": true },
            "space": {
              "type": "object",
              "properties": { "free": { "type": "number", "minimum": 10240 } },
              "required": ["free"]
            }
          },
          "required": ["writable", "space"]
        }
      },
      "required": ["tmp"]
    }
  },
  "required": ["paths"]
}
```

Local `$ref` files are resolved. HTTP resolution is disabled, so verification
never touches the network. The schema is meta-validated before compilation, and
a malformed schema is a `2`, not a `1` — a broken requirement never silently
passes.

## Detection sources

| Field | macOS | Linux | Windows |
|---|---|---|---|
| `cpu` | `sysctl machdep.cpu.brand_string` + `hw.*` | `/proc/cpuinfo`, `cpufreq` | `Win32_Processor` |
| `gpu` | `ioreg -rc IOAccelerator` + `hw.memsize` | `/sys/class/drm/card*/device`, `nvidia-smi` | `nvidia-smi`, else `Win32_VideoController` + registry |
| `power.source`, `battery` | `pmset -g batt` | `/sys/class/power_supply` | `GetSystemPowerStatus` |
| `power.usage` | SMC `PSTR` (system), else `PDTR` (adapter) | battery `power_now` while discharging, else mains `power_now` | WMI `BatteryStatus` discharge/charge rate |
| `fanspeed` | SMC keys `F0Ac`, `F1Ac`, ... via `fans_len()` | `/sys/class/hwmon/fan*_input` (+ `_label`) | `Win32_Fan.DesiredSpeed` via PowerShell |
| `memory` | `vm_stat` + `hw.memsize` | `/proc/meminfo` | `GlobalMemoryStatusEx` |
| `disks` | `df -kP` | `df -kP` | `Win32_LogicalDisk` (fixed drives) via PowerShell |
| `paths` | `df -kP <dir>` + write probe | `df -kP <dir>` + write probe | drive lookup in `Win32_LogicalDisk` + write probe |
| `loadavg` | `sysctl vm.loadavg` | `/proc/loadavg` | — |

Notes and limits:

- `disks` shows mounted filesystems, not physical devices. Partitions on one
  disk appear separately, and a single APFS container is collapsed to its
  user-visible volumes. Removable and network volumes are only included when
  they are backed by a local block device, so a Windows drive letter mapped to
  a share is not counted as local space.
- `paths` is the opposite trade-off: it reports whatever filesystem a directory
  lands on, including network mounts, because that is the space a write would
  actually consume. Use `paths` for "can I write here and is there room", and
  `disks` for "what local storage exists".
- Permissions are not a substitute for space. A directory can be writable with
  zero bytes free, so gate on `space.free` as well when a task needs room.
- The write probe is skipped when a directory does not exist, when the process
  lacks permission, or when the filesystem reports no space for a one-byte
  write. Probe files are named `.capabilities-write-probe-<pid>-<nanos>` and
  removed immediately; a crash between create and remove is the only way one
  survives.
- `--writable permissions` is Unix-only. On Windows the ACL evaluation needed
  for an equivalent check is not available without platform crates, so the
  field is omitted rather than approximated from `FILE_ATTRIBUTE_READONLY`,
  which says nothing about a directory.
- `cpu.current_mhz` is a snapshot, not an average under load. Linux takes the
  fastest core reported by `cpufreq`; Windows trusts CIM's `CurrentClockSpeed`,
  which some firmware pins to the base clock. Apple Silicon reports no clocks.
- `gpu` reports adapter-wide memory, not per-process usage. On Linux, NVIDIA
  cards come from `nvidia-smi` (which also provides `used`/`free`); AMD and
  Intel cards come from DRM sysfs, and only drivers exposing `mem_info_*`
  provide VRAM numbers. Names fall back to `cardN` when sysfs has none.
- On Windows, `Win32_VideoController.AdapterRAM` is a 32-bit field that cannot
  describe more than 4 GiB, so the total comes from the display driver
  registry's `HardwareInformation.qwMemorySize` first. `used`/`free` are only
  available when `nvidia-smi` is on `PATH`, since there is no non-COM OS API for
  live VRAM usage.
- `usage` is best-effort and may be missing: the SMC keys are not present on
  every Mac, Linux exposes `power_now` only on some drivers, and Windows has no
  OS API for instantaneous system wattage at all (only battery rate, via WMI).
- Scope differs between platforms, so comparisons across machines should check
  `scope` rather than assuming every `watts` value means the same thing.
- On macOS the fan count comes from `FNum` (`SMC::fans_len()`), and each speed
  is read from `F{i}Ac`. The `smc` crate's higher-level `SMC::fans()` needs the
  `F{i}ID` key, which is absent on some Apple Silicon machines, so fan names are
  positional (`fan1`, `fan2`, ...).
- Windows fan and battery wattage detection need `powershell.exe`; fan data
  comes from the `Win32_Fan` WMI class, which many machines do not populate. In
  either case the field (or `usage`) is simply omitted.

## Compatibility

The base document shape was taken from the dynamic-capabilities format that
SheetBot tasks were already written against (`scripts/lib/capabilities.ts`), so
existing schemas keep working. The differences are deliberate:

- Field order is deterministic, and `packages` is sorted.
- Memory is integer MiB rather than a byte-derived float, so schemas comparing
  numbers still match without `16384.0`-style output.
- Windows does not lose the whole document when `loadavg` is unavailable.
- Missing version components serialize as `null` rather than being absent.
- `cpu`, `gpu`, `disks`, `power`, `fanspeed`, and `_meta` are additions; each
  hardware group lives behind a Cargo feature.

Field naming and semantics that are still under discussion (core topology,
live clocks, unified-memory VRAM) are tracked in
[`CANONICALIZATION.md`](CANONICALIZATION.md).

## Layout

```
src/
  lib.rs                 public API
  model.rs               serializable capability document
  detect/
    mod.rs               generate() + shared parsers
    software.rs          tool version detection
    os.rs                hostname, OS release, Linux /etc/os-release
    memory.rs            Linux /proc/meminfo, macOS vm_stat, Win32
    disks.rs             `disks` feature: df -kP, Win32_LogicalDisk
    paths.rs             `disks` feature: home/tmp/cwd, write probe, free space
    load.rs              Linux /proc/loadavg, macOS sysctl
    cpu.rs               `cpu` feature: sysctl, /proc/cpuinfo, Win32_Processor
    gpu.rs               `gpu` feature: IOAccelerator, DRM sysfs/nvidia-smi, WMI
    power.rs             `power` feature: pmset + SMC, sysfs, Win32 + WMI
    fanspeed.rs          `fanspeed` feature: hwmon, SMC, WMI
  verify.rs              JSON Schema validation
  bin/
    capabilities-generate.rs
    capabilities-verify.rs
```

## Tests

```bash
cargo test --release
```

## License

MIT-0 (MIT No Attribution). See [`LICENSE`](LICENSE). Source files carry
`SPDX-License-Identifier: MIT-0` headers; the crate metadata uses the same
identifier.
