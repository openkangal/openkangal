# Developer Guide

How to build, test, understand and extend OpenKangal. Written for people (and AI
agents) who did not write the code.

**Read first, in this order:** [VISION.md](VISION.md) (what and why),
[ARCHITECTURE.md](ARCHITECTURE.md) §3–§4 (the two rules everything follows), then this
guide. What is planned stands in [ROADMAP.md](ROADMAP.md), what is open in
[BACKLOG.md](BACKLOG.md).

The two rules:

1. **Front ends do not model.** The GUI (or the MCP server, or a test) only reports
   events to `kangal_core::session::Session` and draws the state it reads back. No
   modelling behaviour lives in `kangal-app`.
2. **Behave as users of CAD expect.** Prompts, selection filters, dialogs, double-click
   editing and both flows (command → selection, selection → command) follow the usual way of large CAD programs.
   Commands with inputs open their dialog at once with selection boxes; an empty
   selection is never an error (ARCHITECTURE.md §4).

## 1. Build, test, check

```bash
cargo run -p kangal-app
```

The MCP server (stdio): `cargo run -p kangal-mcp`. Over HTTP:
`cargo run -p kangal-mcp -- --http 8765`. The application with its MCP port open:
`cargo run -p kangal-app -- --mcp-port 8765`.

What must pass before a merge (warnings are errors). The same is written down for CI,
which is started by hand only:

```bash
cargo xtask fmt
```

(`cargo xtask fmt --check` only looks. `cargo fmt --all` does the same where it runs; on
Windows its command line is too long with so many crates, so the task goes through them a
few at a time.)

```bash
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets --all-features
```

The newest clippy has remarks on style that are not worked through yet ([backlog](BACKLOG.md#tests-and-documents)): your change must not add to them.

```bash
RUSTFLAGS="-D warnings" cargo test --workspace
```

Tests that take more than about 20 s each are ignored by default. They sit
behind the `slow-tests` feature of `kangal-kernel` and `kangal-commands` and are marked
`#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: ...")]`. Run them
before a release and after touching the fillet or boolean code (CI leaves them out):

```bash
RUSTFLAGS="-D warnings" cargo test --workspace --features kangal-kernel/slow-tests,kangal-commands/slow-tests
```

```bash
RUSTFLAGS="-D warnings" cargo test -p kangal-app --features snapshots
```

```bash
RUSTFLAGS="-D warnings" cargo build --workspace --target wasm32-unknown-unknown
```

Once per clone, enable the pre-commit hook that refuses unformatted code:

```bash
git config core.hooksPath .githooks
```

- The first build of the application takes several minutes (GUI dependencies).
- Web build in a browser: `trunk serve --release` **from `crates/kangal-app`** (not the
  workspace root).
- Licences are checked by `cargo deny` in CI (`deny.toml`): permissive dependencies
  only, no GPL / MPL crates, and none at all for core functions.
- Fonts: the UI uses Roboto Regular (Apache-2.0) from `crates/kangal-app/assets/fonts/`
  (README and licence text there), installed by `src/fonts.rs` for the desktop app,
  the web app and the tests alike. egui's `default_fonts` feature must stay off
  (`cargo tree -e features -p kangal-app | grep default_fonts` prints nothing); a new
  symbol in the UI needs a glyph in the bundled font (a test checks every i18n text).
  The PDF writer (`kangal-exchange/src/export/pdf.rs`) embeds a subset of the same file
  (`include_bytes!`), so moving it means changing that path too.

- The logo (`assets/logo/`, README there): the window icon, the `.exe` icon, the web
  favicon and the in-app lockup are pictures of it; after a change of the artwork run
  `python assets/logo/make.py` (Pillow) and commit the PNG / ICO / RES it writes.

### Screenshot tests

`crates/kangal-app/src/app_snapshots/` renders the whole window through wgpu and
compares with `crates/kangal-app/tests/snapshots/*.png` (our own comparison; tolerance 8
per channel, 0 differing pixels). After an **intended** visual change:

```bash
UPDATE_SNAPSHOTS=1 RUSTFLAGS="-D warnings" cargo test -p kangal-app --features snapshots
```

Then **look at every changed image** before committing (a failing run writes
`*.new.png` and `*.diff.png` next to the reference). Screenshots have caught bugs
the click tests could not see (a clipped tree, overlapping dimension values, an
"Equal" offered for an axis). References are made on Windows; CI compares on Windows
only. The tests render on a software rasterizer, so they say nothing about speed.

### Benchmarks

Ignored by default; run in release and record results in the design note they
belong to:

```bash
cargo test -p kangal-solve --release --test corpus -- --ignored --nocapture drag_benchmark
```

```bash
cargo test -p kangal-app --release --features snapshots -- --ignored --nocapture
```

(`KANGAL_GPU_BENCH=discrete` selects the discrete GPU for the scene pass benchmark.)

## 2. Map of the repository

Dependencies point one way; read an arrow as "is used by":

```
kangal-geom → kangal-kernel ─┬─ kangal-exchange ─┬─ kangal-drafting ─┐
                       ├─ kangal-sketch ───┴────────────────┼─ kangal-model → kangal-core
kangal-base ──────────────┴─────────────────────────────────┘

kangal-core → kangal-cmd-base → kangal-cmd-<workbench> → kangal-commands → kangal-mcp ─┬─ kangal-app
                                                                              └─ kangal-run
```

`kangal-sketch` stands on `kangal-solve`, `kangal-drafting` also on `kangal-standard`, and
`kangal-macro` (on `kangal-core` and `kangal-script`) is used by `kangal-commands`; `kangal-plugin`
stands on it and is used by the front ends. The crates
of the analyses know no document; `kangal-model` stores their settings, `kangal-core`
and the commands run them ([design/core-split.md](design/core-split.md) says why the
core was cut there and where new code goes).
A crate that needs no operation (fillet, shell, revolve, ...) depends on `kangal-geom`
alone: it is not compiled again when an operation changes.
The kernel, the model, the core and the crates of commands have no platform code and
build for wasm.

### `crates/kangal-solve` — constraint solver core (no dependencies)

| File | Content |
|------|---------|
| `linalg.rs` | Dense Householder QR with column pivoting: rank, minimum-norm solve, coverage of unknowns, linear dependencies |
| `equation.rs` | `Equation` kinds with analytic gradients: `Linear`, `Distance`, `EqualDistance`, `PointLine`, `Angle`; `Affine` values; soft (weighted) equations |
| `system.rs` | `System`: substitution of equalities, components, damped Newton with minimum-norm steps, diagnosis → `Report` (status, DOF, determined unknowns, redundant / conflicting tags) |
| `tests/corpus.rs` | Generated test families (≥ 150 cases) and the drag benchmark |

Design: [design/solver.md](design/solver.md). It knows nothing about sketches.

### `crates/kangal-geom` and `crates/kangal-kernel` — geometry kernel

`kangal-geom` is the base: `geom`, `tol`, `curve`, `surface`, `spline`, `bspline/`,
`revolved_sweep`, `sweep`, `uv`, `brep`, `body/`, `check`, `primitive`, `profile`,
`prism`, `transform`, `trim/`, `wireframe`, `intersect/`, `boolean/`, `measure/`,
`solid_distance`, `tess`, `bvh`, `triangle`, `parallel`, `interrupt`, and `testing/`
(parts, random numbers and checks the tests of both crates share). Everything
else below is an operation in `kangal-kernel`, which passes the base on. Tests of
the base on parts that take an operation to build are in
`kangal-kernel/src/base_tests/`.

| File | Content |
|------|---------|
| `geom.rs` | `Plane`, `Frame`, `Ray`, `Mesh` (triangles with face index, edge segments with B-rep edge index), ray–triangle |
| `tol.rs` | The tolerances of the kernel, in one place |
| `curve.rs` | `Curve`: line, circle, ellipse, intersection curve (a shared `MarchedCurve`; `Curve` is not `Copy`); evaluation, derivative, projection, parameter of a point |
| `surface.rs` | `Surface`: plane, cylinder, cone, sphere, torus; evaluation, normal, projection, parameters of a point, poles |
| `uv.rs` | Loops in the parameter plane of periodic surfaces: seams and poles |
| `brep.rs` | `Solid`: vertices, edges (curve, range, seam), faces (surface, `reversed`, loops of co-edges), shells, lumps; adjacency, Euler characteristic, closedness |
| `check.rs` | `check_solid`: the validity checker. **Every test that builds a solid calls it** |
| `primitive.rs` | Box, cylinder, cone, sphere, torus as checked solids |
| `boolean/` | `unite`, `subtract`, `intersect` (`BooleanResult`, `History` for naming, `BooleanError`); `check_solid_deep` in `check.rs`. Design: [design/booleans.md](design/booleans.md). `cargo test -p kangal-kernel boolean`; long fuzz: `cargo test -p kangal-kernel random_many -- --ignored --nocapture` |
| `intersect/` | Intersections: `curve_surface(_in)`, `curve_curve(_in)`, `min_distance`, `surface_surface` (closed forms, general marching → `MarchedCurve`), `signed_distance`, `refine_point`; root isolation in `poly.rs`. Design: [design/intersections.md](design/intersections.md) |
| `profile.rs` | `Curve2` (line, circle, arc, point); closed loops (chains of line and arc edges, circles) from curves with the source curve of every edge; regions with holes; triangulation |
| `revolve.rs` | `revolve`: regions about an axis in their plane, full or partial angle, with `FaceTag`s. Design: [design/revolve.md](design/revolve.md) |
| `fillet/` | `fillet`: constant-radius edge fillet (cylinder, ring torus, sphere patch; tangent chains; `FilletFace`); `poly.rs` convex polyhedra (a copy of the chamfer's), `tests.rs`. Design: [design/fillet.md](design/fillet.md) |
| `fillet/` (cont.) | `routes.rs`: sweep a rim or cut with tools; `over_smaller.rs`: a larger round over earlier smaller ones; `foot_loop.rs`: the whole foot of a block boss; tests in `tests_open.rs` and `tests_parts.rs`. |
| `fillet/` (cont.) | `fit.rs`: the surface fitted through the sections and its checks; `spine.rs`: the ball centre's path where section planes fold over; tests in `tests_freeform.rs`. |
| `shell/`, `draft/` | `shell/steps.rs`: the wall between two thicknesses; `shell/spline_offset.rs`: offsets of spline walls; `draft/spline_wall.rs`: draft of a spline wall. |
| `kangal-geom` `revolved_sweep.rs`, `intersect/ssi_graph.rs`, `intersect/ssi_revolved.rs` | Rounds whose ball reaches the axis in closed form; the flanks of a coil cut with a cylinder line by line ([design/intersections.md](design/intersections.md)). |
| `kangal-core` `failed_faces.rs` | The faces a failed feature names, shown in the view. |
| `kangal-kernel` `gsd_surface/` (depth) | `multi_spine.rs`, `coupled.rs`, `tangent_points.rs` multi-sections; `fill_*.rs` fills by number of sides; `subtypes.rs`, `conic.rs`, `cardinal.rs`, `value.rs`, `track.rs` sweeps; `fitted.rs` fitted patches ([design/gsd-depth.md](design/gsd-depth.md)). |
| `kangal-kernel` `heal/` | `smooth.rs` tangency across healed edges, `report.rs` what was closed. |
| `kangal-geom` `parallel`, `interrupt`, `bspline/closest`, `measure/distance/solids` | Work spread over threads with the same result for any count; stopping a long operation; cached closest points on splines; the distance of two solids ([design/large-documents.md](design/large-documents.md)). |
| `kangal-core` `clash/`, `workspace_load.rs` | `pair.rs` one pair, `run.rs` all pairs side by side; documents loaded in parallel. |
| `kangal-core` `kinematics/`, `commands/kinematics/` | Mechanisms, their analysis and simulation ([design/kinematics.md](design/kinematics.md)). |
| `kangal-solve` `joint.rs`, `rigid_jacobian.rs` | Joint coordinates, driven motion, exact derivatives of the rigid constraints. |
| `kangal-core` `params/` (knowledge) | `table.rs` design tables, `condition.rs` conditions of rules, `rule.rs` rules and checks, `evaluate.rs` the order of evaluation, `knowledge.rs` the operations on them; dialogs in `commands/knowledge/`, session side in `session_knowledge.rs`. |
| `kangal-analysis` | Static and frequency cases: joins `kangal-volmesh` and `kangal-fe`; knows no documents. `structure/`: several bodies with joints and bolts ([design/analysis-bodies.md](design/analysis-bodies.md)). |
| `kangal-simulation` | Studies, conditions, named selections, feeds between studies, stamps, states and the order of an analysis document ([design/study-frame.md](design/study-frame.md)). |
| `kangal-fe` (more) | `conditions/` loads and supports, `coupling/` meshes joined by ties, links and bolts, `coupling/contact/` faces that open and rub, `geometric.rs` stiffness of a stressed part, `error/` error estimate and wanted sizes. |
| `kangal-field` (more) | `mapping/` fields between meshes, `series` fields over steps, `exchange/` files for other programs. |
| `kangal-matdata` | Material data over temperature, checks per study, user libraries ([design/material-data.md](design/material-data.md)). |
| `kangal-connect` | Contacts, bolts and proposed connections of placed solids, and the stored connection model; depends on `kangal-geom` only ([design/connections.md](design/connections.md)). |
| `kangal-geom` `kept.rs` | What was found out about a face, kept under a digest of its data ([design/long-operations.md](design/long-operations.md)). |
| `kangal-core` `analysis/` | The analysis document: bodies, `connections.rs`, `joints.rs` what they carry, `kept.rs` results that stay, `mesh_controls.rs`, `report_setup.rs`. |
| `kangal-core` `material/`, `command/{sheet,chart}.rs` | The material of a part over `kangal-matdata`; tables and charts any dialog can hold. |
| `kangal-app` `artisan_canvas/`, `column_dialog.rs`, `sheet_cell.rs`, `chart_cell.rs` | The block editor; wide dialogs with tables and charts. |
| `kangal-response`, `kangal-rotor` | Motion as a sum of modes; shafts as beams with bearings, whirl and critical speeds ([design/response-by-modes.md](design/response-by-modes.md), [design/rotor-dynamics.md](design/rotor-dynamics.md)). |
| `kangal-heat` | Heat conduction on meshes, steady and over time; uses `kangal-field` and `kangal-linsolve`, knows no geometry ([design/heat.md](design/heat.md)). |
| `kangal-flow` | Flow of fluids and their heat on a grid of its own with cut cells; hands wall states to the heat through `kangal-field` `wall.rs` ([design/flow-core.md](design/flow-core.md)). |
| `kangal-fatigue` | Life from stresses: stress life, strain life, cycles, creep ([design/fatigue.md](design/fatigue.md)). |
| `kangal-fe` `nonlinear/` | Plastic metals, large displacements, rubber ([design/nonlinear.md](design/nonlinear.md)). |
| `kangal-handcalc` | Textbook formulas as data; those of heat, cracks and boards stand in their engines ([design/hand-calculation.md](design/hand-calculation.md)). |
| `kangal-voxel`, `kangal-topology`, `kangal-generate` | Stored voxel grids; where material should be; bodies and sizes from results ([design/voxel-grid.md](design/voxel-grid.md), [design/topology-optimisation.md](design/topology-optimisation.md)). |
| `kangal-optimize`, `kangal-form` | Goal search with few evaluations; shapes that follow from forces. |
| `kangal-turbo` | Sizing of turbomachines and exact geometry of bladed wheels; on the kernel only; used by `kangal-core` `bladed_wheel` ([design/bladed-wheel.md](design/bladed-wheel.md)). |
| `kangal-core` `analysis/kinds/`, `kangal-cmd-analysis` `engines/` | What a kind of study is and gives; how it is computed ([design/study-kinds.md](design/study-kinds.md)). |
| `kangal-geom` `stored/`, `kangal-core` `kept_geometry` | Geometry kept between sessions. |
| `kangal-post` | Values, sections, paths and sums from results on a mesh ([design/result-tools.md](design/result-tools.md)). |
| `kangal-report` | Reports as data, written as one HTML file. |
| `kangal-simjob` | Computations in a process of their own, with progress and Cancel. |
| `kangal-remote` | The same on another computer of the house ([design/other-computers.md](design/other-computers.md)). |
| `kangal-shell`, `kangal-midsurface` | Shell and beam elements with their joints to solids; from a thin solid to shells with the thickness of its walls ([design/shells-and-beams.md](design/shells-and-beams.md), [design/thin-part-case.md](design/thin-part-case.md)). |
| `kangal-sheet` | A triangle of thin sheet in small steps, metal that yields, folds: for forming and for walls in a blow ([design/walls-in-a-blow.md](design/walls-in-a-blow.md)). |
| `kangal-impact`, `kangal-motion` | Impacts and drops in small steps of time; mechanisms in motion with the forces of drives and joints ([design/impact.md](design/impact.md), [design/motion.md](design/motion.md)). |
| `kangal-crack`, `kangal-fasten` | Stress intensity, fracture and crack growth, cracks in a mesh; welds, bolts and press fits by rules ([design/cracks.md](design/cracks.md), [design/fastening.md](design/fastening.md)). |
| `kangal-sound`, `kangal-electro` | Resonances and sound of rooms, sound sent out, parts that swing with a fluid; electric fields in bodies and the room around them ([design/sound.md](design/sound.md), [design/electro.md](design/electro.md)). |
| `kangal-composite`, `kangal-layup` | Laminates: stiffness, failure, rules; plies on surfaces: draping, flat patterns, contours ([design/composites.md](design/composites.md)). |
| `kangal-standard`, `kangal-make` | Standard parts by family and size as exact solids; a solid measured against a way of making it ([design/standard-parts.md](design/standard-parts.md), [design/manufacturability.md](design/manufacturability.md)). |
| `kangal-loop` | Design graphs in rounds: feedback wires, conditions, history ([design/design-loop.md](design/design-loop.md)). |
| `kangal-script`, `kangal-macro`, `kangal-plugin` | The language of macros and its machine; recorded steps as text and their runs; folders that add commands, blocks and tables ([design/macros.md](design/macros.md), [design/plugins.md](design/plugins.md), [guide/macros.md](guide/macros.md), [guide/plugins.md](guide/plugins.md)). |
| `kangal-standard/src/thread/` | The thread series, metric and inch, the holes and threads take their sizes from |
| `kangal-geom` `recent.rs`, `boolean/regions.rs` | The last results of the kernel by content, shared by preview, OK and update; skins covered with small boxes, to tell tools that are apart |
| `kangal-card` | Large symmetric systems on the graphics card; the only solver that knows wgpu. The programs install it, the solvers find it through `kangal_linsolve::place` ([design/card.md](design/card.md)). |
| `kangal-machine` | Electric machines in their section: drawing, winding, field, efficiency over the range, a first layout; on `kangal-electro`, knows no solids ([design/machines.md](design/machines.md)). |
| `kangal-battery` | Cells as circuits, packs with their cooling, layers, ageing, runaway; on `kangal-field` and `kangal-calibrate` ([design/batteries.md](design/batteries.md)). |
| `kangal-mould` | Filling, packing and cooling of moulded parts, places for a gate; on `kangal-field` and `kangal-linsolve` ([design/moulding.md](design/moulding.md)). |
| `kangal-run` | `openkangal-run`: opens an analysis, changes inputs, computes and writes, from a command line; decides nothing itself ([design/run-from-a-command-line.md](design/run-from-a-command-line.md)). |
| `kangal-verify` | Reference problems and the generated verification table ([design/verification.md](design/verification.md)). |
| `chamfer/` | `chamfer`: straight edges between planes (corners, mitres), plane / cylinder lines along the axis, circles and arcs between coaxial planes / cylinders / cones / spheres / tori, tangent chains; length-length and length-angle; `Propagation::{Tangency, Minimal}` and `reversed`; `ChamferFace` names every result face; `DoesNotFit` when a chamfer would consume a face; `poly.rs`, `tests.rs`. Design: [design/chamfer.md](design/chamfer.md) |
| `measure/` | `curve_length`, `face_properties`, `solid_properties` (exact or numeric, `Measured`), `closest` in `distance.rs` (points, curves, faces, planes; tests in `distance/tests.rs`). Design: [design/measure.md](design/measure.md) |
| `transform.rs`, `transform/` | `Transform` (rigid motions and mirrors) and `Solid::transformed`; index `i` of the result is index `i` of the input. `scale.rs`: `Scaling` (uniform or along a direction) and `Solid::scaled`. Design: [design/transform.md](design/transform.md) |
| `prism.rs` | Prism from regions (the kernel operation of Pad) with `FaceTag`s for naming |
| `tess.rs`, `trim/` | B-rep → `Mesh` for display and picking (trimmed analytic faces; `trim/`: `chart.rs`, `delaunay.rs`, `mesh2.rs`, `grids.rs`, `rings.rs`, `squash.rs`) |
| `sheet/` | Sheet metal in the kernel. `mod.rs`: walls, bends and their records; `params.rs`, `error.rs`, `plate.rs`, `bend.rs`, `part.rs` (the folded solid), `wall.rs` (wall on edge, reliefs), `flat.rs`, `split.rs`, `cutout.rs`, `flange.rs` |
| `bvh.rs` | `Bvh` and `PickIndex` (triangles, edge segments, vertices) for picking |

Design: [design/kernel.md](design/kernel.md).

### `crates/kangal-cmd-*` — the commands, one crate per workbench

Each holds `commands/` (one file per command family), `modules/` and `help/` (one
file per area of tools: registration, ribbon places and texts; tool library
entries) and `edit_feature.rs` (the dialog a double-click on one of its features
opens). They depend on `kangal-cmd-base` and the core, **never on each other**: one
changed command compiles its own crate and the program above, nothing beside it.

| Crate | Holds |
|---|---|
| `kangal-cmd-base` | What several workbenches use: the frame of a feature dialog (`feature.rs`), the body an operation works on (`own_body.rs`), picking an axis (`asm_pick.rs`), a sketch and its support, choices shown alike (`choices.rs`), ... |
| `kangal-cmd-sketch` | The Sketcher; `auto_constraint.rs` |
| `kangal-cmd-part` | Part Design: sketched features, dress-ups (`dress_up_command.rs`), patterns, bodies, reference elements, sheet metal |
| `kangal-cmd-surface` | Surfaces, curves, laws, free-form shapes, cutting surfaces |
| `kangal-cmd-assembly` | Products, constraints, clash, kinematics; `explode.rs` |
| `kangal-cmd-drafting` | Drawings; `drawing_region.rs` |
| `kangal-cmd-analysis` | Structural analysis; running a case (`analysis_run.rs`), `picture/` its pictures, `commands/results/`, `analysis_report/`, `result_tables.rs` ([design/analysis-results-kept.md](design/analysis-results-kept.md)) |
| `kangal-cmd-texture` | Generative Texture and the block editor |
| `kangal-cmd-composite` | Plies, ply book, flat patterns, core sample, laminate calculator |
| `kangal-cmd-make` | Manufacturing: a part against a way of making it, shop values, rough cost |
| `kangal-cmd-graph` | The design graph: a document of blocks that changes a design, analyses it and goes on |
| `kangal-cmd-general` | Files, tree, properties, parameters, measuring, options; `mass.rs` |

A piece a second workbench needs moves to `kangal-cmd-base`.

### `crates/kangal-commands` — the workbenches together (depends on `kangal-cmd-*`)

Where a command goes ([ADR-0009](adr/0009-commands-above-the-core.md)). Nothing in
`kangal-core` names a type of this crate; a program calls `kangal_commands::install()`
once at start, a test program writes `kangal_commands::install_for_tests!();`.

| File | Content |
|------|---------|
| `modules/mod.rs` | `BUILTIN`: every module, in registration order |
| `install.rs` | `install`: gives the core the modules and the five commands the session opens on data (`registry::Openers`) |
| `commands/` | Every command under one name; `open_feature.rs` asks the workbenches which dialog a double-click on a feature opens |
| `core_tests/` | Tests of core modules that need a command, a text or the ribbon |
| `tests/<area>/` | Behaviour tests of the session, one program per area: `sketch`, `part`, `fillet`, `sheet_metal`, `surface`, `assembly`, `drafting`, `analysis`, `texture`, `making`, `general`; `common/` what they share. `cargo test -p kangal-commands --test part hole` builds and runs one |
| `tests/small_build.rs` | A program without some workbenches opens and saves every old document |

**Small builds.** Each workbench but the Sketcher and the general tools is a
feature of `kangal-app`, `kangal-mcp` and `kangal-commands` (`part`, `surface`, `assembly`,
`drafting`, `analysis`, `texture`; all on by default). To try one out:

```bash
cargo build --profile trial -p kangal-app --no-default-features --features part
```

A document that uses a workbench left out still opens: the core holds, builds,
shows and saves its features; only their dialogs and buttons are missing. What
the other modules name of it is dropped from the ribbon and the menus
(`kangal-core/src/registry/partial.rs`). A program built this way is for trying
things out, never for a release.

### The core: `kangal-base`, `kangal-sketch`, `kangal-exchange`, `kangal-drafting`, `kangal-model`, `kangal-core`

`kangal-core` passes all of them on, so code above it writes `kangal_core::doc` whichever
crate holds it. A row stands under the crate of its first file. Paths that begin
with `commands/`, `modules/` or `help/` are those of the `kangal-cmd-*` crates, and
`session_*_tests.rs` are in `kangal-commands/tests/`. `kangal-drafting` holds the data and
the drawing of sheets, views, dimensions and annotations (`drawing*.rs`) and the
symbols of drafting ([design/drafting.md](design/drafting.md)).

#### `crates/kangal-base` — the ground: platform, texts by key, numbers, progress of long operations

| File | Content |
|------|---------|
| `platform.rs` | The clock and entropy the front end installs (the core has no platform code) |
| `i18n.rs` | `tr`: every text by key, from the strings the modules register (`TEXT` in `modules/<name>.rs`; the window's own texts in `modules/shell.rs`). **User-visible text is English only for now**: add every new key with both its English and its Turkish text (the rule in force is [AGENT_BRIEF.md](AGENT_BRIEF.md)); a missing translation (an old key with an empty Turkish column) still falls back to English. A test fails when a key has no English, and when the number of keys without Turkish grows. Group names are in capitals (CREATE, CONSTRAINTS) so they never clash with a command name |

#### `crates/kangal-sketch` — sketches, their solution, and the names geometry is referred to by

| File | Content |
|------|---------|
| `geom2.rs` | Pure 2D geometry of sketch operations: intersections, cutting, fillets, transforms, offsets |
| `curve_offset.rs`, `geom2/{free,rails}.rs` | Free curves (splines, ellipses): fitted offsets and pieces, their parameters, the crossings at offset corners ([design/spline.md](design/spline.md)) |
| `constrain/symmetry.rs`, `constrain/curve_cache.rs` | Symmetry of whole curves ([design/symmetry.md](design/symmetry.md)); one spline build per changed value |
| `constrain/free_curve.rs`, `commands/transform/offset_free.rs`, `commands/modify/spline_refs.rs` | Solver equations on a spline (offset, point on it, tangency), Offset of a closed curve, constraints on a trimmed spline |
| `sketch.rs` | `Sketch`: elements (stable `ElementId`, `ElementRole`), constraints (stable `ConstraintId`, `ConstraintKind`, `Ref`), support (plane or named face) |
| `constrain/` | `model` unknowns, `equations`, `joints`, `rigid`, `offset`, `branch`, `solve`, `diagnosis`. Sketch constraints → solver equations; branch selection; measuring; solve with drag; per-element status |
| `naming.rs`, `build/` | Topological names ([design/naming.md](design/naming.md)); `mod.rs` the result and entry points, `update_features` the pass over the features, `apply` one feature, `sketch_place` sketch planes, `combine` bodies; update: features → shapes (solid, mesh, names, pick index), errors per feature; `build` from scratch, `build_cached` with the session's cache |

#### `crates/kangal-exchange` — files of other programs, read and written

| File | Content |
|------|---------|
| `export/` | Pure mesh writers (STL binary / ASCII, OBJ, 3MF) and a stored-method ZIP writer with CRC-32; `segments_for` maps sag and angle tolerance to segments |

#### `crates/kangal-model` — the document model and the update that builds its geometry

| File | Content |
|------|---------|
| `body.rs`, `extrude.rs` | The solid of a body: features applied in order with the kernel booleans, names from the boolean history and piece numbering, `BooleanError` in user words; the tool solid of Pad / Pocket with its limits. `build()` gives one `Shape` per body; `Build::shape(feature)` maps a pad or pocket to its body; every face knows the feature that made it. Design: [design/features.md](design/features.md) |
| `format/`, `identity.rs` | The file format as data (`describe` the language of the description, `types/` the description by family of types, `schema` and `markdown` the generators, `test_support/all_features/` a document that uses everything): the description that generates [format/kpart.md](format/kpart.md) and the JSON Schema; document id, origin, reserved revision fields, unknown fields kept. A part of each kind lies in `kangal-core/tests/samples/` |
| `revolution.rs` | The tool solid of Shaft / Groove: a profile revolved about a sketch line, two angles, names from the `FaceTag`s |
| `hole.rs` | The tool of a Hole: a meridian profile revolved about the hole's axis, subtracted from the body. Design: [design/features.md](design/features.md) §8 |
| `dress_up.rs` | Chamfer and Edge Fillet as features of the body: resolve the objects by name in the body before the feature, call the kernel, name the result faces, errors in words ([design/features.md](design/features.md) §7, §10) |
| `transformation.rs` | Translation, Rotation, Symmetry and Scaling of a body: references resolved at the feature's place in the update order ([design/features.md](design/features.md) §9, [design/transform.md](design/transform.md) §8) |
| `pattern.rs` | Mirror, Rectangular, Circular (with crowns) and User Pattern: the instances of a pattern, its object (the current solid or the features' tools from `Build::tools`), Keep specifications (`extrude::tool_moved`), the result with the copies' face names and the instance points the dialog shows ([design/features.md](design/features.md) §13). Tests: `session_patterns_tests.rs`, `session_user_pattern_and_crown_tests.rs` |
| `graphics.rs` | Graphic properties: `Graphics` (fill, opacity, line colour / thickness / type, all optional = inherited), `GraphicsTable` (`DocState::graphics`: features and face overrides), `face_look` (face, feature, body, default), `FaceLook`, `LineLook`. Design: [design/graphic-properties.md](design/graphic-properties.md) |
| `measure.rs` | What Measure Item / Between report: a selection resolved against the build, readings per kind, `between`, cached `solid_properties` (also used by MCP); kept measures (`MeasureDef`, `kept_elements`, C9). Tests of Keep measure: `session_keep_measure_tests.rs` |
| `params/`, `units.rs`, `session_params.rs`, `commands/formula.rs` | Parameters and formulas ([design/parameters.md](design/parameters.md)): `params::Parameters` (`DocState::parameters`: user parameters, relations), `params::expr` (the formula language: parser, evaluator, units, dimensions, stored form with ids), `params::fields` (every feature number by path, the dialog row that edits it), `Document::apply_relations` (called by `Session::refresh`) and `formula_failures` (update errors); `units::NumberFormat` (display units mm / inch, deg / rad: the one number formatter); the session's parameter operations and the formulas of dialog rows (`set_field_formula`, `field_formula`); the Formula dialog. Tests: `params/tests.rs`, `session_params_tests.rs` |
| `sketch_analysis.rs` | `analyse(&Sketch)`: profiles (closed, hole, open) and problems, with the same joining rule as Pad (`find_loops`, ends within 1e-6 mm). Used by Sketch Analysis, Sketch Solving Status, the Pad dialog and MCP |
| `law/`, `commands/curve_laws/` | Laws, Points Repetition, Connect Curve ([design/curve-laws.md](design/curve-laws.md)) |
| `surface_texture.rs`, `commands/gen_texture_surface.rs` | Surface and image textures, Voronoi fill; the field is `texture.rs` of `kangal-implicit` ([design/surface-texture.md](design/surface-texture.md)) |
| `sheet_metal/`, `commands/sm_*.rs` | Sheet metal features ([design/sheetmetal-flanges.md](design/sheetmetal-flanges.md)) |
| `sketch_positioning.rs`, `reference/sketch_position.rs`, `commands/sketch_positioning.rs` | Positioned sketches: the data and frame, what the references give, the dialog rows ([design/sketch-positioning.md](design/sketch-positioning.md)) |
| `doc/` | `mod.rs` `Document` and its state; the data of the features by family (`extrude`, `fillet`, `hole`, `dress_up`, `swept`, `sheet_metal`, `solid_edit`, `transform`, `pattern`, `body_operation`), `feature_kind` and `kind_rules`, the areas of `Document` (`containers`, `insert`, `update_order`, `delete`, `tree_rows`, `history`), `file_io` and `check`. `Document`: ordered features grouped into body sections (bodies, In Work Object, `update_order`), snapshot undo / redo, `.kpart` JSON with `FORMAT_VERSION`; a file of another version is refused |
| `update.rs` | The incremental update ([design/features.md](design/features.md) §14): content keys, `UpdateCache` (feature results and body shapes by key, bounded, memory only), the cached update order (`OrderCache`) |
| `units/` | Unit systems and single units; the only place that turns stored values into text and typed text into values |
| `profile_source`, `screw_holes`, `extrude/{open_profile,thick,taper}`, `multi_sections/guided` | The refinements of the solid features ([design/part-options.md](design/part-options.md)) |
| `asm_limits`, `asm_relations`, `bill`, `drawing_view_look`, `drawing_dim_look`, `drawing_dim_arrange` | The refinements of products and drawings ([design/product-drawing-options.md](design/product-drawing-options.md)) |
| `build/interrupted.rs`, `session/ok.rs` | A stopped update keeps the results before it in the view; Cancel of an OK comes back to the dialog ([design/long-operations.md](design/long-operations.md)) |
| `pattern/batches.rs` | Instances of a pattern that are surely apart are cut in one boolean |
| `asm_flexible.rs`, `asm_datum.rs`, `asm_notes.rs`, `commands/asm_flexible.rs`, `commands/asm_pick.rs`, `session_asm_tree.rs`, `workspace_flexible.rs` | Sub-products and constraint picks ([design/assembly.md](design/assembly.md)): ids and places of the components inside a flexible instance, `AsBuilt` (elements found in the view by path and name), planes and axes of a part as elements, the notes of Update, what a selection box takes, Hide/Show and picks in the product's tree |
| `tree_ops.rs`, `session_tree.rs`, `commands/tree_ops.rs` | The specification tree operations ([design/features.md](design/features.md) §15): Reorder (`plan_reorder`), Deactivate / Activate, Delete with dependents (`delete_with`), Copy / Paste (`Clipboard`, `paste`, `remap_ids`), Parents/Children, the In Work Object on a feature. Tests: `session_tree_tests.rs` |
| `reference/`, `commands/reference.rs` | `defs` the stored definitions, `resolve` and `resolve_defs` the resolver, `axis_system`, `planes`, `curve_item`, `absolute_ref`. Geometrical sets and reference elements ([design/features.md](design/features.md) §16): `GeometricalSet`, `PointDef` / `LineDef` / `PlaneDef`, the resolver (`Resolver`, `feature_geometry`: the one way every command reads a plane, line or point feature), Insert Geometrical Set and the Point / Line / Plane dialog (`RefCommand`). Axis systems ([design/features.md](design/features.md) §18): `AxisSystemDef`, `complete_axes`, `FrameRef` / `FramePart` and `frame_geometry` (the parts of a system and the part origin's arrows as points, axes and planes, carried by `SelItem::Frame`, `Reference::Frame`, `Support::Frame`, `Revolution::axis_frame`). Drawn by `kangal-app/src/viewport/elements.rs` and (axis systems) `viewport/origin.rs`. Tests: `session_reference_tests.rs`, `app_reference_tests.rs`, `session_axis_system_and_scaling_tests.rs`, `app_axis_system_and_user_pattern_tests.rs` |
| `projection.rs`, `projection/free_edge.rs` (spline and ellipse edges), `session_projection.rs`, `commands/project_3d.rs` | Project / Intersect 3D Elements and snapping to the solid ([design/sketch-projection.md](design/sketch-projection.md)): what a 3D source gives in a sketch (`compute`), the update of linked elements (`update`, called by the sketch step of `build/`), the snap candidates and the snap-made projections (`Session::snap_hit`, `snap_ref`), Isolate, the dialog (`Project3d`). Tests: `session_projection_tests.rs`, `app_projection_tests.rs` |

#### `crates/kangal-core` — session, commands, registry

| File | Content |
|------|---------|
| `tool_search.rs` | `search_tools`: ranking and the "cannot run now" reason of the tool search; the status bar box and MCP `list_commands` only draw it ([design/tool-search.md](design/tool-search.md)) |
| `vault_bridge.rs`, `workspace_vault.rs`, `commands/vault.rs` | The session's side of the vault ([design/vault.md](design/vault.md)) |
| `session/` | **The API of the program.** Events in, state out (see §3). `mod.rs` holds the state; `queries` and `shown` what front ends read, `run` commands, `click` picks and selection, `activate` editing a feature, `sketch_events`, `tool_settings`, `dialog`, `options`, `files`, `refresh` what follows every event. Behaviour tests live in `session/tests/` in the `session_*_tests.rs` files, one per area: `session_sketch_tools_tests.rs` (value fields, snap, grid, sticky commands), `session_modify_tests.rs`, `session_profile_tests.rs`, `session_profile_drag_tests.rs`, `session_polygon_offset_tests.rs`, `session_analysis_tests.rs`, `session_revolve_tests.rs`, `session_hole_tests.rs`, `session_chamfer_tests.rs`, `session_fillet_tests.rs`, `session_transform_tests.rs`, `session_bodies_tests.rs` (bodies, In Work Object, Add / Remove / Intersect / Assemble), `session_patterns_tests.rs` (Mirror, Rectangular and Circular Pattern), `session_graphics_tests.rs` (graphic properties, Properties window), `session_tree_tests.rs` (tree operations), `session_reference_tests.rs` (geometrical sets, Point / Line / Plane), `session_projection_tests.rs` (Project / Intersect 3D Elements, snapping to the solid), `session_properties_tests.rs`, `session_tool_settings_tests.rs`, `session_feature_tests.rs`, `session_export_and_measure_tests.rs` |
| `command/` | `mod.rs` the `Command` trait; `cx` and `accepts` the context, `selection` items and filters, `field` dialog rows, `display` view settings and overlays, `requests` to the front end: `Cx` (what a command may read and change), `SelItem`, `SelFilter`, `FieldValue` (dialog rows, selection boxes), `LiveField` (values typed while drawing), `GridSettings`, `SelectionFilter`, `Display`, `TrapMode`, `ViewRequest`, `FileRequest` |
| `commands/` | One file per command family. Sketcher: `sketch.rs`, `sketch_tools.rs` (Line, Rectangle, Circle with auto-constraints), `profile.rs` (Profile), `sketch_shapes.rs` (Point, arcs, Three Point Circle, rectangles, Elongated Hole, Polygon), `modify.rs` (`replace`: swap an element for pieces of itself with its constraints; `element_at`, `ElementBox`), `corner.rs` (Corner, the 2D Chamfer), `trim.rs` (Trim, Quick Trim, Break), `transform.rs` (Mirror, Symmetry, Translate, Rotate, Scale, Offset), `constraint.rs` (dialog, quick Constraint, Contact, dimension edit), `sketch_grid.rs` (Grid Options), `sketch_status.rs` (Sketch Solving Status), `sketch_analysis.rs` (Sketch Analysis). Part Design: `pad.rs` (Pad, Pocket), `shaft.rs` (Shaft, Groove), `hole.rs`, `chamfer.rs` and `fillet.rs` (3D Chamfer, Edge Fillet: `impl DressUp`; the shared dialog and Object(s) box are `dress_up_command.rs`), `feature.rs` (what every feature dialog shares: `Outcome`, the note row, `commit`), `body_transform.rs` (Translation, Rotation, Symmetry of the body), `body.rs` (Insert Body, Define In Work Object), `boolean.rs` (Add, Remove, Intersect, Assemble), `pattern.rs` (Mirror, Rectangular Pattern, Circular Pattern). Surface Design: `wireframe/` (the wireframe features, extracts, operations and moves: `tool`, `boxes`, `result`, `dialog`). Everywhere: `measure.rs` (Measure), `export.rs` (File > Export), `properties.rs` (File > Properties, read only), `object_properties.rs` (Edit > Properties: name, colour, transparency, line properties of the selection) |
| `registry.rs`, `modules/` | The registry ([design/registry.md](design/registry.md), [ADR-0007](adr/0007-plugin-boundary.md)): every module (`modules/<name>.rs`, listed once in `modules::BUILTIN`) registers its commands (factory, workbench, default shortcut), ribbon groups, items, families, menus, strings (`TEXT`), help table and feature hooks; built once, immutable, checked (`Registry::problems`, a debug build panics); `registry::install` adds modules that are not built in (tests: `tests/registry_module.rs`) |
| `workbench.rs` | The types of the tables (`Toolbar`, `Family`, `Item`, `Workbench`, `CommandInfo`, `TreeMenuEntry`) and the accessors front ends read: `commands()`, `command_info`, `workbench`, `quick_access`, `ribbon_end` (SELECT, FILTER), `navigation`, `view_bar`, the menus (`file_commands`, …). Front ends build their UI from these |
| `help.rs`, `help/*.rs` | The tool library: one entry per command (how to use it, and how it is defined in code), one table per module (`help/<module>.rs`, registered by the module). Read by the GUI (F2), MCP `get_tool_help` and the generated [TOOLS.md](TOOLS.md) |
| `ribbon.rs` | Which commands a ribbon group shows large (`defaults()`: the `large` items each group registers; `RibbonPins`): a user preference modelled in the core |
| `toolbar_layout.rs` | Where the toolbars are: docks (ribbon, bottom bar, left, right, floating), order, hidden docks, defaults, moving, reset, stored form (`ToolbarLayout`, inside `RibbonPins`); `Session::{toolbar_docks, move_toolbar, set_toolbar_shown, set_dock_shown, reset_toolbar_layout}` |
| `session_update.rs` | The session's side of the update: `rebuild`, manual update (`defer_update`, `needs_update`, `to_update`), the count of features run, Update Diagnosis (when it opens, its rows, Edit / Delete / Deactivate / Close). Tests: `session_update_tests.rs` (randomised equivalence with a full build, counting, the bound, the diagnosis rules) |
| `options/` | Settings in three layers (built in, administrator, user), one `Row` each, declared by the module that uses it with `r.settings(ROWS)` and read with `cx.options`; the Options window draws them ([design/options.md](design/options.md)) |
| `view_settings/`, `named_views.rs` | What the view draws and how: section, light, camera, accuracy, styles; views kept by name ([design/view-display.md](design/view-display.md)) |
| `selecting/` | Trap shapes and rules, search with conditions, sets, neighbours of what is picked ([design/selection.md](design/selection.md)) |
| `interface/` | Themes, sizes, panes and the layout the user makes ([design/interface-customize.md](design/interface-customize.md)) |
| `session/more.rs` | The closed **More** section of a dialog: remembered per command, open by itself when a refinement is used |
| `workspace.rs` | The open documents ([design/workspace.md](design/workspace.md)): `Workspace` (a `Session` per document, the active one, dereferences to it; New, Open, Close, Exit, Window cycling; file requests per document; `with_document` for MCP), the shared values handed to the active session (`hand_over`), the stand-in without a document. Tests: `workspace_tests.rs` |
| `messages.rs`, `workspace_messages.rs` | The list of messages of a run, and what fills it ([design/messages.md](design/messages.md)) |
| `asm_journal.rs`, `workspace_journal.rs`, `workspace_linked_undo.rs` | A product's changes as journal steps and their replay; undo steps taken in two documents at once ([design/assembly.md](design/assembly.md) "Undo and journal") |
| `recovery.rs` | Recovery after a crash ([design/recovery.md](design/recovery.md)): `Record` (snapshot + journal steps, JSON lines), `RecoveryStore` (blobs by key; `MemoryRecoveryStore`), `Recovery::sync` (writes the records of unsaved work: whole on a new snapshot, appended per step), `Keeper` (store + tracker, shared with MCP), `Workspace::restore_document`. Tests: `recovery_tests.rs` |

### `crates/kangal-vault` — version and revision core (no I/O)

Store trait, items, locks, revision labels, release rule, history, compare and
where-used: [design/vault.md](design/vault.md).

### `crates/kangal-mcp` — MCP server for AI agents (depends on `kangal-core`, `kangal-commands`, `serde_json`)

| File | Content |
|------|---------|
| `lib.rs` | `Handler` (`handle` / `handle_message(&mut Session, &str)`: does not own the session; the GUI hosts it) and `Server` (owns one, for headless use) |
| `tools/` | The MCP tool definitions (+ `screenshot` when hosted in the GUI) and their translation into `Session` events: `schema.rs`, `defs_*.rs` (definitions by family), `calls_*.rs` (calls by family), `exports.rs` (`export_file`: which formats each kind of document has, and the command that writes each), `arguments.rs`, `replies.rs`, `documents.rs` |
| `state/` | Session state as JSON: `labels.rs` (names), `tree.rs` with `rows_part_design.rs`, `rows_surface.rs`, `rows_model.rs`, `rows_other.rs` (tree rows), `elements.rs`, `solid.rs`, `subs.rs`, `sketch.rs`, `dialog.rs`, `application.rs` (the whole state, commands), `summary.rs` (before / after `Snapshot` diff for change summaries) |
| `render.rs`, `shade.rs`, `sheet_picture.rs` | SVG wireframe `render`; the shaded PNG and the PNG of a drawing sheet of `render_shaded` |
| `replacing.rs` | Writing where a file is already: the argument `overwrite`, one for all tools ([design/mcp.md](design/mcp.md)); which files another version made says `kangal-core/src/file_version.rs`; tests in the file |
| `disk.rs` | Desktop files that are not lost ([design/recovery.md](design/recovery.md)): `user_dir`, `write_atomic`, `save_file` (atomic save with a `.bak` of the old file), `FileRecoveryStore` (records as files in `recovery/`); tests in the file |
| `vault_store.rs`, `vault_tools.rs` | The folder store of a vault and the `vault_*` tools |
| `storage.rs`, `transport.rs`, `http.rs`, `mailbox.rs`, `base64.rs`, `headless.rs` | Files, stdio framing, Streamable HTTP server (local only), hand-over to the thread that owns the session, the start without a window |

Design: [design/mcp.md](design/mcp.md). A tool is a thin wrapper: never model here.

### `crates/kangal-app` — egui application (`openkangal` binary, desktop and web)

| File | Content |
|------|---------|
| `app/` | Window shell built from the core tables, one ribbon ([ADR-0006](adr/0006-window-layout.md)). `mod.rs` (the `App`), `startup.rs`, `frame_loop.rs` (frame, shortcuts, remote), `ribbon.rs`, `ribbon_buttons.rs`, `menus.rs`, `tree.rs`, `files_io.rs` (file requests, messages); GUI behaviour tests (`egui_kittest`) in `tests/`; `test_modules.rs` declares the `app_*_tests.rs` modules |
| `viewport/` | The 3D view. `mod.rs`: types, palette, view state. `camera.rs`, `framing.rs` (fit, view requests, view memory, animation), `navigation.rs` (mouse scheme, rotation disc), `frame.rs` (one frame: input and layers), `picking.rs`, `trap.rs`, `handles.rs`, `occlusion.rs`, `overlays.rs`, `paint_cpu.rs`, `paint_gpu.rs`, `sketcher.rs` (sketch drag), `compass.rs`, `origin.rs`, `elements.rs`, `comb.rs`; tests in `tests/` |
| `viewport/sketcher.rs` | The sketch being edited: points, constraint symbols, dimension layout, picking of symbols / points / curves / axes |
| `viewport/compass.rs` | The compass |
| `viewport/origin.rs` | The origin: arrows X, Y, Z (screen sized, compass colours, pickable as the part's axes), the plane corner patches / squares, the faint fill and the letters ([design/renderer.md](design/renderer.md) §8); axis systems drawn the same way, smaller, and the picking of their origin, axes and plane patches (`pick_frame`, features.md §18) |
| `gpu.rs`, `scene.wgsl`, `blit.wgsl` | wgpu renderer ([design/renderer.md](design/renderer.md)) and its benchmark |
| `icons/` | Every ribbon, quick access and navigation icon, drawn in code (original artwork): `icons/<module>.rs` per core module registers its drawings (`r.icon(id, draw)`), `icons/mod.rs` has the pen, the set (`icons::BUILTIN`) and `icons::check()` (called in `App::new`: a debug build stops when a toolbar command has no icon or an icon names no command) |
| `tree_icons.rs` | The small icon before each specification tree row: a kind's registered tree icon (`registry::FeatureHooks`, mostly its command's icon) at tree size, own drawings for part / body / plane, a neutral dot for an unknown kind, the state marks |
| `files.rs` | File dialogs per platform behind `FileIo`; `MemoryFiles` for tests |
| `app_snapshots/` | Screenshot tests and the layout benchmark: helpers in `mod.rs`, one file per area |
| `app_*_tests.rs` | GUI click tests per area (`egui_kittest`), beside the ones in `app/tests/`: `app_analysis_tests.rs`, `app_chamfer_tests.rs`, `app_fillet_tests.rs`, `app_graphics_tests.rs`, `app_hole_tests.rs`, `app_measure_tests.rs`, `app_modify_tests.rs`, `app_pocket_tests.rs`, `app_profile_tests.rs`, `app_profile_options_tests.rs`, `app_properties_tests.rs`, `app_ribbon_family_tests.rs`, `app_ribbon_pins_tests.rs`, `app_shaft_tests.rs`, `app_tool_search_tests.rs`, `app_tool_settings_tests.rs`, `app_transform_tests.rs`, `app_update_tests.rs`, `app_tree_ops_tests.rs` |
| `ribbon_plan.rs`, `ribbon_menu.rs` | Pure layout of the ribbon (fewer large buttons, one, names only, overflow menu) and of rows / columns of toolbars (`plan_strip`: whole toolbars, the rest in an overflow menu); group menus with the pin check boxes |
| `toolbar_dock.rs` | The bottom bar, side docks and floating toolbars, dragging toolbars between docks (drop highlight, `drop_target`), View > Toolbars |
| `tool_library.rs`, `prefs.rs`, `prefs_file.rs` | The F2 tool library window; preference storage per platform (file on desktop, local storage on the web). A damaged file is kept as `preferences.damaged.json` and told; tests in `prefs_file.rs` |
| `value_bar.rs` | The value bar of the running sketch tool (draws `Session::live_fields`, no tool-specific code) |
| `tool_search.rs` | The tool search box of the status bar (draws `Session::search_tools`; Ctrl+K). Design: [design/tool-search.md](design/tool-search.md) |
| `colour_picker.rs` | The colour picker: the cell of a `FieldValue::Colour` row in any dialog (HSV square, hue bar, RGB and hex fields, standard and last used colours, Default) (C9) |
| `update_diagnosis.rs` | Tools > Update Diagnosis: the window over `Session::diagnosis_rows` (rows, Edit..., Delete, Deactivate, Close) |
| `parents_children.rs` | The Parents/Children window over `Session::parents_children` (boxes and lines; a double-click recentres) |
| `messages_ui/`, `app_messages_tests.rs` | The bell at the right end of the menus, the panel of messages, and what floats over the view for some seconds ([design/messages.md](design/messages.md)) |
| `workspace_ui.rs`, `app_workspace_tests.rs` | The Window menu (open documents, Next / Previous Document) and the camera and tree state each document keeps while another is shown (`DocumentViews`, `Viewport::memory` / `show_document`) ([design/workspace.md](design/workspace.md)) |
| `recovery_ui.rs`, `app_recovery_tests.rs` | Recovery in the window ([design/recovery.md](design/recovery.md)): the platform store (files on the desktop, local storage on the web), records written after each frame, the start-up dialog (Recover / Discard / Later) |
| `formula_cell.rs`, `tree_params.rs`, `app_params_tests.rs` | A12: the value cell of every dialog and settings row (display units, the f(x) button and formula line, a formula-driven row shown with its value); the Parameters and Relations nodes of the tree |
| `tool_settings.rs` | The settings window of the running tool (draws `Session::tool_settings`: mode row, settings rows, closed More section; no tool-specific code). Design: [design/tool-settings.md](design/tool-settings.md) |
| `remote.rs`, `app_remote.rs` | MCP port of the running window (`--mcp-port`): mailbox served in `App::logic` / `root`, screenshot PNG, status bar; tests of the queue path |

### `crates/kangal-update` — the program takes a newer version of itself (depends on `kangal-name`, `kangal-packed`, `ring`)

| File | Content |
|------|---------|
| `key.rs`, `list.rs`, `address.rs` | The public key of the project, the signed list, the addresses a package may come from |
| `fetch.rs`, `package.rs`, `work.rs` | Fetching with progress, what a package may hold, both on a thread of their own |
| `place.rs`, `swap.rs`, `start.rs` | The folder beside the program, the exchange with its way back, the start of the new program |
| `hold.rs`, `moving.rs` | One program at a time has an update beside it; the list that makes an exchange whole after a power cut |
| `make.rs`, `examples/sign_update.rs` | What the owner signs a release with (§9) |

Design: [design/site.md](design/site.md#the-update). The link is `kangal-net/src/files.rs`, the buttons `kangal-app/src/site/update.rs`.

### `crates/kangal-volmesh` — tetrahedral mesher of B-rep solids (depends on `kangal-geom`, `kangal-field`, `robust`)

`mesh_solid(&Solid, &MeshOptions)` gives an `kangal-field` mesh (Tet4 or Tet10)
with node, element and side sets per B-rep face and edge. Design:
[design/simulation-core.md](design/simulation-core.md). Tests:
`cargo test --release -p kangal-volmesh` (parts and end-to-end solves).

| File | Content |
|------|---------|
| `lib.rs` | `MeshOptions`, `Order`, `NodeOn`, `MeshStats`, `VolumeMesh`, `MeshError`, `mesh_solid` |
| `mesher.rs` | Construction state (`Mesher`), size sources from the B-rep, stage order and timings |
| `size.rs` | Size field with growth, curvature size, principal curvature of a surface |
| `skin.rs` | Surface mesh: build from the kernel triangulation, split on curves and surfaces, Delaunay flips |
| `delaunay.rs` | Incremental Delaunay core: walk, cavity, star, edge and face lookup |
| `predicates.rs` | Exact orientation and in-sphere signs, circumcentres, dihedral angles |
| `recovery.rs` | Tetrahedralisation of the skin, conforming boundary recovery, inside/outside classification |
| `refine.rs` | Delaunay refinement and encroachment |
| `improve.rs` | Smoothing and 2-3 / 3-2 flips |
| `quality.rs` | Volume (curved Tet10 included), Jacobian ratio, angle statistics |
| `controls.rs`, `divisions.rs`, `sources.rs` | Sizes on edges, vertices, regions and points; edges with a number of divisions; their sources in the size field |
| `thickness.rs`, `proximity.rs` | Wall and gap thickness by rays with a report; sizes for a number of elements across |
| `quality_limits.rs`, `quality_report.rs`, `mesh_view.rs` | Limits with their reasons, the verdict, the picture of a mesh with a cut |
| `cavity.rs`, `flips.rs`, `smooth.rs`, `untangle.rs`, `failure.rs` | Parts of the improvement pass; what failed, where and at which stage |
| `curved.rs` | Tet10 mid nodes on the exact curve or surface, untangling |
| `output.rs` | The `kangal-field` mesh, named sets, statistics |
| `*_tests.rs` | Unit tests beside `delaunay`, `predicates`, `quality`, `size` |
| `tests/parts.rs`, `tests/fe.rs`, `tests/common/` | Bracket, shaft, box meshes; cantilever and bracket solves with `kangal-fe`; part builders and mesh checks |

## 3. How the program works

### Session: events in, state out

A front end holds one `Session` and calls:

| Event | Method |
|-------|--------|
| Start a command (button, menu, shortcut) | `run(id)`; `enabled(id)`, `checked(id)` for its state |
| End a Profile (double-click in the view) | `double_click()` |
| Options of the running command (Profile modes) | `run(id)` with a `workbench::TOOL_OPTIONS` id; `checked(id)` |
| Press and drag while a command runs (Profile tangent arc) | `command_drag_start(p, tol)`, `hover`, `command_drag_end(p, tol)` |
| Options of the running command, for display | `options()` |
| A button or a list row inside a dialog | `set_field(key, Button / List)` (`press(key)`); rows with `list_rows(key)`, `list_row_text` |
| Double-click a command button | `run_sticky(id)`: the command starts again when it finishes, until Esc or another command; `sticky()` |
| Type a value while drawing | `live_fields()`; `set_live(key, value)` locks it, `None` releases it |
| Click an object in the tree or the 3D view | `click(feature)`, `click_sub(feature, SubRef)`, `click_empty()` |
| Double-click | `activate(feature)`, `edit_constraint(id)` |
| In the Sketcher | `point(p, tol)`, `hover(p, tol)`, `click_element`, `click_point`, `click_constraint`, `drag_start` / `drag` / `drag_label` / `drag_end` |
| Dialog | `set_field(key, value)`, `ok()`, `cancel()` |
| Trap selection | `select_trapped(items, additive)` |
| Files and messages | `opened`, `saved`, `file_failed`, `file_cancelled`, `answer`, `dismiss_notice` |

and reads: `prompt()`, `dialog()`, `request()`, `active_id()`, `cx` (document,
selection, build result, workbench, display settings, requests to the front end),
`preview`, `rubber()`, `dimension_preview()`, `sketch_solved`, `error`, `notice`,
`confirm`, `pickable(item)`, `pick_name(pick)`.

Requests **to** the front end are taken from `cx`: `view_request` (camera),
`file_request` (storage is platform specific), `tree_focus`.

After every event `Session::refresh` re-validates the selection, solves the sketch
being edited, rebuilds the model (`build::build`) and recomputes the preview.

### Commands

A command is a small state machine implementing `Command` (`command/mod.rs`):

- `begin(cx)` — read the current selection once when the command starts (never an
  error for an empty selection).
- `request()` — what it waits for now: `pick` (with a `SelFilter`), `point`, `dialog`.
- `prompt()` — i18n key of the status bar text for the current state.
- `fields()` / `set_field()` — dialog rows: `Length`, `Angle`, `Bool`, `Slot`
  (a selection box; the active box takes the next pick).
- `pick(cx, item)` / `point(cx, p)` / `hover(p)` — input.
- `rubber()` / `preview(cx)` / `dimension_preview()` — temporary geometry.
- `ok(cx)` — validate, `cx.doc.checkpoint()` (one undo step), change the document,
  return `Flow::Finish`, or `Err(i18n key)`.

Commands that only switch a setting (view modes, selection filters, trap mode,
element type) are handled in `Session::run` before the running command is cancelled
and report their state through `Session::checked`.

### Document, update and names

`Document` is an ordered list of `Feature`s (planes, then each body with its features: sketches, pads, pockets, shafts, grooves, holes, chamfers, edge fillets, translations, rotations, symmetries, and the boolean features Add, Remove, Intersect, Assemble; design/features.md §12).
Undo is a snapshot of `DocState` (`checkpoint()` before every change). `build()`
applies features in order to the kernel and produces a `Shape` per solid feature
(solid, mesh, face names, pick index) and an error key for every feature that failed.

Anything that refers to a face, edge or vertex stores its **topological name**
(`naming.rs`), never an index, and resolves it again on every update.

### Sketches

Elements own their geometry (a line its two ends, a circle its centre and radius).
Corners are **coincidence constraints**, not shared points. Every element has a role
(`Standard` = profile, `Construction`, `Axis`). Constraints refer to geometry by
`Ref { geom, part }` and remember the branch they were created on (`side`,
`reversed`, `ccw`), so solutions never flip. `constrain::solve` writes geometry
back only when all constraints can be met.

### The view

`Viewport::show` handles navigation and events, then draws: background, grid (in the
Sketcher), the scene (wgpu, or the egui painter when no GPU device exists), overlays
(selection outlines, pre-highlight, sketch points and symbols, trap, rotation disc,
compass). Vertex buffers are rebuilt only when `Session::generation`, the selection
or the view mode change. Everything the GPU draws must be inside
`Viewport::depth_range`.

## 4. Recipes

A tool that takes typed values while drawing implements `Command::live_fields`
and `set_live`; the value bar and the MCP tool `set_value_field` then work with no
front-end code.

A command that depends on where the user clicked (Trim, Quick Trim, Break) takes
`Request { point: true }` and finds the curve with `modify::element_at`
(`Cx::pick_tol` is how far a click may be from a curve); one that works on a set
of elements opens a dialog with an `ElementBox` slot. Their tests are in
`session_modify_tests.rs` (helpers `rectangle`, `assert_consistent`) and
`kangal-app/src/app_modify_tests.rs`.

Dialog rows beyond values and selection boxes: `FieldValue::Choice` (one of a
fixed list), `List` (rows to choose from) and `Button` (with the `Command` hooks
`sync`, `press`, `rows`, `select_row`), `Reading` / `ReadingPoint` (read-only
measured values with a unit; `~` marks an approximate one). A command that draws over the view (Measure Between's closest points)
returns a `command::Overlay` from `Command::overlay`; the app draws
`Session::overlay` and MCP reports it as `state.overlay`. A family may be shared
by groups of several workbenches (Measure). A feature dialog can
explain a refusal with `Info` / `Count` rows and a `Button`, and hand over to
another command with `Cx.follow_up` (Pad → Sketch Analysis). `FileIo` and the
MCP `Storage` also write bytes (`FileRequest::Export`); an agent names the
place with the `path` of `set_field`, `ok` or `run_command`. A file that is a
whole document in another format also gets a row in `DOCUMENTS` of
`kangal-mcp/src/tools/exports.rs`.

### Add an interactive command

Example: `Pocket`.

A new Part Design feature tool starts with the generator, which writes steps 2
to 6 (and the format bump, the count tests, `docs/TOOLS.md`) as a skeleton
that compiles and passes its tests, its geometry a TODO that fails with
`err_<id>_not_built`:

```bash
cargo xtask new-tool draft_angle --name "Draft Angle" --title "Draft Definition" \
    --angle angle=5 --faces faces --element neutral
```

It prints what is left (geometry, checks, Turkish rows marked `TODO-TR`,
icon drawing, help text, tests, the sample file); options in `cargo xtask
help` and [patterns/core.md](patterns/core.md) (Scaffolding a feature tool).
A format change alone: `cargo xtask format-bump --title .. --change ..`.

1. **Kernel:** the operation in `kangal-kernel`, with tests (closed solid, Euler
   characteristic, volume).
2. **Feature:** `FeatureKind::Pocket` in `doc/feature_kind.rs`, its data in the file of its family in `doc/`; teach `users_of`, `deletable`,
   `tree`; build it in `build/apply.rs` with face names (`naming.rs`).
3. **Command:** a command in `crates/kangal-cmd-<workbench>/src/commands/` (Pocket shares `pad.rs`) implementing `Command`; dialog with `Slot`
   fields for its inputs; its line in the crate's `edit_feature.rs` opens it on a double-click.
4. **Register it** in the module of its area, `crates/kangal-cmd-<workbench>/src/modules/<area>.rs`
   (here `part_design.rs`); nothing else is a table any more
   ([design/registry.md](design/registry.md)):
   - `r.command(Cmd::new("pocket").on(PD).create(|_| Box::new(PadCommand::pocket())))`
     (a default shortcut with `.shortcut("Ctrl+…")`; `.order(n)` only to place it
     among the built-in commands, else it comes last).
   - Its ribbon place: `r.item("tb_sketch_based", 20, "pocket")` in an existing
     group, or a new group with `r.group(Group { name, place, order, large })`. A
     command that is a variant of another goes into that tool's family
     (`r.family(group, Family { .. })`, one button; a mode family, `r.mode_family`,
     has no flyout, its variants are chosen in the tool's window,
     [design/tool-settings.md](design/tool-settings.md)); a toggle is a
     `r.palette_item`. The large buttons are the group's `large` (at most
     `MAX_LARGE` = 4 items, a family counts once), else its first items; users
     change them in the group menu. The real Sketcher ribbon must show every
     default large button at 1280 points (GUI test
     `every_sketcher_group_shows_icons_at_1280_with_the_defaults`). Menus:
     `r.menu(Menu::File, order, id)`; the tree's contextual menu: `r.tree_menu`.
   - A new feature kind's hooks: `r.feature(FeatureHooks { kind, command, tree_icon })`.
   - A new area is one new file in `modules/` and one line in `modules::BUILTIN` (`kangal-commands`).
5. **Text:** every key in the module's `TEXT` table (`(key, English, Turkish)`:
   `<id>` = name, `<id>_title` = dialog title, prompts, field labels, errors; a
   new group needs its capitalised name). New keys get both languages.
6. **Icon:** a drawing in `crates/kangal-app/src/icons/<area>.rs` and its
   `r.icon(id, draw)` line (a new area: a new file and a line in
   `icons::BUILTIN`), original artwork.
   **Tool library:** a `ToolHelp` for the command in the module's help table,
   `crates/kangal-cmd-<workbench>/src/help/<area>.rs` (a new module registers its own table
   with `r.help(..)`), in English (`help::en(..)`): summary, when to use it, steps
   (both flows), options and values, what it creates, shortcuts, tips; `Dev` with
   the Rust type, real file paths, Session events, data, kernel operation, tests
   as `path.rs::test_name`, design notes. Then
   `UPDATE_TOOLS_MD=1 cargo test -p kangal-commands tools_md`. Tests fail with a message
   saying what to add when the entry is missing or names a missing file or test;
   the registry's checks (`registry::tests`) say what a module forgot.
7. **Tests:** in `session_<area>_tests.rs` (listed in `kangal-commands/tests/<workbench>/main.rs`): both flows, errors, undo / redo, save / open. A GUI
   click test in `app/tests/` if the GUI gained a behaviour; a screenshot if it gained
   a look.
8. **Records:** a line in `CHANGELOG.md`; the point leaves `docs/BACKLOG.md`.

A new command needs no change in `kangal-mcp` (`run_command` takes any id, and
`list_commands`, the search and `get_tool_help` read the registry:
`kangal-mcp/tests/registry_module.rs`). A new
`FieldValue` or `Session` event does: add matching handling in `kangal-mcp`
(`state/` for output, `tools/` for input).

You should not need to edit `app/` for a new command. If you do, the shared
mechanism is missing something: extend the mechanism (a new `FieldValue`, a new
request), never add command-specific GUI code.

### Add a sketch constraint kind

1. `ConstraintKind` variant in `sketch.rs` (+ `refs()`, `value()` if a dimension).
2. Equations in `constrain/equations.rs` (`equations`); branch in `on_current_branch`;
   `measure` for dimensions. If no existing `kangal_solve::Kind` fits, add one in
   `kangal-solve/src/equation.rs` **with its analytic gradient in the finite-difference
   test**.
3. Offer it: `applicable` (dialog), `quick` / `contact` in `commands/constraint/pick.rs`.
4. Symbol: `glyph` (and `dimension_layout`) in `viewport/sketcher.rs`.
5. Tests: a case in `constrain/tests/kinds.rs` `every_constraint_kind_is_satisfied_after_solving`.

### Add a sketch element type (arc, ellipse, …)

`kangal_kernel::profile::Curve2` variant → loops and regions (`profile.rs`) → prism
side faces and tags (`prism.rs`) → tessellation (`tess.rs`) → unknowns and point /
line / circle accessors in `constrain/model.rs` (`Model`) → `Ref` parts in `sketch.rs` →
snap targets → drawing and picking (`entity_segments` in `viewport/paint_cpu.rs`, points in
`viewport/sketcher.rs`) → a tool in `commands/sketch_tools.rs`.

### Change the file format

Describe the change in `format/types/`, regenerate the specification and the schema
(`UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format::`), then run
`cargo xtask format-bump`: files of the version before are refused from then on. Add a part
that uses the change to `kangal-core/tests/samples/` with its expected summary. A reader must
keep fields it does not know. A field that may be absent can instead be `#[serde(default)]`
without a new version, when a program that does not know it may ignore it.

### Add a setting that is not a document change

A toggle or a choice (like view modes): a field in `Cx`, `checked` / `apply`
handling in `Session::run` and `Session::checked`, the commands registered by
their module (without a factory: the session handles them). Tools > Options rows
are still one typed table (`options.rs`, `commands/options.rs`).

## 5. Tests: where and how

| Kind | Where | Notes |
|------|-------|-------|
| Kernel / solver unit tests | next to the code, `kangal-solve/tests/corpus.rs` | Topology and measure; generated families; no NaN on degenerate input |
| Behaviour (headless) | `kangal-commands/tests/<area>/` | Drive `Session` like a user; helpers `sketch_rectangle`, `padded`, `constraint_dialog`, `elements`, `line_ends` |
| GUI clicks | `kangal-app/src/app/tests/` and `app_*_tests.rs` | `harness()`, `harness_sized(files, size)`, `press(label)`, `click_at(pos)`, `drag(from, to)`, `on_xy(x, y)`, `nodes()` (label, role, rect of every widget), `Viewport::screen_of`, `symbol_position`. Buttons are found by the command's name; a group menu's entries exist only while it is open |
| MCP | `kangal-mcp/tests/{protocol,tools,stdio,http}.rs`, `kangal-app/src/app_remote.rs` | Protocol; an agent driving every flow through tool calls only; the spawned `openkangal-mcp` binary; HTTP over a real socket; the window driven through the mailbox, turn taking with clicks |
| Screenshots | `kangal-app/src/app_snapshots/` | `snap(&mut h, name)`; serialised by the `gpu()` mutex |
| Benchmarks | ignored tests | Results recorded in design notes |

All rules: [rules/tests.md](rules/tests.md). In short: every bug found gets a regression test; a test must fail for the right
reason (check geometry, not just "no panic"); tests that draw with the mouse compare
loosely, tests that drive `Session` compare exactly.

## 6. Known gaps and debts

The open work is listed by subject in [BACKLOG.md](BACKLOG.md). What a newcomer should
know beforehand:

- **Large files.** The files over 1 500 lines are listed in
  `xtask/src/file_size_tests.rs`; the test there fails when one grows or a new one
  appears. Split them when next touched heavily.
- **The name** stands once, in `crates/kangal-name`; code reads names, endings, variables
  and addresses from there. `xtask/src/old_name_tests.rs` fails when the name the
  program had before comes back in a text or a file name.
- **Kernel:** booleans refuse near-tangent marched intersections and cuts with a gap
  below about 10 x LINEAR; chamfer and fillet refuse several corners and edge kinds
  by name (see their notes).
- **Painter fallback** (no GPU) draws hidden edges approximately.
- **No checks on a server:** everything of §1 is run by hand on one computer, on
  Windows; the other systems are built from the same code but not tested.
- **MCP over a network:** a token and a rate limit, no encryption
  ([design/mcp.md](design/mcp.md), Security).

## 7. Git and working in parallel

- One branch for each piece of work. `main` always builds and passes its tests.
- Commit messages: `area: what was done` (`kernel`, `core`, `app`, `io`, `mcp`, `docs`,
  `test`), imperative mood.
- The tables of commands, help and icons are per module (`modules/<area>.rs`,
  `help/<area>.rs`, `kangal-app/src/icons/<area>.rs`), so two pieces of work conflict only when
  they are in the same area. Add at the **end** of a table or section, in one block.
- Kernel (`kangal-kernel`), solver (`kangal-solve`) and the MCP server (`kangal-mcp`) are independent
  of the window and can go on in parallel.
- A report of "done" is not proof: whoever merges runs the checks of §1 again and looks at
  changed screenshots.

## 8. When a change is done

- The behaviour is complete: prompt, selection filter, fields of the
  dialog, double-click to edit.
- A kernel operation has unit tests of its topology (closed, Euler characteristic) and its
  measure (volume, area or length).
- A command has `Session` tests of both flows: command → selection and selection → command.
- New behaviour of the window has a click test, a new look a screenshot.
- It survives undo and redo, and saving and opening.
- Its texts are in the module's table, its help in the tool library.
- No code of a single command was added to the window.

## 9. The key of the updates

Only for the owner. The program takes a newer version of itself only when the list of its
packages is signed with a key that the owner alone holds ([design](design/site.md#the-update)).
A program built without a public key (`PUBLIC` empty) opens the download page instead.

**Once: make the key.**

1. Build the tool first, and only then plug in the memory stick for the key. A build runs programs of other people (the
   build scripts and macros of the crates); none of them is to find the key. So never `cargo run` while the stick is in.

   ```bash
   cargo build --release -p kangal-update --example sign_update
   ```

   Then plug in the stick (`<stick>` stands for its place, which is never in the repository) and run the finished program:

   ```bash
   target/release/examples/sign_update new-key <stick>/openkangal-update.key
   ```

2. It prints 64 signs, the public key. Put them between the quotation marks of `PUBLIC` in
   `crates/kangal-update/src/key.rs` and commit that. This half may be seen by everybody.
3. Copy the file `openkangal-update.key` to a second place that is not this computer. Do not mail it, do not put it on the site, on
   GitHub or into a folder that is copied to a cloud. Whoever has it can give a program to everybody. The file has no password of its own.

**For each release**, after the packages are attached to the release on GitHub:

1. Build the tool as above, without the stick: it knows the public key of the source it is built from. Then plug in the stick,
   sign, and pull it out again. The version is without the `v`; name the very files that were attached:

   ```bash
   target/release/examples/sign_update sign <stick>/openkangal-update.key 0.1.2 update.json openkangal-v0.1.2-windows-x64.zip
   ```

   It looks through the packages as the program will, and refuses one the program would refuse. Packages for the update are
   `.zip` on every system, with the files at the top and no folder around them, named as in [RELEASING.md](RELEASING.md).
2. Give `update.json` to the site, which hands it out unchanged at `/api/v1/update`. Do this before the site tells of the
   new version.
3. Try it: start the version before, press *Update Now* behind the bell, then *Restart Now*.

**If the key is lost**, make a new one and release a version with it. The programs out there know only the old one, so
their button fails and tells the person to take the package from the page; from then on it works again.
**If somebody else has it**, do the same at once and tell the users with a notice of security.
The first version with a key can only be updated *from*; versions before it open the page.
