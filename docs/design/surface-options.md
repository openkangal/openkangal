# Options of the surface and curve tools

What the commands of the surface area take and offer. §2 is the table of the
commands, §3 to §22 say how single options work. Behaviour is the usual one where there is one; what it lacks has a neutral name. No option is on by
default.

## 1. What holds for every command here

- **Before the command:** what is selected is offered to the command in the
  order it was picked; what a box takes fills it. So one click fewer when the
  curve is already selected.
- **Boxes in any order;** an empty box is no error, OK says what is missing. A
  click on an edge of a curve result takes the whole curve, on a face of a
  surface result the whole surface.
- **Preview** while values change; **double-click** in the tree opens the same
  dialog with everything as it was stored.
- **Values** can be typed, dragged where a handle exists, and driven by formulas.
- **Remembered:** nothing between two uses; each new feature starts from the
  defaults.
- **Refused clicks:** a click a box cannot take says why in Extrude, Revolve,
  Sweep, Multi-sections, Fill, Network, Corner, Deform, Near and Untrim; the
  agent interface answers a name that a box did not take instead of reporting
  success (`fill_box`).

## 2. Every command

"Beyond the usual" is what we keep on top. "Not built" is what a
reader would otherwise expect; a dash means nothing is missed in use.

### Wireframe

| Command | Takes and offers | Beyond the usual | Not built |
|---|---|---|---|
| `gsd_circle` | Points, support plane; centre and radius, centre and point, three points; two points and a radius, tangent to one, two or three curves (§12), diameter; whole or arc | All types in one dialog, boxes in any order | Centre on an axis (a point where the axis meets a plane does it) |
| `gsd_polyline` | Points; radius for all corners and per corner; closed | Radius per corner by number | - (a corner on existing curves is Corner) |
| `gsd_spline` | Points of any kind; tangent, tension and curvature radius at a point; a support; a new point after or in place of another; closed | - | - |
| `gsd_helix` | Point, axis; three pairs of values; S law, taper, start angle | - | Radius from a profile curve |
| `gsd_spiral` | Plane, centre, reference; three pairs of values | - | - |
| `gsd_spine` | Planar sections or planes | - | A guide it keeps to; start and end |
| `gsd_parallel` | Curve; plane or face; Euclidean or geodesic; law; both sides; Round or Sharp corners; a point the curve passes; a support of several faces, walked over from one to the next | A law on any plane | - |
| `gsd_curve_offset_3d` | Curve, direction, distance | - | Radius limits of corners |
| `gsd_corner` | Two curves, or every corner of one (§7), on a curved support (§18); radius, solution, trim per curve; a radius per corner, 0 leaves it sharp | One curve alone rounds all its corners | - |
| `gsd_curve_smooth` | A curve, a deviation ([curve-smooth.md](curve-smooth.md)) | Corners and jumps, or the whole curve evened out; what the ends keep; combs before and after | - |
| `gsd_connect` | Two curves, points on them; point, tangent, curvature, curvature rate (G3); tension; trim; the shape of a base curve; tensions dragged in the view | - | - |
| `gsd_intersection` | Several elements each side; curves, points; Near picks one piece (§8); endless lines, the point between lines that pass, the area inside a body (§16) | Lists on both sides make one result each | - |
| `gsd_projection` | Points or curves; normal or along a direction; nearest solution only (§10); smoothed on the support (§17) | Several at once | - |
| `gsd_combine` | Two curves; normal or along directions; Near | - | - |
| `gsd_reflect_line` | Surface, direction, angle; normal or tangent; from a point; Near | - | - |
| `gsd_isoparametric` | Face, one or several points, swap | - | - |
| `gsd_extremum` | Any element, three directions, each max or min | - | - |
| `gsd_extremum_polar` | Planar contour, origin, reference | - | - |
| `gsd_repetition` | Curve or formulas; count, ends, normal planes, fixed spacing | Points from formulas of t | - |
| `know_law` | Formula of t, kind of t and value; or read from two curves | A formula, not a drawn law | - |

### Surfaces

| Command | Takes and offers | Beyond the usual | Not built |
|---|---|---|---|
| `gsd_extrude` | Sketch, curves or edges (§3); direction; two limits, mirrored; limits up to an element (§14) | Empty direction is the profile's normal | - |
| `gsd_revolve` | Sketch, curves or edges (§3); many kinds of axis; two angles, up to an element (§14) | The sketch's own axis is taken | - |
| `gsd_sphere` | Point, axis system; whole or patch | - | - |
| `gsd_cylinder` | Point, direction; two lengths, mirrored | - | - |
| `gsd_sweep` | Explicit, line, circle, conic with their subtypes; spine; laws; profile held by a surface, a second guide or a direction (§4); start and end limits on the path; guides smoothed within a deviation ([gsd-depth.md](gsd-depth.md)) | Laws from formulas | A circle tangent at both guides; several different sections on one guide (Multi-sections with a spine does that) |
| `gsd_multi_sections` | Curves, guides, spine, couplings by hand, end supports with curvature and tension, tangency and curvature along the guides, closing points, open ends | Couplings picked as points | Supports at inner sections |
| `gsd_network` | Curves both ways (§5), lists each way; tangent to surfaces along the border; curves that cross within a tolerance | Order and gaps named by number | - |
| `gsd_fill` | Boundary; continuity, support and tension per curve; several points and curves inside | Continuity per boundary curve | - |
| `gsd_offset` | Surface or face; both sides; faces left out | - | - |
| `gsd_variable_offset` | A distance per face, or along a curve by a law (§19) | - | Distance by points |
| `gsd_rough_offset` | Deviation, both sides | - | - |
| `gsd_blend` | Two curves, supports, trimmed back to the blend; point, tangent, curvature; tension, changing along the edge; closing points; coupled points | - | - |

### Operations

| Command | Takes and offers | Beyond the usual | Not built |
|---|---|---|---|
| `gsd_join` | Surfaces or curves; connexity, tangency, merging distance, simplify; faces left out (§15) | The widest gap is told | Federation of faces |
| `gsd_healing` | Tangency, sharp edges, frozen elements; gaps along part of an edge, faces with holes, distance objective | A report of what moved | Trimmed free-form faces bent instead of filled |
| `gsd_disassemble` | All cells or domains; several elements at once; Near keeps a piece by place | - | - |
| `gsd_near` | Result, element (§8); or the furthest piece | Furthest piece | - |
| `gsd_split` | Several cutting elements, each its side, curves on a surface among them; pieces chosen by a click; keep both sides (a second Split); a short cutter is extended | A side per cutting element by number | - |
| `gsd_trim` | Two or more elements and their sides (§13); of curves the pieces chosen by a click, or the outline | - | - |
| `gsd_untrim` | Faces or whole surfaces (§9) | Only the holes | - |
| `gsd_boundary` | Surface or edge, propagation, two limit points (§15) | - | - |
| `gsd_extract` | Faces, edges, vertices, propagation that follows updates; complement (§15); the angle of the propagation (§17) | Several at once | - |
| `gsd_translate`, `gsd_rotate`, `gsd_symmetry`, `gsd_scaling` | All modes; repeat after OK (translate, rotate) | Repeat with a count in the same dialog | Sizes along each axis (that is Deform) |
| `gsd_pattern` | Rows, two directions, staggered, round an axis, at points, along a curve (turning with it or not), copies left out by a click (§9a) | Second direction by filling its box | - |
| `gsd_deform` | Bend, twist, taper, stretch, shear, soft pull (§6), flow onto a curve (§20) or a surface (§21), a cage (§22), size along each axis | Works on the first click, axis found by itself | See §6 |
| `gsd_invert` | Surface or curve | - | - |
| `gsd_shape_fillet` | Two surfaces and the side of each; one radius, two, a width or an edge to reach; sections; ends short or long, stops; trims both or one; a third surface replaced ([fillet-options.md](fillet-options.md) §11) | Shows all four corners | Ends that run out smoothly |
| `gsd_edge_fillet` | Edges of one surface; radius, width or edges to keep, radius at points, stops, sections (§12 there) | No solid needed | A border that is not flat |
| `gsd_extrapolate` | Edges or a curve's end; length or up to a surface (§14); tangent, curvature; assemble | Several edges at once | - |

### Solids from surfaces

| Command | Takes and offers | Beyond the usual | Not built |
|---|---|---|---|
| `pd_split` | Plane, face or surface; side | - | - |
| `pd_thick_surface` | Surface; two offsets; faces with own offsets (§19) | - | - |
| `pd_close_surface` | Surface, open ones capped | A non-planar opening is filled | - |
| `pd_sew_surface` | Surface on a planar face | - | Borders on curved faces |

### Free-form

| Command | Takes and offers | Beyond the usual | Not built |
|---|---|---|---|
| `ff_control_points` | Curve or untrimmed surface; along normal, plane or mesh; fall-off laws and reach; drag; symmetry about a plane, straighten row | Smooth group moves with typed values | - |
| `ff_match_curve` | G0 to G3; keep the other end; at a point inside the target | G3 | - |
| `ff_match_surface` | G0 to G2; keep the opposite edge; project ends; two sides at once | Reached continuity shown after each update | G3 |
| `ff_rebuild` | Count and degree, ends, boundary; deviation, or until a deviation is reached | Any face, deviation shown | - |

### Analysis

| Command | Takes and offers | Beyond the usual | Not built |
|---|---|---|---|
| `gsd_draft_analysis` | Any element, direction, angle; value under the cursor, own colour steps, kept in the tree | Drawn all the time when kept (judge-skins.md) | - |
| `gsd_curvature_analysis` | Four kinds, combs, radius limits, value under the cursor | Combs in the same tool | - |
| `gsd_connect_checker` | Distance, angle, curvature jump; internal edges; largest readings marked; limits under which nothing is shown | All three read at once | Overlap check |
| `gsd_distance_analysis`, `gsd_light_lines`, `gsd_section_combs`, `gsd_skin_checklist`, `gsd_height_lines` | judge-skins.md | Bound of the largest distance; passed only when all was read | see there |

### No command at all

Work on support with a grid (curves drawn on a face or plane), a bump within a
drawn closed curve (Soft pull has a round one), unfold and transfer of faces
(Develop wraps and unrolls curves on cylinders and cones; sheet metal has its
own unfolding), a junction surface between three or more section borders,
rolling offset, adaptive sweep, geometric information (type, degree and counts
of a curve or face). Dialog values do not last over a session.

## 3. Profiles of Extrude and Revolve

The Profile box takes a sketch or any curves: edges, 3D curves,
boundaries, projections, and single curves of a sketch. A sketch in the box is
replaced by another sketch; any other curve is added, or taken out when it is
clicked again. A click on a sketch in the view means the sketch; the row "Pick
single curves of a sketch" makes it mean the curve under the cursor.

- In Revolve a reference line clicked while curves wait for an axis becomes the
  axis, so a curve and its axis are two clicks.
- A sketch alone names its faces `Side` of its sketch elements. Curves are
  stored beside it (`curves`), and their faces are `Side` of 1, 2, ... in the
  order of the curves.
- Lines and arcs of one plane make planes, cylinders, cones, spheres and tori as
  a sketch does. Other curves make exact rational surfaces, chain by chain
  (`kangal-kernel/src/gsd_surface/carried.rs`).
- Refused with the reason: three curves meeting in a point, a curve that runs
  along the direction or meets the axis inside, a space curve with no direction.

## 4. How a swept profile is carried

An explicit sweep has the subtypes Along the guide, With reference
surface, With two guide curves and With pulling direction, and a scale with the
laws of the angle. With two guides the profile turns to the second one and
grows with the distance; "Only the width follows guide 2" leaves the height. These
options are one field, `carry`. On a closed
guide the size and the angle must end as they start, else the sweep says so.

## 5. Network

A surface through curves both ways, by the sum of the two skins less the surface
through the crossing points. Each curve gets one parameter value from the mean
of its crossings; curves that miss each other by more than the tolerance (0.01 mm
unless another is typed), or are met in another order, are refused with their
numbers. Within the tolerance the surface runs through the middle, half the gap
from either curve; its border is then its own and not exactly the outer curves. The surface is a B-spline fitted
within the modelling tolerance.

Along an outer curve on a surface of the box "Tangent to" the direction across is
turned into that surface's tangent plane by a term that is gone at the next curve
(`network_border.rs`). It is nothing where the curves of the net cross the border,
so they are still met; they must be tangent to the surface themselves (sine under
0.001), else the curve is named. At a corner of two such borders both can be
followed when their surfaces continue each other; what is left there is read, and
above half a degree refused.

## 6. Deform

Six smooth maps of space: Bend (the axis becomes an arc of its own length),
Twist, Taper, Stretch, Shear, along an axis; and Soft pull at a point, fading out
within a reach. Without an axis the part axis the element is longest along is
taken; a bend goes to the part axis most square to it.

- Faces, edges and vertices stay the same in number and order, and names are
  copied, so what is built on them holds.
- Each face becomes a cubic B-spline over its old parameters; its grid is doubled
  until it lies within 3e-7 mm of the mapped face.
  Edges are fitted the same way, so they lie on their faces.
- A face that comes out flat is a plane (the ends of a twisted tooth), so that it
  meets and joins other planes exactly. Soft pull is left out: it may dent a face
  between the places looked at.
- A map that folds the element, a bend tighter than the element is thick, is
  refused.
- A solid is deformed by its skin ("Whole skin of the body") and closed again
  with Close Surface.
- Not built: deforming only a part of the element, tapers that differ across the
  axis, dragging the value in the view (a cage point can be dragged), a deformed
  solid in one step.
- Flow onto a curve is in §20.
- Size along each axis multiplies X, Y and Z by a factor each about a point, else
  the part origin. Unlike a Scaling along a plane's normal, which keeps exact
  faces and refuses round ones, it takes any face.

## 7. Corner

An arc of a radius touching two curves of one plane. The arcs that touch both
are counted from the one nearest where the curves meet; each curve can be cut at
the arc and joined to it. With the second box empty every sharp corner of the
first curve is rounded; the corner whose arc does not fit is named by number.

## 8. Near

Of the connected pieces of a result the one nearest a point, curve, plane or
surface, chosen anew at every update; or the furthest. Distances are taken
between points spread over the pieces, which is close enough to choose by.

## 9. Untrim

A face without its holes, or the whole surface it was cut from. A plane or a
cylinder has no end of its own: it is given over the part of its parameters the
face used.

## 9a. Surface Pattern

A surface or curve repeated in one or two directions, or round an axis, as one
feature. The element is the first copy; the faces of copy n are the element's,
copied as instance n, so they keep their names when the count grows (with two
directions, while the number in a row stays). Copies that would lie on each other
are refused, and more than 2000.

**At points** the element stands at the first point, or at a point given as its
anchor, and a copy comes to every other one. **Along a curve** a copy goes with a
point that runs along the curve; when it turns with the curve, it turns from one
tangent to the next by the shortest way and does not roll about it. A click on
the ring at a copy leaves it out; the others keep their numbers, so what was
built on them stays.

## 10. Nearest solution, both sides

A curve projected on a body falls on its near and its far side; with "Nearest
solution only" the run nearest the curve is kept, for each projected curve. The default keeps all (not only the nearest one). A parallel
curve on both sides is one wire of two runs.

## 11. Tests

`crates/kangal-commands/tests/surface/session_shaping_tests.rs` drives every new
option; kernel tests stand beside `deform`, `gsd_wire/corner.rs`,
`gsd_surface/{carried,guided_profile,network}.rs`.

## 12. Circles touching elements

Two elements and a radius, three elements, or a centre and an element. An
element is a point, or a curve in one plane; a straight line has none of its
own, so the plane comes from another element or from the Support box.

- A circle touches a curve where its centre is one radius beside it. The offsets
  of two curves are walked in steps and their crossings closed in on by Newton's
  method on the exact curves; with three elements the radius is one more unknown.
- All circles found are counted, the one nearest the places clicked first; the
  Solution row goes through them. Eight circles touch three circles, four touch
  three lines.
- Touching means on the piece of curve given, not on its extension.
- With two elements the arc between the touching points can be kept, or the other
  part of the circle.

## 13. Trim of several elements

The first two elements are trimmed; each further one is trimmed with
what is left so far. For each cut two choices: which side of what is left, and
which side of the new element. `Trim::more` holds them; the names of the faces
say how many cuts they came through, so taking an element out in the middle
changes only names from there on.

## 14. Up to an element

Extrude (either limit) and Extrapolate go up to a plane, a planar face or a
surface. A curved face clicked on a surface stands for the whole surface.

- The surface is made one tenth longer than its way to the furthest place of the
  limit and cut there (`gsd_ops::cut_off`). Of what lies on the near side only
  the piece that holds the profile stays, so a second wall of the limit further
  on changes nothing.
- A limit that ends beside the extrusion does not cut it through and is refused
  by that name; one that runs through the profile likewise.
- Names are those of the uncut surface, so changing between a length and an
  element keeps what is built on the faces.
- Revolve ends either angle at an element in the same way. Every point of the
  profile off the axis is followed round in steps of 2 degrees until it meets
  the limit; the surface is turned a little past the last of them and cut. It is
  looked for within 352 degrees, and a profile that starts on the limit is
  refused. A limit thinner than a step along the way is still met, for the way
  between two steps is what is tested.

## 15. Parts of a result: Join, Extract, Boundary

- Join leaves out faces named in "Faces left out" (edges, for curves) before it
  sews; names of the others stay. The angle Check tangency takes as tangent is
  given in the dialog.
- "Ignore erroneous elements" is not offered: a Join that silently misses a
  surface looks right until the part is closed. The element that does not join is
  named instead, and can be taken out of the list.
- Extract with "Everything but the elements" makes one feature of all else in the
  result, of the same kind, chosen anew at every update.
- Boundary between two points: the rim nearest the points is walked once
  (`gsd_wire::between`), cut at the nearest places. On a closed rim the first
  point begins the part; Other part goes on round from the second to the first.

## 16. Intersection: endless lines, passing lines, area

A straight line can be taken as endless for the intersection (Extend linear support), one switch per element; anything but one straight line is
refused by name. Two lines that pass each other give, on demand, the middle of
the shortest way between them, if its two feet are on the lines.

The area is the part of a surface, a plane or a planar face inside a body. It
is taken from a split of the body (`gsd_ops::inside`): the pieces of the
cutter that close the kept half are exactly that part, with holes left out and
trimmed as exactly as any split. It faces as the surface does. A surface that
ends inside the body is refused, as a split is.

A surface can be taken as endless too, so that a trim line runs past its border:
a plane, a tube and a ball become the whole surface; another one is carried on
with the bend it has at its border, straight where that folds, as far as it goes
(`wireframe_meet.rs`). The curve is never lengthened in space: it would leave
both surfaces at once.

## 17. Projection smoothed, Extract's angle

A projected curve has a corner wherever it runs over an edge of the support.
With Smoothing the runs go through Curve Smooth (curve-smooth.md): tangent, or
curvature too, within a deviation. What is new of the curve is laid back onto
the support with its ends held, so it lies on it within 0.0001 mm like the
rest. Where it falls beside the support it stays as Curve Smooth made it, off
it by the deviation at most.

Extract with Tangent continuity goes on where edges or faces turn by at most
its angle, 0.5 degrees in a new Extract.

## 18. Corner on a curved support

For curves that lie in no plane the surface they lie on is named. The middle
of the corner is the place of the surface as far from the one curve as from
the other, the radius, in a straight line; it is found by Newton's method on
the surface from the four places a corner between two straight lines would
have, so curves that cross give up to four solutions, the nearest first. The
corner is the line of the surface at the radius from that middle. It touches
both curves without more: where a curve comes nearest to the middle, it, the
surface and the ball of the radius share one direction. It is a B-spline
within 0.00001 mm. On a plane support, or none, it is the arc of §7.

## 19. Variable Offset along a curve; Thick Surface by faces

With a curve in Along curve a Variable Offset takes its distance from the
place of the curve nearest to each place of the surface: from Offset to the
offset at the end, evenly or as an S, or as a Knowledge Law of a length says.
The faces with own offsets are kept but have no say while the curve is there.
Every face is refitted (`gsd_ops::offset_sheet_by`), planes too; where the
nearest place jumps from one part of the curve to another there is no smooth
surface and the offset is refused.

Thick Surface takes two offsets per face. Such a surface is put together from
the slabs of its faces (`surface_solid::thicken_faces`): a step where two
thicknesses meet, no mitred corner. Without own offsets nothing changes.

## 20. Deform: Flow onto a curve

This shape sets an element from its straight axis, or from a curve it
was drawn along (From curve), onto another curve. A place keeps the length
along the way, its height along the up direction laid square to the way, and
its distance across; with Spread over the whole curve the lengths along are
scaled so that both ends meet. Up is the picked Direction, else the normal of
the plane the new curve lies in, else the part axis most square to it. A fixed
up direction does not turn about the curve as a carried frame would, and is
refused where the curve runs along it.

The curve must keep its curvature at its joints: beside a line that runs into
an arc the shape would have a crease at every height. Curve Smooth takes such
jumps away. The third derivative of a spline still jumps at its knots, so the
mapped faces are made finer only at the spans that stray (`deform::local`),
beside each other at most four times as long. A face whose parameters run
askew to the curve cannot be refined that way and may be refused, with how far
off it is.

A raised area with a drawn border is no such map: at the border the shape
changes over a line that lies anywhere on the face, and a grid that follows it
within the tolerance needs thousands of lines. It needs the face cut there.

## 21. Deform: Flow onto a surface

The element is taken from a face, or without one from the rectangle it stands
on: seen along the picked Direction, else along the part axis it is thinnest in.
A place keeps its share of the way across in both parameter directions and its
height along the normal, so the element is spread over the whole rectangle of
the parameters of the new face, also where that face is trimmed.

- Lengths are not kept: they grow with the face, unevenly where its parameters
  run unevenly.
- The longer side of the flat rectangle goes along the longer way across.
- Faces that look the other way are met by turning, never by mirroring.
- An element that reaches past the face it is taken from is refused, as is a
  base or a target of several faces.
- Across a crease of the target the map is not smooth and the shape is refused
  with how far off it is.

## 22. Deform: Cage

The box round the element carries 27 points, three to each side along the part
axes. A place in the box is moved by the moves of all points weighted with the
Bernstein polynomials of degree 2, so an untouched cage changes nothing, the
corner points take the corners of the box along whole and the others draw it
softly. The points are dragged in the view, or chosen by a click or their number
and moved by typed values, which are parameters. A flat element lies in the
middle layer of its cage.

The box is that of the element's edges as it is before the deformation, so it
follows the element's own changes. A cage can have two to nine points to each
side (`cage_sides`): Bend Against Warping gives a printed part one with as many
as the shape asks for. The dialog makes cages of three; the number of points of
one that has more is kept. A cage turned to other axes is not offered.
follows the element's own changes. More than three points to a side and a cage
turned to other axes are not offered.

## 23. Sweeps and sections with hold

- **A profile that comes by itself.** Drawn anywhere, its anchor (a point, else
  where the guide crosses its plane, else its point nearest the guide) comes to
  the start of the guide and its plane stands square to it. The model's Z in the
  plane of the drawing (its Y in a level plane) goes to the model's Z in the plane
  square to the guide; the Angle turns it from there. With two guides a second
  point goes to the second guide, and the profile is sized to fit or only
  stretched across. A profile that is not flat is refused.
- **Values at points.** A monotone cubic through the values at the points' places
  (Fritsch and Carlson 1980): it meets each value and never leaves what two
  neighbours give. Before the first and after the last point the value stays.
- **Lean of the wall.** With the direction D, the tangent T of the guide and
  e = the unit of D without its part along T, the wall's normal is
  `q e + sqrt(1 - q^2) (T x e)`, `q = sin(angle) / (D . e)`. So the wall leans by
  the angle however the guide climbs; where `q` passes 1 there is no such wall
  and the place is told. A changing angle holds at the guide only.
- **Folds.** At the length s of the path with the bend vector k(s) the surface
  goes along the path as fast as `1 - p . k`, p a point of the profile seen from
  the path; turning and sizing the profile in its plane change nothing of that.
  Where it is not above 0 the stretch is told, drawn red, and may be left out. It
  is not filled.
- **Fewer control points.** Knots are taken out in batches, the net is fitted
  anew against the first one, its ends and end slopes held. The bound told is the
  largest distance of two points once the knots are put back: a spline lies in
  the hull of its points, so no place has moved further. Patches that share a
  border lose the same knots, so borders and smooth joins stay. Half the
  tolerance goes to each direction. A patch run unevenly keeps more points; the
  rows of a sweep run by the length of its path.
- **Tangency then curvature.** A joint that turns by more than half a degree is a
  corner, one where the bend jumps by more than a tenth of that of a circle as
  long as the section is a bend. Two neighbouring sections are paired in order
  with the least sum of `((f1 - f2) / 0.1)^2 + ((turn1 - turn2) / 30 deg)^2`, 4
  more for unlike kinds and 4 for one left out, `f` its share of the length. Rows
  that run through all sections are coupled.

Not offered: a section inside tangent to a surface, couplings dragged in the
view, a spine worked out from two guides, one profile set out several times on
one path, an end drawn together in a point.

## 24. Curves in space

- **A curve by its control points** has even knots, both ends clamped, and a
  degree of at most one less than its points.
- **An end that goes on** takes the direction, or the direction and the curvature
  vector, of a neighbour that ends there. With the first two derivatives at the
  end given, the two control points next to it follow; the speed and the part of
  the second derivative along the curve stay. Three knots are put into the first
  stretch before, so nothing past it moves; for a spline through its points that
  stretch ends at the second point even where one span runs on over the third.
  A control curve of six points or more gets no knots: its two points at the end
  are set.
- **The shortest way** over a surface: 16, 32, ... places, each pulled straight by
  its neighbours except square to the surface, `(P+ - 2P + P-) . Su = 0` and the
  same with Sv. Newton with halved steps on a block tridiagonal system. The length
  is `(4 L2n - Ln) / 3`, until it stays within 1e-4 mm. On a surface that closes the
  ways round are tried too. A singular system (opposite points of a ball) is
  refused. The curve lies on the surface within 1e-3 mm.
- **A conic** is one rational quadratic in two halves. Three points give the end
  tangents and the parameter `w / (1 + w)`, w the weight of the middle one. Five
  points give the conic's six coefficients as the null vector of five rows.
- **A spring** is a row of parts. In a part of n turns the pitch goes from a to b
  as `a + (b - a)(3x^2 - 2x^3)`, so the rise is `n (a + b) / 2`. The radius is that
  of a drawn profile at the height; a profile with two radii at one height is
  refused. Turns at rest start with 1.01 times the wire.
- **A corner in space.** Seen along D it is the arc of the flat corner. Its height
  is the cubic with the height and the slope of both curves at the two ends. It
  is tighter than the arc: two level rods 10 apart, joined with radius 10, have a
  least radius of 3.80. So the least radius `|C'|^3 / |C' x C''|` is told, and
  its row says when it is under half of the one typed.
- **A corner whose bend grows evenly** is one Bezier curve of degree 5, its control
  points on the two legs at a, 0.625 a and 0.25 a from their meeting point. The
  bend is zero at both ends and has one peak, in the middle, for every turn up to
  125 degrees: `r = a (5e + 6c)^2 cos^2(t/2) / (38.4 e sin(t/2))`, e = 0.375,
  c = 0.25, t the turn. The radius typed gives a.
- **One light curve** of a run (Curve Smooth): a line or a circle within 1e-3 mm is
  taken as such. Else the run is cut at corners of more than half a degree, each
  stretch is read by its length, fitted, and loses knots as in §23. A run whose
  pieces are parametrised unevenly must be read by its length first: thinned as it
  stands it keeps the knots that carry the uneven speed.

Not offered: a pitch by a law feature, the shortest way over several faces, a
soft corner on a surface or between bent curves.
