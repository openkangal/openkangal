# Design note: Artisan core

The graph engine of Artisan, the block editor, and how it joins the part. The core
is deliberately small, and grows without breaking files or nodes. Names and licence
bounds are in [generative.md](generative.md).

## 1. What an Artisan feature does

A part can hold an **Artisan feature** (tree name Artisan.1). It stores a node
graph. On rebuild the graph is evaluated, and its results become things the rest of
the part can use:

- **Number outputs** become parameters of the feature, usable in formulas like any
  other parameter (for example a hole count or a length driven by the graph).
- **Point outputs** become points of the feature, which sketches and features can
  reference like datum points.
- **Geometry** on an output node becomes the feature's body (§12).

## 2. Crates

- **`kangal-artisan`** is the engine. It holds the graph model, values, data
  trees, the node registry, the executor and the JSON layers. It depends on glam
  and serde only: no kangal-core and no GUI. It builds for wasm32.
- **`kangal-model`** holds the `Artisan` `FeatureKind` and the nodes that need the
  document and the kernel (`artisan*.rs`).
- **`kangal-core`** holds the session side: commands that edit a graph, the report of
  a run, examples and the library of blocks.

The pure nodes (maths, lists, trees, points, vectors, planes) live in
`kangal-artisan`, so other front ends and tests can use them without a document.

## 3. Contracts that must not change

- **Node type id:** `"<namespace>.<name>@<version>"`, for example
  `"math.add@1"` or `"tree.graft@1"`.
  - A node's ports and behaviour are fixed per version.
  - A change makes a new version beside the old one.
  - Unknown types load as a "missing node" that keeps its data and reports an
    error. They are never dropped.
- **Ports:** each port has a stable name (not a position), a value type, and an
  access mode: item, list or tree. Input ports also carry the flags graft,
  flatten, simplify and reverse.
- **Ports of a block's own:** a type may give a block more ports than its
  definition has, from the settings of that block (`Registry::add_shaped`): a
  catalogue has an output for each column. `Registry::of(node)` gives the ports a
  block has; the fixed ones of the version are always among them. A wire to a
  port that is gone stays, and is named by a warning at the block or an error
  behind it.
- **Value types:** Number, Integer, Bool, Text, Point, Vector, Plane and Domain,
  and the geometry kinds of §12 and §20.
  - There is one fixed conversion table, for example Integer to Number,
    Point to Vector, and Text parsed into each type.
  - A failed conversion is a node warning, not a panic.
- **Data tree:** a map from paths (`{0;1}`) to item lists.
  - **Matching:** branches are paired by path, with a per-node option "by order"
    (the usual behaviour of visual programming tools). Items within a branch follow longest list by
    default, with shortest list and cross reference as options.
  - The output path rule is documented and tested, so it never drifts.
- **Graph document:** two JSON layers.
  - The semantic layer holds nodes (id, type, constant inputs, options), wires
    (from node.port to node.port) and published outputs (name, node.port).
  - The layout layer holds positions, groups and colours.
  - The semantic layer alone must be enough to evaluate. Agents and MCP edit only
    the semantic layer.
- **Output identity:** each published value is named
  (Artisan feature id, output name, tree path, index). This is what references in
  the part store; it never refers to a position in a list.

## 4. Executor

- Nodes run in topological order. Cycles are rejected when a wire is made.
- **Cache:** each node's outputs are keyed by a hash of its type id, its options,
  its constant inputs and the hashes of its upstream outputs (a Merkle key).
  - **Early cutoff:** if an output's hash is unchanged, downstream nodes are not
    re-run.
  - The cache is bounded (LRU), and its size is a setting.
- **Cancellation:** a token is checked between nodes, and in long nodes per
  iteration. A cancelled run leaves the previous results and marks the affected
  nodes Stale. It never panics, which keeps it wasm-safe.
- **State per node:** Ok, Warning(messages), Error(message), Stale or Cancelled,
  plus its last run time. The tree shows the feature as failed only if a
  published output is in error.
- **Determinism:** the same graph and inputs give bit-identical outputs, with no
  hash-map iteration order leaking into results.

## 5. The basic node set

| Group | Nodes |
|---|---|
| **Input** | number, integer, boolean, text, slider (with soft and hard ranges), part parameter (reads a parameter of the part) |
| **Maths** | add, subtract, multiply, divide, power, negate, abs, min, max, round, sin, cos, tan, atan2, expression (reuses the part formula parser `params::expr`, depth-limited), compare, and, or, not |
| **Sequences** | series, range, domain, remap |
| **Lists** | list item, list length, reverse, shift, sort, cull pattern, dispatch |
| **Trees** | graft, flatten, simplify, explode tree, tree branch |
| **Vectors** | construct point, deconstruct point, vector two points, unit vector, amplitude, cross, dot, plane from point and normal, point on plane (u, v) |
| **Output** | publish number, publish point |

Each node has a help entry and text rows like a command (`ToolHelp`, `TEXT`), so
the editor and the agents can explain it.

## 6. Part integration

- `FeatureKind::Artisan(Artisan { graph: GraphDoc, ... })`, stored in the part.
- **Rebuild:** the graph is evaluated as part of `update`. Its inputs are the
  values of the part parameters it reads; `depends_on` lists those parameters and
  any referenced features.
- **Outputs:**
  - parameters named `Artisan.1\<output>` for Number outputs;
  - points named per output and path for Point outputs.
  - Both survive a re-evaluation that keeps the output name, even if the list
    length changes. A missing index gives a clear broken-reference error
    downstream.
- **Commands:** create Artisan; add node, remove node, set input constant,
  connect, disconnect; publish and unpublish an output. They are undoable Session
  commands, usable from MCP.

## 7. Tests

- A flange plate: a graph reads the part parameters `pcd` and `n`, computes `n`
  points on the bolt circle and publishes them; holes are placed on these points.
  Changing `n` from 6 to 8 and rebuilding moves and adds the holes.
- Unit tests: tree matching, port flags, every node, cache hits and early cutoff
  (by counting node runs), cancellation, loading a missing node.

## 9. Decisions

- **Crate.** `crates/kangal-artisan` depends on glam and serde only (no petgraph:
  Kahn's order over a `BTreeSet` is enough and deterministic). It builds for
  wasm32. The part side is `kangal-model/src/artisan.rs` and the files beside it
  (part parameter and expression nodes, evaluation, the point body, `ArtisanEdit`)
  and `kangal-core/src/session_artisan.rs`.
- **Node help lives in the type.** Every `NodeDef` carries a title, a one-line
  summary and a summary per port and option. MCP `artisan_read` without a
  feature lists them; there is no separate node help table to keep in step.
- **Data rule.** Inputs pair branch by path (the union of the paths; a one-branch
  input goes to every branch; a missing branch is empty) or, with `by_order`, the
  i-th branches pair up (the last repeats; paths from the input with most
  branches). Item outputs go to the branch path; a list output goes to the path
  when there is one run, else to `{path;run}`. A node with a tree input runs once.
  An empty item input gives no runs. Flags apply as simplify, flatten, graft,
  reverse.
- **Cache key.** FNV over type, options, flags, matching, by-order and, per input,
  the upstream's content hash (or the constant or default). An upstream that ran
  again but gave the same data leaves the key alone: early cutoff. The cache is
  one LRU executor (4096 entries) per process, shared by all graphs and
  threads, since keys hold content only. Per thread it missed every time: an
  update runs on a worker thread of its own (long-operations.md), and the
  canvas's report on the window's thread then ran the whole graph again.
- **Failures.** A missing type, a cycle, a node error or an upstream error marks
  the node Error and only its dependants fail. A value that does not convert and
  an input with no data are warnings. A published output that fails makes the
  Artisan feature fail with `err_artisan`; the other outputs still publish.
- **Numbers as parameters.** An output `name` with one value is the Real
  parameter `Artisan.N\name`; with several, `name.1` ... `name.k`. They are
  read-only: a value or formula aimed at them is refused (`ParamError::ReadOnly`).
  At each refresh the graphs run after the formulas, in update order (a graph
  that reads another's number runs after it, wherever the two are in the
  tree); when a published number changed, formulas (if any) and graphs
  alternate up to 8 rounds, with or without formulas in the part.
- **Points.** All point outputs make one point body; point `k` of output `id` is
  named `FaceName{feature, Side, element id, piece k}`, so renaming an output keeps
  references. A User Pattern takes an Artisan feature as its positions: copy
  `2 + k` goes to point `k`, the anchor (or the object's position brought into
  the points' plane) to the point; a point at the anchor makes no copy. The
  Positions box (`SelFilter::Positions`) accepts by what a feature gives,
  not by its kind: a sketch, a reference point, or a graph with a point
  output (`pattern::gives_positions`). A graph with none is refused with
  `err_up_positions_no_points`, anything else with
  `err_up_positions_refused`.
  An empty graph, or one whose points are all gone, has no shape in the
  view.
- **Part parameters.** A part parameter node keeps the stored reference
  (`{u:1}`, `{f:5:FirstLimit\Length}`) in its `parameter` option; the value is
  filled in before each run. A paste maps the feature id in it like every
  other reference (`Artisan::remap_ids`, from `FeatureKind::remap_ids`). Reading a parameter of the graph itself or of a
  feature updated after it is refused (it would make a cycle).
- **Session.** Tools > Artisan Graph is off while a sketch is edited (and in
  products and drawings). Activating Artisan.N (double-click) selects it
  and puts what it holds in `status_text` (`Session::artisan_status`:
  empty, failed with why, or nodes and published numbers and points). The
  canvas brackets its edits with `begin_artisan_edits` /
  `end_artisan_edits`: consecutive edits of that graph fold into one undo
  step (`Document::fold_undo_since`); a step of anything else in between
  starts a new one. Each edit stays one journal step.

## 10. Limits and failures that are not panics

Every bound is a
field of `exec::Limits` (`Executor::limits`, default `Limits::DEFAULT`); going
past one is a node error that names the limit, never an exhausted memory, a
hang or a panic.

| Limit | Default | Checked |
|---|---|---|
| nodes / wires in a graph | 10 000 / 100 000 | before the run; every node fails |
| values in one tree | 1 000 000 | each input before and after its flags, each output after every run |
| branches in one tree | 100 000 | as above |
| runs of one node | 1 000 000 | over all branches; a cross reference is the product of its list lengths with checked arithmetic |
| values handed to one node | 20 000 000 | over all runs; a list input counts once per run |
| values in one evaluation | 4 000 000 | the sum of all node outputs, cached ones included |
| sequence count | 1 000 000 | `seq.series` / `seq.range` (`MAX_COUNT`) |
| grid points | 1 000 000 | `vector.grid` (`MAX_GRID_POINTS`), count x times count y |
| divide points | 100 000 | `curve.divide` (`artisan_nodes::MAX_DIVIDE`), by count or by distance, cancel checked every 1024 points |
| polyline / spline points | 10 000 | `curve.polyline`, `curve.spline` (`MAX_CURVE_POINTS`) |
| boolean tools | 1 000 | `solid.boolean` (`MAX_TOOLS`), cancel checked before each tool |
| loft sections | 1 000 | `solid.loft` (`MAX_SECTIONS`) |

- **Cancellation.** The token is checked between nodes, between branches,
  before every run, every 4096 converted values and in the long loops of
  series and range. Opening a part and updating it have **no limit of
  time**: they are cancelled, and a busy computer must not cost a part its
  body. Only where a frame of the window waits for the answer
  (`artisan::at_once`: what the canvas shows, a click while parts are
  computed beside) a run gets a deadline (`artisan::TIME_BUDGET_MS`, 10 s;
  per thread with `set_time_budget`): the executor's clock, read before and
  after each node it runs, cancels the token once the deadline is past, so
  the run stops at the next node; one node stays bounded by the limits above. No thread and
  no timer: where `platform::now_ms` has no clock (a browser without an
  installed timer) there is no deadline. The same clock stops the run when
  Cancel is pressed in the window's progress dialog (`progress::cancelled`):
  the feature is then left not updated and keeps its last results. The
  deadline counts from when the run holds the shared cache. A stopped run publishes nothing
  (its stale nodes may hold an older run's data): the feature keeps the body
  and the numbers it had, is marked not updated and says "the graph took
  longer than ... and was stopped"; Update runs it again. Results that were
  kept with the file ([kept-geometry.md](kept-geometry.md)) spare the run:
  `Results::stamp` says what they were made of.
- **Numbers that are not finite.** An output value holding NaN or infinity
  (number, point, vector, plane, domain) fails the node with "not a finite
  number"; such values never reach the part. Core checks again where values
  enter the part (`artisan::evaluate`: a published number or point that is
  not finite fails its output; the parameter and expression nodes refuse
  one), so no engine change can let one through. Nodes that know their undefined
  cases (division by zero, a power with no real result) still leave the item
  out with a warning.
- **File values.** A slider range or value that is not finite is a node
  error. Node ids up to `u32::MAX` read from a file
  never overflow: when no id is left, adding a node or output is refused.
- **Broadcast.** By path, only inputs with more than one branch give paths;
  a one-branch input is handed to each of them and adds no branch of its own. Only when every input has one
  branch at most do their paths make the union.
- **Cache key of a failed input** holds the failure text (with the source
  node) and a hash of the upstream's own error, so two different failures
  never share an entry in the shared executor.

## 11. The canvas

The graph of an Artisan feature is edited on a canvas: a
panel at the right of the window, beside the 3D view, drawn on egui's
painter (`crates/kangal-app/src/artisan_canvas/`: `mod.rs` the panel, events
and painting order; `view.rs` node boxes, hit tests, wires, grid; `finder.rs`
the node finder and typed shortcuts; `inspector.rs` the side inspector). A
canvas library was not taken: the egui release in use (0.37) had one
matching version, but its own graph model would have duplicated
`GraphDoc` and its zoom scales widgets one by one; ours is a view of
`GraphDoc` and nothing else.

- **Opening.** The session decides when a canvas opens:
  `Session::take_graph_to_open` gives the graph made by Tools > Artisan
  Graph (`create_artisan`), double-clicked in the tree (`activate`) or
  chosen with the tree's Edit Graph entry (`open_graph`). The canvas calls
  `begin_artisan_edits` when it opens and `end_artisan_edits` when it
  closes (Close, the feature deleted or its creation undone, another graph
  opened), so one opening is one Undo step and each edit one journal step.
- **The GUI only reports.** Every change is an `ArtisanEdit` sent to
  `Session::artisan_edit`: `AddNode` (with its place), `Move`, `Connect`,
  `Disconnect`, `RemoveNode`, `SetConstant`, `SetOption`, `SetFlags`,
  `SetMatching`, `Publish`, `Unpublish`. A gesture that is several edits
  (rewiring, a finder shortcut, extracting values) is a batch: it stops at
  the first refused edit, and edits after an `AddNode` name the node it
  made. A refused edit's reason shows at the bottom of the canvas for six
  seconds. Selection, the view, a drag in progress and typed text are the
  canvas's own state; positions live in the layout layer (`Move`), so no
  format change. A place farther than `place::REACH` from the middle, or
  that is no number, is on no canvas: an edit that gives one is refused, a
  file's block with one is placed by its wires, a note goes to the edge.
- **What it shows.** `Session::artisan_report` (`artisan_report.rs`) runs the
  graph against the part with the shared cache (only what changed runs)
  and gives each node's state and, per output, the value count, branch
  count and first three values written short. The canvas asks again only
  when the graph or the feature's results change. Nodes are boxes with a
  header coloured by group (input nodes show their value there), inputs
  left and outputs right, ports coloured by type, the value count before
  each output's name, flag letters (G F S R) beside flagged inputs. A
  warning or error gives an orange or red border and badge; the message,
  the node's summary, a port's type and access and its values show on
  hover. Wires take the colour of the output's type and its data shape:
  plain for one value, double for a list, dashed for several branches.
- **Profiler.** Profile runs the graph once more on an executor of its own
  (`artisan::run_graph(graph, fresh = true)`), so every node runs and the
  executor's clock times it; the times show under the nodes with their sum
  in the title bar until the graph changes. Cached runs carry no time,
  which is why the shared cache is not used for this.
- **Gestures.** Wheel zoom about the cursor (0.25 to 3), middle drag or
  Space drag pans, Fit / Home fits, and once more shows the beginning large enough to read when all shows names only. A click selects (Shift toggles), a drag
  on empty canvas selects by a box, Ctrl+A all, Delete removes, Esc clears.
  Dragging an output onto an input wires them, replacing the input's wires;
  Shift adds a wire, Ctrl removes that wire. An output goes to any number of
  inputs; a drag off a wire makes one more branch of it (with Shift the drag
  selects by a box, as on empty canvas). How wires run is in
  [canvas-wires.md](canvas-wires.md). Dragging a wired input's end
  unwires it or moves it to another input; dragging from an unwired input
  to an output wires backwards. While a wire is dragged over a port that
  cannot take its type, it turns red with the reason beside the cursor
  (from `value::can_convert`); the session refuses it anyway if dropped.
  Over the canvas the window's shortcuts are off except Undo and Redo.
- **Finder.** A double-click on empty canvas or Tab opens a search box at
  the cursor: every word must appear in a type's title, id, group or
  summary; title prefixes rank first. Enter or a click adds the node where
  the finder opened. Typed shortcuts make a ready node: a number a slider
  (`0..6..12` or `0<6<12` its range, whole-number when no number has
  decimals), `x,y,z` a point, `=formula` or `f(a,b)=formula` an expression.
- **Inspector.** The selected node's title, type, summary, state and Delete;
  a slider over a Slider node's drag range; its options (a part parameter
  shows the parameter's name); per input the typed values (`;` between
  several, read by the conversion table) or what it is wired from, and the
  four flags; matching and by-order for nodes with more than one input; per
  output its preview line and Publish as numbers / as points with a name,
  or Unpublish. With nothing selected it lists the published outputs.
  Right-clicking an input gives its flags, Disconnect and Extract to an
  input node; an output, Publish; a node, Delete.
- **Not built.** Slider types even / odd and decimal places, wire marks for lossy
  conversions, a disabled node look, culling for very large graphs, keyboard focus
  traversal inside the canvas, closing the edit group of a document that is no
  longer in front.

## 12. Geometry: curves, surfaces and bodies

Graphs make and read real geometry,
and their geometry becomes the feature's body.

### Values

- The engine stays kernel-free: `kangal_artisan::Geometry` is an opaque,
  shared handle (`Arc<dyn GeometryData>`) of one of three kinds
  (`GeometryKind::{Curve, Surface, Body}`), with the port types `curve`,
  `surface`, `body` and `geometry` (any of the three). A handle gives its
  kind, a content hash, a one-line summary, a bounding box and a finiteness
  check. Curve, surface and body convert to geometry and back (back only
  when the kind matches); no other type converts to or from them.
- **Hashing.** `Value::hash` of a geometry is its kind and content hash, so
  the Merkle keys of §4 hold: a node fed the same geometry is a cache hit,
  a changed shape runs its readers again. Equality is the same (kind and
  hash).
- **Never stored.** A geometry value serializes as its summary text (for
  results and agents) and is never read back: a graph file holds no
  geometry. Constants and options refuse
  geometry (`Graph::set_constant`, `Graph::set_option`): it comes from wires.
- Core's handle is `artisan_geometry::Shape`: a kernel `Solid` (a wire, a
  sheet or a solid) that passed `check_wire` / `check_sheet` /
  `check_solid` when made, and for a planar curve its 2D profile
  (`Profile { plane, curves }`, the curves a sketch would hold). The profile
  is what extrusion, revolution and loft use, exactly as Pad, Shaft and
  Multi-sections Solid use a sketch. The content hash is the FNV hash of the
  solid and profile as written; the box is exact for lines, circles and
  planar, cylindrical and conical faces, sampled otherwise.

### Reading the part: the part geometry node

`part.reference@1` holds one `doc::Reference` in its option `reference`, as
JSON text: a feature (`Plane(id)`: a sketch, a plane, a reference element
or a feature with a body), a face, edge or vertex by its topological name
(`Sub`), a sketch element (`Element`), an axis system's part (`Frame`). The
same reference other features store: faces and edges keep their names
through upstream edits, and `Artisan::remap_ids` maps it on copy and paste
like every reference. It is set by `ArtisanEdit::SetReference` (agents, the
canvas) or `SetOption reference` with a feature name; a reference to the
graph itself or to a feature updated after it is refused (a cycle).
`artisan::reads` adds the referenced features, so the graph is updated
after them.

What it gives: a sketch is one planar curve (its profile, splines exact)
and its points and plane; a feature with a solid or surface body is that
whole body; a face is a surface (`extract_faces`), edges a curve, vertices
and reference points points, planes planes.

**When it is read.** The update evaluates each graph with the part as built
just before it (`artisan::ready_in`, `build.rs`): the references are
resolved with the bodies at that point, the result hash is part of the
feature's update key, and the results go to `Build::artisan`, which the
session writes back into the feature (`session_update.rs`). Between updates
(`Document::apply_artisan`, which publishes numbers before formulas run) a
reference node is given what the last update read (`Results::inputs`). So a
number measured from geometry reaches formulas one update after the
geometry changed; geometry that only flows to the body is always current.

### Giving geometry to the part: the output node

`part.output@1` takes curves, surfaces and bodies. The feature's body
(`artisan_part::bake`) is: every body of every output node united into one
solid (checked); else the surfaces side by side as one surface body
(`check_sheet`); else the curves side by side as one wire body
(`check_wire`); else the point body of the published points.
Published points stay available to User Pattern either way. Face names are
`FaceName { feature, Side, element: 0x4000_0000 | node, piece: k }`; they
follow the order of the faces the kernel gives, so a reference to a face of
an Artisan body is only as stable as that order. A published output is a number
or a point (`OutputKind`); geometry goes to the part through the output node.

### Nodes

Registered by kangal-model (`artisan_nodes.rs`, `artisan_part.rs`); the engine
adds `seq.bounds`, `seq.graph_map` (curves linear, square, root, sine,
bell, smooth), `vector.distance` and `vector.grid` (a tree, one branch per
column).

| Group | Node | Inputs -> outputs | Kernel |
|---|---|---|---|
| input | `part.reference` | (reference) -> geometry, planes, points | `wireframe::gather`, `extract_faces` |
| output | `part.output` | geometry -> geometry | `boolean::unite`, `side_by_side` |
| curves | `curve.line` | start, end -> curve | `body::wire` |
| curves | `curve.circle` | plane, radius -> curve | profile circle |
| curves | `curve.arc` | plane, radius, start, end -> curve | profile arc |
| curves | `curve.rectangle` | plane, width, height -> curve | profile lines |
| curves | `curve.polyline` | points, closed -> curve | `wireframe::polyline` |
| curves | `curve.spline` | points, closed -> curve | `BsplineCurve::interpolate`; planar points keep a spline profile |
| curves | `curve.offset` | curve, distance -> curve | `curve_offset::parallel_in_plane`; a closed curve goes outward for a positive distance |
| curves | `curve.divide` | curve, count, distance (option mode) -> points, tangents, frames, t | arc length |
| curves | `curve.evaluate` | curve, t -> point, tangent, frame | arc length |
| curves | `curve.analysis` | curve -> length, start, end, closed, plane | |
| solids | `solid.extrude` | profile (list), height, symmetric -> body | `profile::regions`, `prism` (Pad) |
| solids | `solid.revolve` | profile (list), origin, direction, angle -> body | `revolve` (Shaft) |
| solids | `solid.loft` | sections (list) -> body | `loft::loft` (Multi-sections Solid), capped |
| solids | `solid.cap` | surface -> body | `surface_solid::close` |
| solids | `solid.box` | plane, x, y, z, centred -> body | `primitive::make_box` |
| solids | `solid.boolean` | body, tools (list) (option operation) -> body | `boolean::{unite, subtract, intersect}` |
| analysis | `geometry.measure` | geometry -> length, area, volume, centroid, min, max, exact | `measure::*` |
| analysis | `geometry.closest_point` | geometry, point -> point, distance | `measure::closest` |
| transform | `transform.move` / `rotate` / `mirror` / `scale` | geometry, ... -> geometry | `Transform`, `Scaling::uniform` |

Profiles: the curves on an extrude, revolve or loft input must be planar
(they carry a profile) and lie in one plane; they are re-expressed in the
plane of the first and found as loops like a sketch's (`SKETCH_TOL`). Curves
inside others make holes; separate loops make separate lumps of one body.
Curves no loop uses are left out with a warning.

Angles are radians, as everywhere in the engine and in the file. A port says so
in its description ("..., in radians"): `kangal_artisan::angle` reads the unit there,
the canvas and the inspector show `rad` behind the name, and the lists for
scripts have it as `unit`. An angle typed with its unit (`360 deg`, `360°`) is
kept as its number in that of the port; a number without one stays what it is, and
the inspector says beside it what it comes to in degrees. A circular pattern and
a revolution over more than a whole turn are refused in words. Every made shape passes
its checker before it leaves a node; what the kernel refuses (a profile
crossing the revolution axis, a twisted loft, an empty boolean) is the
node's error or warning in the kernel's own words.

### Results for previews

`Results` holds `geometry` (what each output node gave), `inputs` (what
each reference node read) and `previews`: for every node output that holds
geometry, the count, the summaries of the first eight and the box of all.
`ArtisanEdit::SetReference` sets what a reference node reads.

### Not built

A loft through turned copies of an outline is refused when they twist relative to
their neighbours (`Twisted`).

### Acceptance graphs

`session_artisan_geometry_tests.rs` builds, through `artisan_edit`: a plate
(offset outline divided by distance, circles extruded through and subtracted;
spacing and width edits keep the pattern), pins on a grid sized by the distance to
an attractor, a loft through circles on frames of a divided line with radii from the
graph mapper, a face reference that follows a Pad length edit, a reference
by feature name with the cycle check, the remap on paste and the divide
limit.

## 13. Curve tools, surfaces, topology, copy and paste

### Kernel

- `body::surface_patch` makes patches of cones, spheres and tori as well
  as planes, cylinders and B-splines (the iso curves of each: lines and
  circles; a cone's generator scaled by `1 / cos(half angle)`). A patch
  that reaches a cone's apex or a sphere's pole is refused (`Unsupported`):
  its edge would be a point.
- `face_grid::FaceGrid`: a face mapped into its parameter plane by
  the booleans' face chart. It gives the box the boundary spans (clamped
  to the surface's domain), whether `(u, v)` is on the face, the point,
  outward normal and the unit u and v directions there, the parameters of
  the nearest surface point, and `cell(u, v)`: a parameter box `Inside`
  the face (its patch, oriented like the face), `Outside` it, or
  `Crossed` by the boundary. A cell is inside when its centre and the
  samples along its sides are on the face and no boundary point lies
  strictly within it (a hole); the cut of a crossed cell by a curved
  boundary is not built.

### Nodes

| Group | Node | Inputs -> outputs | Kernel |
|---|---|---|---|
| curves | `curve.join` | curves (list) -> curve, closed | `sew::join` (Join); planar curves keep their common profile |
| curves | `curve.fillet` | curve, radius -> curve | lines: `wireframe::polyline` with radii (corners in space); lines and arcs in a plane: the sketch Corner (`geom2::fillets`) |
| curves | `curve.project` | curve, onto (surface or body), direction -> curve | `wireframe::project_curve` (Projection); zero direction is along the normals |
| curves | `curve.project_plane` | curve, plane, direction -> curve | `project_curve` on a plane target |
| surfaces | `surface.extrude` | curves (list), direction, height, symmetric -> surface | `profile::find_paths`, `body::extrude_sheet` (Extrude surface): open chains too |
| surfaces | `surface.sweep` | profile, path -> surface | `gsd_surface::sweep_explicit` (explicit Sweep) |
| surfaces | `surface.pipe` | curve, radius, cap -> geometry | `sweep_circle`; capped by `surface_solid::close` |
| surfaces | `surface.divide` | surface, face, u, v (option at) -> points, normals, frames, uv (trees, a branch per U column), cells (list) | `face_grid` |
| topology | `body.faces` | geometry -> faces, centres, normals, areas | `extract_faces`, `face_properties` |
| topology | `body.edges` | geometry, parallel (option type) -> edges, indices, midpoints, lengths | seams left out; the filter keeps lines along `parallel` and circles about it |
| topology | `body.vertices` | geometry -> points | |
| solids | `solid.fillet` | body, edges (indices), radius -> body | `fillet::fillet` (Edge Fillet) |
| solids | `solid.chamfer` | body, edges (indices), length -> body | `chamfer::chamfer`, equal lengths |
| topology | `intersect.curve_curve` | a, b -> points | `intersect::curve_curve_in`, piece by piece |
| topology | `intersect.curve_surface` | curve, surface -> points, curve | `wireframe::curve_section` (Intersection) |
| topology | `intersect.surface_surface` | a, b -> curve, points | `wireframe::section` (Intersection) |
| output | `view.values` | data (tree) -> data | none: the value viewer |

Two palette groups are new: Surfaces and Topology. Edge indices are the
kernel's edge ids of the body as it is: an edit upstream that changes the
body's topology can move them (as in every tool that picks by index); the
filter of `body.edges` is the way to keep a choice stable. A fillet or a
chamfer with no edge passes the body on with a warning. The path of a pipe
must be smooth: a sharp corner is an error that says to round it with
`curve.fillet` first. Divide surface leaves out the points off a trimmed
face and the crossed cells, each with a warning that counts them; at most
4096 cells.

### Canvas

- **Copy and paste.** `ArtisanEdit::Paste { fragment, offset }` adds the
  fragment's nodes (new consecutive ids, the first returned), their
  values, settings, flags and matching, and the wires among them, in one
  edit: one Undo step, refused as a whole. Options go through `SetOption`,
  so a pasted part parameter or part geometry node is checked as when set
  by hand. `Fragment::of(graph, ids)` builds the copy. On the canvas Ctrl+C
  copies the selection (also to the system clipboard as JSON) and Ctrl+V
  pastes at the pointer, into this graph or another one (the copy stays
  when another graph opens); the node menu has Copy, the empty canvas
  menu Paste. The pasted nodes are selected.
- **Value viewer.** `view.values` passes its tree on. The report gives it
  a listing (a line per branch path with its count, a line per value with
  its index, at most 200 lines, the rest counted); the node draws its
  first eight lines inside a taller box and the inspector shows them all
  in a scroll area.

### Acceptance graphs

`session_artisan_edges_and_joins_tests.rs`: a tube's outer face divided 6 x 2
at the cell centres, a radial hole at each through the wall; the cells
tile the face), a handrail (lines joined out of order, corners rounded,
piped, capped; volume pi r² L; the sharp-path and too-large-radius errors),
a planar D shape with its two sharp corners rounded and extruded, an L
bracket with its six vertical edges chosen by the filter and filleted
(exact volume), a block chamfered, intersections and projections with
known answers, faces and vertices of a block, paste with wires and one
Undo (and into another graph), and the viewer's listing.

### Not built

- The cut of a crossed cell by the face's boundary (cells come out whole or not
  at all).
- Edges chosen by convexity.
- Sweeps with a guide and a spine, or with a twist law.


## 14. Picks, variable pipes, offsets in space, arc length

### Reference from Part by picks

What is selected in the view (faces, edges, vertices, features; the graph
itself and duplicates left out) becomes one part geometry node per item.
`Session::artisan_selection_fragment(graph)` builds a `Fragment` of
`part.reference@1` nodes, one under the other 110 apart, each with its
`reference` option set to the stored `Reference` of the pick
(`transformation::reference_of`). `Session::artisan_reference_selection
(graph, at)` pastes it: one `ArtisanEdit::Paste`, so one Undo step, every
reference checked by `SetOption` as when typed, and the whole gesture
refused when the edit is refused; a feature updated after the graph is taken and
its node reports that it cannot read it. An empty selection is an error
that says what to pick. On the canvas: From Selection in the header (at
the canvas centre) and on the empty canvas's menu (at the pointer); over
MCP: the `artisan_edit` pseudo-edit `{"edit": "from_selection", "at":
[x, y]}`.

### Nodes

| Group | Node | Inputs -> outputs | Kernel |
|---|---|---|---|
| curves | `curve.offset_space` | curve, distance, direction -> curve | lines moved exactly; other runs fitted (`BsplineCurve::interpolate`) through samples of the exact offset, doubled from 16 to 4096 until the fit is within 1e-4 mm half way between samples |
| surfaces | `surface.pipe_variable` | curve, radii (list), at (list), cap -> geometry | `gsd_surface::sweep_circle_law`; capped by `surface_solid::close` |

The offset side is `direction x tangent`, square to both: with the
direction up a positive distance goes to the left of the travel. The curve
must be one chain without corners (a corner says to round it with
`curve.fillet`), and must never run along the direction (no side there).

The variable pipe's law: radius i at fraction `at[i]` of the centre
curve's length (evenly from 0 to 1 when `at` is its default -1), a
smoothstep between neighbours (`r0 + (r1 - r0)(3x² - 2x³)`), flat past
the ends. Places outside 0..1, places that do not grow, a count unlike the
radii's, and a radius not above zero are errors that say so. In the kernel,
`sweep_circle_law(center, radius)` places a circle of `radius(s)` in each
rotation-minimizing frame of the centre chain, `s` the fraction of the
chord length run so far, and skins them as `sweep_circle` does.

### Acceptance graphs

`session_artisan_picks_and_lofts_tests.rs`: a flange's top face and rim edge
picked into a graph (areas and length measured, a pad edit re-read, one
Undo step); the graph itself left out of the picks; a lamp-shade spiral
(a helix through points) offset 3 mm inside and outside, a corner and a
vertical line refused; a lamp arm piped along a quarter arc from 8 to 4 mm
(volume the integral of pi r²). A tower lofted through six turned and tapered L
floors is kept ignored: the kernel loft refuses it as twisted.

## 15. Divide by length, cells of extruded and swept faces

- `surface.divide@1` has the option `spacing`: `parameter` (the default: equal steps of the face's parameters) or `length`: the cell
  lines cut the face's middle iso-curve each way into equal lengths
  (measured on a polyline of 64 samples per cell, the parameter between
  samples taken linearly). On a face whose parameters run unevenly (a
  spline through unevenly spaced points, a lofted skin) the cells come out
  of one width.
- Cells of a padded spline's side (`Surface::Extrusion`) and of a swept
  fillet face (`Surface::Sweep`) are made: `body::surface_patch` bounds an
  extrusion patch with rulings along its direction and the profile moved
  up (both exact, in the surface's own parameters), and a sweep patch with
  the iso-curves of its exact NURBS form.
- Test: `session_artisan_picks_and_lofts_tests.rs::a_wavy_panel_is_divided_into_cells_of_equal_length`
  (a facade panel of a spline through uneven points, 8 x 3 cells by length
  of one area within 0.5 %, by parameter not); kernel
  `body::tests::an_extrusion_patch_is_a_sheet_bounded_by_rulings_and_moved_profiles`.
- Cells crossed by the face's boundary are left out, not cut.

## 16. The workbench

Artisan is an entry of the Start menu and of the workbench switcher
(`kangal_core::artisan_workbench`). It is a tab of Part Design's ribbon like the
other surface areas (ADR-0006), so the part, its tree and its 3D view stay.

- **Window.** The canvas is a panel beside the 3D view, with a split to drag;
  *Split*, *Canvas* and *3D* let either side fill the window. Without an open
  graph the panel is a start page: a new graph, the ready examples, the graphs
  of the part. Leave (or another tab) closes a canvas that was opened in the
  workbench; Tools > Artisan Graph and Edit Graph open it beside any workbench.
- **Ribbon.** `artisan_blocks::AREAS` is the one table of what the ribbon
  places: command, node type, size. Texts and help come from the `NodeDef`,
  icons from the stroke lists of `icons/artisan_blocks.rs`. A block goes to the
  middle of the canvas; without a graph a new one is made for it.
- **Dimension blocks** (`part.dimension@1`, `artisan_dimension`). One block
  stands for one parameter of the part. Without a wire it reads it, with one it
  drives it: `apply_artisan` writes the values before the build, in rounds with
  the formulas. A driven parameter cannot be typed. A wire that would make a
  parameter depend on itself (through the graph, a formula, or geometry built
  later) is refused with the names on the way. Angles are in degrees on the
  block's wires unless its option says otherwise.
- **From the part to the canvas.** Parameters, features, sketches, faces and
  edges are dragged from the tree or the view; with Shift a feature gives all
  its dimensions. *Dimensions to Graph* makes a block of every parameter, in a
  group for each feature.
- **Layout.** Names, groups with a colour, notes and the switch *Show in 3D*
  are in the layout layer (`artisan_layout_edits`), beside the positions: they
  never change what a graph gives.
- **Faces of blocks** (`artisan_canvas/faces.rs`). A slider, a toggle and a
  drop-down are used on the block itself. While a slider is dragged the part
  follows on the worker: each update runs to its end, then the next one starts
  from where the pointer is. When the last update took over 0.4 s the part
  waits until the slider is let go.
- **Examples** (`artisan_examples`) are written as a graph is drawn and opened
  by pasting a fragment; a test builds each into a valid solid.

## 17. Data blocks

An input can be *optional* (`PortSpec::optional`): with no wire it gives no
data, and the block runs all the same.

- **Lists** (`nodes/list_edit.rs`): sub list, split, partition, insert,
  replace, remove by index or every n-th, repeat, duplicate, weave. An index
  below zero counts from the end.
- **Sets** (`nodes/sets.rs`): distinct values, comparison of two lists, places
  of a value. Values are the same when their content hash is.
- **Trees** (`nodes/tree_edit.rs`): merge, entwine, swap rows and columns,
  trim, prune, unflatten, statistics, and the path mapper. Its rule
  (`path_rule.rs`) has the form `{a;b}(i)` to `{b;a + 1}(i)`: names for the
  indices, whole-number expressions for the new places. Items whose path has
  another depth are left out and counted in a warning.
- **Choice** (`nodes/choice.rs`): if, choose stream, drop-down, text panel.
- **Numbers and texts** (`nodes/numbers.rs`, `nodes/texts.rs`): totals, random
  numbers by a seed, split and inside of a domain, remainder, roots and
  logarithms, degrees and radians; join, split, fill in, replace, length.

## 18. Blocks of the part tools

A block of a modelling ability is a thin wrapper over the operation of the
command of the same name, never geometry of its own. `artisan_solids` has hole
(`hole::blind_solid`), shell, thickness, draft and the choice of faces by
direction; `artisan_features` has pad, pocket, rib, the rectangular, circular
and point patterns, mass and distance. Faces are given by index, as edges are
for the fillet block. `artisan_shapes` has the curves and surfaces of the
wireframe and surface tools; `artisan_cuts` has split by a plane or surface (both
sides come out), split of a curve, plane section, join, extrapolate, parallel on a
surface, sew, remove faces, extreme point, plane between, plane to plane and scale
by axis. `artisan_joins` has connect curve, trim and blend; `artisan_pieces` takes
geometry apart (pieces, near, copied faces) and puts surfaces right (untrim,
healing, invert) and has the cylinder; `artisan_rounds` the variable fillet, the one
between faces and the one over a face; `artisan_deform` bend, twist, taper, shear
and pull. Pad and pocket take a wall to the left and right of open or closed
curves, the chamfer a second length. `artisan_evaluate` reads places: a face at two
numbers from 0 to 1 of what it spans, the nearest place of a curve or surface,
control points, corners, points inside a body, scattered points (even by the area
of the triangles, then laid onto the exact face; in a body by trying); and makes
the part of a face and a surface of control points. `artisan_meetings` has the line
of two planes, clash (the volume two bodies share, else their gap) and a body cut
by many tools. `artisan_text` sets a line of text in the font the program ships; a
font file cannot be read by a block, as a graph runs in the browser too.

A limit such as "up to a face", and the stiffener, need the body the operation
works on. `artisan_limits` calls the command's own operation with an empty
part and names the faces of the body on the wire by their index;
`artisan_stiffener` takes the plane of its profile too, as one line spans
none. A thread by its designation (`M8`) sets the hole's diameter from the
thread tables; the thread itself is a note of a feature and is not carried by
a body.

`artisan_command_results_tests` runs a block and its command on the same inputs
and compares what they make. A new block of this section gets a test there.
What is still missing is in [artisan-coverage](artisan-coverage.md).

## 19. Clusters and the library of blocks

A cluster is one node (`graph.cluster@1`) that holds several blocks: they are
kept, with their wires, places and names, as text in one option of the node
(`artisan_cluster::Definition`). So a cluster is saved with the part, copied
with the node, and pasted into another graph.

- *Make Cluster* takes the selected blocks. Every input wired from outside and
  every output wired or published outside becomes a port; without one, the
  outputs nothing takes. A block with a name of its own lends it to the port.
- Blocks that read or write the part (dimensions, parameters, geometry of the
  part, the output) stay beside the cluster and are wired to it, also when they
  are selected with the others: so a cluster fits any part. Adding one inside is
  refused with that reason.
- **Ports** have the names and types of the definition, on the canvas, on the
  wire and for agents (`Registry::of`, up to 200 a side). - **Settings on the outside** (`Setting`): the maker chooses which options of the
  blocks inside, and which values typed at their inputs (a slider), the closed
  block shows. Such a setting is an ordinary option of the cluster's node; without
  a value the blocks keep their own. Its choices are those of the block inside, so
  the items of a catalogue can be chosen at the closed cluster.
- *Ports and Settings* names, orders, adds and takes away what is shown
  (`ClusterEdit::Outside`). Wires and values follow a new name; a port taken away
  takes its wires with it.
- *Look Inside* (or a double-click) shows the blocks on the canvas and changes them
  where they lie: any edit of a graph goes inside as `ClusterEdit::Inside`. If a
  block behind a port goes, the port goes, and its wires stay and say so.
- Before a run `put::expanded` puts the blocks in place, with new ids, up to
  eight levels deep. The cluster's node stays behind them and passes their
  results on: wires, report and published outputs of the graph need no special
  case, and the cache works block by block inside too. `put::places` tells where a
  block inside went, for its values on the canvas and the first error in it.
- *Open Cluster* puts the blocks back.

### Files and the library

Blocks, a cluster above all, are stored in a file of their own
(`artisan_block_file`, `.kblocks`: a version and the same fragment a copy
holds). *Save to File* is in the menu of a block, *Blocks from File* in the ribbon.

The **library** (`block_library`) is a folder of such files; each says too what
its block is: an id that stays, a version that counts, name, group, note and picture
(that of a block inside). The folder is an option; empty, it is the folder of the
own parts. A shared one serves several people:

- It is read when a canvas opens and with *Read Again*, and again before a block
  is saved. A new version is written only over the version its author saw; else
  the refusal names the one somebody saved meanwhile. A name stands once.
- The drawer *Library* of the canvas lists the blocks by group; one is dragged onto
  the canvas or double-clicked. The finder has them too.
- A browser has no folders: there files of blocks do.

**Copy or link.** A placed block is a copy unless *Link* is on in the drawer (the
option is kept). The copy is the usual way because it is complete by itself: its owner
may change it, and a part given to somebody without the library shows no marks that
mean nothing there. A linked cluster (`Definition::link`: id, version and a stamp of
the content) says over the block which version it has, whether the library has another
one, whether it was changed here, and whether the library lost it. *Update from
Library* takes the new content (`ClusterEdit::Replace`): wires, values and settings of
the same names stay. Nothing is ever updated by itself. The part keeps the whole
definition, so it opens the same without the library.

Only one cluster can be linked. Other blocks, such as a filled catalogue, are placed as
copies; in a cluster with the chosen item as a setting on its outside they can be linked.

## 20. Fields and meshes

Two kinds of geometry beside curve, surface and body travel on wires
(`GeometryKind::Field`, `Mesh`; `artisan_fields.rs`):

- A **field** is an expression of [implicit-core](implicit-core.md) with its
  leaves bound: the wall of a fill, a grid of voxels, or a size that changes
  from place to place. A body on a field input stands for the distance from its
  surface, so a fill takes a box without a block between. A field without an end
  (a size, an unbounded lattice) is refused where triangles are needed.
- A **mesh** is triangles over shared points.

They are not exact geometry: a port for "geometry" does not take them, and the
wire says so. A field is told apart by its expression and by what was taken into
it, as the leaves of two features may bear the same name.

The blocks (`artisan_field_blocks.rs`, `artisan_mesh_blocks.rs`) write the
expressions of the commands of Generative Texture: TPMS, lattice and Voronoi
fill, shell, offset, boolean, voxel grid; sizes by distance and along a line,
which any fill or shell takes in place of one number; values of a field at
points. A mesh is made of a field, read, taken apart, put together, combined
with others and made a body again.

*Texture to part* (`artisan_texture.rs`) makes fields or meshes the feature's
result. It is a block beside *Output to part*, not a second meaning of it: the
part must know from the stored graph, before any update, that the feature is a
texture, because holes, patterns and booleans after it in its set act on
textures only (`FeatureKind::is_texture_result`). A graph gives one or the other.
The result is like that of a texture command: meshed for display, exported,
converted to a mesh or solid, read by *Part geometry* of another graph.

In the 3D view a selected block shows triangles of its field from a coarse mesh,
made once for each field, and at most a few thousand edges.

## 21. Macro

`script.macro@1` (`kangal-model/src/artisan_macro/`) computes values with a text in the
language of Tools > Macros ([macros.md](macros.md)); it has no language of its own.

- **Ports:** two settings name them: `width = 20, sizes: list` and `area, places: point`.
  The value after `=` is used without a wire. The inputs are variables that are there from
  the start, the outputs variables to be given a value; one called as an input is that input,
  changed. Values are numbers, texts, yes or no, points as lists of three numbers, and lists.
- **It only computes.** The machine gets no host but the ports, so there is nothing to change
  the part, read it, open a file or ask with; such a call is refused before the run, with the
  reason. The same inputs give the same outputs, so the cache of the graph holds.
- **Limits:** 20 million steps and 5 seconds for one item, and Cancel. A mistake is named with
  its line of the text; what `print` writes stands at the block.
- **The window** (*Edit Macro*, or a double-click) says what is wrong while one types; the
  graph gets the text with *Use This Macro*. *Start From* has examples, the macros kept in the
  part and the user's own; of these the text is copied, and ports are named by hand.

A design graph does not have it: its blocks are those of `kangal-loop`.
