# Canonicalization notes

This project starts at "the best version of what SheetBot has today", not at a
new format. Before changing the emitted shape, these are the problems a
canonical capability format has to solve.

## What is canonicalized, and for whom?

There are three consumers with different needs:

1. **Agents / generators** need to report facts about a machine.
2. **Task authors / schemas** need a stable vocabulary to match against.
3. **The server / matcher** needs a boolean decision and, ideally, an
   explanation.

A canonical format should optimize for (2): a task author should be able to say
"Linux with git and >= 500 MB available" once and have it work across runners.
That means the normalized document is likely **not** the raw detection output.

## Current ambiguities

### `os` is two different types

The dynamic library emits:

```json
"os": { "os": "linux", "release": { ... } }
```

But runner base payloads emit:

```json
"os": "linux"
```

Because local capabilities are merged last, using the dynamic library changes
the *type* of `os`. Existing schemas work around this with:

- `anyOf`: plain string **or** `{os: {const: ...}}` (`sheetbot_internal/library/nivgen.ts`)
- forcibly rewriting `properties.os` in meta-tasks
  (`meta_feltyrion-godot_multios_compilation.ts`)

Canonicalization options:

- **A. One type only**: define `os` as an object and never a string. Runners
  without details still emit `{ "os": "linux" }`. Simplest for schemas.
- **B. Separate fields**: `os` (string family) + `os_release` (details).
  Friendlier for hand-written schemas, but changes more.
- **C. Keep both**: canonicalizer accepts either on input, emits one on output.

### `arch` is not normalized

Observed values vary by source: `x86_64` (Deno/Rust/uname), `AMD64` (Windows
env), `arm64` (macOS `uname -m`), `aarch64` (uname on Linux). This is a classic
normalization target. A canonical arch enum would be
`x86_64 | aarch64 | x86 | arm`, with aliases accepted on input.

### `os` value aliases

Observed: `darwin`/`macos`, `win32`/`windows`, `linux`. Canonical family enum:
`linux | darwin | windows | freebsd | ...`. The bash runner derives from
`uname -s`, which yields `darwin`, `linux`, but on Windows/MSYS may yield
`windows` or `mingw*`.

### `packages` means two things

It is the union of:

- tools discovered by running `--version` (git, clang, cmake, ...)
- asserted facts/features from static capabilities
  (e.g. `virtualbox_vm_freedos`)

Both are matched with array `contains`/`const`. This conflates "installed
software" with "environment feature flags". Canonicalization should split
them, e.g.:

```json
"software": { "git": { "version": "2.39.5", ... } },
"features": ["virtualbox_vm_freedos"]
```

or keep `packages` as the compatibility projection and add a new field.

### Versions are "major.minor.patch or null"

Current parsing uses `parseInt`-style leading digits:

- `7.0.20r163906` -> major 7, minor 0, patch 20
- `15.0.0 (clang-1500.3.9.4)` -> 15.0.0
- `2.39` -> patch null
- versions with suffixes (`2.39.5.windows.1`) are truncated by component

A canonical version representation needs decisions:

- Is the full raw string preserved? (yes, useful)
- Are comparisons semver, numeric components, or raw string?
- What about rolling/unknown versions? (`"unknown"`, missing key, null?)
- Should tools expose `version_full` + parsed components explicitly?

### Memory units and semantics

Current output divides bytes by `1024 * 1024` and labels `"MB"` (strictly
MiB). `free` vs `available` are OS-specific. macOS `available` is approximated
from `vm_stat`; Windows has no separate `free`.

Canonicalization should:

- pick one unit and name (`MiB` vs `MB`; integer vs float),
- define `total`, `free`, `available` semantics per platform,
- decide whether unavailable values are `0`, `null`, or omitted.

### `loadavg` availability

`Deno.loadavg()` is unavailable on Windows, which currently makes SheetBot's
whole dynamic capability scan fail there (the agent falls back to static
capabilities). This tool omits `loadavg` on Windows. Canonicalization should
make absence explicit and make schemas able to say "loadavg if known".

### `power` and `fanspeed` are provisional

These two fields are new, not part of SheetBot's current document, and shaped
to be useful first rather than final:

```json
"power": {
  "source": "ac" | "battery" | "unknown",
  "battery": {
    "percent": 82,
    "state": "charging" | "discharging" | "full" | "not_charging" | "unknown",
    "minutes_remaining": 205
  },
  "usage": { "watts": 5.2, "scope": "system" | "battery" | "adapter" }
},
"fanspeed": { "unit": "rpm", "fans": [{ "name": "fan1", "rpm": 1000 }] }
```

Open questions:

- Should `source` include AC *and* battery simultaneously (some machines report
  both), or is a single enum enough?
- Is `minutes_remaining` the right unit/name, and should charge time be
  reported while charging?
- Is a scalar `usage.watts` plus `scope` the right model, or should the document
  separate `system`, `battery`, and `adapter` readings into distinct fields?
  The best available source differs by platform, so a consumer looking for
  "power draw" silently gets different things on each machine.
- Should wattage be a smoothed/averaged value? SMC and sysfs readings are
  instantaneous and jump around under load, which makes threshold schemas
  flaky.
- Should electric cost/energy (kWh over time) ever be part of a capabilities
  document, or is that monitoring rather than capability?
- Should fan entries identify a hardware location (`left`, `cpu`, `gpu`)
  instead of positional names? Linux has `fan*_label`, macOS usually has
  `F{i}ID`, but neither is guaranteed and they do not agree on vocabulary.
- Should `fanspeed` express percentages or target/current speeds as well, and
  should a stalled fan (`rpm: 0`) be reported or treated as absent?
- Should battery health (design capacity, cycle count, condition) be included
  at all, given it is more device inventory than capability?

Both fields are compiled behind Cargo features (`power`, `fanspeed`) so a build
can exclude them entirely; canonicalization should decide whether that maps to
an output flag as well.

### `cpu` and `gpu` are new, platform-shaped

```json
"cpu": {
  "type": "Apple M1",
  "cores": 8,
  "logical_cores": 8,
  "max_mhz": 3200,
  "current_mhz": 2100
},
"gpu": {
  "devices": [{
    "name": "Apple M1",
    "vendor": "apple",
    "cores": 8,
    "vram": { "total": 16384, "used": 1024, "free": 15360, "unit": "MB", "shared": true }
  }]
}
```

Open questions:

- `cores`/`logical_cores` are clear on x86, but Apple Silicon has performance
  and efficiency clusters and no SMT. Should per-cluster details be exposed
  (`clusters: [{name, cores, max_mhz}]`) rather than one flat count?
- `current_mhz` is inherently a sample: Linux reports the fastest core,
  Windows reports whatever firmware says, and Apple Silicon reports nothing
  without root or private IOReport. Is a scalar meaningful, or should the
  document carry per-cluster frequencies or omit live clocks entirely?
- `type` is an opaque OS string with no normalization (`Intel(R) Core(TM)...`,
  `Apple M1`). Matching on it is fragile; should there be a stable
  vendor/family/model triple?
- For unified-memory GPUs, `vram.total` is really "memory the GPU can address",
  and `used` excludes reserved-but-not-resident allocations. Is `shared: true`
  enough to make that honest, or should unified memory be a distinct field
  (`"memory": {"kind": "unified"}`)?
- `used` is adapter-wide, never per-process, and is often unavailable. Schemas
  that gate on free VRAM need a clear "unknown" story (omitted field vs 0).
- Multiple GPUs (integrated + discrete) have no stable identity here beyond
  `name`; should devices carry PCI bus ids, or a primary flag?
- Windows `AdapterRAM` cannot exceed 4 GiB; the registry total is reliable but
  undocumented. Is honoring it acceptable in a "canonical" document?

Both fields are compiled behind Cargo features (`cpu`, `gpu`), like
`power`/`fanspeed`.

### `disks` is new and mount-shaped

```json
"disks": [
  {
    "mount": "/",
    "device": "/dev/disk1s1",
    "total": 512000,
    "used": 204800,
    "free": 307200,
    "unit": "MB"
  }
]
```

It reports mounted filesystems rather than physical devices, because that is
what a task actually writes to. Open questions:

- One physical disk can appear several times (partitions, bind mounts, the same
  APFS container through helper volumes). Should the document group entries by
  device, or add a `physical`/`volume` distinction?
- `free` is "available to unprivileged users", so `total != used + free` on
  filesystems with reserved blocks. Is that acceptable, or should the document
  add `reserved` or define `free` as a strict remainder?
- Should network and removable volumes be representable at all, given that a
  scheduler may care about them? Today they are excluded, which means "not
  present" does not distinguish "no such volume" from "not local".
- Inodes/quota limits are not represented; a mount can have free bytes and still
  fail a write. Should that be a separate field?
- Capacity is reported in MiB like `memory`, but users reason about disks in
  decimal GB. Is one unit across the document worth the mismatch?

`paths` answers the companion question — can this process write to the
directories a task uses, and is there room — and is part of the same feature:

```json
"paths": {
  "home": { "path": "/home/example", "writable": true,
            "device": "/dev/sda1",
            "space": { "total": 512000, "free": 307200, "unit": "MB" } },
  "tmp":  { "path": "/tmp", "writable": true, "device": "/dev/sda1",
            "space": { "total": 512000, "free": 307200, "unit": "MB" } },
  "cwd":  { "path": "/home/example/project", "writable": true,
            "device": "/dev/sda1",
            "space": { "total": 512000, "free": 307200, "unit": "MB" } }
}
```

Open questions:

- `writable` has two implementations. The default probes by creating and
  deleting a one-byte file, which is exact but writes; `--writable permissions`
  asks `access(2)` instead, which never writes and still accounts for ACLs,
  read-only mounts, and mandatory access control, but cannot see quotas or a
  full filesystem. `_meta.writable_check` records which ran. Should the document
  standardize on one, or is carrying the method acceptable for a field that
  consumers will treat as a boolean?
- Permission-based checks are Unix-only here; Windows would need the
  security-descriptor APIs. Is an omitted field on one platform preferable to a
  weaker approximation, or should the tool grow a Windows ACL check?
- `tmp` resolves through the environment, so it is `$TMPDIR` on macOS and
  usually `/tmp` elsewhere. That makes the field useful for "can I write temp
  files" but unstable for cross-machine comparison. Should both be reported
  (`tmp` and the platform default), or should the path be fixed?
- Directories are a fixed set of three. Real tasks care about the workspace
  they were given, which is not necessarily the working directory. Should
  `paths` become an array that accepts caller-supplied paths?
- Symlinked directories (`/tmp` is `/private/tmp` on macOS) report the path as
  given, while `device` and `space` describe where it resolves to. Is that
  split acceptable, or should the resolved path be included?
- A path can pass the probe and fail seconds later (filesystem fills, permissions
  change). `writable` is a snapshot, like `current_mhz`, and is not a guarantee.

Compiled behind the `disks` feature, like the other hardware groups.

### `linux` is a special case

`linux` details are only meaningful on one OS, and `windows` has a key that is
always `undefined` (dropped in JSON). A canonical document should either:

- use a single `os_details` field whose shape is discriminated by `os.os`, or
- keep per-OS sections and document that they are optional.

### `build` is runtime-specific

SheetBot emits `Deno.build`. This tool emits the Cargo target. Useful fields:
target triple, arch, os, vendor. Canonicalization should decide whether
`build` describes the **agent runtime** (Deno/Node/Rust) or the **machine**.
They are not the same when an agent runs in a container/emulator.

### No document version

There is currently no way to tell which capability vocabulary a document uses.
Adding a version field (e.g. `"capabilities_version": 1`) is a breaking-ish
change but makes migrations and verification possible. It also allows the
verifier to reject or adapt old documents.

`_meta` is the natural place for that: it already carries
`generated_in_ms` and is ignored by inspection tasks, so
`_meta.capabilities_version` could be added without touching the capability
fields. Note that `_meta` is also a convenient escape hatch for
non-capability diagnostics, which should not grow without bound.

## Suggested evolution

1. Keep emitting the current SheetBot shape as the default (`--format sheetbot`).
2. Add a canonicalizer module that:
   - accepts the current shape (and raw agent payloads),
   - normalizes aliases and arch/os enums,
   - splits `packages` into software + features,
   - records unknown values as explicit `null`/omitted.
3. Add `--format canonical` (and possibly `--format sheetbot` compatibility
   projection) once the canonical shape is agreed.
4. Make the verifier able to run against either format, with clear errors for
   "schema expects old `os` string" vs "document uses canonical `os` object".
5. Add a schema test corpus covering:
   - plain and nested `os`,
   - x86_64 vs AMD64 vs arm64,
   - missing patch versions,
   - packages/features,
   - Windows without `loadavg`.

## Open questions

- Should `os` be one object, or `os` + `os_release`?
- Is the canonical version tied to SheetBot compatibility, or independent?
- Are `software` keys the canonical tool registry? Should entries include
  command paths, or just versions?
- Should capability documents include privacy-sensitive data (hostname, exact
  kernel, full package inventory) by default, or behind a flag?
- Should matching remain strict boolean, or should the verifier eventually
  explain partial matches / score candidates?
