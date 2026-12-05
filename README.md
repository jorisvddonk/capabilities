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

Power and fan-speed detection are optional Cargo features, both enabled by
default:

| Feature | Adds | Extra dependencies |
|---|---|---|
| `power` | `power` field (source, battery, wattage) | `smc` + `four-char-code` on macOS only |
| `fanspeed` | `fanspeed` field (fan RPM) | `smc` + `four-char-code` on macOS only |

```bash
cargo build --release                              # both (default)
cargo build --release --no-default-features        # neither
cargo build --release --no-default-features --features power
cargo build --release --no-default-features --features fanspeed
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
| `power.source`, `battery` | `pmset -g batt` | `/sys/class/power_supply` | `GetSystemPowerStatus` |
| `power.usage` | SMC `PSTR` (system), else `PDTR` (adapter) | battery `power_now` while discharging, else mains `power_now` | WMI `BatteryStatus` discharge/charge rate |
| `fanspeed` | SMC keys `F0Ac`, `F1Ac`, ... via `fans_len()` | `/sys/class/hwmon/fan*_input` (+ `_label`) | `Win32_Fan.DesiredSpeed` via PowerShell |

Notes:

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
