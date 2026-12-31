# Design note: options of the fillets and the other dress-ups

- **Code:** kernel:
  `crates/kangal-kernel/src/fillet/shaped/` (`fillet_spec`, `fillet_faces`),
  `fillet/profile.rs` (sections), `fillet/skin.rs` (the surface through
  them). Model: `doc/fillet_options.rs`, `dress_up/options.rs`,
  `dress_up/face_fillet.rs`. Dialogs (in `crates/kangal-cmd-part/src/`):
  `commands/fillet.rs`, `commands/fillet_options.rs`,
  `commands/face_fillet.rs`, `commands/chamfer.rs`,
  `commands/tangent_faces.rs`. §10 is the table of every dress-up command.
- **Frame:** [fillet.md](fillet.md) (the ball and the tools),
  [fillet-general.md](fillet-general.md) (the rolling ball between any
  faces), [fillet-variable.md](fillet-variable.md) (open chains).
- **Stored:** `EdgeFillet::options`, the feature kind `FaceFillet`,
  `Chamfer::limits` and the chamfer modes, `DraftAngle::second_limit`,
  `second_limit_reversed` and `other_angle`.

## 1. What is offered

An Edge Fillet has, besides its radius: the **shape of its section** (§2),
its **size as a width** (§2), **edges to keep** (§4) and **limiting
elements** (§5). The **Face-Face Fillet** (§6) rounds between two faces that
need not touch. A plain fillet (circular, by radius, without edges to keep or
limits) goes to `fillet_with` (corner patches, tools and booleans); everything else goes through one engine, §3. A Variable Radius
Fillet takes none of the options.

## 2. Sections

The ball decides where the fillet touches the two faces, whatever the shape;
the shape is what lies between the contacts `a` and `b`, in the plane of the
two contacts and the ball's centre. `m` is where the tangents at `a` and `b`
meet.

- **Circular:** the ball's arc, a rational quadratic `a, m, b` with the
  middle weight `sin` of half the angle at `m`.
- **Conic**, parameter `rho` in 0.05 to 0.95: the same three points with the
  middle weight `rho / (1 - rho)`. The curve crosses the line from the
  middle of `ab` to `m` at the share `rho`: 0.5 is a parabola, less an
  ellipse, more a hyperbola that nears the sharp edge.
- **Curvature continuous**, tension `t` in 0.05 to 0.95: a Bezier curve of
  degree five. Its second and fifth points lie on the tangents, `t / 2` of
  the way to `m`; its third and fourth `t` of the way, moved along the
  face's normal by `5/4 |P1 - P0|² k`, `k` the face's normal curvature in the
  direction of the section. The curve then has the curvature `k` at the
  contact. The fillet shares its tangent plane and its curvature across the
  contact line with the face, and along the contact line trivially, so the
  two surfaces join with continuous curvature (Dupin indicatrices that agree
  along a line and in one direction across it agree). Beside the edge the
  faces must run into each other with one curvature across the edge: a wall
  whose flat part goes on into a rounded corner does (both are straight up);
  where it jumps, no one surface can follow it and the request is refused.
  A slight jump, up to 5 % of one over the fillet's reach, is passed over
  along a stretch as long as the fillet is wide, both sides meeting halfway: a
  drafted wall that runs into its rounded corner (the corner's axis leans, by
  5 degrees of draft its curvature up the wall is under 1 % of the corner's).

**Size.** Radius: the ball's. Chord width `w`: the ball at every place is the
one whose contacts lie `w` apart, found by the secant method on the radius
(the distance grows almost in proportion to it).

**The surface** through the sections is a B-spline, cubic along the edge and
rational quadratic (or of degree five) across, refined until it lies on the
sections between its rows (the measure of [fillet-general.md](fillet-general.md)
§4). **Every edge of a chain has a face of its own**, as the tools of a plain
fillet give it, so that each face can be named by its edge and later tools
find short faces: the skin is cut at the chain's vertices, and neighbours
share the section and the tangent plane there (each skin is interpolated with
the derivative the whole chain has at its ends). Only near a slanting end
face, within twice the fillet's reach, a chain is not cut. A chain of one
closed edge stays one closed, periodic face. A circular fillet whose
sections are one section moved along a line or turned about an axis is stored
as the cylinder or torus it is (`shaped/exact.rs`), so that later tools find
the surface they know.

The inner quadrature of mass properties cuts a rational span finer towards
its ends the more its weights differ (`measure::bspline_pieces`): a sharp
conic's denominator has zeros close beyond them.

## 3. Laying a fillet on the body

`shaped/cutter.rs` is a surgery on the boundary that knows nothing of
fillets. A closed curve is drawn on the skin, edge by edge, each edge with
the skin that goes on its left. Every face it crosses is traced anew (at each
vertex the next edge is the first one clockwise from the way back; where the
curve leaves the face outwards, as at the end of a filled edge, the first one
the other way round). From the curve the skin is walked over all edges not in
the curve: what is reached from the left goes, from the right stays; reached
from both the fillet does not fit, and the face is named. A face may go as a
whole only where the caller allows it (between a filleted edge and a kept
one; between the two faces of a Face-Face Fillet). The patches take the
place of what goes, on the same edges.

`shaped/ribbon.rs` turns a fillet into that curve: its faces in a row
(ribbons), each with a row of contacts on either side, lying on the faces
beside the edge or along kept edges, and what closes its ends. The result is
checked like every solid, and the new faces and those beside them for
crossings (`check_solid_deep_near`): a fillet that runs into something it
does not see from its edge is refused as not fitting.

All chains of a request are laid in one go. Chains that meet at a vertex end
before it and leave a hole for a corner patch, or meet in a mitre beside a
sharp edge ([fillet-setback.md](fillet-setback.md)).

**Sizes.** Beside a radius and a chord width a fillet can reach **up to the
edges to keep** (`FilletSize::Hold`): in every section the radius is solved for
so that the contact lies where the kept edge crosses the section's plane. The
kept edges are on one side only. A variable radius is a law on the same
sections (`FilletSpec::law`), so it takes every section, limits, edges to keep
and corners.

## 4. Edges to keep

Where the ball would touch the face beyond a kept edge, it touches the edge
instead: the foot on that side is the nearest point of the edge. The sections
change over where the free contact meets the edge, and the fillet has a face
on each side of that place; both surfaces share the arc there and are
tangent. Along the kept edge the fillet meets the face beyond it at an
angle. A step that is taken up over its whole width goes as a face, its far
edge stays.

## 5. Limiting elements

A limit is a plane, a face (its surface, carried on past its bounds) or a
point on the edge, which stands for the plane square to the edge there. The
fillet keeps the side the plane's or the face's normal points to; for a
point, the side where the greatest coordinate of the edge's direction grows;
**Other side** takes the other. Several limits leave what is on the kept side
of all of them. On a closed edge two points bound the stretch from the first
in its direction to the second; one alone is refused.

The fillet ends on the limit with a face of its own, on the limit's surface,
between the section there and the curves where that surface cuts the two faces
beside the edge. Minimal propagation is the same with a plane square to the
edge at the vertex.

A limit that misses the edge leaves the whole fillet, or nothing, which is
refused in words; so is an edge that runs along the limit (within 6 degrees
of it where it crosses).

## 6. Face-Face Fillet

The ball rolls between two faces wherever it touches both. A start is looked
for from places over the first face, on both sides of it (the side that works
says whether material goes or comes); from there the centre moves along the
cross product of the two normals, by steps that halve where the path turns
fast, until both contacts have left their faces or it is back where it began.
Whatever lies between the two contact lines goes: a small chamfer, a step, a
groove.

**Ends.** The fillet is cut off, square or slanting, by the face behind the
edge a contact leaves its face over. Mostly that is the same face on both
sides (the end of a bracket). When one contact leaves first and the other face
goes on past that wall, a plate past the end of a wall that stands on it, the
wall reached first closes the round, and it and the plate meet from the round
to the corner they share. Two walls reached at the same place are refused. Contacts that leave their face on the way are
refused as not fitting.

**Faces that go on.** Where a contact comes to an edge its face goes on over
smoothly (a wall into its rounded corner), the ball goes on with the face
beyond. The path has a place exactly there, and the round one face for every
two faces the ball touches on its way; neighbours share the section at the
change. They are pieces of the fillet's one `Fillet` element. Only a tangent
edge is gone over; a sharp one ends the round. With two radii or a hold curve
the changes are looked for again with the ball as large as it then is. In a
curvature continuous section the curvature of the faces passes over from one to
the other near a change, as along an edge.

**Two radii.** The sections stand in the planes square to the way of a ball of
the first radius; in each a ball of the radius the law gives there touches
both faces. The law is Cubic (the smooth step of degree 5, as in a variable
fillet) or Linear, between the places where the first ball's centre stands on
the two end faces. The first radius is at the end from which the first face
lies on the left, seen from outside. A round that closes on itself has no ends
and is refused.

**Hold curve.** Edges of one of the faces, in one smooth line. At each place
of the line the ball touches that face there, so its centre lies on the face's
normal; the radius at which it touches the other face too is found by Newton's
method (one step between planes). No spine is needed. The line itself is the
edge of the round: the face goes as a whole when it lies between the line and
the round, else it stays as a whole.

## 7. In the program

**Dialog.** Size and Section are lists; the one value a choice takes has a
row, the others none (as the Chamfer's modes). Edges to keep and Limiting
element(s) are boxes: a click on a box makes it take the picks, a second pick
of an element takes it out. Other side acts on the limit named by number when
there are several. The preview shows the result as it is.

**A limit on an edge** is the picked spot, projected onto the edge at every
update, as the points of a variable fillet.

**Names.** The faces along an edge are `Fillet` of the object it came
through; end faces are `FilletCorner`. The Face-Face Fillet's face is its
`Fillet` element 1. The faces beside keep their names; a kept edge is named
by the fillet's face from then on.

**Parameters:** `Radius`; `HollowRadius`, `Width`, `ConicParameter`, `Tension` while they are
in use.

**Patterns** that copy a fillet move its limits and find its kept edges as
they find its edges.

**All edges between two features.** Beside edges and faces the objects of an
Edge Fillet, a Variable Radius Fillet and a Chamfer may hold a question: all
edges between two features (`doc::Between`, kept with the smaller id first).
Each update answers it anew (`dress_up::between`): an edge counts when one of
its two faces was made by one feature and the other by the other. This is the
way to keep a selection through changes by what the edges are, not by which
they were (Capoyleas, Chen and Hoffmann 1996; Shah 2001). A face belongs to the
feature it is named after, to the feature it is a copy of and, where two solids
lie flush, to both; between a face of both and a face of one there is no
border. The box "All edges between", under More, takes the two one after the
other; a pair
without an edge is refused at the pick, and one that loses its last edge later
is named with both features. The kind is shared: other commands that need the
edges between two features use it, not one of their own.

## 8. Limits

- **Joining two halves of a body with a conic or curvature continuous
  fillet.** The body can be cut across such a fillet, but the union of the
  halves is refused: across the cut a flat face of one half and the fillet of
  the other are tangent along a curve, which the union cannot decide for
  free-form faces ("surfaces tangent along a curve"). So a Draft Angle with a
  limiting or parting element that crosses such a fillet is refused in words;
  draft first, then fillet. Circular fillets are not affected. To see it: an
  L-shaped pad, a conic fillet along its outer edge, a cut at half its length,
  the halves united.
- An edge to keep that runs into a corner where filleted edges meet, mitres of
  fillets with different sizes, chamfers that meet under limits.
- Hold lines on both sides at once.
- A Face-Face Fillet whose end is closed by two walls that meet in the middle
  of the round, and a hold curve that goes over from one face to the next.
- A Face-Face Fillet with two radii along a wall that goes over from a straight
  part into its rounded corner is a patch for each part. Where they meet the
  edge is shared, but the surfaces meet at a slight angle: the radius changes
  there, and the ball's centre leaves the wall at the same rate along a line
  that starts to bend. The angle stays below the slope of the radius along the
  way.

## 9. Chamfers by the same engine

**Modes.** Beside Length1/Angle and Length1/Length2 a chamfer can be given by
the width of its face (**Chord/Angle**) or by how deep the face lies under
the edge (**Height/Angle**). Both become a length and an angle on the faces as
they stand in the middle of a chain's first edge (`ChamferMode::on_faces`),
from the triangle between the two faces; along an edge where the angle between
the faces changes the length stays, not the chord.

**Limits.** A chamfer takes the limiting elements of §5, with the same
picks, sides and refusals. A limited chamfer, and Minimal propagation inside
a chain that has to be swept, are laid by the engine of §3: its section is the
straight line between the contacts (`SectionShape::Flat`). Where the sections
are one section moved along a line or turned about an axis the face is stored
as the plane, cone or cylinder it is. A chamfer without limits is built from
tools and booleans ([chamfer.md](chamfer.md)).

**Tangent faces.** Shell, Thickness, Remove Face and Replace Face have the
button **Add tangent faces**: the faces that run on smoothly from those in
the active box come into it, except those another box holds. They are stored
as picked faces, not as a rule: a face that becomes tangent later does not
join by itself.

## 10. Every dress-up command

The elements may be selected before the command is started. No command here
remembers the values of its last use; a new one starts with the defaults in the
table. The simple case comes first (Edge Fillet: radius, objects, propagation;
Chamfer: mode, values, objects, propagation, reverse); size, section, edges to
keep, reversed edges and limits stand under More, closed, and open by
themselves on a feature that uses one. Redefining opens the same dialog with
the stored values, and later features are left out of the preview's input.

| Command | Takes | Options and defaults | Beyond the usual | Not built |
|---|---|---|---|---|
| Edge Fillet | edges, faces (all their edges); before or after | Size: Radius 5 mm / Chord width / Up to edges to keep; radii of single edges and of all hollow ones; All edges, with edges left out; Section: Circular / Conic / Curvature continuous; Corners: Automatic / Tangent / Curvature continuous with setbacks; Propagation: Tangency / Minimal; Edges to keep; Limiting elements | one dialog for the radius, the chord and the shape; setbacks proposed; the failing places named and highlighted; empty boxes are no error | trim ribbons where two fillets overlap |
| Variable Radius Fillet | edges; points on them | Radius 5 mm, a radius per point; Variation: Cubic / Linear; Propagation; section, edges to keep, limits and corners of the Edge Fillet | points picked in the view with their own rows | a spine for the sections |
| Face-Face Fillet | two faces, before or after | Radius 5 mm, a second radius at the end with its variation, or a hold curve; Section | the start is found without a hint; a third face takes the second's place; goes on over tangent edges by itself | a spine for the hold curve; edges to keep, limits |
| Tritangent Fillet | two faces and the face to remove; before or after | none | a pick into a full box takes the last one's place | limits |
| Chamfer | edges, faces; before or after | Mode: Length1/Angle (1 mm, 45 degrees) / Length1/Length2 / Chord/Angle / Height/Angle; Propagation; Limiting elements; Reverse for all, Reversed edges one by one | reversal per chain in a box; modes by chord and height; limits | edges to keep; concave root corners |
| Draft Angle | faces, or a neutral face and what is round it; before or after | Angle 5 degrees; neutral element with propagation; pulling direction; parting (neutral, own, both sides with an angle each); two limiting elements | all in one dialog, refinements under More; the pulling direction of the body's first draft is offered | cone and square form; curved neutral faces; free-form faces; clickable arrow |
| Draft from a round | rounds | in the Draft Angle dialog: Draft type From a round; pulling direction | one dialog for all drafts | walls between two rounds |
| Variable angle draft | faces; points of the neutral line | in the Draft Angle dialog: Draft type Variable angle, up to 8 points with their angles | as above | curved walls |
| Two-sided draft that meets at the parting line | - | - | Draft both sides with an angle each covers planar partings | faces fitted so that both sides meet |
| Automatic fillet, automatic draft | - | - | faces as Edge Fillet objects take all their edges in one pick | the whole commands |
| Shell | faces to remove, before or after; none gives a closed hollow | Inside 1 mm, outside 0; other thickness faces with both values; faces to ignore; Add tangent faces; Ignore the failing faces | failing faces put aside by one button; own outside thickness per face | smoothing with a permitted deviation |
| Thickness | faces, before or after | 1 mm; other thickness faces; Add tangent faces; faces to ignore | negative values thin | - |
| Remove Face | faces, before or after | faces to remove, faces to keep; Add faces up to the faces to keep; Add tangent faces | several details in one feature; the spread faces are seen in the box before OK | free-form neighbours |
| Replace Face | a surface, a plane or a face; faces | Reverse direction; Add tangent faces | planes and faces as the surface | extending a surface that is too small |

## 11. Between surfaces

Shape Fillet: `fillet::shaped::fillet_surfaces(sides, spec, trim)`, the feature
in `kangal-model/src/surface_fillet.rs`. The
ball of the Face-Face Fillet (§6) rolls between a face of one sheet and a face of
another. No body tells inside from outside, so each side says on which side of
its face the ball lies (`SheetSide::behind`): two sheets that cross leave four
corners, and all four can be rounded. All sections of §2 are there but the
flat one.

The result is the round, its two contact curves and, with `trim`, one sheet of
the round and what is left of both surfaces. Each surface is cut along its
contact by a narrow ribbon standing on it (`gsd_ops::cut_along`).

**Several faces.** The ball goes on over an edge its face runs into the next one
smoothly over (0.006° for sheets, which may be joined less exactly than the faces
of a body), and the round has one face for every two it touches, in the order of
the way: never one fit across such a place, where the bend of the way may jump. A
free-form face is not carried on past its border, so there the contact comes to
the edge and stands still; it goes on from that place. A sharp edge ends the round.

**Size.** One radius; two, one at each end, along the way of a ball of the first
(`SheetBall::To`); the width between the contacts, for which the radius follows
from r · width / distance until both agree; or edges of one of the two faces that
the ball touches it along. The section is always the arc in the plane square to
the way, as for a body, so that both give the same round. The skin around a ball
that grows is a slightly different one; the two are never mixed.

**Ends.** `Short` where the first of the two surfaces is left, square to the way;
`Long` where the second one is: the shorter one is thought to go on, so the round
hangs over its border. Up to two stops, points or planes, cut the way before that.

**Trimmed** may be both, one of them or none. A surface that goes on past the end
of the round is not parted by it: refused by name.

**Three surfaces** (`fillet_three`). The ball touches all three:
(nA − nM)·c, (nB − nM)·c and the plane across the way give the centre, its
distance to the middle one the radius. It works for parallel sides, where a ball
of a given radius has no way to go. The round is two strips that meet where it
touches the middle surface, which goes as a whole.

Not built: ends that run out smoothly, turning about a sharp edge, a curve that is
no edge as the line to reach (split the surface along it first).

The dialog has a box for each surface with an option to turn its side, a third
one for the surface to replace, the stops, and the rows. A click on a face of a
surface of several rolls the ball on that face and trims the whole surface; the
surfaces are hidden while they are trimmed. The round's faces are named `Fillet`,
those of the surfaces are copies of their own.

## 12. Edges of one surface

Surface Edge Fillet (`kangal-model/src/skin_fillet.rs`) holds an `EdgeFillet` and
the surface it applies to, so that everything of §2 to §5 is there: the kernel's
`fillet_spec` takes a sheet too (`fillet/shaped/skin_edges.rs`).

A sheet has no inside. The ball lies where the two faces make the smaller angle:
with u the way into the first face and n the normal of the second, in front of the
sheet when u · n > 0 and behind it when less. Turning the surface over therefore
changes nothing.

What a sheet lacks for the work on a body is a face a round ends on at the border.

1. Every border lies in a plane: the sheet is closed with planar caps, rounded as a
   solid and opened again. The rounds end on the caps, where they would end anyway,
   and all corners come out as those of a solid (a ball's piece for equal radii).
2. Else a flange, a flat strip a fiftieth of the border edge wide, stands for a
   while on both borders at each such end, away from the ball. The ball then only
   adds to it, whatever its width. Edges hollow to the other side come in a second
   go with the sheet turned over. A border edge between two such ends is parted in
   its middle and joined again.

Where a border is not flat beside the edge's end the fillet is refused and says so:
nothing tells how the round should end there. Edges of the border itself are
refused, and an edge that goes on smoothly into the border.
