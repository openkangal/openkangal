# Architecture

OpenKangal is a multi-platform CAD program written in Rust that follows the usual way of large CAD programs. The look is modern; **the behaviour is the usual one of large CAD programs**.

## 1. Decisions

| # | Decision | Record |
|---|----------|--------|
| D1 | Rust, one workspace | — |
| D2 | Our own B-rep geometry kernel (`kangal-kernel`) | [ADR-0001](adr/0001-own-kernel.md) |
| D3 | GUI in egui / eframe; the same code builds for desktop and web | [ADR-0002](adr/0002-egui.md) |
| D4 | Front ends report events to a `Session` and draw its state | [ADR-0003](adr/0003-session-events.md) |
| D5 | AGPL-3.0-or-later with dual-licensing rights kept by the project; permissive dependencies only | [ADR-0004](adr/0004-licence.md) |
| D6 | The 3D view renders with wgpu (offscreen depth + MSAA target); painter fallback | [design/renderer.md](design/renderer.md), [ADR-0005](adr/0005-painter-renderer.md) |
| D8 | Web (wasm), AI agents (MCP), Assembly, Drafting and STEP / IGES are designed for from the start | [VISION.md](VISION.md) |
| D9 | One ribbon (menus and quick access, one ribbon of command groups, a navigation bar over the view); the usual behaviour of large CAD programs | [ADR-0006](adr/0006-window-layout.md) |
| D10 | Tools register themselves: modules fill one immutable registry at start-up (commands, ribbon, strings, help, feature hooks; icons in the front end); the ground of the plugin API | [ADR-0007](adr/0007-plugin-boundary.md), [design/registry.md](design/registry.md) |
| D11 | Versions: one number for tools and people; the last place for repairs and small features, the middle one for a new field of work or another file format, the first one for a great change; the first release is `v0.1.1`; the file format number is its own counter | [ADR-0008](adr/0008-versioning.md) |
| D12 | Generative design comes as two workbenches: **Artisan** (node graph; one graph is one feature) and **Generative Texture** (implicit and voxel bodies, lattices, meshing). Every conversion to a mesh or B-rep is a visible parametric feature. | [design/generative.md](design/generative.md) |
| D13 | Several geometry representations live in **one document and one feature tree**. Each body carries a kind (solid, surface, later SubD cage, mesh, implicit), and each command declares the kinds it accepts. Conversions are features with a tolerance; Bake cuts the link; live links are one-way re-runs. There is no separate model-manager layer. Free-form modelling comes as the **Freeform Shape** workbench, rebuilt in our own kernel with no foreign code, text or names. | [design/freeform.md](design/freeform.md) |
| D14 | The commands are a crate of their own (`kangal-commands`) above the core; nothing in the core names a command's type | [ADR-0009](adr/0009-commands-above-the-core.md) |
| D15 | Macros are scripts in a small language of our own; plugins are folders of such scripts, no native libraries | [ADR-0010](adr/0010-scripts.md), [ADR-0011](adr/0011-plugins.md) |

## 2. Layers

```
┌──────────────────────────────────────────────────────────────┐
│ kangal-app (egui)        kangal-mcp (stdio/HTTP)    tests          │  front ends
│ draws + reports events  agent reports events   report events │
└───────────────┬───────────────┬───────────────────┬──────────┘
                │        Session API only           │
┌───────────────▼───────────────▼───────────────────▼──────────┐
│ kangal-commands          installed once at program start         │
│  commands/ : Sketch, Line, Rectangle, Circle, Pad, …          │
│  modules/  : one register() per area of tools                 │
│  help/     : the tool library's entries                       │
└───────────────────────────────┬──────────────────────────────┘
┌───────────────────────────────▼──────────────────────────────┐
│ kangal-core                                                      │
│  session   : active command, selection, workbench, prompt     │
│  command   : interactive command state machine (trait)        │
│  registry  : what the modules register (commands, ribbon, …)  │
│  workbench : workbench → toolbar → command types, accessors   │
├──────────────────────────────────────────────────────────────┤
│ kangal-model  : documents and the update                         │
│  doc       : feature list, specification tree, undo / redo    │
│  build     : applies features in order to the kernel (update) │
│  product, drawing, analysis, design_loop: the other documents │
├──────────────────────────────────────────────────────────────┤
│ kangal-sketch, kangal-drafting, kangal-exchange, kangal-base              │
│  sketches and names; drawings; foreign files; texts by key    │
└───────────────────────────────┬──────────────────────────────┘
┌───────────────────────────────▼──────────────────────────────┐
│ kangal-kernel : the operations (sweeps, dress-ups, surfaces)     │
├──────────────────────────────────────────────────────────────┤
│ kangal-geom : the base they stand on                             │
│  geom    : plane, ray, triangle mesh                          │
│  brep    : vertex / edge / face / solid, curves and surfaces  │
│  profile : closed profiles and regions from 2D curves         │
│  prism   : prism from a profile (the kernel operation of Pad) │
│  tess    : B-rep → triangle mesh (display and picking)        │
│  bvh     : picking acceleration                               │
└──────────────────────────────────────────────────────────────┘
┌──────────────────────────────────────────────────────────────┐
│ kangal-solve (used by kangal-sketch and by the assemblies)          │
│  equation : residuals with analytic gradients                 │
│  system   : substitution, components, damped Newton, diagnosis│
│  linalg   : dense QR with column pivoting                     │
└──────────────────────────────────────────────────────────────┘
```

`kangal-mcp` is a front end like the GUI: each tool reports `Session` events and reads
state; it holds no modelling logic ([design/mcp.md](design/mcp.md)).

Dependencies point one way: `kangal-app → kangal-mcp → kangal-commands →
kangal-cmd-<workbench> → kangal-core → kangal-model → {kangal-drafting, kangal-sketch,
kangal-exchange} → kangal-kernel → kangal-geom`; `kangal-solve` and `kangal-base` depend on nothing
of ours ([design/core-split.md](design/core-split.md)).

The **analyses** stand beside this column. Their engines (strength, thin parts,
impact, motion, heat, flow, sound, electric fields, electric machines, batteries,
moulding, cracks, rotors, optimisation)
work on meshes and fields (`kangal-field`) and know neither documents nor windows;
`kangal-analysis` joins them with solids; a kind of study is described in one place and
its commands are `kangal-cmd-analysis` ([design/study-kinds.md](design/study-kinds.md)).
**Macros and plugins** reach the program through the same steps as a user:
`kangal-script` is the language, `kangal-macro` the functions and the runs, `kangal-plugin`
the folders that add commands.

Front ends call `kangal_commands::install()` once at start and then talk to
`Session`; the core finds a command by its id and names no command's type
([ADR-0009](adr/0009-commands-above-the-core.md)). The application can host the MCP handler against its own session
(`--mcp-port`); it still models nothing: both front ends only report events.

## 3. The basic rule: front ends do not model

Lesson from an earlier attempt: when command dialogs and drawing tools were written by
hand in the GUI, the program *looked* right but did not *behave* right. So:

1. A front end only **reports events**: command started (`run`), object clicked
   (`click`), double-clicked (`activate`), point indicated on the plane (`point`),
   field changed (`set_field`), OK / Cancel.
2. A front end only **reads state**: prompt text (`prompt`), dialog fields (`dialog`),
   tree rows, meshes, preview, rubber-band geometry.
3. Dialogs are drawn automatically **from the field list**. No command-specific GUI
   code is written; adding a command does not touch the GUI.
4. The ribbon, quick access bar, navigation bar and menus are generated from the
   tables the modules register (`registry.rs`, read through `workbench`); the GUI
   has no hard-coded button. Buttons show icons from `kangal-app/src/icons/`
   (drawn in code, registered per module); a command without an icon falls back
   to a text button.
5. A flow does not count as working until a headless `Session` test exercises it.

## 4. Interactive command model

Every command is a state machine (`kangal_core::command::Command`):

| Member | Meaning |
|--------|---------|
| `request()` | What it waits for now: a selection (with a filter), a point on the plane, the dialog |
| `prompt()` | Key of the status bar text |
| `fields()` / `set_field()` | Dialog fields: length, angle, checkbox, selection box (slot) |
| `begin()` | Reads the selection when the command starts |
| `pick()` / `point()` / `hover()` | User input |
| `rubber()` / `preview()` / `dimension_preview()` | Rubber band (2D), preview (3D), dimension being placed |
| `ok()` | Validate and write to the document; may return an error key |

`Session` provides both flows for every command:

- **Command → selection:** the command starts, `request()` asks for a selection, a
  clicked object that passes the filter is handed to the command.
- **Selection → command:** when a command starts, the current selection is offered to
  it in order.

### Command dialogs and selection boxes

A command that needs inputs opens its definition dialog as soon as it starts, with
its settings and a **selection box** (`FieldValue::Slot`) for every input to pick.
Nothing selected is never an error: the boxes start empty (or filled from the
current selection), the active box is highlighted, a pick in the view or the tree
fills it and the next empty box becomes active; clicking a box makes it active,
clicking the active box again empties it. Only OK reports what is still missing.
Pad's Profile and Constraints Defined in Dialog Box work this way; every new command
with inputs (Pocket, Shaft, Hole, …) must too. Quick commands that need no dialog (Constraint, Contact, the sketch tools) stay quick.

## 5. Document model

- A document is an ordered **list of features**; the order is the update order. The
  specification tree is derived from it (a sketch consumed by a pad is shown under
  that pad).
- Features refer to each other by `FeatureId`; deleting removes dependents too.
- Undo / redo uses state snapshots (simple and reliable; incremental records later).
- File format: JSON (`.kpart`), with its version (a file of another version is refused) and specified in [format/kpart.md](format/kpart.md) (its field reference is generated from `kangal-model/src/format/`); documents carry a permanent id; unknown fields survive a read / write.
- Parameters and formulas ([design/parameters.md](design/parameters.md)):
  every number a feature stores is a parameter by path; user parameters and
  relations live in the document's parameter table and are applied before the
  update; display units go through one number formatter (`units.rs`).
- Besides the part there are products (`.kproduct`), drawings (`.kdraw`),
  analyses (`.kanalysis`) and design graphs, each with its own format and version number
  ([format/](format/)); they point to each other by permanent id.

## 6. Kernel (`kangal-kernel` on `kangal-geom`)

Two crates, so that a change to an operation does not compile the base again:
`kangal-geom` holds curves, surfaces, bodies and their checkers, intersection,
booleans, measuring and tessellation; `kangal-kernel` holds the operations built on
them and passes the base on (`kangal_kernel::brep` is `kangal_geom::brep`).

A real boundary representation is kept: vertices, edges with curves (line, circle,
ellipse), faces with surfaces (plane, cylinder, cone, sphere, torus) and loops of
co-edges, grouped in shells and lumps. The triangle mesh is derived from the B-rep
for display and mouse picking only.

Each body is one solid: sketch-based features add to it or remove from it with
the kernel booleans in update order; a failing boolean makes a failed feature
(marked in the tree, with a message naming the faces), never a broken solid;
names follow the boolean history ([design/features.md](design/features.md)).

Invariant: every solid a kernel operation returns passes `check_solid`
(`check.rs`): closed and manifold, loops oriented against the outward normal,
edges on their surfaces, normals pointing out of the material. Every kernel test
that builds a solid asserts it. Details: [design/kernel.md](design/kernel.md).

Faces and edges are found again after an update by names that say how they came to be:
[design/naming.md](design/naming.md).

## 7. Display

The 3D view renders through wgpu (`kangal-app/src/gpu.rs`, `scene.wgsl`, `blit.wgsl`):
solids, edges, the translucent preview, plane symbols and inactive sketches are
drawn into an offscreen target with a depth buffer and 4× multisampling, which an
egui paint callback composites into the frame. Screen-space overlays (grid, the
sketch being edited, rubber band, snap marker, compass) stay on the egui painter. The
F1 painter path is the fallback when no wgpu device exists (for example in unit
tests). Picking is done on the CPU by ray–triangle intersection and is independent
of the renderer. Details: [design/renderer.md](design/renderer.md).

## 8. Layout

Help is data: `kangal_core::help` is the single tool library, its entries registered by
the modules of the `kangal-cmd-*` crates and read by the
GUI (F2), the MCP server (`get_tool_help`) and the generated `docs/TOOLS.md`;
tests tie it to the registered commands and to the files it names. User preferences that are
not documents (the ribbon's large buttons) are modelled in the core (`ribbon.rs`)
and only stored by the front end, so agents and every front end see the same
choice. Ribbon groups hold single commands, families (variants of one tool on
one button) and a palette of toggles; a group shows at most four large items;
workbenches describe tabs of groups ([design/ribbon.md](design/ribbon.md)). Every
group is a toolbar that lives in a dock (ribbon, bottom bar, left, right,
floating); the layout is plain data in the core (`toolbar_layout.rs`), stored
with the pins per workbench, and changing it is an interface event (not
journalled). A running command may take a press-and-drag
(`Command::drag_start` / `drag_end`); front ends report drags generically and
never interpret them.

### Window ([ADR-0006](adr/0006-window-layout.md))

The window has one ribbon; everything in it is
generated from the tables the modules register (`kangal-cmd-*/src/modules/`, read
through `kangal-core/src/workbench.rs`).

```
 Start File Edit View Insert Tools | New Open Save Undo Redo      menus + quick access
 [Sketcher] | CREATE v | MODIFY v | CONSTRAINTS v | ...        [Finish Sketch]   ribbon
 +------------------------------------------------------------+
 | specification tree (floats, top left)       compass (top right) |
 |                          3D view                            |
 |            [ SELECT | FILTER | VIEW ]  bottom bar           |
 +------------------------------------------------------------+
 prompt of the active command                                    status bar
```

| Part | Table | Content |
|------|-------|---------|
| Menus | `file_commands()` (`Menu::File`), the workbench's groups (Insert), `common_toolbars()` | Text entries; every command is also in a menu |
| Quick access bar | `quick_access()` | Small icons: New, Open, Save, Undo, Redo |
| Ribbon, left | `Workbench::toolbars` | The workbench's name, then its groups: up to four large icons each (`ribbon::MAX_LARGE`), the group's name below with a down arrow; the name opens a menu of all the group's commands |
| Ribbon, right | `Workbench::finish` | The finish command (Finish Sketch) as a green button, fixed; nothing for a workbench without one |
| Bottom bar | `ribbon_end()`, `view_bar()` (`navigation()`) | By default the toolbars SELECT, FILTER and VIEW (standard views and display modes); small, semi-transparent, floating at the bottom centre of the view, inside it |
| Side docks, floating toolbars | `toolbar_layout.rs` | Any toolbar the user dragged there; side docks are one column of icons and take their room from the view |
| Tree, compass | none | Over the top left / top right of the 3D view |
| Command dialogs | none | Open at the top right of the 3D view, left of the compass |
| Status bar | none | The prompt of the active command |

A button's accessible label and tooltip are the command's name (with its shortcut);
group names are separate keys with capitalised texts (CREATE, CONSTRAINTS, ...). In a
narrow window the groups of the workbench collapse to their names first, then the
selection groups; then the groups that still do not fit move into an overflow
("more", three dots) menu that lists them as sub-menus. The workbench name, the
selection groups and the finish button always stay.

### Repository

```
crates/kangal-name     the name of the program: file endings, folders, variables, addresses (no dependencies)
crates/kangal-base     texts by key, numbers, progress, platform
crates/kangal-solve    constraint solver core (no dependencies)
crates/kangal-geom     geometry base (depends on: glam, serde)
crates/kangal-kernel   geometry operations (depends on: kangal-geom)
crates/kangal-implicit, kangal-mesh, kangal-voxel   implicit bodies, triangle meshes, voxel grids
crates/kangal-sketch, kangal-exchange, kangal-drafting   sketches, foreign files, drawings
crates/kangal-notes    notes and tolerances of parts and drawings, and their checks (depends on: kangal-sketch)
crates/kangal-standard standard parts as exact solids
crates/kangal-model    documents, their files and the update
crates/kangal-core     session, command framework, registry (depends on: kangal-model)
crates/kangal-artisan, kangal-loop   engines of the block editor and of the design graph
crates/kangal-form, kangal-generate, kangal-optimize   form finding, geometry from results, search
crates/kangal-vault    items, revisions, locks (stores are traits)
crates/kangal-cmd-*    commands, modules, tool help, one crate per workbench (depend on: kangal-cmd-base, kangal-core)
crates/kangal-commands the workbenches together; behaviour tests (depends on: kangal-cmd-*)
crates/kangal-script, kangal-macro, kangal-plugin   the script language, macros, plugins
crates/kangal-field, kangal-volmesh, kangal-midsurface, kangal-linsolve   meshes and fields, their makers, linear algebra
crates/kangal-card     large systems on the graphics card, installed into kangal-linsolve by the programs (depends on: kangal-linsolve, wgpu)
crates/kangal-limits, kangal-calibrate   how many threads a computation takes, laws of materials from tests
crates/kangal-fe, kangal-shell, kangal-impact, kangal-motion   strength: solids, thin parts, impacts, mechanisms
crates/kangal-heat, kangal-flow, kangal-sound, kangal-electro   heat, flow, sound, electric fields
crates/kangal-network, kangal-burn, kangal-bearing   circuits of pipes and machines, flames, bearings (kangal-network depends on kangal-matdata for fluids that boil)
crates/kangal-waves, kangal-surface-waves   electromagnetic waves in rooms and through ports, and on large bodies by the currents on their skins
crates/kangal-optics, kangal-particles, kangal-float   lenses, grains and splashing liquids, craft that float
crates/kangal-machine, kangal-battery, kangal-boards   electric machines in their section, cells and packs, circuit boards
crates/kangal-mould, kangal-forming, kangal-sheet, kangal-additive   moulded, formed and printed parts: what the making does to them
crates/kangal-topology, kangal-rotor, kangal-turbo, kangal-make   optimised shapes, rotors, bladed wheels, manufacturability
crates/kangal-composite, kangal-layup   laminates, plies on surfaces
crates/kangal-crack, kangal-fasten, kangal-fatigue, kangal-response   cracks, welds and bolts by rules, life, motion by modes
crates/kangal-handcalc, kangal-post, kangal-report   hand calculations, values from results, reports
crates/kangal-analysis, kangal-connect, kangal-matdata, kangal-simulation   studies on solids
crates/kangal-simjob   a computation in a process of its own
crates/kangal-remote   a job on another computer of the house: friends, the encrypted line, the jobs of others (depends on: kangal-simjob)
crates/kangal-verify   reference problems with known answers
crates/kangal-mcp      MCP server (stdio, HTTP, or hosted by the application)
crates/kangal-run      openkangal-run: computes a file from a command line (depends on: kangal-commands, kangal-mcp for its file work)
crates/kangal-net      the way to the project's site and the store of a sign-in (used by kangal-app only; its state is in kangal-core/src/site)
crates/kangal-app      egui application (desktop + web)
docs/               documentation; its index is docs/README.md
```

