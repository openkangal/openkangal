# Design note: boolean operations

- **Code:** `crates/kangal-geom/src/boolean/`. Builds on [kernel.md](kernel.md) (data
  model, seams and poles, checker) and [intersections.md](intersections.md).
- **Rule:** a boolean returns `Empty`, a solid that passes `check_solid`, or
  an error that names the input faces / edges involved. Never a broken solid,
  never a guess.

## 1. API

```rust
pub fn unite(a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError>;
pub fn subtract(a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError>;   // a − b
pub fn intersect(a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError>;
pub fn boolean(op: Operation, a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError>;

pub enum BooleanResult { Empty, Solid { solid: Solid, history: History } }
pub struct History { pub faces: Vec<FaceOrigin>, pub edges: Vec<EdgeOrigin> } // indexed like the result
pub struct FaceOrigin { pub source: FaceRef, pub merged: Vec<FaceRef>, pub split: bool, pub flipped: bool }
pub enum EdgeOrigin { Copied(EdgeRef), Piece(EdgeRef), Intersection { a: FaceId, b: FaceId }, Merged(Vec<EdgeOrigin>) }
pub struct FaceRef { pub operand: Operand, pub face: FaceId }   // Operand::{A, B}
pub struct EdgeRef { pub operand: Operand, pub edge: EdgeId }

pub enum BooleanError {
    InvalidInput { operand, defects },            // an input fails check_solid
    EdgeFace { edge: EdgeRef, face: FaceRef, error: IsectError },
    FaceFace { a: FaceId, b: FaceId, error: IsectError },   // e.g. Uncertain
    Unsupported { a: FaceId, b: FaceId, what },   // not produced by the imprint (§14)
    Imprint { face: FaceRef, what },              // a face could not be split
    Classification { face: FaceRef, what },       // no trustworthy ray, inconsistency
    Assembly { what },                            // pieces do not close
    Touching { a, b },                            // the result would touch itself (§15)
    InvalidResult(Vec<Defect>),                   // assembled solid fails check_solid
    Stopped,                                      // the caller stopped the operation
}

pub fn check_solid_deep(solid: &Solid) -> Result<(), Vec<Defect>>;   // check.rs, §9
```

Inputs may have several lumps and voids; the result may too.

## 2. Pipeline

| Step | Module | What |
|------|--------|------|
| 0 | `mod.rs` | `check_solid` on both inputs (`InvalidInput`) |
| 1 | `imprint.rs` | Edges × faces, faces × faces, vertices, edge pieces, cut edges, coincident imprint |
| 2 | `graph.rs` | Faces with cut edges rebuilt by a walk in the parameter plane |
| 3 | `mod.rs`, `classify.rs` | Every face piece: on (same / opposite), inside, outside the other solid |
| 4 | `mod.rs` | Selection by the operation table; pieces of B flipped in a subtraction |
| 5 | `assemble.rs` | Non-manifold edges and vertices separated, faces and edges merged, shells and lumps |
| 6 | `mod.rs` | `check_solid` on the result (`InvalidResult`) — in every build |

**Release builds also run `check_solid` on every result.** It costs one
tessellation and is the only guarantee of the kernel's rule; the booleans are
far more expensive anyway (every face pair is intersected). If profiling
ever shows otherwise, a flag can skip it for intermediate results of a chain,
never for a result that reaches a document.

`boolean` keeps its recent results by the content of both solids and the
operation (`recent.rs`; long-operations.md, "The same result is computed
once"). `regions.rs` says beforehand whether two solids are surely apart, by
many small boxes over their skins; patterns use it to cut instances whose own
boxes meet in one boolean (features.md §13).

### 2.1 Workspace: shared topology

Both solids' vertices and edges live in one workspace (`workspace::Workspace`):

- **Vertices** within `tol::LINEAR` are one vertex (spatial hash; the first
  one keeps its position). A's vertices are added first, then B's, then the
  intersection vertices.
- **Edges** with the same end vertices and the same geometry (the middle of
  one within 10·`LINEAR` of the other) are one edge, possibly used in the
  other direction. So an edge of A lying in a face of B, the boundary of a
  coincident face and an intersection piece along an existing edge all become
  one edge that both solids' pieces use; sewing is then by identity.

### 2.2 Intersections (step 1)

1. **Edges × faces:** `curve_surface_in(edge, face surface)` for every edge
   of one solid and every face of the other with overlapping boxes (face
   boxes from a coarse tessellation, enlarged by 1 % + 10·`LINEAR`; the
   samples of a curved edge add 15 interior points, since a short arc is
   tessellated by its two ends only and its box would miss its bulge, for
   example a short ellipse arc that a fillet tool's edge crosses). A hit
   inside or on the face (§4) is a vertex; a transversal hit inside is
   refined by Newton on the **three surfaces** that meet there (the edge's
   two faces and the other face; `refine3`, accepted only when the normals
   are independent and the move is within 10·`LINEAR`). An edge lying in
   the surface (`on_surface`) is intersected with the face's edges
   (`curve_curve_in`; hits and overlap ends are vertices).
2. **Faces × faces:** `surface_surface` on the overlap of the face boxes.
   `Coincident` pairs are recorded. Two **planes within `LINEAR/2` of each
   other over the whole overlap box are coincident too**, even when their
   normals differ by more than `ANGULAR` (a face rotated by 1e-8 rad: their
   intersection line would be undefined within the tolerance band). A
   B-spline patch whose control points lie in one plane counts as that plane
   here. Exact
   curves are kept (lines clipped to the overlap box, rays from their apex);
   `Marched` curves become edges too (§14); `Uncertain` gives `FaceFace`
   with the two faces. Junction points inside both faces are vertices;
   isolated touching points are not imprinted.
3. **Edge pieces:** every input edge is split at every workspace vertex
   within `LINEAR` of it (strictly inside its range). "Any vertex on an edge
   splits it" makes the imprint consistent without bookkeeping of where a
   vertex came from.
4. **Cut edges:** every intersection curve is cut at the vertices on it
   (closed curves without any get one). Only the vertices in the overlap of
   the two faces' boxes are looked at; a closed curve that meets none there
   takes one it passes elsewhere before it gets a new one, and a curve in
   neither face gets none (`begin`). The input edges are split by then, so a
   new vertex on a rim would cut a later curve along that rim into pieces
   that are not the rim's. Each piece is classified by its
   middle (`where_on`, three fall-back points) in both faces: inside face A
   and inside-or-on face B → a cut of A; the symmetric case → a cut of B
   (a piece along an edge of B is only a cut of A). The piece is a workspace
   edge with origin `Intersection { a, b }` unless it matches an existing
   edge.
5. **Coincident faces** imprint each other's boundary: every piece of a
   boundary edge of B's face lying inside A's face is a cut of A's face and
   vice versa. Seams are not imprinted (they are not boundaries).

### 2.3 Vertices, seams and poles

- A cut curve crossing a seam crosses the seam **edge**, so step 1 makes a
  vertex there and the curve is cut at it; seams need no special case.
- A curve through a pole (sphere pole, cone apex) passes through the face's
  pole vertex, which is in the workspace: the curve is cut there. The face
  walk splits the pole segment of the parameter plane at the `u` where the
  cut arrives (§5).
- A cut **along** a seam (the plane through a torus's outer equator) makes
  that seam a real boundary of the face: it is not joined in the walk.

## 3. Tolerances

One policy, from `tol.rs`: `LINEAR` for "same point", "on the curve", "on the
surface"; `PARAM` for parameter ranges; `CLOSE` for loop closure; `ANGULAR`
via the intersection layer. Derived values: 10·`LINEAR` for matching edge
geometry and for "a ray starts on a surface"; `LINEAR/2` for coplanar faces
over their overlap. Nothing is per entity: every result curve is an exact
analytic intersection, every vertex is refined onto its surfaces.

## 4. Faces in the parameter plane (`chart.rs`)

`FaceChart` maps a face's loops into the unwrapped parameter plane as in
`uv.rs` (seams on both sides, pole segments; holes shifted by whole periods
into the outer loop's window, see `uv::align_holes`) and keeps the exact
boundary curves. `contains(p)` for a point on the surface:

1. the nearest non-seam boundary edge (exact `project_in`): within `LINEAR`
   → **On**;
2. within the chord band of the samples (8 × sagitta at 128 segments per
   turn + 10·`LINEAR`): **exact local test** — the side of `p` relative to
   the edge (`(p − q) · (n × t)`, material on the left), or at a vertex the
   sector between the outgoing and the reversed incoming tangent (around the
   outward normal; any sector of the vertex counts); a cusp → **Near**. A
   seam that leaves the vertex is no boundary: a point on it lies between two
   sectors and is **In** (`Corner::across`). Bodies turned about one axis have
   their seams in one half-plane, so their crossings beside a rim lie exactly
   there;
3. otherwise polygon parity in the parameter plane, tried at every period
   shift, with a fixed 1e-9 nudge against exact degeneracies (a point on a
   seam line).

Interior points of pieces: the middle of the widest scan-line interval of the
parameter polygon, scored by its clearance in both directions in surface
units.

## 5. Face splitting (`graph.rs`)

Half-edges of one face: its boundary co-edges (one direction), its cut edges
(both directions, placed in the period where their middle is inside the face)
and pole segments. Nodes are (vertex, parameter position): one vertex on a
seam is two nodes; at a pole the `u` along the pole segment distinguishes
them, and pole segments are split at the cut nodes on them. The walk takes
at every node the first outgoing half-edge clockwise from the reverse of the
arrival (counter-clockwise for reversed faces), so the face is always on the
left. The angles are compared a short distance from the node, from each
curve's tangent and curvature there (the circle through its first three
samples): curves tangent at the node, such as a hole's circle touching the
circle that bounds the face, are told apart by how they bend, not by the
angle of a first chord that depends on how finely each was sampled. Samples within 1000 tolerances of the node are left out: a cut is
traced on beside a seam it ends on, and a sample within the tolerance of the
seam is given the seam's parameters, so the first chord showed the seam's
direction and the walk would take the wrong way (a groove along a helix
ending on the seam of a sleeve, or crossing the smooth joint of its own two
halves; `rib/tests_seam.rs` in the kernel). Then:

- cycles that use one seam edge in opposite directions are joined (the seam
  is no boundary), with the period shift that makes the seam coincide;
- a cut edge used in both directions by one cycle separates nothing (a
  dangling cut, a bridge, a tangent line through a wrapped face): it is
  dropped and the walk repeated;
- cycles with positive area (relative to the face orientation) are outer
  loops, negative ones holes, each assigned to the smallest outer loop that
  contains a point just outside it.

## 6. Classification (`mod.rs`, `classify.rs`)

1. **On:** a piece of a face with coincident partners whose interior point is
   inside a partner is `OnSame` / `OnOpposite` by the outward normals.
2. **Rays:** `point_in` casts a ray (24 fixed directions) and counts the
   transversal hits inside faces of the other solid (`curve_surface_in` on a
   line, exact). A direction is not trusted when a hit inside a face is
   tangent or singular, on or near the face boundary, within 10·`LINEAR` of
   the start, or the ray lies in a surface. No trusted direction → no answer.
3. **Propagation:** after the imprint the other solid's boundary consists of
   intersection edges and edges both solids use; across every other edge the
   two pieces have the same class. Pieces are ray-cast largest first and the
   class flows across these "clean" edges — this classifies slivers no ray
   can (a face 1e-6 above another).
4. **Cross-check:** every propagated piece is ray-cast as well; a trusted ray
   that disagrees means an intersection was missed → `Classification` error
   ("inconsistent classification"), never a wrong solid.

## 7. Selection

| Operation | Pieces of A kept | Pieces of B kept |
|-----------|------------------|------------------|
| Unite | Out, OnSame | Out |
| Intersect | In, OnSame | In |
| Subtract | Out, OnOpposite | In (flipped) |

Hence: identical solids give A (∪, ∩) or `Empty` (−); boxes sharing a face
glue (OnOpposite dropped); a pocket flush with a face removes that face's
piece (OnSame dropped in −).

## 8. Assembly (`assemble.rs`)

1. **Balance:** every edge must be used equally often in both directions,
   else `Assembly`.
2. **Non-manifold edges** (four or more uses: results touching along an
   edge): the uses are sorted by angle around the edge; a material wedge is
   between a face and its successor; each wedge pair gets its own copy of the
   edge.
3. **Non-manifold vertices:** every fan of faces around a vertex (the walk of
   the checker) gets its own vertex.
   **Decision:** solids touching along an edge or at a point give **separate
   lumps** with their own copies of the touching edge / vertex — never a
   non-manifold solid. (`check_solid_deep` accepts lumps that touch, and
   rejects shells of one lump that touch.)
4. **Seam flags** are recomputed (both uses in one face).
5. **Face merging:** adjacent faces on the same surface with the same outward
   orientation (unite of boxes sharing a face, coplanar tops) are merged: all
   their co-edges except the shared ones are mapped into the chart of the
   first face (by (operand, index): A first), aligned by whole periods across
   the shared edges, and rebuilt by the face walk. The alignment runs
   through shared edges off the surface's period lines first; a shared edge
   along a period line (the seam line) whose two sides land a whole period
   apart stays in the merged face as its seam (a cut whose boundary runs
   exactly along a cylinder's seam, such as a fillet run-out on a boss).
   When the alignment is otherwise inconsistent or the walk gives
   more than one face, the faces stay separate.
6. **Edge merging:** two edges meeting at a vertex of degree two, on the same
   line / circle / ellipse, with the same seam flag and the same faces on
   both sides, are joined (circles may close into a full circle).
7. Unused edges and vertices are dropped.
8. **Shells** are connected components; positive mesh volume → outer shell,
   negative → void, assigned to the smallest outer shell containing an
   interior point of it (ray casting); a void outside every outer shell, or a
   zero-volume shell, is an `Assembly` error.

## 9. `check_solid_deep` (`boolean/deep.rs`)

After `check_solid`, every pair of faces with overlapping boxes is
intersected; the exact curves are sampled (64 points per curve), marched ones
on their skeleton, polished onto both surfaces (§14):

| Pair | Defect when |
|------|-------------|
| Faces of one shell | a sample strictly inside both faces (`FacesCross`); coincident faces overlapping |
| Shells of one lump (outer and voids, voids among themselves) | a sample inside or on both (`ShellsTouch`), an isolated touching point inside both |
| Shells of different lumps | a sample strictly inside both (they cross), coincident faces overlapping |

Then every lump's outer shell must lie outside the other lumps
(`LumpsOverlap`, ray casting an interior point; a lump in another lump's void
is fine) and every void inside its own outer shell (`VoidOutside`). Limits:
sampling can miss a crossing shorter than the sample spacing; cost is
quadratic in the number of faces (tests only).

Faces of one shell of which one is free-form (B-spline or sweep) are first
told apart by their triangles (`boolean/apart.rs`): intersecting surfaces that
run tangent into each other, as a round and the face beside it do, take
minutes to intersect on a rounded free-form body moved inward for a shell
(about 200 s without this step, 16 s with it). Each
triangle gets a box that holds the surface over it (measured at four places,
doubled). In the triangles whose boxes meet, four points each are looked at:
when all that stand over the inside of the other face are clear of it and on
one side, for both faces, they do not cross and are not intersected. A foot on
the border of the other face stands over nothing of it. A
crossing smaller than a triangle can be missed, as with the samples above.

The pairs are looked at on the machine's threads, and a pair found good is
kept by the digests of both faces ([long-operations.md](long-operations.md),
"What a face was found to be"): a shell made again after a change elsewhere in
the part looks only at the pairs with a new face.

`check_solid_deep_near` (crate-internal) does the same for a solid made from
a valid one by changing some faces (Draft Angle): only pairs with a changed
face are intersected (a face whose surface, or an edge or vertex of whose
loops, moved); two unchanged faces meet as they did in the input. Lumps and
voids are checked in full.

`FaceChart::contains` (used by every sample) projects the point only onto
the boundary curves that can hold the nearest boundary point: each curve has
17 points and a box holding it (their box grown by twice their largest
spacing); a curve whose box is farther than the nearest of all these points
is skipped. The answer is the same; without this, projecting onto marched
curves is most of the cost of the deep check on a filleted part.

## 10. Tests (`boolean/tests.rs`, `boolean/fuzz.rs`)

Every result goes through `valid`: `check_solid`, `check_solid_deep`,
history totality (one origin per face and edge; every face lies on its
source face's surface, with the right `flipped` flag).

- **Case table** with exact volumes (tessellated at 512 segments, relative
  1e-9 for planar results, 1e-4 for curved ones), V/E/F counts, lumps and
  voids: boxes in general position (∪ 20/30/12, − 14/21/9, ∩ 8/12/6, both
  orders), sharing a face (∪ = one box 8/12/6), sharing part of a face, flush
  tops merged (16/24/10), pocket (16/24/11), through slot, one inside the
  other (void 16/24/12), identical (∪ = ∩ = A, − = Empty), disjoint,
  touching at an edge and at a vertex (two lumps 16/24/12); plate − through
  cylinder, core, plate ∪ cylinder, blind hole, boss, notch across a plate
  edge, horizontal tunnel; equal crossing cylinders (Steinmetz solid
  16r³/3; ∪, ∩, − with two lumps); sphere − / ∩ / ∪ box (caps), box inside
  a sphere (− gives Empty, sphere − box gives a void); box − sphere at a
  corner (planes through the sphere's axis and poles); truncated cone cut ⟂
  axis; cone cut through its apex (rays); sphere ∩ / − coaxial cylinder;
  oblique slabs through a cylinder (ellipses) and a truncated cone; torus cut
  by its equatorial plane (a cut along its seam), by a plane through its
  axis, by a plane ⟂ axis (Pappus); chains ((a − b) − c) ∪ d; history of a
  pocket and of a unite with merged faces and edges.
- **Identities on random placements** (deterministic LCG, random rotations):
  vol(A∪B) + vol(A∩B) = vol(A) + vol(B), vol(A−B) = vol(A) − vol(A∩B),
  (A−B) ∪ (A∩B) has the volume of A, ∪ and ∩ commute; 60 box pairs (exact),
  60 box / cylinder / sphere pairs (about a third with marched curves).
  `random_many` (`#[ignore]`): 1200 more pairs.
- **Near-degenerate sweeps:** a box slid across another's face and across a
  flush top in steps 1e-2 … 1e-7, through 0, both sides (offsets of 1e-6 =
  `LINEAR` included); a box rotated by 0 … 1e-4 rad about a line in the
  other's top face. Valid results on both sides, volumes continuous within
  1e-5.
- **Errors:** marched pairs whose surfaces nearly touch beside the curve →
  `FaceFace` / `Uncertain` (`near_tangent_cases_fail_cleanly`, §14); a broken
  input → `InvalidInput`.
- **Large models:** crossing cylinders 4 m across (`crossing_cylinders_metres_wide`):
  the vertex grid's cell count of an overlap box saturates, as it would
  overflow `i64` beyond about 2 m.

## 11. Known limits (honest)

- Pairs whose surfaces nearly touch beside a marched curve (estimated gap
  below `10 · LINEAR`, or sine of the angle below 4e-4; §14) fail with
  `FaceFace` / `Uncertain`. The `Unsupported` variant is not produced by the
  imprint; it stays for later limits.
- Trimmed faces are triangulated in charts without poles
  ([kernel.md](kernel.md) §6); folded triangles on a sphere face whose loop
  runs through both poles would put the mesh volume off.
- A projection centre of a sphere chart is accepted only if the projected
  rings are also simple (`trim::rings_simple`), largest clearance first:
  otherwise a long narrow lens can bend across itself and the face gets
  almost no triangles (test `sphere_minus_cylinder_rim_sliver`).
- Faces within the tolerance of each other are detected for **planes** only;
  two cylinders that differ by less than `LINEAR` but more than the
  intersection layer's coincidence test are intersected as distinct
  surfaces (tangent / `Uncertain` cases).
- Tangent contacts of faces along curves are imprinted and merged back by the
  simplification; isolated touching points are not imprinted (lumps touching
  at such a point are reported by `check_solid_deep` only if they are shells
  of one lump).
- A ray cast fails (→ `Classification`) only if every one of 24 directions
  grazes; propagation makes this rare, but a sliver piece that has no clean
  edge to a classified neighbour can still fail.
- The face walk orders half-edges by their curves a short distance from the
  node (§5); curves it cannot tell apart there could be ordered wrongly. The
  checker catches the resulting loops.
- Face merging gives up on groups that wrap around a periodic surface with
  seams at different places (two stacked cylinders with seams at different
  `u` stay two faces); the result is still valid.
- `check_solid_deep` is sampling-based (§9).
- Performance (optimised): box / box 0.5–2 ms, box / cylinder or sphere
  1–10 ms, sphere / sphere up to ~150 ms (curved charts and the cross-check
  ray casts dominate); no spatial index beyond face boxes, so large models
  are quadratic in the number of faces.

## 12. Naming from the history (naming.md)

The kernel stays ignorant of features; `kangal-core` maps the history to names:

- **Faces:** a result face with `split == false` keeps its source face's name
  (`name(A face)` or `name(B face)`). With `split == true` it is
  `Split { parent: name(source), k }`, `k` ordering the pieces of one source
  geometrically (e.g. by their interior point along a stable direction of the
  source surface: the feature's sketch axes for planar faces, `v` then `u`
  for curved ones). `merged` faces keep the name of `source` (A before B, the
  earlier feature; naming.md: "merged faces keep the name of the earliest
  feature"). `flipped` does not change the name (a pocket's walls are the
  tool's side faces).
- **Edges:** `Copied(e)` → the old edge's name; `Piece(e)` →
  `Split { parent: name(e), k }` (k along the edge); `Intersection { a, b }`
  → `Edge { faces: [name(A face a), name(B face b)], k }` (k when the two
  faces meet more than once, ordered along a stable direction); `Merged`
  → the name of its first part (or of the pair of faces now on both sides,
  which is what users mean). Edges and vertices of a result can also simply
  be renamed by the faces around them (naming.md: "edges and vertices are
  named by the faces that bound them"), using the face names above.

## 13. How features use this

- **Pocket and limits:** the tool prism is built from the sketch (with
  `prism`'s `FaceTag`s) and subtracted from the body. Faces of B (`flipped`)
  take the tool's `Generated { pocket, Side / EndCap }` names; faces of A keep
  theirs, `Split` where the pocket outline cut them. "Up to next / last /
  plane / surface" limits build the tool long and intersect or subtract
  against the limit ([up-to-limits.md](up-to-limits.md),
  [up-to-surface.md](up-to-surface.md)).
- **Shaft and Groove:** Shaft is `unite(body, revolved)`, Groove `subtract`
  ([revolve.md](revolve.md)). Coaxial cases (the common case: a groove in a
  shaft) are closed forms; non-coaxial revolutions against prisms need marched
  curves (§14).
- **Bodies, Add / Remove / Intersect:** direct calls of `unite` / `subtract` /
  `intersect` on the bodies' solids; `Empty` is a valid result (an empty
  body); several lumps are one body. History maps to names as in §12; feature
  failures report the `BooleanError` text (it names the input faces, which
  `kangal-core` can translate to user names).

## 14. Marched intersection curves as edges

Pairs without a closed-form intersection (cylinder / cylinder of unequal
radii or skew axes, cylinder / sphere off axis, cylinder / cone, cone / cone,
plane / cone parabolas and hyperbolas, oblique plane / torus, sphere / torus,
torus / torus, ...) give `IsectGeom::Marched` curves, which become edges.

**Representation — decision: `Curve::Intersection(Arc<MarchedCurve>)`.**

| | `Arc<MarchedCurve>` in `Curve` | per-solid curve table, `Copy` handle |
|---|---|---|
| evaluation | self-contained: every `curve.eval(t)` works as before | needs the table at every call (API change everywhere) |
| booleans | pieces share the skeleton by `Arc` | tables of A, B and the workspace must be merged and remapped |
| prism, clone, history, future serde | nothing to do | the table is carried and remapped by each |
| cost | `Curve` / `Edge` lose `Copy`: mechanical `.clone()` and one match arm in `kangal-core` export, `kangal-mcp` | dangling or stale handles possible |

The `Copy` loss is mechanical and checked by the compiler; a table spreads a
context argument over the whole kernel. Equality is by content; edge merging
treats two curves as one carrier when the `Arc`s are the same or equal.

**The curve** (`intersect/marched.rs`): parameter = chord length of the
skeleton, `[0, L]`; a closed curve is periodic with `L` (`Curve::period`), so
edges may run past `L`. `eval` interpolates the skeleton and refines onto both
surfaces in the plane ⟂ the chord (on both to ~1e-12 mm); `d1` is the unit
tangent `n_a × n_b`; `project` / `project_in` take the nearest skeleton chord
within the range and polish by Newton; `validate` checks the skeleton.
Splitting is a sub-range, reversal is a reversed co-edge (as for every
curve). `check_solid` additionally requires an open intersection edge to lie
within `[0, L]`; the edge-on-surface samples are refined points, so they lie
on both adjacent surfaces.

**Sampling** (`MarchedCurve::sample_params`, used by `uv::sample_edge` and
the boolean charts): every skeleton point, plus points so that each piece
turns at most `2π / segments` and is at most `(D / 2)·2π / segments` long
(`D` the curve's box diagonal): the chord error is that of a circle of radius
`D / 2`. Both faces of an edge use these samples: meshes stay watertight.
Skeleton points within `10·LINEAR` of an edge end are dropped (a range ending
a rounding error past a skeleton point made two coincident samples and
ruined the face triangulation).

**Intersections with marched edges** (chains of booleans): curve / surface
samples the signed distance densely (finer than the skeleton and than 5 % of
the radii of the target and the curve's own surfaces), bisects sign changes
and refines minima of `|distance|` as tangent contacts; a target equal to one
of the curve's surfaces is `on_surface`. Curve / curve minimises the distance
numerically along the marched curve. These are sampling methods (not the
complete polynomial methods of the analytic curves): a contact shorter than
the sampling spacing could be missed; the cross-check of the classification
(§6) turns such a miss into an error rather than a wrong solid.

**Nearly tangent surfaces.** A small angle alone does not make a cut edge
uncertain: the curve is computed on both exact surfaces (to ~1e-12), so its
position is as good as the surfaces. What is uncertain is a configuration
where the surfaces nearly *touch* beside the curve: then a tolerance-sized
change decides the topology (two curves merge or not, a bridge appears).
Across the curve (along `w = n_a × t`) the distance between the surfaces is
about `g(s) = sin φ · s + ½ k s²`, `k` the difference of their normal
curvatures along `w`; its extremum `sin² φ / (2k)` is how close they come
(`intersect::sine_and_gap`, `MarchedCurve::tangency`, over the skeleton
points of the piece). The imprint refuses a marched piece with
`FaceFace` / `IsectError::Uncertain` ("surfaces nearly tangent along the
intersection curve") when that gap is below `10 · LINEAR`, or when
`sin φ < 4e-4` (the smallest sine tested exact: crossing cylinders of radii
1000 and 1000 − 1e-4). A wider limit such as `sin φ < 1e-2` would refuse
exact cases: crossing cylinders of radii 1 and 1 − 3e-5, of 100 and
100 − 3e-3, and a sphere 3e-5 wider than the cylinder it nearly fills
(`nearly_equal_crossing_cylinders`, `sphere_just_larger_than_a_cylinder`).
Still refused: equal cylinders with axes 3e-6 apart (a 3e-6 saddle between
the curves), radii 3e-6 apart, a sphere 3e-6 wider
(`near_tangent_cases_fail_cleanly`). `Uncertain` from the intersection layer
(the tracer giving up on a long near-tangent crawl, subdivision too deep)
still fails the boolean.

Two rolling-ball fillets of one radius that meet at a corner are tangent where
their balls coincide (the entry of a bearing seat and its edge in the joint
face: a torus and a cylinder of radius 1). Their intersection is a figure
eight, and every branch ends at the crossing with the angle between the
surfaces going to zero. That is no uncertainty: the crossing is a vertex of its
own and the branches leave it at a plain angle, so a change within the
tolerance moves them but leaves them apart. Points of a branch are therefore
not counted where the other branch, `2 sin φ / k` away, is farther than a
twentieth of the distance to the crossing. A figure eight that is only nearly
closed (radii 3e-6 apart) has no crossing and is refused.

The deep check polishes the skeleton points of marched curves onto both
surfaces (`refine_point`) before testing them. Raw skeleton points are on the
surfaces only to about `LINEAR / 100`, so at `sin φ ≈ 8e-3` they sit 1.1e-6 off
the true curve, beyond the `On` band of the face charts, and an edge point would
count as inside both faces (`FacesCross`).

**Tessellation of seams** (`trim.rs`): the Lawson flip refuses only flips that
would *create* a triangle joining two copies of one point in space (both sides
of a seam). Refusing every quad that holds such copies leaves long fans of them
on a torus, whose trimmed faces have seams on all four sides. The edge to split
is chosen by its length along the surface in the parameter plane (two ends of
an edge wrapping round the tube are close in space); grid points lying exactly
on an edge are inserted; the developed cone keeps its rulings compressed (a
radial metric) so cone faces are not over-refined; needles are judged by their
chord error only.

**Tests** (`boolean/marched_tests.rs`): unequal and skew crossing cylinders
and cylinder / sphere off axis and cylinder / cone against volumes by
quadrature; plane / cone hyperbola (with a fold check of the apex face) and
parabola; oblique plane / torus, sphere / torus, cylinder / torus, torus /
torus, cone / cone by the inclusion–exclusion identities (at 128 segments,
2e-3 relative); chains (a − b cut again by a sphere across the marched
edges, (a − b) ∪ (a ∩ b) = a, a further cylinder); near-tangent pairs fail
cleanly. Every result passes `check_solid` and `check_solid_deep`.

**Cost.** A boolean with marched curves takes 20 ms – 1 s; the torus cases
dominate (trimmed torus faces at 512 segments take about a second to
tessellate).

## 15. Tangent contacts

Tools that touch a body without crossing it (a drill tangent to the flat
bottom of a hole, a boss whose wall touches a wall along its edge, a ball
in a bore of its radius) are handled by kind of contact:

1. **Contact inside a face that one side drops** (the drill's wall on a
   hole's bottom; the ceiling of a pocket; a cone lying on a floor
   along a ruling; a ball touching a floor at a point). Nothing has to be
   imprinted; the risk is the classification. On a symmetric piece the
   scan-line midpoints all fall on its axis, and for the drill that axis is
   the tangent line, on the hole's bottom, where no ray decides. So
   `chart::interior_uvs` gives up to six candidates (fractions 0.5, 0.3 and 0.7 of the scan intervals,
   best clearance first, `SAMPLE_POINTS`) and the rays try them in order
   until one decides.
2. **Contact along an existing edge** (a half-cylinder boss whose
   wall touches the body's wall along its bottom edge). The four uses of
   the non-manifold edge leave it in the same direction two by two, so
   sorting them by angle (§8.2) alone would pair them wrongly. Uses within
   `ANGULAR` of each other are ordered by how they bend away (`assemble::bend`: the
   normal curvature along the leaving direction, signed by the side); the
   edge is split in two, one for each solid, as in §8.3.
3. **Contact inside faces that both stay** (a hole beside a bore, walls touching along a segment in the material; a ball
   added into a bore of its radius). The result would touch itself along a
   line or curve, a wall of no thickness. The imprint records every
   `Contact::Tangent` cut span inside both faces (`Imprint::touching`);
   after the selection the boolean refuses with
   `BooleanError::Touching { a, b }` when both faces are kept through the
   contact (a kept piece around the point, or two kept pieces of the face
   meeting at it). Without the refusal the hole case would give a solid whose
   faces meet in their interiors and the ball case two lumps that overlap
   along the circle.

**Swept fillet and chamfer surfaces** (`Surface::Sweep`, the faces of a
fillet or chamfer along a closed chain) are not handled by the
intersections themselves. `SweepSurface::to_bspline` gives the same surface exactly as a
rational `BsplineSurface` (degree 3 periodic along the chain, rational
quadratic across, the sweep's own knots and weights; made once and cached);
`intersect::curve_surface::intersectable` substitutes it for every curve /
surface and surface / surface intersection.

**Curves crossing a region corner.** The face pair's region is the
overlap of the face boxes. A curve may cross the sides of the general
intersection's coarse cells only outside that region (a blade's small end
face against a cone hub); such seeds are followed into the region
([intersections.md](intersections.md) §5); regression
`marched_tests::a_blade_on_a_cone_hub` (four hub heights, three blade
positions, against quadrature).

**Tests** (`boolean/tests_tangent.rs`): the tangent drill along both axes
and through, against quadrature; the pocket ceiling, the cone on its side
and the ball on the floor, each continuous with the tool moved ±d off the
contact; the boss on the wall in both orders and a groove beside it; the hole and
ball cases refused as `Touching`; `sweep::tests::the_nurbs_form_is_the_same_surface`.

**Slivers.** A tool entering a face by a little (a cone
or cylinder on its side pushed 0.001 into a floor, a ball 1e-4 into it)
cuts the face along two near-tangent curves around a thin sliver. The
rule, by the depth `d` of the entry:

| Depth | Result |
|---|---|
| `d ≤ LINEAR` | a tangent contact (the intersections return one `Tangent` curve): handled as above; a union that keeps both faces is refused as `Touching`. |
| `LINEAR < d ≤ SLIVER` (`imprint::SLIVER` = 10 `LINEAR`, the distance within which the imprint takes two edges with the same ends as one) | refused as `Touching { a, b }` (the user reads "would touch along a line or curve"): the sliver's two sides would be one edge, which no tolerance can hold. |
| `d > SLIVER` | built in every operation (cut, common, union pass the deep check), but see the limits below. |

Three rules make this hold, each where every surface pair goes through it:

1. *Short arcs sampled as their chords.* The parameter-plane polylines
   (face walk, cut parity, loop orientation, measure) sampled a circle or
   ellipse piece by turn angle only (128 per turn): a piece of 0.045 rad
   would be one segment, its chord, and the chord of the tool end's arc that
   bounds the sliver *is* the sliver's other side: the walk would cycle, the
   probe of a cut fall on the boundary and loops come out reversed. So every
   curved piece has at least four segments (`uv::piece_segments`): the
   polyline is off its arc by at most 1/16 of the arc's sagitta, however
   thin the sliver.
2. *Sides of a sliver are not merged.* `Workspace::edge` takes two edges
   with the same ends within `SLIVER` of each other as one; for a sliver
   thinner than that the arc would become its chord. Two exact (not marched) curves more
   than `LINEAR` apart are different edges: the imprint records them
   (`Workspace::sliver`) and refuses as `Touching`, naming the face of A
   and of B along the sliver.
3. *The point of a tangent hit.* A curve dipping into a surface by less
   than `LINEAR` crosses it twice inside its tolerance band; the point of
   smallest `|distance|` is one of those crossings, up to the band's half
   width (some 1e-3) off the tangent curve of the faces, and the union would
   come back as two shells touching along the tangent line. So a tangent hit
   whose curve dips through the surface takes the extremum of the signed distance over its band
   (`curve_surface::deepest`), on the tangent curve; a curve that only
   touches or runs on the surface keeps the point closest to it (taking
   the extremum there too would move hits along flat bands).

Tests (`tests_tangent`): `tools_entering_a_floor_by_a_sliver` (cone in a
hole and on a block, cylinders ending on the floor, across the block and
in a hole, a ball; cut, common and union at 0.001, against the touching
tool; down to 5e-5 in the slow `tools_entering_a_floor_by_thinner_slivers`),
`slivers_thinner_than_the_tolerances_are_refused_as_touching` (2e-6 and
5e-6 refused in every operation; 1e-7 tangent); the cone on its side is
continuous at ±0.001.

**Limits.** Within `LINEAR < d ≤ SLIVER` a cone or a ball is refused by an
earlier step with another reason (the marched curve's near-tangent check,
`w_bool_undecided`; the ball's tiny cap gives no ray a decision,
`w_bool_missed`), not as `Touching`. Just above `SLIVER` (1.1e-5 and
2e-5) the common of the cone and a block fails in the assembly
(`w_bool_result`). All are refusals; none returns a solid.

## 16. Grazing hits at an existing vertex

An edge that touches a face tangentially (a generator of a drafted side
grazing the round on top of it, a fillet tool's joint arc grazing the
side it rolls on) is within `LINEAR` of the surface over a band some
1e-3 mm long; where the curve / surface intersection puts the hit inside
that band is a matter of rounding. On a drafted hull (plane sides
tangent to cone ends) rounded on its rim, such a hit can land 2.3e-6 mm along
the generator from the vertex the contact lines already meet at, beyond the
vertex merge distance. That would leave a stub edge 2e-6 mm long, over which a
shell or thickness fails.

So step 1 of the imprint asks the workspace first
(`Workspace::vertex_in_band`): a vertex already within `LINEAR` of both the
curve and the surface inside the hit's band *is* that hit, the nearest to
it when several; only otherwise is a new vertex made. A crossing hit (band
no wider than the tolerance) is unchanged. As every vertex of both solids
is entered before step 1, the vertex found is the exact one where the
fillet's contact lines and the tangent edge meet.

Regressions: kernel
`fillet::tests_cone::a_drafted_hull_rim_leaves_no_stub_at_the_tangent_joints`
(R3.2 to R5), `kangal-commands/tests/dress_up_after_edits.rs`, `a_round_before_the_shell_leaves_no_stub`
(R3.2 to R5 against the hand integral, the shell builds).

## 17. Faces that touch along an edge of one of them

Two halves of a body cut across a fillet, put together again: at the cut the
wall of one half runs on tangent into the fillet of the other. The faces touch
along an edge one of them has, and the intersection is taken beside it
([intersections.md](intersections.md) §5, "Contacts that are known"). For the
imprint this means:

- the edge cuts the face it runs through (`Imprint::along_edges`), as the
  boundary of a coincident face does;
- a piece of a cut that lies all in the tube round the edge is left out;
- a piece whose interior points and edges are within `LINEAR` of the face it
  touches lies **on** that face (`on_touching_faces`);
- where curves meet at such angles a hit is known only within its band. The
  vertex is put where the three surfaces meet, if that is in the band
  (`refine_in_band`); hits of an edge with the edges of a face whose surface
  holds it come last and take a vertex that is in their band already.

Two tubes of one radius end to end, the second typed 1e-4 rad off: their walls
run into each other for up to 1.6 µm, and are apart by 2e-7 mm there. The curve
in which they cross is lost in the tolerance. Such faces are **one surface where
both are** (`within.rs`): seen from every edge that lies in the other surface,
the gap stays within `LINEAR` as far as both faces reach. The pair is taken as
coincident, and the strip between the rims is there once. On the other side of
the axis the tubes stand apart by as much; that crack stays, as it is drawn.

## 18. Edges with a gap

An import may hold an edge that lies beside its faces by a known distance, its
gap (kernel.md §4). A tool face that crosses it meets the edge in one point and
the two faces in curves that pass that point as far off as the faces do. The
strict rule of §3 would leave these curves without an end.

- **Vertices** (`open_edges.rs`). The vertex is where the edge itself goes
  through the tool; it is not moved onto the faces, which may have no common
  point. It is noted with the faces of the edge and the gap. A cut curve is
  taken to a noted vertex of one of its two faces when both faces pass it
  within the gap and cross at a sine of 0.2 or more. No other vertex gets a
  wider tolerance than before. The curve crosses the rim of its face somewhere
  beside the vertex, not where it is nearest to it (a slanted cut); it is ended
  one gap inside the rim, or its last samples lie outside the face and cross
  the rim's own edge.
- **New edges** keep their exact curve. The distance from their ends to their
  vertices is their gap, times 1.25, and `check_solid` measures them by it.
- **Points** within the gap of an edge are *on* the boundary of its face
  (`FaceChart::contains`). A ray through the crack between two faces is
  therefore not trusted, and another is tried.
- **Refused** (`Imprint`, naming the face): an edge of the other body that goes
  through a face within the gap at its rim, and a cut that runs along the rim
  within the gap. Which of the two faces is hit is not known there.
- **The result is compared** with the inputs (`agree.rs`), beside
  `check_solid`: both sides of every face of the result, and points spread over
  the bodies, must be inside or outside as the operation says. One
  contradiction, or fewer than half of the faces comparable, and the operation
  fails. A split by a plane that reaches past the body is compared by the side
  of the plane; by any other cutter only against material that was not there
  before.
- `check_solid_deep` lets two faces cross within ten gaps of an edge with a gap
  they share.

Without a gap in either body none of this runs, and results are what they were.
No surface is changed. Tests: `tests_open_edges.rs`, and
`import/step/gap_use_tests.rs` in kangal-exchange on a block with a free-form roof
in two pieces.

## 19. Faces that nearly coincide

Two flat faces a few 1e-5 mm apart and turned by a few 1e-6 rad against each
other are not one plane (§3) and cross along a line. What follows from the small
angle `s` (its sine):

- **The line** is found from the cross product of the normals. `1 − (n·m)²` is
  `s²` too, but at 1e-5 rad it has six digits left: the line lay 1e-5 mm to the
  side, no vertex was on it, and nothing was cut.
- **Vertices** where an edge runs through such a face are refined onto the three
  planes down to a determinant of 1e-8 (`refine_in_band`).
- **A line without ends** in the middle of both faces is refused (`Imprint`).
- **The result is compared** with the bodies at 24 points spread over each body
  and their common box (`holds`, `agree::spread_over`): where two planes or two
  cylinders are less than 0.01 mm and 1e-3 rad apart without being one, where the class of a piece came from its neighbours and no
  ray from it said the same, and where the boxes overlap and no face was
  found to cross or lie on another. `check_solid` only says that a result is a solid.
  With a missed crossing two whole bodies are one, or nothing is left, and both
  pass it.

So such bodies give the right result or are refused by name. Refused are above
all bodies whose sides leave a strip thinner than 1e-5 mm (§15). Tests:
`tests_nearly.rs`.

## 20. Curves that come back to where they began

A flat face that touches the hole of a ring from inside cuts it in a figure
eight: two loops, each from the touching point back to it. Each loop is an open
curve with one vertex at both its ends.

- `on_curve` gives such a vertex both places on the curve. With one place a loop
  had no piece, and the common of the two bodies came out empty without a word.
- A loop that meets no other vertex gets a second one half way. An edge with one
  vertex means a whole smooth curve, a circle, to all that follows; a loop has a
  corner there. The vertex stays (`merge_edges` joins no edges into a closed one
  whose curve has no period).
- **An end in the middle is an error** (`Imprint`): where a cut runs on beyond
  its last vertex, inside both faces, it ends where neither has an edge. Before,
  that part was left out. Left alone are lines of contact, cuts along an edge
  the faces touch by, stretches within ten tolerances, and bodies with a gap
  (§18), whose cuts end beside the rim by design.

Tests: `tests_eight.rs`, a ring R 6, r 2 and a block from x = 4: 124.6156 in
common, 349.1255 left.
