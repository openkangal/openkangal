# Composites: layers in design and analysis

One laminate for both sides: what the designer lays is what is computed. Materials: [material-data.md](material-data.md).

## Crates

| Crate | Holds | Stands on |
|---|---|---|
| `kangal-composite` | layers, theory, failure, rules, plies and zones as data | `kangal-matdata` |
| `kangal-layup` | the same on surfaces: draping, flat pattern, contours, thickness, solid | `kangal-composite`, `kangal-geom`, `kangal-kernel` |
| `kangal-model/src/layup/` | the feature Layup: data, solid, rows of the ply book | both |
| `kangal-cmd-composite` | commands, their texts and help | `kangal-core`, both |

The first two know no documents and no windows. Shells take `kangal-composite` without the kernel.

## Conventions

- Layers count from the **tool surface** up; z grows along the draping direction, zero at the middle of the thickness.
- An angle is measured from the first axis of the rosette, anticlockwise seen against the draping direction (from the
  top), in degrees in the model and in files, in radians in formulas.
- Ply axes: 1 along the fibre (warp), 2 across, 3 through. In-plane values in the order `11 22 12`, engineering shear.
- mm, N, MPa, K; moisture as mass of water over dry mass.
- Written form: `[45/-45/0/90]s`; the first one lies on the tool. Repeats `0_2` or `(0/90)_3`, `~` before the last
  angle of an `s` laminate: it is not doubled. A stack with a name stands where an angle may: `[skin/0/skin@90]`; `@90` turns
  it. A stack that is a part of itself is refused.

## Model

| Thing | What it is |
|---|---|
| Ply material | kind (one direction, fabric, core, even), cured thickness, elasticity, expansion by heat and moisture, strengths, roll width, warning and limit angle of shear |
| Stack | materials, angles, thicknesses in order: the laminate of a place |
| Rosette | a first direction, a curve it follows, round an axis, away from an axis or a point; turned at places by a table |
| Ply | material, angle, rosette, shape (contours with holes, on the group's surface), name |
| Sequence | plies laid at the same height |
| Group | sequences on one surface with one draping direction |
| Zone | shape and stack; between two zones a transition with the length each step takes |
| Core | material, solid or thickness, chamfer |

Zones here have an **ordered** stack; numbers of layers per direction are also accepted and put in a good order.

## Commands

Tab Composites of Part Design:

| Command | What it does |
|---|---|
| Layup | surface, direction of 0 degrees, plies (written laminate, table, contour each) or zones, rules, materials, solid |
| Core Sample | layers at a point, thickness, stiffness; with the directions of the draped cloth |
| Ply Book | each ply draped from a point: cloth, mass, shear, roll width; table as CSV, flat patterns as DXF; sheets as PDF |
| Laminate Calculator | needs no part: a laminate, loads per width, temperature; reserve of each layer, first and last failure, every criterion side by side, warping, moduli over the direction, a box of it as a beam |

## In a part

One feature, `Layup`, holds all that is laid on one surface. Plies as features of their own would each hide the solid of
the one before and make a tree of a hundred rows; the table in one dialog keeps their order in sight.

- **Plies or zones.** With zones the plies are computed (`kangal_layup::zones`); the ones typed before stay in the file and
  are not used, so that switching back loses nothing.
- **Contour.** One reference to closed curves on the surface; the largest is the outside, the rest are holes. Without
  one a ply covers the whole surface, on any number of faces.
- **Solid.** `layup::tool` gives the solid that is added to the body. Its faces are `StartCap` (on the surface), `EndCap`
  (over the plies) and `Side`, numbered by their place. Off: the body stays as it is.
- **Reading.** `layup::resolve` gives the plies with their areas, without the solid; the core sample, the draping and the
  ply book use it, also where the solid is refused.
- **Materials** are in the feature, so that a file says all of itself. New layups begin with four typical ones. Each
  says where its values come from and which are still to be checked (`PlyMaterial::source`); a value changed in the
  dialog adds a mark there. Layers of the material library bring their strengths by
  direction when all five in the layer are given (`Strength::of`), else none; between the layers they count when both
  planes through it have one.
- **0 degrees along a curve.** With `follow` the box Direction holds curves; 0 degrees at a place is the direction of the
  curve at its nearest point, laid into the surface.
- **Round and away.** `zero` says that the box holds an axis or a point: `d x (X - p)` round it, `X - p` without its share along `d`
  away from it. On the axis, or where that stands on the surface, there is no direction: the ply is refused there.
- **Turned by a table.** `turns` holds places and angles. Between them the directions, not the angles, are mixed with one over the
  square of the distance, so that 179 and -179 degrees give 180.
- **By a rule.** In place of a contour a ply or a zone may have a rule of balls, tubes and slabs with `and`, `or`, `not`
  (`kangal_layup::rule`). It gives a value at a point, below zero inside; its zero line on the triangles of the skin becomes an
  ordinary area. The value changes by no more than the way gone, so only triangles nearer to zero than their own size are made finer. The document keeps the rule, so the area follows the surface.
- **Joints over more places.** With n places joint k goes to `(k m) mod n` steps, m the first number from n/2 on without a common
  divisor with n: neighbours lie about half of the places apart. Three places keep their old order.

## Out of a solid

The third way to lay: the shape is there as a body, and the plies are wanted (`kangal_layup::out_of`, `Layup::out_of`).

- **Height.** H(p) is the stretch of the solid along the normal n of the surface from a place p on it. Ply k begins at
  z_k = t_1 + .. + t_(k-1) and covers the places with H >= z_k + s t_k. s = 1/2: its middle lies inside, the volume is
  right to the second order; 1: nothing stands out; 0: the solid is filled, half a ply too much over the ends.
- **Contours.** A net of triangles over the surface (edges of 2 mm at most and a quarter of the smallest ply, wider on
  surfaces that would take more than 60 000 points) carries H, asked by rays against the exact faces. Contours are
  level lines on it. Every point of them is then found on the solid itself to 1e-7 mm, by turns through the two values
  and by halves, so that the foot of a wall is found as well as a slope. Points are added until the lines between them are
  within 0.008 mm; corners are where the lines before and after a piece meet, when just inside of that place is inside
  and just outside is not. The rim of the surface is taken over as it is. A contour nearer to it than 0.05 mm is the rim.
  Pieces that are narrower than the net may be missed.
- **Rays.** A ray that runs into an edge between two faces says nothing for sure: places are asked twice, 1e-4 mm to both
  sides, and at a wall the lower side counts.
- **Pieces.** Parts of a ply that do not hang together are pieces of it. A piece whose width 2 A / U is below the smallest
  one is left out; how many and how much volume is said.
- **Which one is long.** The set of contours belongs to the heights. Covered ends give the same contours to the plies in
  the opposite order. The angles are never guessed: the volume is the same for any order.
- **Bent surfaces.** The area of a ply is measured at its middle height, on the net moved along its normals. Where an edge
  of the net turns round on the way up the normals have met: refused.
- **Even plies.** Where the solid is equally high everywhere, a whole number of plies can be made to fit by one factor on
  their thickness, within the share that is typed. Elsewhere the plies keep theirs, and it is said.
- **From the middle** are two layups on a surface in the middle, one of them on the other side.
- **Core.** With c = H - s1 - s2 the core lies where c is at least its least thickness; so many plies lie under it, further
  ones only beside it. Its body is the solid with its faces moved in by the plies of both sides (`thickness`), cut with a
  slab over that area. Its edge is a wall: a chamfer is made with the usual command. s2 is moved along the normal of the far
  side; the volume that is told counts it along that of the surface.
- **Told, not made right:** material above a hollow, ends of plies closer than the slope that is typed.
- **Limits.** One layup reads the shape from one side. The table of the plies cannot be edited: cuts for single plies need
  plies with contours.

Checked against hand values: a wedge 100 x 50 from 4 to 0 in plies of 0.2 (lengths 97.5 .. 2.5, 95 .. 5, 100 .. 5), a bent
plate of radius 50 (41 233.40 mm³), squeezed plates, a panel of 0 to 20 with a core (161 500 mm³).

## Corners that close

A stack of plies shrinks more through its thickness (e3) than along it (e1), by heat and by its resin. With E1 = 1 + e1 and
E3 = 1 + e3, several shares multiplied, a bend of the turn f and the radius r becomes one of f E1 / E3 and r E3, and
lengths become E1 times as long. The map (radius, angle) -> (E3 radius, angle E1 / E3) has just these strains everywhere,
so no stress is needed and the formula is exact. The tool is the inverse, then smaller by its own growth until the resin sets.

- `kangal_kernel::closing::changed` does it to a sheet of flat and round faces that hang together along lines. One face is
  held; going out from it every face takes the turn of the one before it, planes and cylinders stay such. A sharp edge
  is a bend of the radius 0. In the program it is a shape of Deform, whose element and options it shares.
- Every edge must go to one place with both of its faces. Where it does not (a box corner, a frame closed round) the bends
  cannot turn freely, stress stays in the part, and the tool is refused: a skin bent both ways needs a study with e1 and e3 as
  free strains.
- A measured closing of a right angle can take the place of the computed one; it changes the turns alone.
- Left out: cones and free-form bends, a closing for each bend of its own, rubbing on the tool, uneven cure, flanges
  held stiff.

Checked: 2.72 and 60.1 millionths per kelvin and 160 K turn 90 into 90.834295 degrees, with 0.5 % of shrinking 91.290748; the tool
has 88.727501 degrees, a radius of 10.147833 for 10 and legs of 100.043539 for 100, and gives 90 back to 1e-9.

## Theory

Thin plate: strains are straight through the thickness, `e(z) = e0 + z k`, each layer in plane stress.
`N = A e0 + B k - Nfree`, `M = B e0 + D k - Mfree`, where the free part is `Σ Q (alpha dT + beta dm)`. Curvatures without
load are the warping. Shear through the thickness needs the change of the moments from place to place, so it comes
from the shell and not from here.

The linear plate gives one shape. Thin unsymmetric laminates that are wide snap into a cylinder; that is not covered,
and where the rise of a plate (`Response::rise`) exceeds its thickness the number is not to be trusted.

## Sheared cloth

A cloth sheared by `g` is two half layers of one direction, `45 - g/2` degrees to both sides of the long diagonal of its threads. The
half layer is found from the values of the cloth as woven (`cloth.rs`): its shear modulus is that of the cloth, its modulus across is
taken as twice that (an estimate), its modulus along follows. The axes of the layer turn to the diagonal, so that A, B and D have the
coupling of themselves. The volume stays, so the layer gets thicker by `1/cos g`. The other case, a closed mould that holds the thickness
while the share of fibres rises, needs the values of fibre and resin, which a ply material does not have.

The strengths are judged along the threads. Where warp and weft differ by more than a tenth no half layer is found: the
stiffness stays as woven, and the study and the core sample say so.

## A closed section as a beam

`beam.rs`: walls round one cell, each with its softness per width `a11, a16, a66`, one shear flow that closes the cell. It gives the 4 x 4
stiffness for pull, two moments and torque with the coupling of fibres askew to the beam, and two shear stiffnesses.
Without `a16` it is `EA = ∮ds/a11`, `GJ = 4 Ac² / ∮a66 ds`. Not in it: warping held back at a clamped end, bending of single walls, buckling.
Walls thicker than a tenth of the smaller side are refused.

## Failure

A criterion answers with the **exposure**: 1 at failure, in proportion to stress along a ray from zero, so its
inverse is the reserve factor when everything grows together. Stresses that do not grow (temperature, moisture) stay:
the reserve is the factor on the loads at which `constant + factor * load` reaches 1.

| Criterion | Modes named | Source |
|---|---|---|
| Largest stress, largest strain | fibre, across, shear; pull or push | 1 |
| Tsai-Hill, Tsai-Wu (interaction -1/2 unless given) | the largest share | 1, 3 |
| Hashin 1980, plane stress | fibre and matrix, pull and push | 4 |
| Puck, plane stress | fibre; between fibres A, B, C with the angle of the crack | 5 |
| LaRC03, plane stress, with or without the strengths a thin layer has between its neighbours | fibre pulled, fibres kink, between fibres | 4 |
| Between layers | shear stresses against their strengths | 1 |
| Core: shear, wrinkling of the faces, dimpling over cells, crimping | each by name | 6, 7 |

LaRC03 does not grow in proportion to the load, so its reserve is found by halving. The strengths of a held layer need the energies of a
crack between the fibres and hold up to 0.7 mm of equal layers together.

**Side by side.** `by_all` asks every usual criterion. The table names the criterion a layer was judged by, which is the largest stress for a
cloth under a criterion for fibres one way. The smallest number is not taken as the truth.

**Not judged.** A strength that is missing is told, never passed over: `failure::not_judged` names materials without strengths between the
layers. The Compute window says it before the run, the study and the report after it, and "nothing gives way" is then no good verdict but
one on what was judged. The same holds for bodies without a yield strength in thin parts and frames.

**Stepwise loss of stiffness.** Load grows until a layer fails, that layer loses the stiffness of its mode (matrix: across
and shear; fibre: all), the load is distributed again at the same height, and so on. First failure, last failure and
every step between are kept. The rests of stiffness are inputs: 0.1 across, 0.01 along the fibre **(to be checked)**. It
is a plate at one place, not a structure.

## Rules of good laminates

Each rule can be switched off or changed; a finding names the layers.

| Rule | Preset | Source |
|---|---|---|
| Symmetric; what is not symmetric lies near the middle | on | 8 |
| Balanced: as many plus as minus | on | 8 |
| Share of 0, +-45 and 90 | at least 10 % each | 9 |
| Largest share of one direction | 60 % | 10 |
| Equal layers together | at most 4 (one study: 3) | 8, 9 |
| Outer layers | +-45 | 8, 9 |
| Neighbours | not over 60 degrees apart, off unless chosen (to be checked) | |
| Slope of drop-offs | 1:20 along the load, 1:10 across | 8 |
| Layers ending in one place | at most 2, not neighbours; outer layers go through | 8 |
| Chamfer of a core | 20 degrees, 30 widely used | 8 |

## Draping

A fabric is a net of threads that do not stretch and turn at their crossings. From the seed two threads run as
geodesics along warp and weft; every further crossing lies on the surface at one mesh from two known neighbours. The
shear angle is the difference from 90 degrees. The flat pattern is the same net in the plane, so the contour is carried
over cell by cell.

Behind a lock the cloth of both sides meets on the part, so every point of an outline is still found while its flat
pattern jumps over cloth that lies nowhere. `Net::pattern` therefore gives a `Draft`: an outline for the screen and the
places that cannot be laid. Only `Draft::to_cut` gives a `Pattern`, and it refuses while there are places. They are the
locks in the ply or within a mesh of it, pieces of the outline that lie beside themselves when they are taken back onto
the part, and meshes inside that are missing. A hole over them, a split ply or another start point helps.

A ply may be cut into pieces (`Area::divided`): along curves, or straight over the surface through its start. A cut runs
from edge to edge. Each piece is a cloth of its own (`Cloth`), laid from its own middle in the direction the ply has
there, and a line of the ply book. A start point within a piece holds for that piece; one on a cut, where the cloth of
both sides would begin at its edge, for none. The pieces meet edge to edge; the solid and the stiffness are those of the whole ply.
`Laid::propose_cuts` tries one straight cut, then a cross, and keeps what can be laid with the least shear.

There is no dart that ends within a ply. In a net that is laid from one start the two threads through it decide every
crossing: a slit takes nothing away from the shear behind its end, so it would promise what the cloth does not do. A cut
that runs on to the edge does.

Knowns: on every developable surface the net stays square. On a sphere of radius 1 the angle `w` between the threads at
lengths u, v depends on `s = u v` alone: `s w'' + w' + sin w = 0`, `w(0) = 90 degrees`; it reaches zero at `u v = 1.3644²`,
where the cloth cannot follow any more (source 11). The angles of a cell sum to the curvature under it.

The net says what is possible with a shearing cloth; layers of one direction also slip. Wrinkles, bridging over hollow
corners and tension are not computed. The other way of spreading, smallest shear in every new mesh, is not built.

A sharp edge is passed as on the unfolded sheet: the direction turns with the surface. Meshes across it are cut short
by their straight threads, so the mesh is to be small against the radii of the part. `Skin::tightest` reads the bends from the
normals of the display mesh: the first width of a mesh is a fortieth of the ply, at most half the tightest radius under the plies, and
no less than a four hundredth of the ply. When a ply is not covered and its mesh is wider than that radius, the mesh is named as the cause and one that
follows the bend, not a dart or another start (`Laid::told`).

Plies of one shape and one direction are one cloth, laid once (`Laid::drape_all`). The quarters between the four threads are
laid side by side, and each crossing is searched from its neighbour, so that a free-form surface is not searched as a whole every time.

## The table of plies

Plies over zones can be told in a table: a row for each ply, a column for each zone (`layup::TableRow`). It is what `plies_from_zones`
finds from the laminates, stored, so that a ply can be of any material and lie in any zones. With a table the zones only hold contours:
one owner. Going back to zones writes the columns as laminates.

- **Out and in.** `ply;material;angle;<zone>;...` with 1 or nothing. Zones and materials are found by name; a line that does not fit
  is named, and nothing is changed.
- **Ends told for each border** (`BorderRow`): which plies end first, one or two in one place, a slope or the lengths from one end to the
  next. The others follow the slope of all. `zones::Over::lay` gives the plies and what ends at each border; the dialog says when steps are steeper
  than 1:20 or 1:10, more than two plies end in one place, an outermost ply ends, or the last one leaves the thinner zone.
- **Stairs.** `PlyRow::back` cuts a ply back from its contour all round (`moved::cut_back`), so ten plies need one contour.
  A contour that crosses itself is refused with the name of the ply.
- **Fields kept free** (`keep_free`): the length of the ends of plies in each field is told (`field::ends_in`), and seams stay out of it. The
  edge of the part is no end.

## From numbers to an order

`search::ordered` takes the number of layers in each direction. `arrange` answers at once; when its order breaks a rule, the half is searched
from the outside in: the direction with the largest rest first, back as soon as a rule that looks only outwards is broken, the whole
laminate checked at the end. After 200 000 layers put down it gives up. Two odd numbers cannot be symmetric. When there is no order
the rules without any one of which there would be one are named. What the numbers alone decide, balance and shares, is
left to the line of the rules.

## Plies wider than the roll

`seams.rs` places seams along the fibres. A piece takes the width of the roll `w` at most and `m` at least, with an overlap `l`; so the first seam
lies in `[m - l/2, w - l/2]`, each next one `[m - l, w - l]` farther, the last one as far from the other edge. The places reached
by the first, second, ... seam are sets of intervals, without the fields kept free (widened by half the overlap) and what is nearer than `s` to seams of
earlier plies in the same direction. The first set that reaches the end gives the least number; going back from there each seam takes the place
nearest to an even division. An empty set proves that there is none. `s` is given up in ten steps, never below the overlap, since overlaps would then lie
on each other. The presets, 20 mm or 100 thicknesses of overlap and 100 mm between seams, are those of source 8.

The ply is measured in its flat pattern; then each piece is draped from its own middle, and the ply book checks its width again. A ply
with cuts of its own, or one that locks, is not divided.

With rolls of several widths (`more_widths`) the least cloth is looked for (`rolls.rs`), a seam counted as `per_seam` of width. The
cost depends only on how many pieces come from each roll, so for each such choice the set of places of the last seam is kept, over all
orders: `R(n1, n2, ..) = F and union of (R(.., nk - 1, ..) + [m - l, wk - l])`. The cheapest choice that reaches the other edge is exact. Known:
1000 wide with rolls of 300 and 450 and an overlap of 20 takes 300 + 300 + 450. *Plies on the Roll* lays each pattern on the narrowest roll it fits on.

## Strips

A zone can be a strip between two others (`strip.rs`). It has no laminate of its own; the `n` groups of plies that end between the two end in it, on
lines of one share `u = a / (a + b)`, `a` and `b` being the distances to its two borders: `u_i = m + (1 - 2 m) (i - 1) / (n - 1)`, one group alone at
a half, `m` the share kept free. Where the strip gets wider the ends fan out. The lines are found by going straight over the skin from
200 places of one border, with a fan of directions at corners that turn away; what is nearer to another place of the border is left out. The distances
are straight ones, so on a strongly bent skin the shares are a little off. The window tells the steps at the narrowest place. A strip lies between exactly two
zones, across the part or all round; next to a third one, or to another strip, it is refused.

## Cells of a net

Curves in two directions, each from edge to edge, cut the surface into cells (`cells.rs`). A cell is known by how many curves of either direction
lie before it, so its zone follows when curves move, and is missed by name when they go. Curves of one direction follow one another along the axis
on which their middles lie farthest apart. All cells begin with one laminate; common plies stay one piece.

## Section

`section.rs` samples the plies along a curve and finds their ends by halving. The chart has real lengths on both axes; on the part the thickness is
drawn larger, a tenth of the length of the section unless a number is typed.

## Smooth top

The height of a smooth face over the plies (`top.rs`): the one with the least sum of squared second differences on a net in the parameters of
the skin, within half of the thickest ply of the stair everywhere. At a step both bounds meet, so it goes through the middle of the riser. Solved by projected
over-relaxation on nets of growing fineness, read as an even cubic spline. Cores count with their real height and no play: an upright edge of a core
stays a cliff, and the fit of the face says so; slant it. In the program it is a choice of Variable Offset, *Over the plies of*.

**Groups.** Another layup on that face is the next group: it begins at the height the first one has there, and its cloth is draped on the face it
really lies on, as the upper skin of a sandwich on its core. Studies, ply book and mass take each layup for itself.

Left out: surfaces of several faces, and those that close round.

## Cut after curing

Holes, pockets and trimmed edges that come after the layup cut the plies. A place of ply `k` is left when the point of the skin there, moved
out to the middle of the ply, lies in the finished solid (`left.rs`): the middle stands for the whole thickness. The meshes of the cloth
are halved where the answer changes or an edge of the solid passes. The ply book gives cloth and mass that are left beside those that are laid;
the patterns stay the uncut ones. The core sample leaves out the layers that are gone. The shell study and the thickness map
still read the plies as laid.

## What is read from it

- **Thickness map** (`map.rs`): each combination of plies with its area; areas times thicknesses are the volume of the plies.
- **On the roll**: the patterns laid by `kangal_make::nest` on a roll without end, turned by 180 degrees at most, a layout for each
  material; length, waste, price and the kit list.
- **Contours in space** for a projector: `ply;contour;x;y;z;nx;ny;nz` in mm, on the face the ply lies on, within 0.2 mm.

## Borders and joints

`kangal_layup::lap` adds to a pattern what is cut but is no part of the ply: a border along its edges, and at a joint of two pieces half of
their overlap (or it takes off half of the gap). It is laid off in the flat pattern, not on the skin: beyond the edge of a skin there is
nothing to lay it off on, and the cloth goes on flat there. Corners stay pointed up to three times the width. A hole too narrow for its
border is not cut. `joints` tells the joints from the edges: a side of a piece that does not run along the contour of the whole ply.

- **Joints apart.** Straight cuts of plies that are cut at the same angle go to the middle, one side, the other side, in turn, so of three
  plies one after the other no two joints lie on each other. Cuts along curves stay where they are drawn.
- **Heaps.** Along all joints, in the middle and at both rims of the overlap, the layers beyond the first are counted over all plies;
  three or more are marked in the Ply Book. A cross of two cuts in one ply is such a place by itself.
- **Not in the solid.** The solid, mass and stiffness have each ply once; both windows say so, and the core sample says how thick the place is
  with its overlaps.
- **Layers of the file.** The kind of line decides the layer: outlines are full lines (VISIBLE), the arrow along the fibres is a chain line
  (AXIS), the name is on TEXT. So a cutter that takes VISIBLE cuts nothing else.

## On surfaces

**Skin.** The faces of a sheet, read as one surface; off its faces the surface with the nearest edge goes on, so that a net may
reach over the end of a channel and still finds a channel there. A free-form surface has an end of its own, where its parameters end: from
there it goes on flat (`carried_on`), since its formula curls up within a few meshes and a cloth would seem to lock beside the ply. The draping direction is the normal of the faces or its opposite.

**Areas** are closed contours of sides between corners, each side a row of points on the skin within a tolerance of
its curve; the left is inside. Which side that is, the
parameters say on one face; on several faces the edge of the skin does (its longest
loop): it has the skin to its left and lies on or outside of every contour, so a contour runs the way the edge does where
the two are nearest, also where it lies on the edge. Only on a closed skin the mean normal along the contour decides. A point is inside when it lies to the left of the nearest piece. "Nearest" counts a way that
leaves the surface up to five times, so that the opposite flange of a channel does not answer.

**Plies from zones.** Laminates of the zones are merged into one order (`zones::plies_from_zones`): what is common
stays one ply, outer layers first. A ply is the outline of all its zones, borders between them left out. Where its
neighbour lacks it, the border moves outwards by the height already lost there times the slope: the first plies end at
the border, the outer ones last. At the edge of the part the outline follows the neighbour's edge.

**Zones over each other.** Plies end at the borders between zones, so zones have to lie side by side. `without::side_by_side`
sees to it before the plies are made: a zone over the whole surface is what all others leave of it, wherever it stands in
the list, and of two contours the later one lies over the earlier one. `Area::without` cuts both contours where they cross,
keeps of the first what lies outside of the second, and goes back along the second where it lies inside of the first; lines
that run together within 0.05 mm are one line, so zones that only touch are not changed. A zone of which nothing is left is refused by
its name.

**Sample.** The plies that contain a point give its layers, with a net their real directions; sheared cloth gets
thicker by one over the cosine of the shear, so that its volume stays.

**Mass** is that of the flat pattern, since cloth keeps its area when it shears; the centre is summed over the meshes.

**Slanted cores.** With `slant` the edge of a core within a contour rises at that angle, `min(h, r tan w)` at the distance r from it; the plies
above follow, and the samples have the thickness of their place. The solid is made for flat skins and convex contours of straight sides; anything
else is refused with its reason, not made upright.

**Solid.** Wherever other plies lie (every combination of areas met beside their contours) the common area becomes a slab
up to the height of the laminate there; the slabs are united. So plies may lie within each other or cross. The body has
steps, as the plies have. An area on a plane, or one bounded by lines of the parameters, is made directly. Any other one,
also over several faces, is cut out of the skin by a narrow strip that stands on its contour (`fence.rs`); sides on the
edge of the skin are left as they are. Bent contours on a plane become straight pieces within the tolerance.

**Solid on a free-form skin** (`layered.rs`). The skin is cut once along all contours into cells that share their borders
(`fence::cells`; a line that several plies end on is cut once), each cell gets the height of the laminate at a point well inside
it, and the kernel puts the body together from offsets and walls without a union (cutting-tools.md, "Stepped wall"). Slabs of
fitted surfaces that stand on the same edge of the skin nearly coincide, and uniting them gave thousands of edges or none at all.
The thickness map takes its patches and their areas from the same cells. On a skin with sharp edges the slabs are still united.

## Interface to shells

Both sides exchange plain numbers (`kangal-composite/src/section.rs`); neither crate knows the other.
`kangal-analysis/src/laminate.rs` joins them.

- **In:** `Laminate::section(rosette, turned, around)` gives the layers from the bottom up: thickness, `e1 e2 nu12 g12
  g13 g23`, density, angle in radians from the first axis of the element about its normal, and the free strain
  `11 22 12` of temperature and moisture. `rosette` is the angle from the first axis of the element to that of the
  laminate, `turned` what draping adds to each layer.
- **Out:** the shell returns strain and stress of a layer in the axes of the layer and the shear stress `13 23` between
  layers. `state_from_shell` makes a `LayerState` of them, `reserves_of` the reserves; states that stay (temperature)
  and states that grow with the loads are given apart.
- Strains are total ones with the engineering shear; only the stress has the free strain taken off.
- **Density** is in kg/mm³ here. A shell model in mm, N and MPa needs t/mm³: `kangal-analysis` multiplies by 1e-3.
- The element's normal is the draping direction; its surface is the middle of the thickness unless the shell has an
  offset.

The theory here serves the calculator and checks that of the shells: the tests of `kangal-analysis/src/laminate.rs` compare
A, B, D, the forces of the free strains and the stresses of the layers of both.

## A study takes over a layup

The elements lie on the faces of the solid that are on the surface (`StartCap`), so the plies lie on one side of them and
no wall is looked for. `layup::on_cells` finds the plies over the middle of each element, with the directions of the
draped cloth; `kangal_analysis::laid` turns them into layers as the element sees them (from the other side when it looks
out of the plies) and gives the weakest ply of each element: failure in the layer, shear between layers, core and faces
of a sandwich. Heat is there from the start and does not grow with the loads. A step within an element counts as what
lies over its middle: elements smaller than the run-out follow it.

In the window it is a choice of the Thin Part study, "Walls are of". The body may hold nothing but the plies of one Layup;
it needs no material. The study is refused while the cloth of a ply does not reach an element; where threads lock it is
computed with a note that names the places. The strain left by the hardening resin (`Lamina::shrink`) counts as heat does. A bend sharper than the plies are thick is not one of thin walls.
Plies that are wound get angle and thickness from the winding: [winding-and-curing.md](winding-and-curing.md).

## Layers in a solid

Plies in Body, an item among the loads of a Static or Frequency study, computes the solid of a Layup as it is meshed, of any elements.
`kangal_analysis::laid::LaidSolid` finds the plies over the middle of each element (`layup::on_cells`) and the part of the element in each
by the heights of its corners over the surface, at 512 places spread evenly. `kangal_composite::through` gives a ply its nine constants
(through it as across the fibres, `n23 = E2 / 2 G23 - 1`; a core its own `E3`) and makes one stuff of several: the strains in the plies are the
same in all, the stresses through them too. The strain of the cure and of heat is a constant in each element (`Placed::with_jumps`), since it jumps between plies.

Back: the stresses of each ply come from the strain at the corners, moved to the height of the ply along the slope the corners show. They are
judged by the criterion asked for; between the plies by `sqrt((s33 / Yt)² + shear²)`, a pull through them only. The reserve is on the whole stress,
that of the cure too. An element with several directions is right when pulled and too stiff or too soft when bent; the notes tell how many there are.
Checks: two crossed plies as one stuff by hand; the thick strip of N. J. Pagano (1969), 0/90/0 and 4 times as long as thick, whose sag 2.8875 comes from the exact states.

Refused: a warming of the body as one stuff, places beyond the plies, studies that go on from its stress. Not there: the stress between plies from
the balance through the thickness, elements without thickness inside one mesh (glue between two bodies does it), growth under repeated load.

## A layup as a file

`layup::LayupFile` is JSON for programs that know nothing of this one: `file: "layup"`, `version: 1`, the units, materials, stacks, the kind of
zero direction with its turns, plies in order with material, angle, rule and the rings of their edges in mm, and the regions. Numbers are
written so that they come back unchanged. Read back, a layup keeps its surface; its direction stays when it is of the same kind, and contours
stay with rows of the same name. A ply for which only the file knows the edge is named in the dialog, for it covers the whole surface until
one is picked.

## A mirrored layup

`Layup::mirrored` names another layup and a plane; nothing else of the feature counts but whether it makes a solid. [`resolve`] resolves the
first one as it is now and mirrors what came out (`kangal-layup/src/mirrored.rs`), so solid, ply book, samples, patterns and studies need
to know nothing of it, and it follows every change.

- The surface is the picture of the first, laid on the same side; 0 degrees is mirrored too. Seen from the top left and right have changed
  places: contours run the other way, and an angle has the opposite sign. +45 becomes -45, and its fibres are the picture of the first.
- The order of the plies stays, counted from the surface. Cuts, seams, borders and materials are those of the first; mass and volume are equal.
- A picture is not mirrored again, and a layup that makes a core has no plies to mirror: both are refused.
- Not built: taking a layup over to another surface.

## Checks

Theory, failure and rules are recomputed from sources 1 to 3 and tested for rotation and symmetry
(`kangal-composite`).

## Not built

Slanted cores on bent surfaces or in hollow contours, joints between cores and their strength, thickness by a table, regions by the distance
from an edge, cloth in a closed mould, splices that overlap, groups and sequences in the commands, limit
contours; delamination inside one mesh; a strip between two zones in which the ends fan out, zones from a net of ribs and spars, a smooth
face over the steps, a section with thick plies, several widths of roll for one ply; fatigue; damage in a structure; holes and bearing; tapes of
machines; slip in the net; allowables with statistics; darts proposed where the limit of shear is
passed.

## Sources

1. A. T. Nettles, Basic Mechanics of Laminated Composite Plates, NASA RP-1351, 1994: theory and examples 7, 9.
2. D. Roylance, Laminated Composite Plates, MIT course 3.11, 2000: examples 1, 2.
3. S. Dag, ME 451, METU, files 7.1 and 7.3: failure of [0/90/0] by Tsai-Wu, with and without cooling.
4. C. G. Davila, P. P. Camanho, Failure Criteria for FRP Laminates in Plane Stress, NASA/TM-2003-212663, table 1.
5. R. Sierocki, thesis, HAW Hamburg, equations 2.4 to 2.19, table 2-1, after Puck; N. Dutra et al., Materials 13 (2020) 1653.
6. On Wrinkling in Sandwich Panels with an Orthotropic Core, Materials 14 (2021), PMC8434023: formulas and two examples.
7. R. T. Sullins et al., Manual for Structural Stability Analysis of Sandwich Plates and Shells, NASA CR-1457, 1969:
   dimpling (equation 2.1-4, factor 2.0) and crimping (2.3-11). Its own lower bound for wrinkling was not legible.
8. Abbott Aerospace, AA-SB-001, section 4.1.8, which draws on MIL-HDBK-17F volume 3.
9. Hong Kong Polytechnic University, virtual laboratory, composite laminates, design rules.
10. J. Bailie, R. Ley, A. Pasricha, Composite Laminate Design Guidelines, NASA contract NAS1-19347, 1997 (contents only).
11. P. Howell, H. Ockendon, J. Ockendon, Draping woven sheets, ANZIAM Journal (text of the authors, Oxford archive).
12. A. Tabiei, Composite Material Properties, table (c2.pdf on the site of the author, 2017): strengths of T300/5208, E-glass Scotchply and
    E-glass / LY556.
    Its modulus of the latter is 36.6 GPa, that of 13 is 38.6 GPa.
13. A. Tafreshi 2018, doi 10.1111/ffe.12835, accepted manuscript (University of Manchester), table 1: Scotchply 1002.
14. J. Tomblin et al., AGATE-WP3.3-033051-134, Wichita State University, 2002, pages 32 to 39: Toray T700SC-12K-50C/#2510,
    plain weave.
15. Evonik, ROHACELL IG/IG-F, technical information, January 2014; expansion from the sheet of Rohacell 51 at lookpolymers.com.
