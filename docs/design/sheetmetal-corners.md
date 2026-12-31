# Sheet metal corners, several edges, height types

Follows [sheetmetal-core.md](sheetmetal-core.md). Behaviour source: the usual sheet metal practice; where
nothing could be measured the
rule below is inferred from the definitions and marked so.

## 1. What a Wall On Edge stores and does

- `edges`: one or more edges, named in the body before the feature. Each gets a
  wall and a bend, in list order; every edge is found in that body first, then
  matched to the sheet as it stands after the walls made before it
  (`sheet_metal::find_edge`: the whole segment, else the segment's middle, for
  an edge an earlier corner cut back). The same edge twice is refused
  (`err_sm_edge_twice`).
- `height_type` (the height types): `OuterMould` (default) measures from the
  outer mould line along the outer face, so the straight part is
  `h - (R + T) tan(θ/2)`; `InnerMould` from the inner mould line,
  `h - R tan(θ/2)`; `Straight` is the straight part itself. θ is the turn,
  `π - angle`.
- `clearance` (>= 0, `err_sm_clearance` otherwise) and `invert`: the new wall's
  mould line moves away from the edge by `(clearance + invert·T) / sin θ` along
  the support (the gap is measured square to the new wall). The support is
  then cut back by `setback - shift` (it grows when the shift is larger). For
  90° the folded wall stands `clearance` (or `T`) outside the edge. *Inferred.*

## 2. Corners

Where a new bend's edge meets an edge of the same wall that is already bent
(the loop neighbour, before or after it), the kernel
(`sheet::wall_on_edge`, `relieve_corner`) does, end after start:

1. The new bend's cut-back moves the corner point (the support shortens along
   its edge).
2. The earlier bend is shortened so it ends at the corner, or where the notch
   meets its edge; the earlier wall keeps its length (it runs on past its bend
   over the notch).
3. The part's corner relief notches the support at the corner:
   - `None`: no notch; the bends meet at the corner point.
   - `Square`: two edges, a square of side ρ with its corner on the support
     corner.
   - `Round`: an arc of radius ρ centred on the corner.
   - `TearDrop`: an arc of radius ρ tangent to both edges, centre on the
     bisector at `ρ / sin(half angle)`; it reaches `ρ / tan(half angle)` along
     each edge.

   ρ is `corner_radius`, absent `T + R` (the default formula for the
   corner relief radius).
4. The notch must fit: it may not reach past either edge, cut a hole, or make
   the outline cross itself (`DoesNotFit`: "the corner relief does not fit the
   wall's edges" / "reaches other material of the wall").

Deviation from the usual way, which cuts the corner relief at the intersection of the two bend zones and also trims the bends; here the bends
stay prismatic and only the support is notched. The flat outline is the same
for square and round notches at 90° corners; the tear-drop is placed by the usual circle. Non-90° corners use the same constructions.

The notch edges carry `src = RELIEF_SRC + 8·bend + 4·end + piece`
(`sheet::relief_of`): their faces are named after the bend whose making cut
them, `Bend.(10n + 5 + 2·end + piece)`.

A new wall that would run into a wall made before (convex walls, separating
axis test) is refused: "the wall runs into a wall made before". Bend zones are
not checked against each other yet.

## 3. Edges the kernel takes

`cut_back` accepts a neighbour of the cut edge that is a line (convex or not)
or an arc (its intersection with the cut line; a cut that would run past the
arc is refused); a spline neighbour is refused. So a wall on edge stands on an
edge next to a rounded or chamfered corner, and on an edge of a wall on edge.

## 4. Flat pattern

- Each child wall is placed in the flat by its bend's ends and its own
  plane's origin along the edge, so a bend shortened at a corner unrolls the
  wall where it really is.
- The flat solid is one slab per wall and per bend strip
  (`boolean::unite_unmerged`, a single outline slab if that fails): its edges
  include the two tangent lines of every bend (`FlatPattern::bend_lines`), and
  every top and bottom face lies on one record (`FlatPattern::face_record`),
  so the flat view keeps the folded names.
- The outline (`flat_ring`) walks each wall's ring and splices in the child's
  ring at each bent edge, whatever the wall's shape (notches, arcs, chamfers).

## 5. Commands

- Sheet Metal Parameters: Corner Relief (None, Square, Round, Tear Drop),
  `Corner Radius = Thickness + Radius` (on by default) and Corner Radius
  (typed). Parameter `CornerReliefRadius` while typed.
- Wall On Edge: Edges box takes edges only (`SelFilter::Edge`), several, a
  second click takes one out; Height type list.

## 6. Tests

- Kernel `sheet/tests.rs`: clearance and inversion, height types, an enclosure
  tray with walls on every edge, the three relief shapes, refused corners
  (relief too large, leaning walls colliding), a bracket on a chamfered base
  with an arc corner and a hole.
- Core `session_sheet_corner_tests.rs`: the enclosure from one Wall On Edge
  with tear drops (names, flat extents, bend lines, flat names, undo), a relief
  too large refused in words, the height types through the dialog, a bracket
  with a chamfer flange. `session_sheet_metal_tests.rs`: clearance and
  inversion moving the wall.

## Not built

- The flat lengths are checked against the formula `Σ legs - 2·Σ setbacks + Σ BA`, not against measurements.
- Sheet features after other solid features; a stand-alone Bend between two
  walls; Stamps.
