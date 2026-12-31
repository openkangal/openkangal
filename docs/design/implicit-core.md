# Design note: Generative Texture core, `kangal-implicit`

The names, licence bounds and stages of Generative Texture are in
[generative.md](generative.md).

## 1. What the core does

The crate `kangal-implicit` holds an implicit (signed distance) modelling kernel that can
be used and tested on its own:

- Build an expression from primitives, booleans, offsets, transforms, TPMS fields and
  beam lattices.
- Evaluate it at points, in batches, over boxes (interval) and with gradients.
- Find the cells near the surface with interval pruning.
- Make a preview mesh (Surface Nets) for display, STL output and tests.
- Use an OpenKangal B-rep solid as a distance leaf.

Part features, meshing for export and conversion to solids are built on it (§11 to
§15).

## 2. Licence bound

The crate is written in-house. Fidget, libfive and mpr (MPL) are **read for ideas
only**. No code is copied from them, and no file is opened next to ours while
writing. Permissive crates may be used if really needed.

## 3. Contracts that must not change

- **Expression DAG.** Nodes are hash-consed (equal subtrees are shared) and
  immutable, held in an arena with `NodeId`s. Each node carries a
  **`DistanceKind`**:
  - **Exact:** a true Euclidean distance, for example sphere, plane or box.
  - **Bound:** the magnitude never overestimates the distance (Lipschitz ≤ 1);
    min, max and offset of bounds stay bounds.
  - **Field:** only the sign is meaningful, for example a TPMS before
    normalisation, or a smooth blend.

  Operations propagate the kind, and offset and shell warn when the input is not
  Exact or Bound.
- **Basic ops:**
  - primitives: sphere, box, rounded box, cylinder (capped), cone, torus, plane
    half-space;
  - booleans: union, intersection, difference, and smooth union and difference
    with a radius;
  - offset, shell (thickness), and transforms (translate, rotate, scale with the
    distance fix);
  - TPMS: gyroid, Schwarz P, diamond, with a cell size and a thickness, made into
    a solid by `abs(f) - t` (Field kind);
  - remap and clamp;
  - one leaf type, `Leaf(Arc<dyn DistanceLeaf>)`, through which B-rep and mesh
    distances enter.
- **Serialization:** the DAG serialises to JSON with versioned op names
  (`"sphere@1"`). An unknown op is an error that names it, never a silent drop.

## 4. Evaluators

- **Tape:** the DAG is compiled to a linear SSA tape of instructions with a
  register count. All evaluators run the same tape.
- **Point:** f64 for one point.
- **Batch:** many points, with the tape loop outside and the points inside, so
  the compiler can vectorise. Values are f64.
- **Interval:** box in, interval out, with conservative rounding: widen the
  result by a few ulps per op, since Rust has no directed rounding. Each min and
  max records which side won over the whole box. The tape can then be
  **shortened** for that box (pruning), and evaluation inside the box uses the
  shorter tape.
- **Gradient:** forward-mode dual numbers over the same tape, giving a normal and
  `|∇f|`.
- **Determinism:** the same DAG and points give bit-identical results on every
  platform we test.

## 5. Spatial search and the preview mesh

- **Octree search:** start from a bounding box and subdivide only the cells whose
  interval contains zero, down to a cell size. It returns the surface cells and
  the shortened tapes. Empty or full regions are skipped entirely, which is what
  makes fine resolutions affordable.
- **Surface Nets preview:** runs on the surface cells and gives a closed
  triangle mesh (vertices from edge crossings, normals from the gradient). It
  feeds tests, STL output and the viewport display.
- **Limits:** a cell-count cap and a cancel token. Running out of either returns
  a clear error or a coarser result, never a hang or a panic.

## 6. B-rep distance leaf

`BrepDistance` wraps an `kangal-kernel` solid:
- the magnitude is the distance to the closest point on the boundary;
- the sign comes from the point-in-solid test.

The leaf's interval bound is `d(center) ± half diagonal`, which keeps it a Bound. How
the distance is computed is in §9 ("Kernel").

## 7. Tests

- **Unit tests:**
  - each primitive matches its analytic distance;
  - booleans and smooth booleans;
  - the `DistanceKind` propagation table;
  - interval evaluation always encloses the point samples (randomised);
  - a pruned tape gives the same value as the full tape inside its box;
  - gradients match finite differences.
- **Meshing:** a sphere and a gyroid block mesh to closed, consistently oriented
  meshes, with the vertex distance error under half a cell.
- **Realistic parts:** a 60 × 40 × 20 bracket with a 1.5 mm solid skin and a gyroid
  infill (cell 6 mm, wall 0.8 mm), meshed at 0.5 mm, and a B-rep housing with a gyroid
  taken from it (§9).
- **wasm:** the crate builds for wasm32-unknown-unknown.

## 9. Modules and decisions

Modules of `crates/kangal-implicit/src/`:

| Module | Holds |
|---|---|
| `kind.rs` | `DistanceKind` and its propagation rules |
| `dag.rs` | `Graph` (arena, hash-consing by op key with parameter bits), `Op`, `NodeId`, builders with checked parameters, `Warning`s |
| `leaf.rs` | `DistanceLeaf` trait: `name`, `kind`, `eval`, and defaults for `interval` (Lipschitz bound; none for a Field leaf), `gradient` (central differences), `bounds` |
| `json.rs` | `Graph::to_json` / `Graph::from_json` with a leaf resolver |
| `tape.rs` | lowering to SSA instructions (`X Y Z`, constants, `neg abs sqrt square sin cos`, `add sub mul min max`, `leaf`), CSE and constant folding, `simplify`, `clipped` |
| `eval.rs` | `PointEval`, `BatchEval` (chunks of 128 points), `IntervalEval` (with choices), `GradEval` (dual numbers) |
| `interval.rs` | interval arithmetic, one ulp outward per rounded op |
| `det.rs` | own `sin` / `cos` (Cody-Waite reduction, Taylor polynomials) |
| `search.rs` | `Grid`, `Limits`, `CancelToken`, `visit_surface_cells`, `surface_cells` |
| `mesh.rs` | Surface Nets `mesh`, `Mesh` (`is_closed`, `volume`, `area`, `to_stl`) |
| `brep.rs` | `BrepDistance` leaf |
| `compose.rs` | `Graph::import` (copying expressions between graphs), `Graph::bounds` |
| `lattice.rs` | beam lattices as beams (§12) |
| `trace.rs` | which part of an expression makes its surface (§14) |
| `grid.rs`, `reach.rs` | stored voxel grids ([voxel-grid.md](voxel-grid.md)) |
| `texture.rs` | surface textures and Voronoi cells ([surface-texture.md](surface-texture.md)) |
| `par.rs` | work spread over the cores |

Decisions:

- **Primitives lower to arithmetic.** Only `min` / `max` are pruned, so every
  primitive, boolean and blend is written with them. The cone is the exact
  distance to a convex quadrilateral in `(ρ, z)`: with `s` the largest line
  distance and `m` the nearest segment, `max(s, m + 2 min(s, 0))`.
  `sqrt` is `sqrt(max(x, 0))`, so no instruction makes NaN; there is no
  division (scales multiply by the reciprocal).
- **Shell is inward:** `abs(f + t/2) - t/2`, the skin between `f = -t` and the
  boundary, so the outer surface stays where it was.
- **Kinds:** offset, shell, clamp and a stretching scale turn Exact into Bound
  (an offset of an exact distance is exact only outside); min and max give
  Bound; smooth blends, TPMS and stretching remaps give Field.
- **TPMS thickness** is a length: section 12.2a.
- **Determinism:** no platform maths (own sine and cosine; glam's matrix from
  a quaternion uses only multiply and add); a test pins two values' bits.
- **Rotations** are stored as quaternions; reading one that is already unit to
  rounding keeps its bits, so JSON round-trips bit for bit.
- **Search tapes are not stored.** `visit_surface_cells` hands each surface
  cell to a callback with its shortened tape; storing a tape per cell would
  cost hundreds of MB at 0.5 mm. `surface_cells` collects only the indices.
- **The mesher clips to its box** (six planes, a bound) and samples a grid
  one cell larger, so the mesh is always closed. Vertices are pulled onto the
  surface by two Newton steps and kept in their cell. A sign change next to a
  cell the search skipped is `MeshError::Inconsistent`, never an open mesh.
- **Kernel:** `kangal_kernel::solid_distance::SolidDistance` prepares
  a solid once: face charts and conservative face and edge boxes. The nearest
  point comes from `measure::surface_candidates` inside each face and from
  projections onto edges, visited by box distance. The side comes from the
  face normal when the nearest point is inside a face (exact), otherwise from
  ray casting over the prepared charts, as the booleans' `point_in_solid` does.
  The existing `point_in_solid` and `measure::closest` re-chart the solid on
  every call, which is too slow for a leaf. The leaf's gradient is the unit
  vector from the nearest point.

Measured on the two realistic parts (debug test profile, opt-level 1, one thread):

| Part | Cell | Triangles | Surface cells | Mesh time |
|---|---|---|---|---|
| Bracket 60 × 40 × 20, skin 1.5, gyroid 6 / 0.8 | 0.5 | 212 816 | 148 263 | 0.57 s |
| B-rep housing 50 × 40 × 25 minus gyroid 5 / 0.8, skin 1.5 | 0.5 | 251 204 | 205 117 | 4.1 s |

Limits: the search has no adaptive (octree-sized) cells, and the B-rep leaf on
free-form faces is as good as the kernel's single projection onto them.

## 10. Limits and values that are not finite

- **Shared subgraphs.** Lowering memoises by (node, coordinate frame). A
  frame is an affine map of `X Y Z`: nested translations, rotations and
  scales compose into one map (keyed by its bits, `-0` as `0`), and a
  frame's coordinates are emitted only when a primitive or leaf reads them.
  A node reached along many paths with the same accumulated transform is
  lowered once, so 30 levels of `Union(Translate(c, x), Translate(c, y))`
  make a few hundred instructions, not 2^30.
- **Tape caps.** `tape::MAX_INSTRUCTIONS` = 200 000 instructions (a batch
  pass holds 128 values each, about 200 MB) and `tape::MAX_LOWERED` =
  1 000 000 (node, frame) pairs. Past either, `Tape::new` fails with
  `BuildError::TooLarge { limit }`. Transforms that make truly different
  frames (rotations by different angles on every path) still grow, and the
  cap is what stops them.
- **Search caps.** `Limits::max_cells` (4 000 000 surface cells) and
  `Limits::max_nodes` (32 000 000 octree nodes, inner ones included:
  `MeshError::TooManyNodes`). A grid made by hand is checked: every side in
  `1 ..= search::MAX_DIM` (2^20), a finite origin and a positive cell; the
  octree side comes from `checked_next_power_of_two`, so it never wraps to
  zero.
- **Trigonometry.** `det::sin` / `cos` are accurate to a few ulps up to
  `det::REDUCTION_LIMIT` = 1e6. Past it the reduction loses bits, the point
  value is held in `[-1, 1]` (NaN from an overflowing polynomial becomes 0,
  still deterministic) and the interval `sin` / `cos` of any interval
  reaching past it is the whole `[-1, 1]`, so no surface cell is pruned.
- **Surface Nets.** NaN counts as outside. An edge crossing with an
  infinite or NaN end sits at the finite end (two such ends: the middle), a
  Newton step with a value or gradient that is not finite stops, a normal
  that is not finite is zero. `MeshStats::non_finite` counts the corner
  values, Newton steps and normals met this way. No vertex is ever NaN.

## 11. Part integration and meshes

Implicit bodies are part features. Their meshes are made by the crate `kangal-mesh`.

### 11.1 Features

- **`FeatureKind::Implicit(ImplicitBody)`** (`crates/kangal-model/src/implicit.rs`).
  The stored definition is the `kangal-implicit` JSON document
  and its named parameters. A number of the document may be
  `{"param": "Cell"}`; `ImplicitBody::params` gives the value, and the
  parameter is a tree parameter (`TPMS Fill.1\Cell`). The leaves `in0`,
  `in1`, ... are the inputs, by feature id:
  - a part body is its exact B-rep distance (`BrepDistance`, §6);
  - an implicit feature is its own expression, inlined by
    `Graph::import` (`LeafSwap`).

  Mesh inputs (Convert to Mesh, imported or baked meshes) are refused:
  they have no field.
- **The generator** says which dialog wrote the document and writes it
  again when a value changes: Shell, Offset, TPMS Fill (gyroid, Schwarz P,
  diamond), Boolean (union, subtract, intersect, blended by `Blend`),
  Lattice Fill (§12.4), Surface Texture, Voronoi Fill, Voxel Grid, and
  Graph. A Graph is kept as typed. Typing an expression into any dialog's
  Expression row makes the feature a Graph. The generators are only
  writers of graphs, so:
  - a number can become a field node (field-driven cell size and thickness)
    without a change of the stored form;
  - a new generator is a new `Generator` variant.
- **`FeatureKind::MeshConversion`** (Convert to Mesh): source, tolerance
  and method. The cell is twice the tolerance.
  - Dual contouring (QEF vertices, sharp edges kept) is for export.
  - Surface Nets is the smooth choice.

  The mesh is repaired to a 2-manifold where an edge is used more than
  twice. Its distance from the surface is measured at 20 000 samples. A
  deviation over the tolerance, or a mesh that is not closed, is a
  warning: the mesh is kept.
- **Bake** makes a static `FeatureKind::Mesh`. Its source is
  `Bake of <feature name>` and it no longer follows the generator.
- **Geometry features in geometrical sets.** Implicit and conversion
  results have no B-rep: a `Shape` with an empty solid and the mesh.
  Every existing mesh path works on them unchanged: picked whole, exported
  as STL/OBJ/3MF, clashed and measured as a mesh.
- **Naming.** A result is named after its feature (`TPMS Fill.1`,
  `Mesh Conversion.1`), never after the output order. An exported file
  takes that name.
- **Update order.** `Document::whole_bodies` gives the bodies a feature
  reads whole. Their last member comes before the feature in the update
  order.

### 11.2 `kangal-mesh`

- `MeshBody` holds indexed triangles. `Topology` counts boundary,
  non-manifold and misoriented edges and non-manifold vertices.
  `is_watertight` and `is_manifold` are read from those counts.
- `repair::make_manifold` pairs the faces round an edge used more than
  twice by angle, then splits vertices whose fans do not meet, then parts
  edges still used more than twice with a vertex inside them.
- `contour::contour` is a dual mesher on clipped tapes:
  - `Placement::Mean` (Surface Nets, Newton-pulled) for previews;
  - `Placement::Qef` (dual contouring: regula-falsi crossings, gradient
    normals, truncated-SVD QEF about the mass point) for export. When the
    minimiser leaves its cell, the best point inside the cell is taken
    (see **Creases** below).

  Quads are split on the better-agreeing diagonal, or, where they bend, on
  the diagonal whose midpoint lies on the surface. Every case that is not
  possible is a `MeshError`, never a panic.
- **One vertex per surface patch** (manifold dual contouring). The
  crossings on each cell face are joined in pairs as the surface crosses
  the face; a face with four crossings is decided by its bilinear saddle
  (asymptotic decider), computed from the face's four values in the face's
  own order, so both cells that share it agree. Each cycle of joined
  crossings is a patch with its own vertex, and a quad takes, in each of
  the four cells round its grid edge, the vertex of the patch holding that
  edge. Two sheets in one cell (a thin gap, a TPMS wall near the box) get
  two vertices: the mesh is a 2-manifold as meshed and every vertex is its
  own point, so an STL welded by position stays watertight.
  What is left: two neighbouring cells that both join the two crossings of
  their shared face through the cell make two sheets of one surface run
  along one edge (the bracket's inner skin planes on grid planes at 0.5 mm:
  4 edges in 247 504 triangles). Copying the ends cannot part them (each
  end has one fan passing the edge twice), so `make_manifold` then adds a
  vertex inside the edge for each extra sheet, set a fifth of the way
  towards that sheet's far corners (`Repair::edges_parted`).
- **Gradients where the field is not smooth.** On a box side that lies on
  a grid plane, every crossing sits where `max(q, 0)`, `min(m, 0)` and a
  length meet at zero, and the evaluated gradient is zero. The mesher then
  averages the gradients a millionth of a cell off the point along the
  axes (crossing normals: a hair off along the edge, inside first). Without
  it a whole-number box lost its corners by a quarter cell.
- **QEF candidates.** Tangent planes of different features can meet where
  the surface is not (a wall cut by the box: the box corner the wall does
  not reach). The minimiser is tried with all directions down to 1e-4 of
  the largest eigenvalue, then the usual 0.1 truncation, then two, one and
  no directions; the first candidate inside the cell and within 0.05 cell
  of the surface (`|f| / |∇f|`) is the vertex. When none is, the nearest is
  pulled onto the surface by Newton steps (`ContourStats::qef_fallbacks`).
- **Creases.** Plain dual contouring leaves the edges of booleans (a box
  side and a plane, a TPMS sheet and a shell's skins) saw-toothed, up to
  half a cell off the edge. Each of the causes is handled for every crease:
  - *Minimiser outside the cell.* A crease passing near a cell's corner
    has its point nearest the mass point in the next cell; falling back
    to one direction would put a vertex on one side up to half a cell off
    the crease. `Qef::solve_in_box` minimises the QEF over the cell
    (regularised by 1e-4 of the trace, all 27 sets of active box faces
    tried, the lowest feasible energy kept), so the vertex stays on the
    crease where it crosses the cell. The candidates are now: the free
    minimisers inside the cell, the box minimiser (these keep features),
    then one and no directions.
  - *Curved sides.* On a TPMS wall the tangent planes of a crease meet a
    little off the surface (more than 0.05 cell). A candidate that keeps
    features and lies within 0.25 cell is pulled onto the surface by two
    Newton steps inside the cell; the pulled point is taken over a
    one-direction candidate when it fits the planes better
    (`Qef::error`).
  - *Missed features.* A feature can pass a cell without crossing its
    edges. When the vertex is off the surface (over 1e-3 cell) and the
    normal there differs from every crossing normal of its patch by more
    than 20°, the projection with that normal is added as a plane and
    the vertex placed again, at most twice, while it gets closer.
  - *Empty cells.* An acute crease, or one close to a grid plane, passes
    some cells between their corners: no crossings, no vertex, and the
    mesh would cut the edge off. A vertex whose free minimiser lies in such a
    neighbouring cell (within one cell, on the surface, fitting the planes
    four times better) is moved there; a move that turns a triangle of its
    fan against the gradient is undone (`unfold`).
  - *Diagonals.* A quad split across a crease cuts it off. Where the
    halves bend (cosine under 0.9) the split takes the diagonal whose
    midpoint has the smaller `|f|`, if they differ by 0.01 cell; the
    splits are decided in parallel, in order. This applies to previews
    too, so their volume moves slightly (the lamp preview: 77 910 to
    78 206).

  `crease_tests` measures it: points on the crease of two fields (Gauss-
  Newton on `a = b = 0`, kept where the two normals are 30° or more
  apart) and their distance to the mesh, in cells. Plain dual contouring
  → with the handling above:

  | Case (cell) | Worst gap | Over 0.1 | Over 0.25 | Worst triangle point |
  |---|---|---|---|---|
  | box ∩ slanted plane (0.5) | 0.186 → 0.036 | 115 → 0 | 23 → 0 | 0.136 → 0.014 |
  | cylinder ∩ slanted plane (0.5) | 0.363 → 0.104 | 220 → 12 | 91 → 0 | 0.212 → 0.053 |
  | gyroid 18 / 2.2 ∩ slab (0.6) | 0.577 → 0.369 | 17 % → 3 % | 7 % → 0.3 % | 0.365 → 0.287 |
  | lamp wall ∩ gyroid (0.6) | 0.565 → 0.257 | 23 % → 4.7 % | 9.5 % → 0.4 % | 0.313 → 0.217 |

  The gyroid lamp (tolerance 0.3, cell 0.6, 553 576 triangles, watertight
  and manifold): sampled triangle points within the middle of its height
  off the surface by over 0.06 mm went from 55 840 to 10 103, over 0.15 mm
  from 26 062 to 2 393 (99th percentile 0.187 to 0.041 mm); conversion
  25.8 s to 28.0 s.

  The box is exact to the cell's corners. What is left on the lattice is
  where the sheet grazes a skin: loops and fins smaller than a cell,
  which no mesh of that cell follows. The tests bound the box and the
  cylinder by the worst gap and the lattices by the shares.

Gyroid block 30 × 20 × 12, gyroid 6 / 0.8 (release build, one thread):

| Cell | Triangles | Vertex error | Triangle deviation | Fill | Time |
|---|---|---|---|---|---|
| 0.3 | 247 172 | 0.015 | 0.134 | 0.414 | 2.3 s |
| 0.4 | 134 772 | 0.019 | 0.193 | 0.410 | 1.0 s |
| 0.5 | 80 292 | 0.024 | 0.242 | 0.405 | 0.6 s |

All watertight 2-manifolds without repair. The fill matches the gyroid's
area per cell, about 3.09 t / L = 0.41. The worst triangles lie where a
wall meets two sides of the block at once, a feature smaller than a cell:
about half a cell, which is why a conversion's cell is twice its
tolerance.
- `boolean::boolean` runs mesh booleans through `manifold-rust`. That crate
  is permissive (Apache-2.0), pure Rust and builds for wasm. It is used
  with `default-features = false`. The inputs
  are repaired and checked to be manifold first;
  `MeshBooleanError::NotManifold` names the input that is not.

- **As written** (`clean::finish`, after `make_manifold`). An STL keeps
  f32 corners and readers weld them by their bits. Dual-contouring
  vertices of neighbouring cells on one sharp corner can lie a few
  micrometres apart (the gyroid bracket's inner skin plane on a grid
  plane: 12 zero-area triangles and 24 edges used twice in the STL
  of 358 244 triangles). `finish` works at `separation` (32 f32 steps at
  the largest coordinate, at least 1e-5 cell and 1e-6 mm):
  - edges shorter than it are collapsed (the lower vertex kept) and the
    folds this leaves removed;
  - caps (a triangle whose height over its longest edge is under it) are
    flipped with their neighbour when that raises the lower height;
  - `make_manifold` runs again if either changed the topology;
  - distinct vertices still closer than it, not joined by an edge, are
    moved apart (towards the mean of their neighbours).

  It repeats until `MeshBody::written` (f32, welded by bits) has every
  used vertex distinct and no degenerate triangle, at most four rounds.
  `Converted::topology` is the written mesh's, so the dialog's Closed and
  the MCP `watertight` / `manifold` say what the file is. OBJ and 3MF
  weld at 1e-7 mm, under the separation.
- **Threads.** `kangal_implicit::par::map` spreads work over the cores with
  scoped threads (one on wasm), results in order:
  `search::surface_cells_par` (the octree split to 32 items per thread)
  and the vertices of `contour` (corner values, then per-cell vertices,
  in chunks of 2048 cells). The result is the same as on one thread.

### 11.3 Limits

- **Preview.** A preview stops at `PREVIEW_MAX_CELLS` (1.5 M surface
  cells). Past it the cell is doubled, up to 4 times, with the warning
  `warn_gt_coarse`. A conversion uses the `Limits` default (4 M cells,
  32 M nodes); past it the dialog refuses with `err_gt_too_fine` and the
  limit in words.
- **Dialogs.** While its values change a dialog meshes a draft:
  `implicit::draft` and `implicit::convert_draft` stop at
  `DRAFT_MAX_CELLS` (40 000 surface cells). The cell to start from is
  predicted by counting the surface cells on a grid of 48 along the
  longest side (cells go as the inverse square of the cell size), then
  doubled while the limit is still met, up to 10 times. A conversion's
  draft uses Surface Nets. A draft says so in the note (`warn_gt_draft`, with its cell) and
  Closed reads `gt_closed_on_ok`. The search stops at the limit before any
  vertex is placed, so a too-fine try costs little. OK makes the full
  mesh once: TPMS Fill and the other generators in the update; Convert to
  Mesh in the dialog (to refuse a tolerance too fine with the dialog
  kept), and `implicit::convert` remembers that result for the update
  that follows.
- **Cell and tolerance.** A preview cell of 0 is half the thinnest wall:
  of the Thickness, Wall and Skin parameters and of what the expression
  knows (`Graph::thinnest`: a TPMS wall, a shell, a primitive's least
  width, scaled as the nodes above scale it), when that is finer than a
  hundredth of the diagonal (the cell otherwise). A typed expression's struts
  are therefore meshed fine enough to stay whole. When the cell set, or
  a limit, makes it more than half that wall, the preview warns
  `warn_gt_coarse_walls` with both sizes (the dialog's note, and
  `warning` / `thinnest_wall` on the MCP row): such a preview may break
  thin walls (the gyroid lamp's 1.3 mm struts at a cell of a hundredth of
  the diagonal have half the volume of its conversion). A tolerance of 0 or less is `err_gt_tolerance`.

### 11.4 MCP

- The commands run through `run_command`, `click_feature` and `set_field`:
  `gt_tpms_fill`, `gt_shell_field`, `gt_field_boolean`, `gt_graph`,
  `gt_convert_mesh` and `gt_bake`. Their fields are `f_gt_*`, and
  ToolHelp has an entry for each command.
- The Expression row `f_gt_graph` is an Edit row:
  - `set_field` with text sets it;
  - a refusal returns the reader's words.
- The tree row of an implicit feature gives:
  - `generator`, `inputs`, `params`, `preview_cell`;
  - `graph` (the row's text);
  - `triangles`, `watertight`, `manifold`, `volume`, `cell`, `deviation`.
- `get_state.meshes` lists every mesh result: kind (`implicit`,
  `mesh_conversion` or `mesh`), triangles, closed / watertight / manifold,
  volume, bbox, generator and params.
- `export_file` exports a mesh body by name.
- `render` draws a mesh result (no edges) by its outline: silhouette,
  open and crease (40 degrees) edges, hidden parts left out by a depth
  buffer of all mesh triangles at the picture's size. A path per result
  (`data-mesh="TPMS Fill.1"`); the dialog's mesh preview dashed
  (`data-mesh="preview"`).

### 11.5 What is stored

- The feature kinds `Implicit` and `MeshConversion`, with the types
  `ImplicitBody`, `ImplicitGenerator`, `Tpms`, `FieldOp`, `ImplicitParam`,
  `MeshConversion` and `MeshMethod`.
- Meshes are never stored: they are made again on update.

## 12. Field-driven fills and beam lattices

A fill's wall, strut radius and cell can change over the part. Beam lattices
are written to 3MF as beams.

### 12.1 Field nodes (`kangal-implicit`, ops `name@1`)

| Op | Value | Kind |
|---|---|---|
| `axis@1 {origin, dir}` | `(p − origin)·dir`, `dir` made unit | exact |
| `const@1 {value}` | the number everywhere | field |
| `add@1 {a, b}`, `mul@1 {a, b}` | `a + b`, `a · b` | field |
| `mix@1 {a, b, t}` | `a + (b − a)·clamp(t, 0, 1)` | field |
| `distance@1 {a}` | `|a|`: the distance to a surface of any node (a B-rep body, selected faces) | bound when `a` is a distance |
| `shell_field@1 {a, thickness}` | `|a + t/2| − t/2` with `t` a node | field |
| `tpms_side@1 {type, cell}` | the length to the middle of a sheet, less than zero on one side of it | field |
| `tpms_graded@1 {type, cell [c0, c1], origin, dir, length, thickness}` | a graded sheet, below | field |
| `lattice@1 {type, cell, radius, blend}` | a beam lattice, below | bound (constant radius) or field |

`Graph::ramp` (remap then clamp; equal targets give a constant) is the
"linear between two values over a range" field; in JSON it is `remap@1`
and `clamp@1`. The tape has these two unary ops too: `Recip` (`1/max(x, 1e-12)`)
and `Floor`. Every op has its value, interval (rounded outward) and
gradient (dual numbers) paths; tests compare gradients with finite
differences, intervals with point samples, and batch with point bits.
`thinnest` reads a constant, a clamp's low end and a mix's least end
(`Graph::least_value`), so a graded wall still sets the preview cell.

**Distance from faces.** `FaceDistance` is a leaf: the distance to the
chosen faces of a solid, from the same `SolidDistance` as the body's
`BrepDistance` (shared, built once), through
`SolidDistance::nearest_on_faces` (the faces' own edges bound the
search). With no face chosen it is `f64::MAX` everywhere. Its gradient is
the unit vector from the nearest point.

### 12.2 Graded TPMS

A cell that changes along a direction `d` must keep the sheet whole.
Writing the sheet as `f(k(x)·x)` with a varying `k` tears it: the phase
`k(x)·x` is not the integral of the frequency, and its gradient grows
with `|x|`. The phase along `d` is therefore integrated:

- the frequency goes linearly from `k0 = 2π/c0` at `origin` to
  `k1 = 2π/c1` at `origin + length·d` and stays at the ends' values
  outside (the cell is harmonic between the two sizes);
- with `s = (p − origin)·d`, `u = clamp(s, 0, length)`, the phase along
  `d` is `k0·u + (k1 − k0)·u²/(2·length) + k(u)·(s − u)`: smooth (C¹) and
  strictly increasing, so no sheet is born or lost;
- across `d` (the two frame axes `e1`, `e2` from the axis nearest `d`)
  the phase is `k(u)·q`;
- the value is that of the constant op: the distance in phases over
  `k(u)`, less `t/2`, `t` the thickness node.

Limit: across `d` the local frequency is `k(u)` but the phase also tilts
by `k′·q`, growing with the distance `q` from the grading line. With a
ratio `c1/c0 ≤ 2` over a few cells the shear is small in a part (the
graded gyroid test meshes watertight); stronger grading over a wide part
gives slanted, stretched cells far from the line. A cell graded by the
distance from faces has no such closed-form phase and is not offered:
the cell grades linearly only (the wall grades both ways).

### 12.2a Walls of wave patterns

The value of the function over its mean slope is a length only on average:
the wall of a gyroid was 0.89 to 1.08 of what was asked, of Neovius 0.56 to
2.9, and a gyroid 0.2 cells thick held 8 % too much. So a place `p` goes to
the surface (`tape/waves.rs`): `y = p`, three times
`y ← y − f(y) ∇f(y) / |∇f(y)|²`, and the distance is `|p − y|`.

- A step is no longer than with 0.85 of the least slope on the surface, or
  it would fly off where the function is flat.
- Midway between two walls the slope is zero and leads nowhere. There the
  distance is the height over a number measured for each pattern; else a
  lump would stand in the middle of the cell.
- `|f| / steepest` and `|f| / lowest`, sure bounds for every place, are laid
  round the result. They leave it as it is and let interval evaluation throw
  away a box at once.

Shares counted at 60 000 places in a copy of the formulas, not in the
program, against the true distance (nearest of a dense cloud on the surface):

| wall / cell | 0.1 | 0.2 | 0.3 |
|---|---|---|---|
| gyroid | 0.302 of 0.302 | 0.582 of 0.585 | 0.809 of 0.814 |
| Schwarz P | 0.234 of 0.235 | 0.447 of 0.456 | 0.619 of 0.649 |
| diamond | 0.371 of 0.371 | 0.690 of 0.699 | 0.909 of 0.925 |
| I-WP | 0.347 of 0.347 | 0.646 of 0.662 | 0.850 of 0.894 |
| Neovius | 0.332 of 0.344 | 0.572 of 0.614 | 0.741 of 0.771 |
| F-RD | 0.451 of 0.465 | 0.782 of 0.798 | 0.971 of 0.939 |

For Neovius and F-RD the steps settle only near the surface: up to a wall of
0.05 cells it is as thick as asked, at 0.1 up to a fifth thinner in places.
`TpmsKind::even_up_to` holds the limit of each pattern, and past it the
expression warns. The fills of a printer (`infill/walls.rs`) are straight
walls and arcs and were true distances all along.

The operations keep their names: a stored mesh stays as it is, an update
gives the new walls.

A graded sheet with both sizes equal is the constant op itself
(`tpms_graded` builds `tpms@1`), so a constant grading gives the same
bits as before.

### 12.2b Fills by a rule

`implicit/rule.rs` and `implicit/share.rs`; each rule is a parameter that is
absent or 0 until it is used, so files made before stay as they are.

- **Share of solid.** 60 000 places spread evenly; those in the room of the
  cells (inside the body, outside skins and what is kept solid) keep twice the
  distance to the middle of the wall over the wall there. In order, the one at
  the share asked for is the factor of all walls: no search, true for cells
  the border cuts, for blends and for graded walls. The error is
  `sqrt(share (1 − share) / N)`, 0.2 % at half. Past a wall of half a cell, or
  a radius of 0.24 cells, the share is refused with the most that can be had.
  The share is stored, not the wall. Struts along cube edges:
  `3π x² − 8√2 x³`, so a fifth at 0.16235 cells. A target weight is not
  asked for yet.
- **Fill one side of the wall.** `tpms_side@1` less half the wall.
- **Faces without a skin.** The skin is what lies within its thickness of the
  other faces (leaf `skinf`), so a side wall keeps its rim. Cutting a shell near
  the open face would take that rim with it.
- **Cells round an axis** (`kangal_implicit::round`). The place is rolled out:
  `U = R θ`, `V` along the axis, `W = ρ − R`, or `R ln(ρ / R)` for cells that stay
  square across the axis, with `R = N cell / 2π` and `N` whole. The distance is
  taken by the least of the three scales, `min(1, ρ / R)`: never a thinner wall
  than asked. A box is bounded by the box of its places rolled out. Within the
  first cells the pattern runs together at the axis.
- **Loose ends** (`kangal_implicit::lattice::{keep, Struts}`). Struts from node
  to node; the border cuts each by samples and halving. Leaving out: cut struts
  go, then those with an end nothing else meets, again and again, then all
  pieces but the largest. The net: round each side of each cube the two ends
  of every stretch inside are joined, in pieces laid on the border. Known: cell
  10, a node in the middle of a ball of radius 21: 60 whole, 78 cut; 54 left
  after one round; the net has 156 struts. With a skin the cut ends are held
  by it.
- **Flat struts** are left out by their angle to the plate, unless they reach
  less across than a bridge. (1, 1, 1) stands at 35.26°.

What such a fill makes is written as triangles in 3MF, not as beams: the cells
are a leaf there. Not here: cells along a free skin, a cell size from any
field (the results of a study give one, geometry-from-results.md), rods along
the edges of Voronoi cells, holes to let powder out (a Hole on the result makes
them).

### 12.3 Beam lattices

`lattice@1` of kind `cubic`, `bcc`, `fcc`, `octet` or `kelvin`, period
`cell` on all three axes, strut radius a node (constant or a field),
optional node `blend`:

- The point is folded per axis, `q = |x − cell·floor(x/cell + ½)|`, into
  one eighth of the cell, `[0, cell/2]³`. Every kind is symmetric in the
  three mirror planes through a node and the cell centre, so the distance
  to the struts of that eighth (and their mirror copies, which lie on the
  eighth's faces) is the distance to the whole lattice. The diamond
  lattice is not mirror symmetric and is left out.
- The struts of the eighth, in units of half a cell: cubic, three axis
  struts from the node; BCC, the node to the centre; FCC, the three face
  diagonals; octet, FCC plus the links between face centres; Kelvin, the
  six edges of the truncated octahedron's quarter-hexagon.
- The value is the least capsule distance minus the radius. With a blend
  the struts and balls at the nodes are joined by a smooth minimum, so no
  crease appears on the mirror planes.
- A constant radius must be under a quarter of the cell (the struts of
  neighbouring cells would merge); a field radius is checked where it is
  read.

`lattice::find_lattice` finds the lattice node and what clips it (the
other side of the intersection that holds it); `lattice::beams` lists the
struts of the periodic lattice that meet the box, samples each at an
eighth of a cell, keeps the runs inside the clip (bisected to the
boundary, 40 steps), and gives each end the radius field's value: a
`sphere` cap at a node, `butt` where it was cut. Vertices are shared
between beams by position.

### 12.4 Part features

- `ImplicitBody.grading` (`Grading`, absent when constant):
  `thickness` (`Constant`, `Linear`, `Faces`), `cell` (`Constant`,
  `Linear`), `direction` (`Option<Reference>`; none: the part's Z) and
  `faces` (`Vec<FaceName>` of the input body).
- `Generator::LatticeFill(Lattice)` with parameters `Cell`, `Radius`,
  `Blend`, `Skin`.
- A grading adds parameters: `WallEnd` / `RadiusEnd`, `CellEnd` (linear),
  `WallFar` / `RadiusFar` and `Range` (by faces). Parameters a grading no
  longer reads are kept (a formula may name them).
- The expression reads the grading geometry through derived parameters
  `@dx @dy @dz` (direction), `@ox @oy @oz` (the input's lowest point
  along it) and `@length` (its extent along it), worked out on update
  from the input's bounds; and the faces through the leaf `faces0`. A
  face that is gone fails the feature (`err_ref_missing`); no face is the
  far value everywhere.
- A TPMS Fill with no grading writes the plain TPMS expression.

### 12.5 Dialogs

TPMS Fill and Lattice Fill have a Grading section: Thickness (Constant,
Linear along a direction, By distance from faces), Cell size for TPMS
(Constant, Linear), the end, far and range values, and two pick boxes:
Direction (a plane, line, edge or axis; empty: Z) and Faces (faces of the
filled body; a face picked with no body chosen also fills the Body box).
Choosing By distance from faces makes the Faces box active. Empty boxes
are never an error. A type change keeps the grading and its values.

### 12.6 3MF beams

File > Export as 3MF writes a result holding a lattice with the 3MF Beam
Lattice extension (public specification 1.2; own writer): namespace
`http://schemas.microsoft.com/3dmanufacturing/beamlattice/2017/02` as
`b`, listed in `requiredextensions`. The object's vertices are the skin's
(meshed with dual contouring at the preview cell) followed by the beams';
`<triangles>` holds the skin and is left out with no skin; then
`<b:beamlattice minlength radius cap="sphere">` with one `<b:beam v1 v2
r1 [r2] [cap1|cap2="butt"]>` per beam. Beams reach to the middle of the
skin (the clip is inset by half the skin), so they join it. Beams are
capsules; a node blend is written as a ball at every node where two or
more beams meet (the balls of Beam Lattice 1.2, namespace
`http://schemas.microsoft.com/3dmanufacturing/beamlattice/balls/2020/07`
as `b2`, not required: `b2:ballmode="mixed"`, a `<b2:ball vindex r>` per
node after the beams), of the largest radius there plus a quarter of the
blend (what a polynomial smooth union adds at most). A drilled result
(Hole, Pocket and their patterns, a chain of differences over the
fill) is written as beams too: the clip and the skin lose the removed
tools, so beams stop at the bores. A result something was added to
(Pad, Shaft) is written as triangles. STL and OBJ write the mesh.

## 13. Classic features on textures and keep-out zones

### 13.1 Classic features on a texture result

Hole, Pocket, Pad, Shaft, Groove, the three patterns and Mirror act on a
Generative Texture result (TPMS Fill, Lattice Fill, Implicit Graph, Shell
Field, Field Boolean, Mesh Conversion, an imported mesh) the way ordered geometrical sets work: with the geometrical set holding the
result in work, the command starts (it is not refused with
`err_in_work_set`), the feature is appended at the end of that set, and
it acts on the nearest earlier texture result in the set, which may be
the result of an earlier classic feature (`Document::texture_target`, a
walk back in the set). No target is stored: the position in the set is
the reference, as in an ordered set, so cut / paste and reorder need no
remap; the update order has an edge from the target. A feature in a set
with no texture result before it is refused as before (a file holding one
is not valid, `chk_solid_in_set`). A set in work with a texture
keeps every other command as it was.

The result is a new implicit result in the feature's own body slot; the
target is absorbed (hidden; one result shown for the whole chain), and
its tools are kept for the preview while the dialog is open
(`texture_ops::preview`).

Two paths, one behaviour for the user (`texture_ops::apply`):

- **In the field** while the target is implicit: the tool's B-rep
  becomes a `BrepDistance` leaf `tool<i>` of a copy of the target's
  graph; a remove-type tool is `difference(target, tool)`, an add-type
  `union` (bounds grown by the tool). The result is meshed at the
  target's preview cell like any implicit result, stays a field (Convert
  to Mesh makes it a mesh with sharp bore edges: dual contouring keeps the
  tool's creases), and chains: another feature, a fill of it, a Field
  Boolean read it as a field. Chosen over meshing at once because the
  field keeps the texture's accuracy and the exact tool, and a later
  parameter change rebuilds only the graph.
- **By mesh booleans** on a mesh target (a Mesh Conversion, an imported
  mesh, or a result already made by mesh booleans): the tool is
  tessellated at the target's tolerance (its Tolerance parameter, half
  its cell, 0.01 for an imported mesh) and welded, then
  `kangal_mesh::boolean` subtracts or unites, `make_manifold`, `separation`
  and `finish` make it closed and 2-manifold as written; a result that is
  not is a warning (`warn_gt_not_manifold`), the mesh kept. Such a result
  is `mesh_only`: Convert to Mesh and fills refuse it as input
  (`err_gt_mesh_input`), a later classic feature takes the mesh path.

Patterns and Mirror repeat the tools of the classic features they list
(`pattern::texture_tools`): each copy of each tool joins the result. The
whole result is not repeated (`err_tex_pattern_whole`), Keep
specifications is refused (`err_tex_keep_specs`), and a listed object
must be a classic feature on a texture in the same set, or a pattern of
such features (`err_tex_pattern_object`), whose copies are then repeated
too. Up to Last of a Hole or Pocket runs past the box of the whole texture
(`texture_reach.rs`). Up to Next, and Up to Last of a Pad, are refused as
on an empty body: a fill has no face to end on, and every strut would be
the next one, another at each place of the profile. Keep specifications
stays refused for the same reason: with lengths as limits, every copy is
the same as without it.

Every result of a classic feature records `chained`. The 3MF beam writer
then accepts only a chain of differences over the lattice (§12.6); anything
else is written as triangles.

### 13.2 Keep-out zones

TPMS Fill and Lattice Fill keep solid a sleeve around chosen faces of the
filled body (bolt bores, mating faces) and around other bodies of the
part: `ImplicitBody.keep_out` (`KeepOut { faces: Vec<FaceName>, bodies:
Vec<FeatureId> }`, absent when empty) and the parameter `Sleeve` (2 mm
when a zone is first picked). The generated expression is

```
union(intersection(inner, input),
      shell(input, Skin),
      intersection(union(offset(keepf, -Sleeve), offset(keep0, -Sleeve), ...), input))
```

with `keepf` the distance to the faces (a `FaceDistance` leaf) and
`keep<i>` the distance to each body (`BrepDistance`). Inside the sleeve
the result is solid whatever the lattice does there, so a hole later
drilled through it cuts solid material; the sleeve joins the skin where
they meet and is clipped to the body. With no zone the expression has
no keep-out term. A face that is gone or a body that is not a
solid fails the feature (`err_ref_missing`, `err_gt_not_solid`); the
filled body itself cannot be a keep-out body (`err_gt_keep_input`).
`dependencies`, `whole_bodies` and `remap_ids` cover both lists.

The dialog's Keep solid section has a Keep out pick box (faces of the
filled body, or a body node or a face of another body; a second pick
takes one out; a face picked with no Body chosen fills it) and Sleeve.

### 13.3 What is stored

`ImplicitBody.keep_out` and the `Sleeve` parameter. Hole, Pocket, Pad,
Shaft, Groove, patterns and Mirror may stand in a geometrical set after a
texture result, acting on it.

## 14. Convert to Solid

Convert to Solid (`gt_convert_solid`, Generative Texture tab, group Mesh)
turns a texture result into an ordinary B-rep solid that the classic
tools take: pick by face, fillet, pocket, measure, draw, B-rep export.

### 14.1 Feature and placement

`FeatureKind::SolidConversion(SolidConversion { source, tolerance,
face_budget, exact })` (parameters `Tolerance` and `FaceBudget`). It is a
solid feature that adds its solid to its body, like Close Surface (it is
listed with the adding kinds in `build::material_sign`). OK puts it in the
body in work when that body holds no solid feature yet, else in a new
body (`Body.N`), and makes it the In Work Object, so the next Fillet or
Pocket acts on the converted solid and never on the texture's own input.
The solid is made on update, not stored: it follows the texture. The
source is any texture result (`Document::is_texture`: implicit features,
Convert to Mesh, Hole / Pocket / Pad / patterns / Mirror made on one).

### 14.2 Tracing the surface to its source (`kangal_implicit::trace`)

`Tracer::trace(root, p)` walks the expression from the root to the node
that decides the value at `p` (the smaller of a min, the larger of a max,
the leaf inside an offset, shell, rigid move or smooth blend) and returns
`Source::Leaf { leaf, level, to_local }` (a distance leaf at the level the
expression takes it: 0 for the face itself, ±skin for a shell, −sleeve for
a keep-out offset; `to_local` the rigid move of patterns and mirrors),
`Source::Plane`, `Source::Sphere` or `Source::Free` (a TPMS, a lattice,
a field that is no distance). `Made.sources` maps each B-rep distance leaf
of the expression (by `Arc` pointer: `implicit::leaf_key`) to the body it
measures: the fill's input, inherited sources, keep-out bodies and the
tool bodies of classic features made in the field (Hole, Pocket, ...).

### 14.3 Classification (`texture_solid::classify`)

The texture is meshed at the tolerance (dual contouring, cell twice the
tolerance, `Quality::Export`). Each triangle's centroid is traced; a leaf
gives the nearest face of its body (`SolidDistance`, in the leaf's local
frame); the region key is (body, face, level, rigid move). The region's
surface is the face's surface offset by the level along its outward
normal (`shell::offset_surface`; exact for planes, cylinders, cones,
spheres and tori; a free-form face only at level 0), moved back to the
world by the inverse rigid move. A plane or sphere of the expression is
its own region. Free triangles, and every triangle when Exact faces is
off or the source is a mesh conversion, carry no region.

### 14.4 Mesh to solid (`kangal_kernel::mesh_solid`)

`mesh_solid(RegionMesh { positions, triangles, regions, surfaces },
MeshSolidSpec { tolerance, face_budget })`:

0. The mesh is checked closed; each fan of a pinched vertex gets its own
   copy, and vertices sharing one point move 1e-4 (at most a tenth of
   their shortest edge) into their own fans, so a boolean on the solid
   meets distinct points. Closed pieces holding no material go: sheets of
   no thickness (volume below tol³/1000) and inverted pieces in no
   positive piece. A mesher leaves both at sharp concave corners.
1. Region triangles grow into pieces (connected, all corners within the
   tolerance of the surface and normals within 45°); closed surfaces are
   cut open along a half plane through their axis so each piece is a
   disc (a seam edge).
2. Vertices on pieces snap onto their surfaces: one surface by closest
   point, two by `refine_point` onto the intersection, three or more by a
   damped Gauss-Newton corner. A vertex that would move more than the
   tolerance fails its piece (faceted).
3. Free triangles are decimated by quadric edge collapse (Garland and
   Heckbert) down to `face_budget − pieces`, piece borders locked or
   sliding along their piece, with an RMS limit of half the tolerance and
   a hard bound: every removed vertex is kept by the facet nearest it,
   and a collapse that would leave one farther than the tolerance from
   the facets around is refused. A collapse that would fold two
   triangles back onto each other across an edge is refused too, also
   where they share all three: the last four triangles of a small piece
   (the voids a wall and a skin leave between them) stay as they are.
4. Faces are built: a piece is one face on its surface; coplanar facets
   (within 0.25·LINEAR) merge into one planar face. Edges between two
   exact surfaces are their analytic intersection (line, circle, ellipse)
   when it passes through all border points, else a marched intersection
   curve; edges touching a facet are lines. Loops, outer loop by area,
   shells, voids by ray parity.
5. `check_solid`; faces named in its defects turn their pieces into
   facets and the build repeats (at most 8 attempts, the last all
   facets). Still invalid: `InvalidResult`.

The report gives exact and planar face counts, the largest deviation
(snap moves and facet distance from the mesh), whether the budget held,
the regions that were faceted, and the attempts. A budget the tolerance
cannot hold leaves more faces: the feature warns `warn_gt_solid_budget`.

### 14.5 Names

An exact face from a B-rep face is that face's name copied by the
conversion (`FaceName::copied(me, n)`: `n` = 1 for a skin's inner wall,
the nearest level inside the face, as Shell names its inner walls; 2, 3,
... for the other levels nearest the face first, 2 the face itself); a
plane or sphere of the expression `Side.<region+1>`;
a facet the new role `Facet.<k>` in the order of its first triangle.
Pieces of one name are numbered in mesh order. Facet names are as stable
as the mesh: an edge on an exact face keeps its name across updates, an
edge between facets may not.

### 14.6 Limits

* No quad remesh and NURBS fit of the free regions: they stay facets. The
  place for it is the `RegionMesh` contract: split the free triangles into
  patches, fit a B-spline surface to each and hand them to `mesh_solid` as
  more regions with surfaces. Snapping, edge building and the retry loop
  then take them like any analytic region.
* Folds at sharp concave edges are taken out by `kangal_mesh::fix_folds`
  (§15) on every export; a few folds in planes on grid planes are left
  (§15.4).
* Faces picked as keep-out zones (`FaceDistance` leaves) are not recorded
  in `Made.sources`: their sleeves are faceted (keep-out bodies are exact).

### 14.7 What is stored

`SolidConversion` and the face role `Facet`.

## 15. Folds, deviation and speed

### 15.1 The fold invariant

`MeshBody::folds(min_cos)` lists every edge used once each way whose two
triangles' normals meet at a cosine under `min_cos`; `FOLD_COS` is
-0.985 (about 170 degrees). It runs on a vertex-to-triangle table
(`body::Fans`) over the cores. `Converted::folds` is the count in the
finished mesh; the trial tests and `fold_tests` hold it at zero (one
synthetic plate at a bound, §15.4).

### 15.2 Taking folds out (`kangal_mesh::fold`)

Dual contouring folds where the grid cannot resolve a sharp concave
feature: a pocket's floor on a grid plane meeting a thin gyroid wall,
struts meeting at a lattice node, a sheet grazing a skin. `fix_folds`
works only where it folds, fold by fold, a few rounds:

1. the quad's other diagonal;
2. moving a corner of the fold, then a neighbour, towards the mass point
   of its crossings (Surface Nets' place), the centre of its neighbours or
   (a third corner) its mirror image across the fold's edge, pulled onto
   the surface, by the smallest of four steps that helps;
3. collapsing one of the fold's edges (link condition, both ends and the
   middle tried);
4. a fold in a plane: the patch whose triangles all lie in it is laid
   out again at the means of its neighbours with its rim held (Tutte),
   staying on the plane.

A change is kept when it leaves no more folds round it and fewer folds
and triangles facing against the gradient together; a sliver (lower than
1e-3 cell) counts as facing against, so no fold is traded for a triangle
of no height. Export runs it in `contour` (with the mass points) and
again after `finish` (whose sliver collapse can fold a few triangles
again), up to four rounds of fixing and cleaning. Preview skips it.

| Part (cell) | Folds raw | Folds left |
|---|---|---|
| graded gyroid lamp (0.6) | 740 | 0 |
| lattice bracket, octet (0.4) | 3 025 | 0 |
| drilled plate field (0.2) | 24 | 0 |
| mounting plate Mirror.1 at tolerance 0.1 | | 0 |
| mounting plate Mirror.1 at the solid's cell (1.0) | 131 | 3 |
| synthetic pocketed plate (1.0) | 224 | about 10 |

The crease tests (box, cylinder, gyroid slab, lamp wall) keep their
bounds.

### 15.3 Deviation measured everywhere, and refinement

Sampling the deviation is not enough: a drilled plate's bore rims can lie
some per cent over the tolerance between samples. `Converted::deviation` is
the largest |f| / |grad f| at every triangle's centroid (and the vertex
error). At export quality `kangal_mesh::refine` splits the longest edge of
each triangle farther than `REFINE_WITHIN` (0.45 cell) at its middle
pulled onto the surface, up to four rounds, skipping a split that would
turn a triangle over. The mounting plate converts at 0.1 with deviation
0.067, closed, 2-manifold, no folds and no warning.

### 15.4 Open

* A synthetic pocketed plate keeps about ten folds in planes where the
  cleanup tangles slivers on grid planes; the patch layout cannot always
  free them because their rim lies on the crease.
* Convert to Solid of the gyroid mounting plate test part (tolerance 0.5)
  reports a deviation of 0.58: two input vertices (one per mirrored half,
  z = 15.08, about 0.08 above the pocket's floor) end up 0.58 from every face
  of the result.
  - The deviation measures every input vertex no piece holds against all
    faces of the result, a piece's triangle on its exact surface, and the
    decimation bounds a removed vertex at its input place, not its snapped
    one.
  - The cause: `Decimator::within` drops the points a faceted triangle kept
    when a collapse leaves only exact triangles around (a strip of facets
    between two pieces collapses away). Refusing such a collapse when a kept
    point lies farther than the tolerance from the exact faces does not
    work: every one of the eight attempts then fails `check_solid` (the
    strips left behind do not build). A fix needs the strip either kept and
    built, or its points homed on the pieces' faces with the pieces' rims
    moved to them.
  `an_agent_converts_the_gyroid_mounting_plate_to_a_solid` and the fillet
  test `a_converted_gyroid_mounting_plate_takes_a_fillet` are ignored for
  this.
* In that conversion most of the time goes into `mesh_solid`, which makes
  several attempts (`check_solid` retries), with decimation a large part of
  each.

### 15.5 Speed

* Contour: each grid edge's crossing (point and normal) is found once
  over the cores and shared by its four cells.
* Convert to Solid's classification traces the sources over the cores
  (`par::map`, one tracer per thread), regions numbered after in triangle
  order.
* Decimation's best collapse per vertex orders the neighbours by quadric
  cost and checks the collapse only until one passes, which gives the same
  collapses as checking all of them.
