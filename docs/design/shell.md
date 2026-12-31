# Design note: Shell (Part Design dress-up)

- **Code:** `crates/kangal-kernel/src/shell/` (`mod.rs` the operation, `offset.rs`
  surface and solid offsets, `spline_offset.rs` spline walls, `steps.rs`
  step walls, `ignore.rs` faces to ignore, `gapped.rs`, `tests*.rs`),
  `crates/kangal-model/src/shell.rs` (names),
  `crates/kangal-cmd-part/src/commands/shell.rs` (dialog).
- **Behaviour:** Shell. Every kept face moves into the
  material by the default inside thickness (or its own, for an
  other-thickness face) and out of it by the default outside thickness
  (or its own: an other-thickness face may have an outside value too,
  `OtherThickness::outside`, the Other outside thickness row; the kernel's `ShellSpec::with_other_outside` gives the outer solid's
  offset that face's distance, and the cavity's reach is the largest);
  removed faces are left open; no face removed gives a closed hollow body
  (a void inside, two shells).
- **Rule:** a shell returns a solid that passes `check_solid`, or a
  `ShellError` naming the input faces involved. Never a broken solid, never
  a solid where a kept face silently lost its wall.

## 1. Method

The shell is two topology-keeping offsets of the input solid and one
boolean:

```
shell = outer − cavity
outer  = the solid                      (outside thickness 0)
       | offset_solid(solid, kept: +outside, removed: 0)
cavity = offset_solid(solid, kept: −inside_f, removed: +reach)
```

`reach` is the largest thickness of the request. A removed face moves *out*
by it, so the cavity passes through the removed face's plane and the
boolean opens it without coincident faces. A removed face that cannot move
out that far (a small hole whose offset would vanish, walls that would
cross) is retried with `reach / 4` and `reach / 16`. Only failures at a
removed face are retried; any other failure is the shell's.

The boolean's history gives each result face's origin: faces of `outer`
are `ShellFace::Outer { face }` (an outer wall, or the rim left of a
removed face), faces of `cavity` are `ShellFace::Inner { face }` (an inner
wall). The result is checked: every kept face has an Outer and an Inner
face, and no removed face has an Inner face. Anything else is `DoesNotFit`
(the walls consumed a face).

### 1.1 Surface offsets (`offset_surface`)

Exact, of the same surface type, same frame, for the analytic surfaces;
fitted for free-form faces:

| Surface  | Offset by `d` along its normal                         | Vanishes when            |
|----------|--------------------------------------------------------|--------------------------|
| Plane    | origin moved by `d·n`                                  | never                    |
| Cylinder | radius `r + d`                                         | `r + d ≤ 10·LINEAR`      |
| Cone     | radius at `v = 0` is `r + d / cos α` (origin moved to the new apex if negative) | checked per face (§1.2, `check_faces`) |
| Sphere   | radius `r + d`                                         | `r + d ≤ 10·LINEAR`      |
| Torus    | minor `m + d` (ring tori only)                         | minor ≤ 10·LINEAR or not a ring |
| Spline extrusion | extrusion of the fitted offset profile (`offset_extrusion`: the wall as a B-spline surface through the same fit, one row of it the new profile), so its edges on caps stay planar splines | as below |
| Swept arc about an axis (`Sweep`, §1.5) | the concentric arc about the same axis | the arc's radius ≤ 10·LINEAR |
| B-spline, other swept (`Sweep`) | fitted B-spline within `OFFSET_TOLERANCE` = 0.1·LINEAR, same parameters ([surface-fitting.md](surface-fitting.md) §5) | `1 − d·κ < 0.02` for a sampled principal curvature `κ` |

The fitted offset of a free-form face (rib and slot faces, NURBS faces,
variable fillets) stays within a tenth of the modelling tolerance of the
exact offset, so it meets the offsets of its neighbours within `LINEAR`
and the solid needs no per-edge tolerance. A fit that does not converge
is refused (`UnsupportedSurface`, "the offset of a free-form face could
not be fitted").
A fillet swept along a sampled spine (the root of a reducing tee) has
hundreds of pieces along it; its offset is refined across only.

### 1.2 Solid offsets (`offset_solid`)

The offset keeps the topology: the same faces, loops, edges and vertices
with new geometry.

1. **Faces:** each surface is offset by the face's own distance (signed by
   the face's orientation).
2. **Vertices:** a vertex is where the offsets of its faces meet. It is
   solved by Gauss-Newton from the old position (the residuals are the
   signed distances to each offset surface; the step uses a truncated
   pseudo-inverse from the Jacobi eigen decomposition of `JᵀJ`, so three
   or more faces, tangent pairs and over-determined corners all work). A
   vertex on a pole (a cone apex, a sphere pole) is handled on the axis.
   A vertex at the end of an edge along which two faces are tangent (a
   wall running into a round) is placed on that edge's exact offset (the
   old edge moved along the common normal) and moved along it by a
   one-dimensional Newton to meet its other faces (`on_tangent_edge`):
   Newton on two touching surfaces would leave a drift across the touching
   line, and the mapped edge through drifted ends would not fit.
   A vertex at the end of a seam (a hole's wall, a revolved face) is
   placed on the offset seam, the same iso-curve of the offset surface
   (an analytic offset keeps its frame, a fitted one its parameters), by a
   one-dimensional Newton along it to meet another face (`on_seam`). With
   only two faces at the vertex, Gauss-Newton has a line of solutions: when
   the other face's normal leans across the seam (a hole drilled at an angle
   to its floor or top) the one nearest the linear prediction drifts around
   the hole and the seam's two ends leave one iso-curve (test
   `block_with_an_oblique_hole`).
   A vertex whose faces do not meet in one point is `Vertex`.
3. **Edges:** an edge first tries a mapped candidate: a line parallel to the
   old one, or a circle coaxial with the old one, through the new start
   vertex. It is kept when it lies on both offset faces and ends at the
   new end vertex. An edge along an iso-curve of a free-form face (a seam,
   a tangent edge between rib faces, a boundary) then tries the same
   iso-curve of the fitted offset face, kept on the same test; tangent
   offset faces touch rather than cross, so intersecting them would be
   ill-conditioned. Otherwise the edge comes from the kernel's
   surface/surface intersection (exact branch or marched curve; a marched
   branch reaching the edge of a fitted face that has no extension, the
   rational direction of a rib, ends exactly on that edge). The
   branch through the new vertices is chosen and oriented like the old
   edge. Failing both gives `Edge`.
4. **Checks:**
   - `check_faces`: every boundary sample of a curved face, moved along
     its normal, lands on the new surface with its normal kept. This
     catches a convex round thinner than the wall, which gives
     `Curvature` with the local radius.
   - `check_tangent_edges`: two tangent faces (a smooth edge) offset by
     different distances never meet, which gives `TangentFaces`. The shell
     and the thickness call `offset_solid_stepped`, which puts a wall there
     first (§1.3).
   - The edges of the result keep their turning direction.
   - `check_solid` and `check_solid_deep` (faces do not cross) on the new
     solid. A failure gives `DoesNotFit` with the faces of the defects.

The offset walls meet at sharp edges: they are extended and intersected,
never rounded. An inner round of a filleted part therefore becomes a round
of radius `r − t` (convex edges) or `r + t` (concave edges).

### 1.3 Step walls between tangent faces (`steps.rs`)

Two tangent faces that move by different distances are parallel along
their common edge and never meet. That is the case of a removed top whose
rim is rounded, of a removed round, of one thicker side of a rounded box,
and of a thickness on one of several tangent faces. `offset_solid_stepped`
closes the gap with a *step wall*: the surface of the common normals along
the edge, from one moved face to the other.

1. **Topology first** (`steps::split`), with everything still in its old
   place: the step edge becomes two edges with a step face between them,
   and a vertex on step edges becomes one vertex per moved height, joined
   by a *riser* (an edge along the normal). Two step edges meeting at a
   vertex share the riser. A step edge that ends alone on a third face (a
   side's round running out on the flat bottom) has its riser in that face.
2. **Geometry** by the ordinary offset (§1.2, `rebuild`). The step's surface
   is exact where the edge and its normals allow: a plane on a line or
   circle, a cylinder or cone on a circle, an extrusion on a planar spline
   under one height; else a fitted B-spline.
3. **Labels.** In the cavity a step beside a removed face is that face's
   rim (`ShellFace::Outer { split: true }`, the removed face's name): the
   opening's edge. Any other step belongs
   to the inner wall of the face moved further (`ShellFace::Inner { split:
   true }`).

Refused: a vertex where three or more steps meet (`NoStep`, reported as
`TangentFaces`).

### 1.4 Faces to ignore (`remove_faces`)

*Faces to ignore* leaves faces out of the shell: a round thinner
than the wall, a small face that cannot be offset. The erosion of a convex
round of radius `r ≤ t` equals the erosion of the sharp corner it rounds,
so the walls are made from the solid **without** the face, its neighbours
extended until they meet (`kangal_kernel::shell::remove_faces`,
`shell/ignore.rs`):

1. **Topology.** The face must be a *strip*: one loop of two to four
   coedges, two *rails* (the edges with the two faces that will meet) and at
   most one *end* edge on each side between them (a cap face, the face's
   own seam, or nothing where the rails already meet). The rails are chosen
   among the opposite pairs: across faces that stay, tangent to the face (a
   round's rails), then the longer. Each end edge leaves its cap face's
   loop and collapses into a vertex (its two vertices merge); the second
   rail is replaced, in its neighbour's loop, by the first rail run as the
   face ran it, so the two neighbours now share one edge. Several faces are
   removed one after the other on the same working copy (a chain of rounds:
   the end between two rounds collapses with the first, the second is then
   a strip of three coedges).
2. **Geometry.** The new topology is refitted like an offset by zero
   (`offset::rebuild`, the second half of `offset_solid`): every vertex is
   placed where its faces' surfaces meet (Gauss–Newton from its old place,
   seam vertices on the seam's iso-curve), every edge gets the curve where
   its two faces meet (the old curve's kind through the new vertices when it
   fits, else the intersection branch nearest the old edge), and the solid
   is checked deeply. A rail of a round along a straight edge becomes the
   line where the two planes meet; the rail of a round around a cylinder's
   rim becomes the rim circle.
3. **Shell.** With faces to ignore, `shell` builds this *base* solid first
   and makes the cavity (and the outer offset, when there is an outside
   thickness) from it; result faces are mapped back to input faces. With no
   outside thickness the outer side is the input itself, so the ignored
   rounds stay round outside and the inside has sharp corners. An ignored
   face has no inner wall; a face cannot be both removed and ignored
   (`BadValue`).

**Islands.** Faces whose whole border is complete loops of faces that stay (all
faces of a boss, a pocket or a hole) are left out with these loops; nothing is
extended.

**Bosses too thin to be hollow** stay solid without being asked for: when a
shell without outside thickness is refused, the bosses on flat faces whose foot
is no wider than two walls, or that hold a full cylinder no thicker than the
wall, are ignored and it is tried once more (`ignore::solid_bosses`). When that
fails too, the first refusal is told.

Limits, refused with `CannotIgnore` (`err_shell_ignore`, naming the
faces): a face with holes or more than four edges (a corner blend with
three rails), rails that do not border two distinct other faces, or
neighbours that do not meet when extended (the refit or the deep check
fails). Thickness takes faces to ignore too (`err_thickness_ignore`).

### 1.5 Rounds whose ball reaches the axis (`revolved_sweep.rs`)

`Surface::Torus` holds ring tori only. A fillet round a circular edge of
radius `R` with a radius near `R / 2` or more (a flask's shoulder, 18 on
36) has its ball's centre no farther from the axis than its radius, and is
made as a swept surface. That surface has hundreds of rows, and every
operation treated it as free-form: its offset was fitted, its intersections
with the coaxial walls beside it were searched by subdivision, its moments
integrated row by row.

`SweepSurface::revolved` recognises such a sweep once: an arc turned about
an axis, every point of a grid of four per row and eighths across within a
tenth of `LINEAR` of the horn or spindle torus. Then

- its offset is the concentric arc turned about the same axis, a sweep with
  the same parameters (`revolved_sweep::offset`), exact to that tolerance;
- its intersections with surfaces about the same axis are circles;
- a spline edge that clearly passes the tube by is known not to meet it;
- its moments are integrated on the closed form.

The fillet makes the two rims of such a round circles (`rim_circles`)
instead of splines of hundreds of spans, so the walls beside it, too, are
sampled, offset, cut and measured in closed form.

A flask of radius 36 with a shoulder of 18, a neck of 8 and a wall of 0.8
takes 0.19 s to shell and 0.04 s to measure in a release build, against 3.9 s
and 9.2 s with the round treated as free-form (`tests_flask.rs`).

### 1.6 Edges with a gap (`gapped.rs`)

Faces that do not meet exactly (kernel.md §4) have offsets that do not either,
and where they run into each other smoothly, intersecting the offsets finds a
line far away or none. For an edge with a gap, and the edges at its ends:

- a new vertex or a point of a new edge is moved to where the offsets of its
  faces are nearest, along the directions their normals determine. A direction
  they leave open (normals closer than about 0.03 rad) is damped, evenly, so
  that neighbouring points stay beside each other;
- the new edge is the old one's kind or an iso-curve if that fits, else a
  spline through such points, from one new vertex to the other;
- it may lie off its faces by 2.5 times the old gap and half of `LINEAR`. What
  it does is measured and becomes its gap; more is refused (`Vertex`, `Edge`).

`check_solid` and `check_solid_deep` run on the offset as on every other, and
the cavity is taken out by a boolean that is compared with its inputs
(booleans.md §18). For a body without gaps every tolerance is what it was.

## 2. Naming (kangal-core)

The shell's data names faces of the body before the shell:

- `removed: Vec<FaceName>`;
- `others: Vec<OtherThickness { face, thickness }>`.

The result names every face:

- **Outer side:** an input face's outer side, and the rim left of a
  removed face, keep the input face's name. Merged names stay merged.
- **Inner wall:** the inner wall made from input face `X` is named
  `inner_name(X, shell)`, which is `X` with `feature = shell`, `piece = 0`
  and `instance = { of: X.feature, number: 1 }`. Pattern instances are
  numbered from 2, so the name is never a pattern copy's. Sketches and
  later features on an inner wall follow it through upstream edits.
  Boxes and messages write it `Shell.1\Side.1[5] (inner wall of Rib.1)`,
  not as an instance.
- **Pieces:** faces split into pieces are numbered by `number_pieces`.

When redefining, a click on an inner wall stands for the input face it was
made from. This is how the removed or other-thickness face is picked on
the shelled body.

### 2.1 Dress-up behaviour

Shell and Thickness are face dress-ups (`FeatureKind::is_face_dress_up`):

- **Patterns and Mirror:** a Shell (or Thickness) is not accepted as
  an object to pattern or mirror; it acts on the whole body. Picking one
  as an object is refused with `err_pattern_object_whole_body`. Patterning
  or mirroring the current solid still copies the shelled body.
- **Delete:** like Edge Fillet, a shell is a kept dress-up (`delete_kept`):
  deleting a feature that made some of its faces keeps the shell and drops
  only the lost face names (`drop_lost_faces`). When every named face
  would be lost (or every removed face), the names stay and the shell
  fails at update, so the user sees which faces to pick again.

## 3. Parameters and stored data

- **Parameters:**
  - `InsideThickness` (row `f_shell_inside`).
  - `OutsideThickness` (row `f_shell_outside`).
  - `OtherThickness.<n>`, 1-based in selection order. The dialog's Other
    thickness row edits the last face picked, and a formula on that row
    becomes a relation on that face's parameter only.
- **Stored:** feature kind `Shell` (`docs/format/kpart.md`). `Shell::ignored`
  holds the faces to ignore (absent when empty), box `f_shell_ignored`.

## 4. Refusals

| Case | Kernel | Message key |
|------|--------|-------------|
| Negative thickness, inside + outside = 0 | `BadValue` / dialog check | `err_shell_value` |
| Every face removed | `AllFacesRemoved` | `err_shell_all_removed` |
| A kept face with no wall | `NoWall` | `err_shell_no_wall` |
| A free-form offset that could not be fitted | `UnsupportedSurface` | `err_shell_surface` + reason |
| Wall ≥ a convex round's radius | `Curvature` | `err_shell_curvature` + "radius r" |
| Three or more tangent faces with different thicknesses around one vertex | `TangentFaces` | `err_shell_tangent` |
| Walls around a vertex / along an edge that do not meet | `Unsupported` | `err_shell_unsupported` + reason |
| Walls thicker than the part, faces vanishing, walls crossing | `DoesNotFit`, `Boolean` | `err_shell_fit` |
| An input edge shorter than `SHORT_EDGE` (1e-3 mm) whose offset vanishes or turns | `ShortEdge` | `err_shell_short_edge` + "edge length" |
| A face to ignore that is not a strip, or whose neighbours do not meet when extended | `CannotIgnore` | `err_shell_ignore` |

Each message names the faces in words (`Pad.1 side face 2`, …).

**Short input edges:** a fillet that ends where a line meets an arc
tangentially can leave a stub edge a micrometre long between its cylinder and
torus faces. Its offset falls below the tolerance or turns with rounding
whatever the thickness, so blaming the thickness would be wrong. When an
edge's offset fails, or the offset solid has a degenerate edge, at an input
edge shorter than `SHORT_EDGE`, `offset_solid` returns `ShortEdge` and the
message names the earlier feature's faces. Thickness shares the path
(`err_thickness_short_edge`).

**Rounds thinner than the wall:** a convex round smaller than the wall is
refused with `Curvature` without faces to ignore. Put
the round in the Faces to ignore box (§1.4): its neighbours are extended to
a sharp inner corner and the outer round stays.

**Showing and ignoring the failing faces:** while the dialog says why the
shell cannot be made, the faces the message names are drawn highlighted
(`Command::at_fault`, features.md §11), and for the refusals about single
walls (`err_shell_curvature`, `_surface`, `_unsupported`, `_fit`) the button
*Ignore the failing faces* moves them into Faces to ignore. A face that is no strip is then refused with
`err_shell_ignore`; a click in the box takes it out again.

## 5. Tests and tolerances

Kernel (`crates/kangal-kernel/src/shell/tests.rs`). Volumes are of the exact
solid (`check_solid` passes for every result):

- **Exact, to 1e-9 relative:**
  - open box, closed box (two shells), outside thickness, other-thickness
    face, two faces removed;
  - cylinder cup (848π), cone cup;
  - L bracket open and closed;
  - rounded box (the exact rounded-rectangle formula);
  - block with a hole.
- **Within 1e-7 relative:** the hollow sphere (its volume is integrated
  numerically).
- **Within 1e-8 relative:** the housing with a rounded bottom, compared with
  the same cavity built by the fillet operation. A box drafted 2° with its
  four leaning corner edges rounded R8, shelled 2.5 closed,
  against horizontal sections integrated by Simpson (exact for them).
- **Tangent openings, exact:** a box with one top edge filleted and its top
  removed; a cylinder cup with a toroidal rim fillet, with and without
  outside thickness. Within 1e-8: a housing rounded all round, open at the
  top.
- **Within 1e-6 relative:** the tee of two cylinders, whose inner edges are
  marched intersection curves.
- **Refusals:**
  - a round thinner than the wall;
  - walls too thick;
  - bad requests;
  - a wall thicker than the rounds of a free-form tube.
- **Free-form faces** (fitted offsets; behind `--features slow-tests`
  except the first): the offset of the block's NURBS top; the NURBS-topped
  block shelled open at its top and at its bottom (within 1e-7 of Simpson
  integrals of the exact offset heights); a free-form tube opened at both
  ends (within 1e-7 of `10·(L·t − π·t²)`); a rib along a spline opened
  at both ends, a hollow bent pipe with ring rims (within 1e-6 of the
  section-area ratio). All pass `check_solid_deep`
  and are watertight.

Whole parts (`crates/kangal-kernel/src/shell/tests_parts.rs`): a housing with
rounded corners, one side between rounds removed alone and with the top, or
thicker than the rest (exact); a pump cover hollowed through its hub and rib
round six bolt holes, its hub top thicker (1e-8), too thick refused by name;
the lofted barrel of a hair dryer open at its mouth, with a thicker rear (slow test).

Core (`crates/kangal-commands/tests/part/session_shell_tests.rs`):

- the empty dialog;
- removed and other-thickness picks;
- formulas;
- undo/redo, save/open and redefinition;
- an upstream edit;
- the refusals in words;
- a top with a rounded rim opened along the tangent edge;
- a rib along a spline opened at both ends: a hollow pipe (slow test).

Core (`crates/kangal-commands/tests/part/session_pattern_objects_tests.rs`): Delete keeps
a shell that also names a face of another feature; a pattern or mirror
refuses a shell as an object.

Their volumes are mesh volumes: exact for planar parts, within 1% for the
cylinder cup.

## 6. Performance

The cost is two offsets plus one boolean. Most of it is `check_solid_deep`
on the offset solids, which is prefiltered by bounding boxes. Large parts
with many curved faces have not been profiled.
