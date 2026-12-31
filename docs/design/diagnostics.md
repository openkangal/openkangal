# Diagnostics: logs, update timings, bug reports

One layer that every front end (desktop, web, MCP, tests) and every crate
uses to say what went wrong and how long it took. Code:
`crates/kangal-core/src/diag/` (`mod.rs` records and timings, `logger.rs` the
log backend, `report.rs` the bug report, `zip.rs` the archive) and
`crates/kangal-geom/src/diag.rs` (kernel refusals). Tests:
`crates/kangal-core/src/diag/tests.rs`,
`crates/kangal-commands/src/core_tests/diag_tests.rs`,
`crates/kangal-mcp/tests/tools/commands.rs`
(`an_agent_saves_a_bug_report_of_a_failing_part`) and
`crates/kangal-mcp/tests/stdio.rs` (`stdout_stays_json_rpc_with_logging_at_debug`).

## 1. Principles

- **The `log` facade everywhere, one backend.** Core and kernel write through
  `log` (0.4, feature `kv` for key-value pairs, no further dependency). The
  backend is `kangal_core::diag::logger`, installed once by the front end
  (`kangal-app` `logger.rs`, `kangal-mcp` `main.rs`). The kernel installs nothing.
- **Free when off.** A record below the level costs one comparison against
  `log::max_level()`. Nothing is formatted, timed or collected for it. The
  timings themselves are a few clock reads per feature (section 4).
- **Never changes results.** Logging reads; it never decides. Tested by
  `logging_does_not_change_the_result` (the same part with capture on and
  off gives the same solids and errors).
- **Never on stdout.** The MCP server speaks JSON-RPC on stdout, so the
  backend writes to stderr and a file only (`stdio.rs` test at debug level).
- **No personal data.** Records name features, kinds, error keys and
  topological names; never user names, machine names or file paths beyond
  the part's own name.

## 2. Turning it on

| Where | How |
|---|---|
| Environment, any front end | `OPENKANGAL_LOG=<filter>`; it pins the level, the Options row then has no effect |
| Log file | Desktop: `openkangal.log` in the preferences folder; without a window: `openkangal-mcp.log` in the user folder. `OPENKANGAL_LOG_FILE=<path>` puts it elsewhere, `OPENKANGAL_LOG_FILE=` (empty) turns the file off. Past 1 MiB the file is kept as `<file>.old` (one generation) and a new one starts |
| Options | Tools > Options > Files > Log detail (`o_log_level`): Warnings and errors (default) / Information (timings) / Debug (everything) |
| Web | The browser console (the records are forwarded to `eframe::WebLogger`); the in-memory tail feeds the bug report |
| Tests | `kangal_core::diag::logger::capture(|| ...)` returns the records written on this thread inside the closure, at every level, whatever the global filter |

Filter syntax, as `env_logger` writes it: a default level and
`target=level` pairs, comma separated, the longest matching module prefix
wins. Levels: `off`, `error`, `warn`, `info`, `debug`, `trace`.

```
OPENKANGAL_LOG=info                          timings of slow updates and file opens
OPENKANGAL_LOG=debug                         everything, every update's summary
OPENKANGAL_LOG=warn,kangal_geom=debug,kangal_kernel=debug  failures plus every kernel refusal
OPENKANGAL_LOG=warn,kangal_kernel::fillet=debug only the fillet's refusals
```

A line reads `<UTC time> LEVEL target: message key=value ...`; a value with
a space, a quote or `=` is quoted.

- **Start line.** Every run begins with one line written whatever the
  filter (`logger::always`, target `openkangal`): program name, version,
  commit, system and the log filter; the desktop adds the graphics adapter.
  So the runs in one file can be told apart, and a report names its build.
- **Quiet graphics stack.** `wgpu_hal`, `wgpu_core`, `wgpu` and `naga`
  (`logger::QUIET`) warn about driver layers on every start; below debug
  they log only errors, unless the filter names them
  (`OPENKANGAL_LOG=warn,wgpu_hal=warn`).
- **Panics** are logged (`log_panics`) before the default hook runs, with
  the thread, the last actions (the trail, below) and a backtrace.
- **The trail.** `diag::breadcrumb` notes what the user did; the session
  notes every command it starts (also at debug, target
  `kangal_core::command`). The last 20 (`TRAIL_LEN`) go into the panic record
  and into `report.json` as `recent_actions`. Command ids only, never
  typed values or paths.

## 3. Failure records

When an update leaves a feature failed that was not failed before (once per
failure and per error key, not on every update; reset when a document is
opened), `diag::log_update` writes a `FailureRecord` as a warning of target
`kangal_core::update`:

```
2026-12-07T10:42:07Z WARN kangal_core::update: EdgeFillet.1 failed: The fillet does not fit: it would consume or cut through these faces (Pad.1\StartCap.1) feature=7 name=EdgeFillet.1 kind=EdgeFillet stage=dress_up error=err_fillet_fit body=PartBody inputs="Pad.1; Face(Pad.1:EndCap.1)"
```

| Field | Meaning |
|---|---|
| `feature`, `name`, `kind` | The feature's id, tree name and kind |
| `stage` | Where it failed, from the error key (`Stage::of`): `formula`, `references`, `sketch`, `limits`, `tool`, `boolean`, `intersection`, `dress_up`, `pattern`, `measure` |
| `error` | The error key (`err_...`), stable across languages |
| `body` | The body it belongs to |
| `inputs` | What it was made of, by topological name (`naming::sub_text`, the names MCP and the dialogs use) |
| message | The English message, as the tree shows it |

`Session::failure_records()` gives the same records as values;
`FailureRecord::json()` is what `report.json` holds. A new error key must
map to its stage: `every_failure_key_has_a_stage_of_its_family` reads every
`err_` key of the TEXT table.

**Kernel refusals.** The public kernel operations (`boolean`, `chamfer`,
`fillet`, `draft`, `shell`, `offset_solid`, `thickness`, `loft`, `skin`,
`revolve`, rib `sweep` and `extrude_placed`, stiffener `fill`,
`surface_surface`) log their error at debug level under their own module
(`kangal_kernel::fillet`, ...) as `<op> refused: <error>`. An undecided case
(`BooleanError`, `IsectError::Uncertain`) leaves through the same door. A
new public operation wraps its body the same way:

```rust
pub fn op(args) -> Result<Solid, OpError> {
    crate::diag::refused(module_path!(), "op", op_in(args))
}
```

## 4. Update timings

`Build::timings` (`UpdateTimings`) is filled by every update:

- `total_ms`, and `stages`: `prepare`, `features`, `tessellate`, `measures`;
- `features`: one `FeatureTime { feature, ms, ran }` per feature in tree
  order; `ran` is false for a result taken from the cache.

A step over `SLOW_MS` (1 s) is a warning with the feature's name. The update
summary (`update took X ms (N of M features ran); slowest: ...`) is written
at info when the update was slow and at debug otherwise. Opening a file is
timed as `OpenTiming` (`parse_ms`, `load_ms`, `rebuild_ms`), logged under
`kangal_core::open`.

`get_state` reports both under `update`:

```json
"update": {
  "feature_runs": 4, "updates": 5,
  "last": {
    "total_ms": 10.217, "features": 7, "features_run": 1,
    "stages": [{"stage": "prepare", "ms": 0.0}, {"stage": "features", "ms": 10.096},
               {"stage": "tessellate", "ms": 0.112}, {"stage": "measures", "ms": 0.0}],
    "slowest": [{"feature": "EdgeFillet.1", "id": 7, "kind": "EdgeFillet", "ms": 10.072, "ran": true},
                {"feature": "Sketch.1", "id": 5, "kind": "Sketch", "ms": 0.014, "ran": false}]
  },
  "file_open": {"parse_ms": 1.2, "load_ms": 0.3, "rebuild_ms": 40.5}
}
```

`slowest` holds the five slowest (`SLOWEST`). The clock is
`platform::now_ms`: `Instant` on the desktop, `Date.now` on the web (set by
the app at start); without a clock every time is 0.

## 5. Bug report

The report a person sends to the project, without the part and the journal: [site.md](site.md).

**Help > Save Bug Report...** (`save_bug_report`) and the MCP tool
`save_bug_report` (`path` optional; without it the zip comes back as base64
in the notes) write one stored zip:

| Member | Content |
|---|---|
| `README.txt` | What the archive holds and what it does not |
| `<document>.kpart` | The part as it is now, unsaved changes included |
| `session.kjournal` | The session's journal on this part (replays with Run Macro) |
| `openkangal.log` | The last 256 KiB of the log: the file, or the in-memory tail (web, or no file) |
| `report.json` | `openkangal_bug_report` (version 1), `created`, `program` (name, version, file format, front end, OS and architecture), `environment` (commit, graphics adapter as the front end set them with `diag::set_info`), `log_filter`, `recent_actions` (the trail), `document` (name, feature count, modified, active command, workbench), `update` (all feature times of the last update, counts), `file_open`, `failed_features` (section 3) |

It does not cancel the running command, is not recorded in the journal, and
holds no user name, machine name or path. The Help text says so; the part
and the journal hold what the user modelled.

The zip writer (`diag::zip`) is ours: stored members, CRC-32, UTF-8 names,
no dependency. `diag::zip::read` reads it back for tests.

## 6. Adding to it

- **Time a stage**: `let t = diag::Stopwatch::start(); ...; t.ms()`. Put a
  new update stage into `UpdateTimings::stages`, not a new field.
- **Log detail** with `log::debug!(target: module_path!(), ...)` (or a
  fixed target such as `kangal_core::update`) and key-value pairs for anything
  a tool might filter on. Never `println!`/`eprintln!` outside tests.
- **A new failure** is an `err_` key whose family maps in `Stage::of`; the
  record and its inputs come for free.
- **A new kernel operation** wraps its body in `crate::diag::refused`.
- **Tests** assert on records with `logger::capture`, not on stderr.
- **Performance work** reads `Build::timings` and the `get_state`
  `update.last` before and after; `OPENKANGAL_LOG=info` lists the slow
  updates with their slowest features.
- **Dress-up work** runs with `OPENKANGAL_LOG=warn,kangal_geom=debug,kangal_kernel=debug`
  to see which kernel step refused behind a failed fillet, and adds the
  refusal reason to its error rather than a new log line.
