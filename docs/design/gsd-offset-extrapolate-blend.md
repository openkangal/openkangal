# GSD Offset, Extrapolate and Blend

Code: `crates/kangal-kernel/src/gsd_ops/` (geometry), `crates/kangal-model/src/surface_ops.rs`
(features: data, build, failure keys), `crates/kangal-cmd-surface/src/commands/surface_ops.rs`
(the dialogs), `crates/kangal-cmd-surface/src/modules/gsd_shape_ops.rs` (ribbon, text),
`crates/kangal-cmd-surface/src/help/gsd_shape_ops.rs` (tool help).

All three are geometry features: their result is a sheet (or a wire for a
curve extrapolation) in a geometrical set, never a change of a body's solid.
The dialogs follow the shared rules (docs/design/features.md §11): the
dialog opens with its selection boxes, an empty box never errors while the
dialog is open, OK says what is missing, a reason the values cannot make the
feature shows in the note row and refuses OK.

## 1. Offset, Variable Offset, Rough Offset

Behaviour: one Offset dialog moves a whole surface along its normal
by one distance, to one side or both; faces can be left out ("sub-elements
to remove"). Variable Offset lets chosen faces take their own distance or a
"variable" one that bridges between their neighbours. Rough Offset trades
accuracy (a deviation) for robustness on surfaces a plain offset refuses.

Kernel: `gsd_ops::offset_sheet(sheet, offsets, deviation)`, one
`FaceOffset` per face.

- The sheet keeps its topology: same faces, loops, edges, vertices. Every
  face moves along its own outward normal (the side the sheet faces;
  `reversed` faces handled).
- Constant faces: planes, cylinders, cones, spheres and tori use the exact
  analytic offset (`shell::offset_surface`); a free-form face is refitted
  through `S + d·N` within a tenth of the linear tolerance.
- Variable faces: `d(p)` is spread from the distances of the constant
  neighbours sharing an edge with the face, weighted by the inverse square
  of the distance to each such edge. On a shared edge it equals that
  neighbour's distance and is flat across the edge, so the variable face
  meets each neighbour's offset tangent continuously.
- Checks: every inner edge must be tangent (half a degree, the Join
  default); two tangent constant faces must share one distance; a variable
  face must touch a constant one; the distance must stay under the smallest
  radius of curvature on the concave side (a fold), checked on the offset
  faces.
- Edges: an edge between two moved faces is the intersection of their
  offsets; the cheapest exact candidates are tried first (the same
  iso-parameter curve, a rigid translation of the edge), then a fit through
  sampled points (`gsd_ops/moved_edge.rs`). Two things keep a plain spline from
  following these points on a free-form face cut by a slanted plane. The
  parameter of a traced cut runs in jerks: the edge is first fitted by its
  length (its *rail*), and everything laid off the edge uses the rail's
  parameters, so the wall of a thickened sheet stays square to it. And the
  normal is only once differentiable where the edge crosses a knot line of the
  face: the moved curve bends in a jump there, evenly spaced points come nearer
  to it only with the square of their spacing, and 1024 of them are not enough
  beside the nose of a wing. The places are known (`bspline/knot_lines.rs`), so
  the pieces between them are fitted one by one and joined with one derivative
  (`fit_between`). A closed edge (a bore through a skin) gives a periodic
  curve, and its wall one face round it with a seam
  (`BsplineSurface::closed_in_u`).
- Rough (with a deviation): each face is offset on its own (fitted within
  the deviation), its edges laid on the new face, and the pieces healed back
  together within the gap they leave (capped at the largest join distance).

Core: `surface_ops::offset`. The Surface box takes the whole surface (a
click on one face of a surface result takes the feature). Faces to remove
are extracted first; what is left must be one piece. Both sides: two
offsets side by side in one result. Result faces are copies of the input
faces (copy 1 and 2 for both sides), so later references survive edits.

- Sharp edges: with fixed distances the sheet is moved as a whole
  (`shell/border.rs`, [corners of a wall](cutting-tools.md)): its faces run on
  or are cut back to where they meet. Not with a variable face, and a Rough
  Offset of such a sheet is this one, exact.

Not built: a rough offset by the distance alone (a skin at distance d from
everything, its outer corners round, slots narrower than 2 d filled up), which
would also hold where faces vanish. Offsets of a body's faces as a whole closed shell (Part
Design's Thickness covers that), propagation of removed faces along tangent
chains.

## 2. Extrapolate

Behaviour: a surface is grown past one or several of its boundary
edges by a length or up to an element, continuing tangent or by curvature;
the extension's sides either follow the neighbouring boundary edges
("tangent" extremities) or run square to the boundary ("normal"); the
result is assembled with the input or not. A curve is extrapolated from an
end point.

Kernel: `gsd_ops::extrapolate_sheet(sheet, edges, spec)` and
`gsd_ops::extrapolate_curve(wire, near, spec)`.

- Per boundary edge a strip is fitted over the edge's parameter and a
  second parameter `v ∈ [0, 1]`: the point at `v` runs from the edge point
  along the surface tangent across the edge (Tangent) or along the circle
  of the surface's normal curvature in that direction (Curvature), by `v`
  times the length. Up to a plane: the length per point is found by
  bisection along that path; a plane not ahead of the edge is refused.
- The strip is oriented like its face and sewn to the input (assemble).
- A curve runs on along its tangent line, or its osculating circle with
  Curvature, from the free end nearest the picked point.

Core: `surface_ops::extrapolate`. Picking a boundary edge fills the
Extrapolated box with the surface it bounds; a point picks a curve end.

### Three ways to bend

With curvature continuity `GsdExtrapolate::bend` says how it bends on
(`gsd_ops/reach.rs`, `own_way.rs`). With k0 the bend at the border and L the
length:

- **Even:** the circle, `k(s) = k0`.
- **Fading:** `k(s) = k0 (1 - s/L)`, so the way turns by
  `a(s) = k0 (s - s^2 / 2L)` and is straight at the end. Its place is the sum of
  `(cos a, sin a)`, by ten Gauss places. Up to an element, L is the length the
  circle would have.
- **Own:** the surface's own parameters run on from the border in the direction
  of the way, by length. A plane or a round surface is the same everywhere. A
  free-form one follows the polynomials of its last spans, at most 0.3 of the
  last span and not where the bend is over three times the one at the border
  (a turn under 0.1 rad is let be): beyond, `TooFar`. The last span of a curve is
  run on exactly, as a Bezier net between 1 and 1 + t.

Known answers (`tests_run_on.rs`): a bend of 1/50 fading over 20 turns 0.2 rad,
rises 2.6545 and goes 19.7872 along; a cubic run on is the same cubic.

Not built: propagating the boundary along tangent edges, twist area handling at
sharp corners (several edges extrapolated at once leave a notch where two of
them meet).

## 3. Blend

Behaviour: a surface between two curves, each optionally on a
support surface. Per side: continuity (point, tangency, curvature), a
tension, a direction switch; for closed curves, closing points; a coupling
of the two curves.

Kernel: `gsd_ops::blend([side1, side2], coupling)`.

- The curves are run by length ratio (without coupled points, below), from the
  closing point of a closed curve; the twist of two closed curves is chosen
  so the coupled points are nearest.
- At each coupled pair a quintic Hermite cross curve: the end positions,
  first derivatives `tension · L · D` (the tension may run from one value to
  another along the curve, on a closed curve there and back) where `D` is the support's direction
  leaving the curve inside its tangent plane (square to the curve, pointing
  towards the other curve, flipped by the switch) and `L` the chord, and for
  curvature the second derivative from the support's normal curvature in
  `D`. A point side uses the chord direction.
- The cross curves are fitted into patches (cubic along the curves, degree
  five across) and assembled into one sheet, checked.

Core: `surface_ops::blend`. Boxes in the order First curve, First support,
Second curve, Second support, then the closing points; each click goes on
to the next box.

Not built: couplings by vertices or tangency, a spine.

Coupled points (`BlendEnd::coupled`): the k-th point of one curve and the k-th of
the other lie on one cross curve. The second curve is run by the smooth increasing
map of `gsd_surface/coupled.rs`, so there is no crease and no further face at a
pair; on closed curves the map goes round, and without closing points the first
pair is where both start. Pairs that cross are refused by their number, a point
without its partner too.

## 4. Sew Surface

Sew Surface is a Part Design feature, not a GSD one: see
docs/design/sew-surface.md. The kernel step (`crates/kangal-kernel/src/sew_surface/`)
imprints a sheet whose boundary lies on the body's faces by closing the
sheet into a tool solid and uniting or subtracting it, and splits the body
when the sheet cuts it through.

## 5. Analyses: Draft, Curvature, Connect Checker

CAD checks only (no simulation). The dialog shows the analysis over the model
while it is open. With *Keep in the tree* OK stores what is looked at and how
(`SurfaceCheck`), never the result: it is read anew from the model as it is.

- Draft Analysis (`gsd_ops::analysis::draft_angle`): at every corner of the
  display mesh of the chosen elements, the angle between the surface and the
  pulling direction, `asin(n · pull)` with `n` the outward normal. Three
  bands: at least the draft angle along the pull (green), at least it
  against the pull (blue), between (red). Readings: the smallest and largest
  draft met.
- Curvature Analysis (`gsd_ops::analysis::curvatures`): the principal
  curvatures from the first and second fundamental forms at each mesh
  corner, signed by the outward normal; the map colours Gaussian, mean,
  minimum or maximum curvature from blue (lowest) to red (highest) over
  the elements shown. Curves get their curvature comb (porcupine,
  `bspline::shape::comb_lines`).
  - *Waves* colours by the principal curvature nearer to 0: along a tube that is
    nothing, so a small wave shows that the bend of the tube hides elsewhere.
  - *The smallest radius* is found on the surfaces, not at the corners of the
    mesh (`gsd_ops::most_bent`): each face is read on a grid laid out by the
    pieces of its surface, a search climbs in halving steps from the highest
    places of it (and to the top of the paraboloid through its neighbours, for a
    ridge askew to the parameters), and the edges are searched by golden section. Where a face is
    drawn together into a point (the tip of a cone) the bend has no end and no
    value is given; it is counted. At the tip of an egg only the parameters fail:
    the readings towards it are carried on to the tip. All faces together get a number of readings;
    those left over, and those of more pieces than are looked at, are counted.
    What was found is kept until the shape changes.
  - *Marks of a curve* (`curve_marks`): the places where it bends more than on
    both sides, by at least a hundredth of its largest curvature, and those where
    the bend turns over.
- Connect Checker (`gsd_ops::joints`): pairs of free edges (of one element, or
  of two different elements) that run within the maximum gap along half of the
  shorter one, or along ten times the gap; two edges that only meet at a corner
  come apart sooner. With Internal edges also every edge two faces of an element
  share. Per joint the distance, the angle and the relative curvature jump.
  - *The angle* is that between the ways in which both faces leave the edge: a
    face lies on the left of its loop seen against its normal, so the way out of
    it is known whichever way the normal points. 0 is straight on, half a turn a
    sheet folded back on its neighbour. Comparing normals cannot tell these two
    apart: they stand on the same line.
  - Both ends of an edge are read, and golden section closes in on the largest
    reading of each kind.
  - A stretch where the edges run beside each other out of reach is found by
    halving, and told with its length and widest gap. Past the end of the
    shorter edge there is no gap.
  - *Limits*: a joint fails that has more than one of them allows, or a stretch
    out of reach. What fails, is folded or open is shown whatever "Show from"
    leaves out.

Curvature can also be coloured by a smallest radius allowed (the larger
principal curvature against it: red or green) and by saddles; the scale takes
a range of its own.

A value at the cursor: `Command::read_at` gets the ray under the cursor and says
what is there; the window shows it as text beside it. The analyses answer with
the exact value of the surface at the place the display mesh is hit
(`surface_analysis_values.rs`).

The core describes the colours in `Overlay::shaded` (triangles with a
colour per corner) and `Overlay::coloured` (segments); the front ends draw
them translucent over the model, far to near, and the MCP state reports
their counts.

## 6. A blend that trims its supports

`gsd_ops::blend_trimmed(sides, coupling, trim)`. Each support
marked in `trim` loses its part on the blend's side of the curve, and what is
left is joined to the blend. The cut is made by a narrow ribbon standing on the
support along the curve (`cut_along.rs`): it crosses the support at a right angle
and nowhere else, so the split is as sure as one by a plane. A curve that is the
border of its support leaves it whole. An open curve that ends inside its
support does not part it and is refused by name; so is a support with a corner
running through the curve. Both curves may lie on one support.

The command has Trim support for each side, off by default. The blend's faces
keep the names they have without trimming, those of a support are copies of its
own (`TrimmedBlend::faces` says which is which). A support is hidden while it is
trimmed and shown again when the option goes off.

## 7. Where an offset folds

With the principal curvatures k, positive towards the normal, an offset by d
stretches the surface by 1 - d·k each way: at 0 it turns back. That marks too
little. What has to go is every place whose offset point is nearer than d to
another place of the surface: a wider strip beside a fold, and walls far apart
along the surface that face each other. `gsd_ops/folds.rs` reads both on a grid
of 16 by 16 per face, along the edges and at the most bent place found from the
grid. For a place in the way it shrinks the ball that touches the surface there
until nothing is inside it: its radius is how far that place can go, and the
least of them is the largest offset, told with half a per cent less.

The dialog looks when an offset was refused for a fold, and also when it was
made (surfaces of up to 64 faces): `offset_sheet` sees only folds, not walls
that meet, so such a result carries a warning. "Leave these faces out" adds the
marked faces to those left out.
