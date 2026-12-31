<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# Design note: Options of the sketch commands

- **Code:** `kangal-geom/src/spline_shape.rs` and `bspline/hermite.rs` (spline
  forms), `kangal-core/src/{sketch_pattern,spline}.rs`,
  `kangal-sketch/src/constrain/{pattern,circle_side,spline_end}.rs`,
  `kangal-cmd-sketch/src/commands/{conic,spline_edit,element_edit,sketch_pattern,
  circle_sides,edit_dimensions,sketch_repair}.rs`,
  `kangal-cmd-base/src/commands/{sketch,sketch_positioning}.rs`.
- **Builds on:** [spline.md](spline.md),
  [sketch-positioning.md](sketch-positioning.md),
  [sketch-dimensions.md](sketch-dimensions.md),
  [solver.md](solver.md).

The rule for every option: it stands under More or in the tool's settings
window with the plain case as its default, so the plain case takes no more
clicks.

## How the options work

**Splines by control points.** `SplineShape::form` says what the points are:
the curve passes through them, they control it with a degree of 2
to 5, or they are the two ends and the tangents' meeting point of a conic with
its parameter rho. All three stay one element kind, so trimming, offsetting,
projecting and padding need no cases of their own.

**Tangents and curvature at points.** A handle holds the tip of the tangent at
one point of a spline through points, and a curvature if wanted. The tips are
unknowns of the solver after the points, so they are dragged, dimensioned and
constrained like points. A tangency of a spline end with a handle (or of a
control polygon) is an ordinary equation on that leg; without a handle it
sets the end direction after the solve.

**Conics through points.** The conics through four points are sums of two line
pairs; the fifth point, or a tangent with one point fewer, fixes one. Its
tangents at the ends and one point give the stored conic. A piece longer than
half an ellipse is not made: the stored form has its ends' tangents meet.

**Rounded offset.** Beside a rounded outer corner each copy ends square to its
original (`OffsetJoint::Open`), and an arc tangent to them joins the two.
Nothing new is stored.

**Several elements in the constraint dialog.** Three or more of a kind take a
constraint together (`constraint_group.rs`): each on its own, or every one to
the first. What the sketch holds already is left out.

**Spline through points that are there.** Points selected before Spline lead the
curve; in Spline Definition a click on another point puts it after the shown
one. Both add a coincidence.

**Trim of several elements** (`commands/trim_many.rs`). The elements selected
before Trim are cut by one other element, clicked next; the parts on the side
the user points at stay.

**Typed chain.** Profile takes a whole outline as text (`profile/chain.rs`):
entries parted by semicolons, each a point, a step, a length with an angle or
with a turn, an arc to any of these, or `c` to close. Every entry goes through
the same path as typed values, so the chain gets the same dimensions and
constraints. All entries are checked before the first is drawn.

**Kept pattern.** One constraint holds copies to their originals: in rows by
the steps of two directions, around a point by an angle. The copies' unknowns
follow linearly, so no copy adds a degree of freedom. Spacings are ordinary
distance dimensions between the original and its neighbour and can carry
formulas; the angle is the value of the constraint. Deleting a copy leaves its
place empty; deleting an original takes its copies out of the relation (they
stay as free elements).

**Sides of circles.** A distance may end at the near or far side of a circle or
arc. `Part::Curve` in a `Distance` is the near side, `Part::FarSide` the far
one. The equation is the distance of the centres with the radii added or taken
off, so it stays smooth where the element crosses the circle.

**Opening a sketch.** The Sketch command takes a plane, a planar face, a plane
of an axis system, or a sketch, which it opens again. A selection made before
it says more:

| Selected | Sketch |
|---|---|
| plane or face, line | H along the line |
| plane or face, line, point | and the origin at the point |
| plane or face, two lines | origin where they cross, H along the first |
| plane or face, one or two points | origin at the first, H towards the second |
| two lines; a line and a point; three points | the plane is made with it |

A selection that does not work out (a line square to the plane) falls back to
the plane alone. A sketch that was selected already is not opened again by the
command, since it stays selected after Finish Sketch and a new one is wanted.
The settings window offers the ways without a plane after the command. A plane
made on the spot is an ordinary reference plane in the same undo step; its
frame is known only after the update, which then opens the sketch
(`Cx::sketch_to_enter`).

**Positioning.** The origin may also be the middle of an edge, where two lines
cross, or the centre of a circular edge; the orientation may also be a point H
points to, or the line a plane cuts the support in.

**Cut of the part by the sketch plane.** `GridSettings::cut_part`, on for the
session until it is switched off. `Session::follow_sketch_cut` sets the live
section of the view (view-display.md) to the plane of the sketch being edited,
with the cut faces filled, and puts back what was set before when the sketch
or the toggle ends. A section the user changes meanwhile is theirs from then
on. The painter without a graphics card drops whole triangles only, so its cut
edge is ragged.

**Animate Constraint.** `commands/animate.rs` solves a copy of the sketch at
each value, from the copy before, in steps no larger than the range by its
number of steps, so it keeps to its branch. The copy is drawn as the tool's
preview; the part is not updated while it runs. `Command::play` gives the next
value, as the simulation of a mechanism does.

**Trim loose ends** (`commands/loose_ends.rs`). At the point of a crossing, a
branching or an end on another element every element is cut there; an arm that
leads to a free end goes, with all its elements. It is done only when just two
arms stay. Two closed profiles that cross have four arms that all lead on:
whether their union, difference or neither is meant is the user's to say, so
that is refused.

**Corners of a chain** (`commands/corner/chain.rs`). With three or more
elements selected, Corner and Chamfer take every place where the ends of just
two of them meet at an angle. The size is typed or taken from the corner
nearest to the cursor; the corners are made one after the other in one undo
step, the first with the dimension, the others equal to it. A corner the size
does not fit stays sharp. The rectangle tools round their corners by the same
code. A full circle has no end to cut back, so it stays whole, and it need not
reach the other element: the arc then joins the two.

## Commands

"Easier here" names what is easier here than the usual way, and is the default.

### Opening a sketch

| Command | Takes and offers | Easier here |
|---|---|---|
| Sketch | see above; double-click opens; view turned or not; undo as one step | one click on a face is enough; no dialog |
| Positioned Sketch | support, origin (5 kinds), orientation, swap, reverse, isolated; edited with Change Sketch Support | boxes in any order; empty ones mean the implicit frame |
| Change Sketch Support | sketch, support, all positioning rows | the geometry can keep its place in the part |
| Exit Sketch | returns to the workbench it came from; note on problems | the note does not stop you |

### Create

| Command | Takes and offers | Easier here |
|---|---|---|
| Profile | line, tangent arc, arc by three points; drag for a tangent arc; typed H, V, length, angle, radius | modes in the settings window, drag, dimensions from typed values, the chain typed as text |
| Line | H, V, length, angle typed; symmetric about its first point, which stays its middle | same |
| Infinite Line | horizontal, vertical, through two points | same |
| Bi-Tangent Line, Bisecting Line, Line Normal To Curve | two curves; two lines; a curve and a point, or away from a curve by a length | nearest solution to the clicks |
| Axis | as Line; one per sketch | - |
| Rectangle, Centered, Oriented Rectangle | width and height typed; constraints made; corner radius while drawing | modes of one family; the first two stay level with the axes, Oriented takes the angle |
| Parallelogram, Centered Parallelogram | sizes and angle | - |
| Circle, Three Point Circle | radius, diameter, or a point typed | modes of one family |
| Circle Using Coordinates, Tri-Tangent Circle | reference point, Cartesian or polar; three elements | polar values kept on a construction line, if asked |
| Arc, Three Point Arc, by limits | centre, radius, angles | modes of one family |
| Ellipse | centre, two semi-axes, angle; in a box, by its foci | typed width and height of the box become semi-axis dimensions |
| Conic, Parabola by Focus, Hyperbola by Focus | ends, tangents, a point or rho; definition | typed rho in the value bar |
| Spline | through points or by control points, degree; definition with tangents, curvature, weights of control points, add, remove, close | double-click ends it; points are sketch points |
| Connect | position, tangency, curvature, tension | - |
| Elongated Hole, Cylindrical Elongated Hole, Keyhole Profile | centres and radii typed | constraints made with it |
| Polygon | sides, inscribed or circumscribed, constraints or not | sides typed once and remembered |
| Point, Point by Using Coordinates | H, V, polar, reference point | - |
| Equidistant Points | a curve, the number or the spacing along it, with or without the ends, spacing kept even on lines and arcs | shows the points before OK |
| Text | a line of text as outlines: height, place, angle, alignment, another font file ([note](sketch-text.md)) | shows the outlines before OK |

Every one of them snaps, infers constraints and turns typed values into
dimensions; that stays as it is. A drawn line, circle, arc or ellipse opens its
definition by double-click.

### Modify

| Command | Takes and offers | Easier here |
|---|---|---|
| Corner, Chamfer | six trim kinds; radius, or length and angle or two lengths; the same size for the next ones, equal to the first; all corners of a selected chain at once; a corner with a full circle | corner picked by its point; one dimension drives all |
| Trim, Quick Trim, Break, Close, Complement | both or one side; arcs and splines run on to what they do not reach, a spline straight from its end, and the other element is cut at that same place; inside, outside, keep parts; the elements selected before Trim are cut together by one | - |
| Mirror, Symmetry | constraint per point | live preview |
| Translate, Rotate, Scale | copies, instances, constraints kept inside and outside | live preview |
| Offset | propagation, both sides, instances, edges of the solid; ends closed straight or round, outer corners rounded | one dimension per chain |
| Pattern | rows and columns, staggered rows, around a point or along a curve, directions, spacing, relation kept or not; edited by double-click | shows the copies before OK |

### Constraints and analysis

| Command | Takes and offers | Easier here |
|---|---|---|
| Constraint | value placed by click; true, horizontal, vertical; circles from the centre, near or far side; the sector of an angle; tolerances | one tool for all dimensions |
| Constraint Definition (double-click) | value, formula, reference, deactivated, direction, radius or diameter, arc length or chord; sides of circles; its elements in boxes, to put it on others; geometric constraints too | in any value cell a formula |
| Constraints Defined in Dialog Box | all that fit up to three elements; any number of one kind | boxes in any order |
| Contact | the natural one of coincidence, tangency, concentricity | - |
| Auto Constraint | geometric and dimensional ones, symmetries about picked lines, checked by the solver | nothing redundant is added |
| Fix Together | rigid set | - |
| Edit Multi-Constraint | all or the selected dimensions with their tolerances, values solved together | the value before stands beside the new one |
| Sketch Solving Status | state, degrees of freedom, redundant and conflicting ones | - |
| Sketch Analysis | profiles, nine kinds of problems, construction, delete, close; Repair what is obvious; Trim loose ends at crossings, branchings and ends on other elements; from Part Design on a selected sketch | steps through the problems in the view |
| Animate Constraint | first and last value, steps, duration, once, again or back and forth, a slider | the sketch itself does not move until its value is kept |

### 3D geometry

| Command | Takes and offers | Easier here |
|---|---|---|
| Project 3D Elements | faces, edges, vertices, reference points and lines, other sketches and their elements; follows the part | edges snap while drawing |
| Intersect 3D Elements | faces, edges, planes; every curve of any face, curved edges, other sketches | - |
| Project 3D Silhouette Edges | the outlines of curved faces, exact where they have a closed form; follows the part | says why a face has none |
| Isolate | cuts the link, keeps the place | - |
| Snap to 3D | snaps to edges, corners, middles and centres | off adds nothing |

### Palette and settings

| Command or setting | Now |
|---|---|
| Construction / Standard | changes the selection, or the role of what is drawn next |
| Snap to Point, Grid, Grid Options | spacing, graduations, H and V apart |
| Geometrical Constraints, Dimensional Constraints | made while drawing or not |
| Turn the view to the sketch | row of Sketch, on; Options has the default |
| Colours by diagnosis | on; a colour per state, or none |
| Shaded sketch plane | an option, off |
| Cut Part by Sketch Plane | what lies in front of the plane is cut from the picture; the section set before comes back |
| Show Geometrical Constraints, Show Dimensions | each hidden by itself; on |
| Coordinates at the cursor | in the value bar |
| Circle centres as points | centres are always points of the circle |
| Dragging with the solver | keeps the constraints; moves as little as possible; or takes along what is joined to it, or is off |
| Error on leaving an under-constrained sketch | nothing, a note or a message |

## A size too many

A size the others give already used to colour the sketch and stop it. The
Constraint tool and Constraints Defined in Dialog Box now try the new size: when
the solver blames more than without it, the size is made a reference dimension.
Nothing waits for an answer, so a script gets the same without being asked; the
answer is the row "A size too many becomes", Read-only or A size, which stands
among the first rows while the value waits to be placed (its choice counts when
it is placed) and in the dialog as soon as such a size is ticked. The trial is
one solve of a copy with and one without the size, at the click only (Hoffmann
and Joan-Arinyo 2005). Geometric constraints are not touched: whoever asks for
Vertical on a horizontal line is shown the conflict.

## Connect by two arcs

One arc has not enough freedom to be tangent at both ends. Connect therefore
lays two (`commands/biarc.rs`, Bolton 1975): the lengths they take of the two
tangents are equal at the start, which fixes both; the equation stands at the
head of the file. Held are the ends, the joint and the three tangencies; the
share of the two stays free and can be sized. Where the first arc already
arrives in the right direction it stays alone, with the second tangency only if
the solver finds it no surplus. A radius over 10 000 times the distance of the
ends is refused in words.

## Points at crossings

Equidistant Points has two more ways (`commands/points_at.rs`): at every
crossing of two curves, held on both, and at the foot of a point. The foot is
held on the curve and by a construction line from the point, square to a line or
through the centre of a circle; there is no such relation for ellipses and
splines, and the window says that only the place on the curve is held. The
solver goes on from where the points stand, so they stay on their side; after a
change so large that the crossing passes the other one they may change places.

## Patterns on curves, foci, tolerances

- Copies along an ellipse or a spline are kept too
  (`PatternLayout::Curve`). Their places are no linear function of what the
  solver moves, so each point of a copy has numeric equations: the length of
  the curve as it stands now, the place of the original on it, and so many
  steps further. The curves of one step of the solver are built once
  (`constrain/pattern_path.rs`). A step is a share of the curve or a length;
  past the end of an open curve the copies go straight on. Equidistant Points
  use the same relation on ellipses and splines.
- The foci of an ellipse are kept (`ConstraintKind::Focus`): a focus clicked on
  a point of the sketch stays there, and "Foci as points" keeps the others.
- A tolerance is written with the dimension a drawing generates, doubled where
  a radius is shown as a diameter.

## A corner of two arcs

With "Second radius" set, Corner joins two lines by two arcs that are tangent
to each other: the first radius lies at the first line and turns by half of the
corner. Both radii become sizes; the ends, the joint and the tangencies hold the
rest. The first arc therefore can take another share of the turn afterwards.
Arcs and circles as sides are refused with a second radius.

## Chamfers on arcs

A length of a chamfer on an arc is walked along the arc from the corner and kept
as the length of a construction arc between the corner and the end of the bevel
(`commands/corner/on_arcs.rs`). The hypotenuse is the straight length. An angle
against an arc is taken against its tangent at the corner; there is no such
relation in the solver, so it shapes the bevel and is not kept.

## Curve from formulas

`kangal_sketch::formula_curve::through` puts points on the curve and halves a
span until the spline through the points is within half of the allowed error at
a quarter, the middle and three quarters of every span. The slopes are not
given to the spline: the solver would clear them. At most 240 points; where that
is not enough the curve has a kink or turns too fast, and the worst place is
named. A place where the direction jumps is a kink even when the points would
follow it: a window halved twelve times still turns there. A curve whose ends
meet smoothly is closed. The formulas are read once (`law::LawExpr`): the sketch keeps the curve,
not the formulas, so a parameter changed later does not change it. "Hold its
shape" ties the points with Fix Together.

## Cam from a lift

`sketch_cam` draws the outline a cam needs so that its follower goes as a table of
lifts over the angle says ([motion.md](motion.md), "The outline of a cam"; the ways
between the rows: [kinematics.md](kinematics.md), "Laws"). The last row, a whole turn
after the first with the same lift, may be left out. The curve is made as that of
Curve from Formulas and closed. With "Keep the table" (preset) the cam is a feature that
the curve in the sketch follows ([table-curve.md](table-curve.md), "A cam"); without it the
sketch keeps the curve only. A cam that
would come to a point, and a roller that cannot follow, are refused: the lift would
be lost. A push that leans more than 30 degrees is told; that limit is our own.

## Pale and hidden bodies

`GridSettings::bodies` is a state of the view while a sketch is edited. Pale
leaves a quarter of the opacity (`Session::visible`), hidden draws no body
(`Session::shows_solid`), so every front end follows. Bodies are picked in a
sketch by the commands that project them only, pale or not.
