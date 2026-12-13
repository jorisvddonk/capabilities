# capabilities

Two small CLI tools for SheetBot-style system capability documents:

- **`capabilities-generate`** scans the current machine (macOS, Linux, Windows)
  and writes a capabilities JSON document.
- **`capabilities-verify`** validates a capabilities document against a supplied
  JSON Schema (the same direction SheetBot uses for `capabilitiesSchema`).

This is the "current SheetBot shape, done properly" starting point. The output
format deliberately matches `sheetbot/scripts/lib/capabilities.ts` (plus the
top-level `arch` added by the agent runners), with a few robustness fixes and
documented deviations. Canonicalization is intentionally a separate next step;
see [`CANONICALIZATION.md`](CANONICALIZATION.md).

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
| `power` | `power` field (source, battery, wattage) | `smc` + `four-char-code` on macOS only |
| `fanspeed` | `fanspeed` field (fan RPM) | `smc` + `four-char-code` on macOS only |

```bash
cargo build --release                              # all four (default)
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
      "version": "24.6.0",
      "major_version": 24,
      "minor_version": 6,
      "patch_version": 0
    }
  },
  "arch": "aarch64",
  "cpu": {
    "type": "Apple M4 Pro",
    "cores": 12,
    "logical_cores": 12
  },
  "gpu": {
    "devices": [
      {
        "name": "Apple M4 Pro",
        "vendor": "apple",
        "cores": 16,
        "vram": {
          "total": 24576,
          "used": 702,
          "free": 23874,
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

`linux` is present only on Linux. `loadavg` is present where the OS exposes it
(Linux/macOS) and omitted on Windows. `software`/`packages` include only tools
that were actually detected.

`_meta` describes the scan itself. `generated_in_ms` is how long detection
took, measured immediately before serialization (so it excludes writing the
document) and rounded to 0.1 ms. It is always present in generated documents
but optional when deserializing, so older documents without it still load.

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

`power` and `fanspeed` are described under [build features](#build-features).
`power.source` is one of `ac`, `battery`, or `unknown`; `battery.state` is one of
`charging`, `discharging`, `full`, `not_charging`, or `unknown`, and
`minutes_remaining` is only reported while discharging. `power.usage` is an
instantaneous draw in watts, rounded to 0.1, with a `scope` saying what it
measures: `system` (whole-machine draw), `battery` (power through the battery),
or `adapter` (DC input). `fanspeed.unit` is always `rpm` for now, and
`fans[].rpm` is a rounded integer.

Detection sources:

| Field | macOS | Linux | Windows |
|---|---|---|---|
| `cpu` | `sysctl machdep.cpu.brand_string` + `hw.*` | `/proc/cpuinfo`, `cpufreq` | `Win32_Processor` |
| `gpu` | `ioreg -rc IOAccelerator` + `hw.memsize` | `/sys/class/drm/card*/device`, `nvidia-smi` | `nvidia-smi`, else `Win32_VideoController` + registry |
| `power.source`, `battery` | `pmset -g batt` | `/sys/class/power_supply` | `GetSystemPowerStatus` |
| `power.usage` | SMC `PSTR` (system), else `PDTR` (adapter) | battery `power_now` while discharging, else mains `power_now` | WMI `BatteryStatus` discharge/charge rate |
| `fanspeed` | SMC keys `F0Ac`, `F1Ac`, ... via `fans_len()` | `/sys/class/hwmon/fan*_input` (+ `_label`) | `Win32_Fan.DesiredSpeed` via PowerShell |

Notes:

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

## Verify

`capabilities-verify` treats the supplied JSON as a JSON Schema and validates
the capabilities document against it:

```bash
capabilities-verify schema.json                 # scan this system, then verify
capabilities-verify -c caps.json schema.json    # verify an existing document
capabilities-verify --json schema.json          # machine-readable result
cat schema.json | capabilities-verify -         # schema from stdin
```

Exit codes:

| Code | Meaning |
|------|---------|
| `0`  | capabilities match the schema |
| `1`  | capabilities do not match the schema |
| `2`  | usage, I/O, JSON, or schema-compilation error |

Examples of schemas tasks use today:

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
    "os": {
      "anyOf": [
        { "const": "darwin" },
        {
          "type": "object",
          "properties": { "os": { "const": "darwin" } },
          "required": ["os"]
        }
      ]
    }
  },
  "required": ["os"]
}
```

Local `$ref` files are resolved. HTTP resolution is disabled. The schema is
meta-validated before compilation.

## Parity with SheetBot

| Area | SheetBot dynamic capabilities | This tool |
|---|---|---|
| `software` | `git`, `virtualbox`, `clang`, `cmake`, `node`, `uv`, `deno`, `scons` | same list |
| `packages` | detected software keys + static packages | detected software keys (sorted) |
| `os` | object: `{os, release}` | same |
| top-level `arch` | added by runners, not the lib | always present |
| `build` | `Deno.build` | actual Cargo target triple split into target/arch/os/vendor |
| `linux` | only on Linux; from `/etc/os-release` | same |
| `windows` | key always present but `undefined` (dropped by JSON) | omitted |
| `memory` | bytes/1024/1024 as JSON numbers, `unit: "MB"` | integer MiB, `unit: "MB"` |
| `loadavg` | `Deno.loadavg()` (fails on Windows) | Linux/macOS; omitted on Windows |
| `_meta` | absent | `{generated_in_ms}` |
| `cpu` | absent | `{type, cores, logical_cores, max_mhz?, current_mhz?}` behind the `cpu` feature |
| `gpu` | absent | `{devices: [{name, vendor?, cores?, vram?}]}` behind the `gpu` feature |
| `power` | absent | `{source, battery?, usage?}` behind the `power` feature |
| `fanspeed` | absent | `{unit, fans[]}` behind the `fanspeed` feature |
| bad version components | `null` via `NaN` | `null` via `Option` |
| key order | insertion order | deterministic (struct + `BTreeMap`) |

Known deliberate deviations:

- `arch` uses Rust's target architecture (`x86_64`, `aarch64`, ...), which
  matches Deno's values on common platforms.
- Memory is integer MiB rather than a byte-derived float. Schemas compare
  numbers, so this is compatible; it avoids `16384.0`-style output.
- Windows does not fail entirely because of `loadavg`.
- Missing version components serialize as `null` rather than being absent.
- `packages` is sorted, and `software` is emitted in deterministic key order.

These deviations, plus the bigger `os`-shape/`arch`/vocabulary questions, are
tracked in [`CANONICALIZATION.md`](CANONICALIZATION.md).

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
