# Design note: Draft Angle (Part Design dress-up)

- **Code:** `crates/kangal-kernel/src/draft/` (`mod.rs` the operation),
  `crates/kangal-model/src/draft_angle.rs` (faces, references, names, messages),
  `crates/kangal-cmd-part/src/commands/draft_angle.rs` (dialog).
- **Behaviour:** Draft Angle, constant draft. Every drafted
  face turns about its curve on the neutral element (the neutral curve,
  which stays where it is) until the angle between the face and the
  pulling direction is the draft angle. A positive angle makes the part
  thinner along the pulling direction (it comes out of the mould that
  way); holes get wider along it. The neighbouring faces are extended or
  trimmed. The Draft type also offers a variable angle (§1.6) and the
  reflect line of a round (§1.5).
- **Rule:** a draft returns a solid that passes `check_solid`, or a
  `DraftError` naming the input faces involved. Never a broken solid.

## 1. Method

### 1.1 New surfaces

| Face | Becomes | Condition |
|------|---------|-----------|
| Plane, outward normal `n` | the plane through its neutral line `L` (the plane ∩ the neutral plane) whose outward normal `n'` is perpendicular to `L`, has `n'·pull = sin(angle)` and is the solution nearest to `n` | not parallel to the neutral plane (`ParallelToNeutral`); the pulling direction must not run along `L` and the angle must be reachable (`Unreachable`) |
| Cylinder or cone | the cone with the same axis and frame through its circle on the neutral plane, half angle `−σ·s·angle` (`σ` = −1 for a reversed face such as a hole, `s` the sign of axis·pull) | axis along the pulling direction and neutral plane square to it (`UnsupportedSurface`); the circle on the neutral plane has a positive radius |
| Torus about the pulling axis (a round between drafted faces) | follows: the torus with the same minor radius whose tube centre keeps the minor radius from both neighbours' new profile lines in the meridian plane (`follow_round`) | exactly two tangent neighbours, each a plane square to the axis or a coaxial cylinder or cone; at least one of them drafted |
| Spline wall (an extrusion of a planar curve along the pulling direction) | a fitted B-spline (`draft/spline_wall.rs`): at height `h` over the neutral plane the neutral curve moved by `h·tan(angle)` into the material along its normals, linear in `h`, within `OFFSET_TOLERANCE`; an open wall is extended past its ends to meet its neighbours | the extrusion along the pulling direction and the neutral plane square to it (`UnsupportedSurface`); no round of the outline smaller than the wall moves there (`DoesNotFit`) |
| Sphere, other torus, other free-form face, swept face | refused (`UnsupportedSurface`) | |

The pulling direction need not be the neutral plane's normal for planes:
the formula above holds for any direction not along `L`.

### 1.2 Rebuild with the topology kept

As the solid offset of the Shell (`docs/design/shell.md` §1.2), with its
helpers (`shell::offset`, crate visible):

1. **Vertices:** a vertex whose faces are all kept stays. Otherwise it
   starts from its predicted place (each drafted face moves its points: a
   rotation about the neutral line for a plane, the generator turned about
   the neutral circle for a cone; the average of the drafted faces at the
   vertex) and is solved by Gauss-Newton on the signed distances to its
   surfaces (minimal-norm steps, so tangent faces work). A cone apex goes
   to the new apex. A vertex on the contact circle of a following round
   is placed exactly on the new contact circle and then moved along it
   (one-dimensional Newton) to meet its other faces: Newton on two
   tangent surfaces is degenerate. A vertex on a seam edge of a drafted
   cylinder or cone also keeps to the seam's half plane (one more row:
   the distance to the plane through the axis and the seam). A vertex
   that does not converge is `DoesNotFit`.
2. **Edges:** between two kept faces the old curve with a new range;
   otherwise the mapped candidate (a parallel line, a coaxial circle), the
   straight line through the new ends (seams and generators), and last the
   surface/surface intersection near the predicted edge. An edge whose
   direction turned over (a face that shrank past nothing) is
   `DoesNotFit`.
3. **Checks:** a drafted face tangent to a face that is not drafted is
   refused (`TangentFaces`): its edge would become sharp. Two drafted
   tangent faces must stay tangent (a slot's flat side and its round end
   do: both turn about the same neutral tangent line), and so must a
   following round and its neighbours. A cone may not
   reach its apex inside the face (`check_apex`). Then `check_solid` and
   the deep check of the changed faces (`check_solid_deep_near`, every pair
   with a drafted face or a face whose edges or vertices moved;
   booleans.md §9); their defects give `DoesNotFit` with the faces.

### 1.3 Parting element and both sides

With a parting plane the solid is cut by a half-space box beyond it
(`intersect` and `subtract`): the half on the side the pulling direction
points to is drafted with the faces that came from chosen faces; the other
half is kept, or with Draft both sides drafted with the opposite pulling
direction. The halves are united again; the boolean merges the coplanar
pieces of kept faces and removes the cut faces where they meet. When the
parting plane is the neutral plane the cut faces meet exactly (the drafted
faces pass through the fixed neutral curve on both sides); a parting
plane elsewhere leaves a step, which is `DraftFace::Parting`.

### 1.4 Touches opened by the draft

A face `P` that is not drafted may only touch the tangent edge between a
drafted face `D` and a round `R` on it, over a short stretch or at one
point, as when the top of a passage reaches the contact circle of a hub's
top fillet to within 2.5e-7 mm. Drafting `D`
moves the contact away from `P`, so the touch disappears and `D` closes
between `P` and `R`; the same topology cannot be rebuilt. When the
rebuild of §1.2 does not fit, `draft::pinch` changes the topology first
and the rebuild runs again; if that does not build either, the first
refusal stands.

- **A stretch** (edge `X` between `P` and `R`, at each end one edge
  `R`–`D` and one edge `P`–`D`, `D` tangent to `R` there): `X` becomes an
  edge between `P` and `D` on new end vertices (its curve is intersected
  again by the rebuild), `R` gets a new edge `G` on the tangent edge's
  carrier over the gap, and `D`'s loop splits into the `R` side closed by
  `G` and the `P` side closed by the former `X`.
- **A point** (a vertex with two edges `R`–`D` and two `P`–`D` that `D`'s
  loop passes twice): the `P` edges get a new vertex and `D`'s loop splits
  into the run of `R` edges and the run of `P` edges.
- On a periodic `D` two loops that both run round it are joined into one
  across a new seam edge on the line `u = 0` (band faces have one loop).

Whether `P` really separates from `R` is left to the checks of the
rebuilt solid: faces that would cross are still `DoesNotFit`.

### 1.5 From the reflect line of a round

`draft/reflect.rs`. The faces picked are rounds. Every steep face that runs
into one smoothly turns about it until it makes the draft angle with the
pulling direction; it stays tangent to the round and leaves it where the round
itself has that angle, its reflect line. A flat wall turns about a cylinder
(the plane tangent to it with the new normal), a cylinder or cone about the
pulling direction turns about a torus or sphere of the same axis (the cone
tangent to the tube). The new edge between wall and round is that line; its
vertices are put on it and slid to the faces that cross it. A wall that runs
into two rounds, and a round without a wall, are refused by name. No neutral
element is used, the pulling direction is required.

### 1.6 An angle that varies

`draft/variable.rs`. Vertices or points on edges of the neutral line carry an
angle of their own. A flat wall with such places becomes a ruled surface
through its neutral line whose rulings lean by the angle there; between two
places it follows the cubic law of the variable fillet, at an end without a
place it is the draft's angle. The surface is a spline fitted to the kernel's
offset tolerance and the rebuild of §1.2 trims it like any wall. A place that is on
no neutral line of a flat face to draft is refused.

## 2. Selection

- **Faces to draft:** the picked faces, then propagated along tangent
  edges (`tangent_closure_to_draft`), never into the neutral face nor
  through a plane parallel to the neutral plane (a hub's root round must
  not pull the flange top and the flange rim in). A torus
  reached this way is not drafted but follows (§1.1). This is the default propagation; it is what keeps a slot or a rounded rectangle
  tangent.
- **Selection by neutral face:** the face picked in the faces box becomes
  the neutral element; the drafted faces are the faces sharing an edge
  with it (`faces_around`), propagated along tangent edges. They are found
  again at every update, so they follow upstream edits; `faces` stays
  empty. Propagation Smooth makes the faces tangent to the neutral face
  neutral faces too.
- **Neutral element:** a plane or a planar face (its plane).
- **Pulling direction:** a plane or planar face (normal out of the
  material), a straight edge, a sketch or reference line, the axis of a
  cylindrical face; empty means the neutral element's normal ("controlled
  by reference": it follows the neutral). For a planar face as neutral
  element without a parting element, that normal is turned toward the
  faces to draft: the part narrows away from the neutral face as a casting
  does from its parting face, so the bottom face pulls up and the top face
  down; with Selection by neutral face it points into the material.
  Reverse direction turns it over.
  The dialog draws it as an arrow from the neutral element over the
  middle of the body (an overlay line).
- **Parting element:** Parting = Neutral, Draft both sides (sets Parting
  = Neutral), or Define parting element with a plane or planar face of its
  own. The three are exclusive.

## 3. Naming

The feature is named `Draft.n`; the kind is
`DraftAngle` in files.

Every result face is an input face or a piece of one and keeps its input
name; merged names follow. With a parting element the pieces are numbered
by `number_pieces`. The step left at a parting plane is
`FaceName { feature: draft, role: Side, element: 0 }`.

When redefining, a click on a drafted face picks the input face of the
same name. Faces made by the draft itself (the step) are not offered.

## 4. Dialog

| Row | Key | Meaning |
|-----|-----|---------|
| Draft type | `f_draft_angle_type` | Constant, Variable angle, From a round (reflect line). |
| Angle | `f_draft_angle_angle` | Default 5°, not 0, within ±90° (parameter `Angle`). |
| Face(s) to draft | `f_draft_angle_faces` | Multi-selection; with Selection by neutral face it shows the faces found. |
| Round(s) to draft from | `f_draft_angle_rounds` | In place of the faces for the reflect line type, which has no neutral element rows. |
| All walls that need it | `f_draft_angle_all_walls` | Check box; the faces box shows how many are found. |
| Selection by neutral face | `f_draft_angle_by_neutral` | Check box. |
| Neutral element | `f_draft_angle_neutral` | One plane or planar face. |
| Propagation | `f_draft_angle_propagation` | None / Smooth. |
| Points with their own angle | `f_draft_angle_points` | Variable angle only; up to 8 places, one angle row each (§1.6). |
| Pulling direction | `f_draft_angle_pulling` | One direction; empty: the neutral's normal. |
| Reverse direction | `f_draft_angle_reverse` | Check box. |
| Controlled by reference | `f_draft_angle_controlled` | Check box: on, the pulling direction follows the neutral element (the box is emptied); off, it is fixed at the neutral's normal. |
| Note | `f_draft_angle_state` | The refusal in words. |
| Parting element (heading) | `f_draft_angle_more` | |
| Parting = Neutral | `f_draft_angle_parting_neutral` | Check box. |
| Draft both sides | `f_draft_angle_both_sides` | Check box. |
| Angle of the other side | `f_draft_angle_other_angle` | With Draft both sides. |
| Define parting element | `f_draft_angle_define_parting` | Check box; shows the next row. |
| Parting element | `f_draft_angle_parting` | One plane or planar face. |
| Limiting element | `f_draft_angle_limit` | One plane or planar face, with Reverse limit side (§8). |
| Second limiting element | `f_draft_angle_second_limit` | Shown once there is a first, with its own reverse box. |

The dialog opens with empty boxes and the faces box active; picking the
neutral element sends the next pick back to the faces box. A new draft
starts from the pulling direction and the Reverse flag of the body's
first draft when that draft has a direction of
its own; a first draft controlled by reference gives nothing, the new one
following its own neutral element (a face neutral given as an explicit
direction would pull along its outward normal instead). A redefinition
keeps its own.

## 5. Parameters and dress-up behaviour

- **Parameters:** `Angle`, usable in formulas.
- **Dress-up:** a face dress-up like Shell and Thickness
  (`is_face_dress_up`): refused as a pattern or mirror object, kept by
  Delete with the lost face names dropped.

## 6. Refusals

| Case | Kernel | Message key |
|------|--------|-------------|
| No faces, no neutral, no parting element when defined | dialog check | `err_draft_angle_no_faces`, `_no_neutral`, `_no_parting` (OK waits) |
| Angle 0 or not within ±90° | `BadValue` / dialog | `err_draft_angle_value` |
| Neutral / parting not a plane, pulling not a direction | | `err_draft_angle_neutral_kind`, `_parting_kind`, `_pulling_kind` |
| Selection by neutral face with a plane feature as neutral | | `err_draft_angle_by_neutral` |
| Sphere, torus that cannot follow, free-form face other than a spline wall, cylinder or spline wall off the pulling direction | `UnsupportedSurface` | `err_draft_angle_surface` + reason |
| Face parallel to the neutral | `ParallelToNeutral` | `err_draft_angle_parallel` |
| Angle unreachable by turning about the neutral line | `Unreachable` | `err_draft_angle_unreachable` |
| Tangency broken | `TangentFaces` | `err_draft_angle_tangent` |
| Faces that do not meet | `Unsupported` | `err_draft_angle_unsupported` + reason |
| Angle too large: faces vanish or cross, cone past its apex | `DoesNotFit` | `err_draft_angle_fit` |
| Cut at the parting plane fails | `Boolean` | `err_draft_angle_parting_cut` |

## 7. Tests

Kernel (`crates/kangal-kernel/src/draft/tests.rs`), exact volumes, every
result checked (`check_solid`, `check_solid_deep`, watertight mesh):
box sides about the bottom and the top, reversed pull, a cylinder boss
becoming a cone, a hole widening, a slot whose flat sides and round ends
stay tangent, both sides, Parting = Neutral, a parting plane above the
neutral (step), refusals (too large, past the apex, parallel, tangent to
an undrafted face, a lying cylinder, bad values), faces around a neutral
face, a shaft's hub drafted about four levels with its root round (and a
rounded hub top) following, checked against Green's-theorem volumes, and
the rounded hub with a passage touching the top round's contact circle
(the touch opened, §1.4; volume by Pappus plus the passage's part outside
by Simpson's rule).

Core (`crates/kangal-commands/tests/part/session_draft_angle_tests.rs`): the empty
dialog, selection first, block sides, reverse and negative angle, a
pulling face, selection by neutral face, a housing's boss and sides,
both sides and Parting = Neutral, refusals in words, undo / redo / save /
open / redefine / cancel, an upstream edit, and a revolved shaft whose hub is
drafted about the flange top, the hub top and the xy plane with the round
following. The reflect line and the variable angle:
`session_draft_kinds_tests.rs`.

## 8. Limiting elements, two angles and limits

- **Limiting element:** one plane or planar face (`DraftAngle::limit`,
  `limit_reversed`; kernel `DraftSpec::limit`). The solid is cut there as at a
  parting plane (`split_draft`, given the point and the side), the half on the
  side the limit's normal points to (Reverse: the other) is drafted about the
  neutral element, the other half is kept, and the halves are united: a step
  face at the limit, the cut faces numbered pieces. A second limiting element
  (`second_limit`) leaves the slab between the two, and limits work together
  with a parting element: `split_draft` cuts at one plane after the other. A
  curved limiting face is not supported.
- **Two angles:** with Draft both sides, `other_angle` is the angle of the
  side the pulling direction points away from; empty, it is `angle`.

## 9. All walls that need it

`DraftAngle.all_walls`, found by `kangal_kernel::draft::needed` at every update. With the
pulling direction `p` and the outward normal `n`, a place leans by `asin(n.p)`.

- **Needs it:** `|asin(n.p)|` is less than the angle, less 0.01 degrees, at every place
  of the face looked at (about 32). Without the 0.01 degrees a wall drafted by the same
  angle before would come and go by rounding.
- **In a part only:** named, not turned; it needs a parting element or a cut. Rounds that
  run smoothly into a wall that is turned follow it and are not named.
- **Which way:** rays from the places along `p` and against it. More places free along
  `p` (or as many): it leans for `p`, else for `-p`. Neither free at more than one place:
  an undercut, named and left. With a parting element the element shares the faces out.
- A box has 4 such walls, the same box with a wall thickness 8.

A neutral face pulls into the material, as with Selection by neutral face. Walls of the
other direction are a second run about the same neutral element. Free-form walls are named.

## Not built

- **Draft form** (Cone / Square, under More). Its behaviour is not measured.
- **Faces of other kinds:** spheres, tori that are not a round between faces
  turned about the pulling axis, spline and swept faces, and cylinders or cones
  whose axis is not the pulling direction are refused (spline walls of §1.1
  excepted); they would need ruled or spline surfaces.
- **Neutral element:** planar only; a curved neutral face is not taken (its neutral curve would not be planar).
- **Pulling arrow:** drawn, not clickable in the view; Reverse direction is the
  check box.
