# Cutting-surface tools

Five tools that cut or fill with a surface:

- **Split** of Surface Design (`gsd_split`, `SurfaceSplit`) cuts a
  surface or a curve with a plane or a surface and keeps one side. A
  curve can also be cut by curves or points.
- **Trim** (`gsd_trim`, `Trim`) cuts two surfaces, or two curves, by each
  other and joins the kept pieces.
- **Split** of Part Design (`pd_split`, `Split`) cuts the body's solid.
- **Thick Surface** (`pd_thick_surface`, `ThickSurface`) thickens a
  surface into a solid.
- **Close Surface** (`pd_close_surface`, `CloseSurface`) fills a surface
  into a solid.

The first two are geometry features of a geometrical set, listed in OPERATIONS
on the SURFACE tab behind one Trim-Split button. The last three are body
features, under SURFACE-BASED on the SOLID tab.

## Behaviour, measured

A reference program was driven through its automation interface: hidden, one
session, Quit at the end. The numbers are in the reference cases
`crates/kangal-commands/tests/reference_values/cases/q8_*.json`.

- **Side rule.** A surface or solid cut by a cutter keeps by default the
  side the cutter's normal points to. This is Part Design's
  `catPositiveSide` and GSD's orientation 1. A planar face cuts as its
  plane, and its normal points out of the material.
- **Curves** follow other rules. A curve cut by a plane keeps the piece
  opposite the plane's normal. A curve cut by a surface keeps the piece
  that holds the curve's start. A curve cut by curves or points
  (`split_curve`: a curve result, a sketch with all its curves and points,
  a reference line or point, an edge, a vertex) keeps the piece from its
  start to the first cut, and Other side keeps the piece from the last cut
  to its end. What lies between two cuts goes: a line 30 long cut at 10 and
  20 keeps 0 to 10 or 20 to 30. A cut at a vertex between two edges parts
  the curve there. All are as measured.
- **Trim of curves.** Each curve is cut where the other crosses it and
  keeps the piece from its start, or with its Other side the piece to its
  end; the two pieces are joined end to end. Two crossing lines 30 long
  with the crossing at 10 of each give 20, 30, 30 and 40 for the four
  orientation pairs.
- **Trim** applies the side rule to each element against the other. Each
  keeps the side the other's normal points to, and each has its own Other
  side.
- **Thick Surface.** The first offset goes along the surface's normal and
  the second against it. Reverse Direction swaps
  them. The defaults are 1 and 0.
- **Close Surface.** The openings of the surface are capped where they are
  planar. A closed surface (a sphere) is filled as it is.
- **Names.** The tree names are `Split.n`, `Trim.n`, `ThickSurface.n` and
  `CloseSurface.n`. The two Splits share one counter in OpenKangal. The reference counts them apart.
- **Hiding.** GSD Split hides the element and Trim hides both inputs (the
  guide). The cutter stays shown. Part Design's tools hide nothing.

## Code

- **Kernel, `kangal_kernel::boolean::split`.** `split(body, cutter, keep)`
  cuts a solid or a sheet with a sheet. It imprints both with the boolean
  code's face intersection and sorts each piece by `side_of` the cutter. A
  solid's cut is closed with the cutter's faces inside it.
  `split_wire` cuts the edges of a wire. `plane_cutter(origin, normal,
  around)` makes a square sheet large enough for the shape it cuts. It is
  sized from the shape's triangles, edges and vertices.
- **Kernel, `kangal_kernel::surface_solid`.**
  - `thicken(sheet, front, back)` offsets each face. A planar face moves
    along its normal; a cylinder face changes its radius. Side walls are
    made along the free edges, and the slabs of several faces are united.
  - `close(sheet)` caps each planar free loop and checks the result as a
    solid.
- **Model, `kangal-model/src/cutting.rs`.** The data structs and the build functions:
  - `surface_split` and `trim` give the result of a geometry feature;
  - `split` gives the body's next solid;
  - `thick_tool` and `close_tool` give the solid that `build::apply` unites
    with the body.

  Every kernel error maps to a sentence (`err_cut_*`, `err_thick_surface_*`,
  `err_close_surface_open`).
- **Picks.** A face or an edge of a surface result stands for the whole
  surface (`cutting::whole`). A face of a
  solid stays a face, for Part Design's Split.
- **Naming.** Kept faces keep their names. The faces that close a split
  solid are named as copies of the cutter's faces by the split feature.
  Trim's faces from the second element are copy 2.

## Limits

- Thick Surface works on planar faces and on faces of cylinders, cones,
  spheres and tori bounded by two meridians and two parallels (the
  section between the two offsets of the profile, closed square to the
  face, turned about the axis; a whole sphere becomes a hollow ball).
  A free-form (B-spline) face bounded by a rectangle of its parameters
  (the patches of Fill, Sweep and Multi-sections) is its sub-patch offset
  both ways (`shell::offset_surface`, fitted within its tolerance) and
  closed by four walls, each the Coons patch of the two offset boundary
  curves and the lines between their ends, a ruled surface
  (`bspline_slab`).
  A sheet of several faces without sharp edges, and a face none of the
  above fits, is moved both ways as it hangs together
  (`gsd_ops::offset_sheet`) and closed by a wall along every free edge, flat
  where both offsets of the edge lie in one plane, else ruled
  (`thicken_smooth.rs`): neighbours share the offsets of their edge and
  nothing is united. A sheet with sharp edges is put together from the slabs
  of its faces, its outer corners closed when asked, or made as a whole
  ("Corners of a wall" below).
- Close Surface caps a planar opening with a plane and any other with the
  surface of a Fill of its boundary (`gsd_surface::chain` and
  `gsd_surface::fill` called as they are, the patch bounded by the
  sheet's own edges and turned to face out). Fill matches position only,
  so the cap meets the sheet with a crease.
- Split takes a list of cutting elements (`SurfaceSplit::more`, a `SplitCut`
  each): what the cuts before kept is
  cut by each in turn, each keeping its own side; Other side acts on the
  current cutting element (the last picked, or the one chosen in
  `f_gsd_split_current`). Keep both sides (`f_gsd_split_both`, a new
  Split only, not stored) makes a second Split keeping the other side of
  every cutting element; both are checked before
  anything is committed. With several cutting elements that second Split
  is not the rest of the element (not measured).
- Trim of a surface with a curve is refused.
- A cutter that does not reach across the solid is refused.

## Tests

- `crates/kangal-commands/tests/part/session_cutting_tests.rs`: each tool through the
  session, with the measured numbers.
- `crates/kangal-kernel/src/base_tests/split_solid.rs` and
  `crates/kangal-kernel/src/surface_solid_tests.rs`: the kernel.
- The reference cases `q8_*`.

## A cutter that is too short

A surface Split tries the cutting surface as it is. When that parts nothing off
(refused, or the area or length kept is the whole), the surface is carried on
past its whole border, tangent, by a tenth, then four tenths, then a little more
than the size of the element (`kangal-model/src/cutter_reach.rs`), and the first
that cuts through is taken. A cut that already parted something is never
changed. "Extend a cutter that is too short" turns it off
(`SurfaceSplit::as_it_is`). A Trim does not do this: there the extension would
become part of the result, which is for the user to decide (Extrapolate).

## Split into several bodies

A Split may have up to five cutting elements and keep every piece, each in a body
of its own ([ADR-0013](../adr/0013-several-bodies.md)). Code: `pieces.rs`
(cutting, keys, the Piece feature), `doc/pieces.rs` (bodies given at OK).

- The solid is cut by one element after the other, every piece into its two
  sides. A sheet that does not meet a piece leaves it whole on the side all its
  corners and the middles of its edges lie on; where they disagree it is refused.
- The key of a piece is the list of elements it lies behind, by their numbers in
  the feature: 0 for the first, others as they were added. A new element adds
  nothing to the keys of what lies in front of it, so those bodies stay.
- With a width g each plane is moved by g/2 to both sides and what lies between
  is dropped. A surface is refused with a width: moved, it would be another one.
- The volumes must add up to the whole within `1e-6 V + 1e-6 mm * A`, or stay
  below it with a width; else the Split fails.
- When the kept side changes, the bodies of the two pieces concerned change
  places, so no piece is held twice.
- Not done: names of the pieces in the dialog (rename them in the tree), threads
  carried to a piece, lumps of one side as bodies of their own.

Known answers (block 100 x 60 x 40): x = 30 leaves 72000 and 168000 mm3; with
y = 20 also, 24000, 48000, 56000 and 112000; a width of 2 at x = 30 leaves 69600
and 165600.

## Cut along a curve

A surface is cut by a curve that lies on it (`gsd_ops/curve_cutter.rs`): the
cutter is the narrow ribbon standing on the surface that a trimmed blend uses
too, so the curve may be up to 0.1 mm off; the cut then runs below it, square
to the surface. Farther off it is refused: projecting it is the user's choice.
An open end inside the surface runs on, straight over the surface (a walk of
`curve_on_surface::support`), to its border; with "Extend" off it is refused,
for it parts nothing. The curves make one run. Several are several cutting
elements, each with its own sides. Not done: a curve that crosses a sharp edge
of the surface, on which no ribbon stands.

Sides: the ribbon's front is one side of the curve all along, given by the
curve's direction and the surface's normal.

## Pieces chosen one by one

Sides do not name every piece: a plane cuts a U in three, two of them on one
side. `cut_pieces.rs` cuts by every element in turn to both sides, keeps what
hangs together as one piece, and marks it by its sides and a point of it. The
areas of all pieces add up to the element's. `SurfaceSplit::pieces` holds the
marks of those kept; after a change of the inputs a mark means the nearest piece
on its sides, and when there is none on them the feature fails and says so.
Kept pieces that meet are sewn.

In the window a click on a piece keeps it, or one on its ring (an overlay
handle), which works while the element itself is hidden, and for an agent.

## Curves trimmed by their pieces

`gsd_wire/crossing.rs` cuts all curves of a Trim at all their crossings (points
within 0.001 mm are one node). A piece is named by its curve, the curves that
cross at its two ends and a count (`TrimPiece`), so it is found again while the
curves move. Curves on top of each other, and three kept pieces at one node, are
refused.

The outline is a loop of the plane arrangement: at each node the pieces are
sorted by the angle they leave at (by their bend when the angle is the same); a
loop goes on over the piece just before the one it came by, which keeps what it
encloses on its left. Of all loops the one with the most negative area runs
round the outside. Ends that hang over are taken off first.

## Corners of a wall

`ThickSurface::corners` says what stands on the outer side of an edge between
two faces: a mitre (new features begin with it), a round, or nothing (`Open`,
which a file without the field means). The kernel is
`kangal_kernel::wall_corners`. What the slabs leave open around a point of the
sheet are the directions between the normals there, so the pieces fit without
overlapping:

- **Along an edge** the wedge between the two normals. With the thicknesses d1,
  d2 and c = n1 . n2 the moved faces meet at
  `w = ((d1 - d2 c) n1 + (d2 - d1 c) n2) / (1 - c^2)` from the edge; the round
  is the arc of radius d about it. The section runs along a line or turns
  about the axis of an arc.
- **At a vertex** of three or more flat faces the cone of all normals, cut by
  the moved planes (mitre) or by the ball of radius d (round).

The pieces are united before the slabs, those at the vertices first: two slabs
that begin on the sheet touch only along the edge, which no solid may have.

A mitre that turns by more than 120 degrees, or stands out more than three
thicknesses, becomes a round. A round needs one thickness; two different ones
are mitred, or left as a step when that would stand out too far.

Not made this way: a corner along a free-form edge, one whose angle changes on
the way, three corners at a vertex with curved faces or on the border, a wall
that begins away from the surface, and a surface one of whose faces has no slab.
With mitred corners the wall is then made as a whole
(`thicken_smooth::thicken_mitred`): the sheet is moved in front and behind with
its topology kept (`shell/border.rs`). The moved faces run on and are cut with
each other, as in a Shell, so the inner side of a corner is right as well.
A point of the border goes along the normal of its face; where a corner ends at
the border both edges go to the common place of the two moved faces nearest to
the old one, so a border that meets the corner at a slant leans a little there.
Between the two sheets stand the same sides as in a smooth one. The result is
checked for walls that run through each other, and the faces concerned are named
(`DoesNotFit`). A mitre that would stand out more than three thicknesses, or a
turn of more than 120 degrees, is refused there, and so are two thicknesses
where the faces go over smoothly. Not done: leaving out a face that vanishes.

Where hollow and raised edges meet, the
slabs already reach over one another and nothing is added at the vertex.

Known answers (`wall_corners_tests.rs`): two plates 100 long at a right angle,
wall 2: the mitre adds 400, the round 100 pi. A box 60 x 40 x 20 grown by 10
holds 80 x 60 x 40 mitred and V + A d + pi d^2 (a + b + c) + 4/3 pi d^3 round.
The cap of a ball of radius 50 inside a circle of radius 20, wall 2: 2729.0632
outwards, 2519.2429 inwards, from `V = d A - d^2 int H + d^3 / 3 int K` and from
the solid angle alike. A bar of radius 10 cut at the slant z = 20 + x/2, grown by
2: 144 pi (20 + 2 sqrt(1.25)) less the bar.

## Stepped wall

`stepped::stepped(sheet, heights)` makes one solid on a sheet with another height on every face, 0 for none: the laminate of a layup.
Slabs united one by one did not carry on free-form sheets. The walls of two slabs on the same edge of the sheet are the same
surface, but each is fitted between its own offsets, so a union met two surfaces a fraction of the tolerance apart: hundreds of
small crossings, or one missed and a refusal.

- **Cells first.** `boolean::cells::imprinted(sheet, cutter)` cuts a sheet by another one and keeps both sides, which share the
  cut. A cut that ends within a face leaves nothing.
- **Levels.** All faces of one height are moved together (`offset_sheet`); faces on one surface share its fitted offset.
- **Walls.** Along an edge between two heights a wall stands from the lower to the higher one; along a free edge from the sheet up.
  In a corner the walls stand on posts parted at every height that meets there, so neighbours have their edges in common.
- **Together.** `boolean::cells::enclosed` pairs the edges, finds shells and lumps and joins faces on one surface, as after a union,
  but intersects nothing.

A sheet with a sharp edge between two heights, or within one, is refused as `Unsupported`; there slabs are united as before.
