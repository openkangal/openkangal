# Cracks

A part with a crack is judged by the stress intensity K at the front of the
crack, not by the largest stress, which has no end there. The engine is
`kangal-crack`; it knows nothing of documents, studies or the user interface.
It works in N, mm and MPa, so K is in MPa·√mm; what people read is in MPa·√m
(1 MPa·√m = 31.62 MPa·√mm).

## Shapes

A crack (`Crack`) is a shape, a depth and a length in a wall (`Wall`):

| Shape | Front | Depth | Length |
|---|---|---|---|
| `Surface` | half an ellipse at a face | into the wall | half of what is seen |
| `Corner` | a quarter at an edge | along the thickness | along the width |
| `Embedded` | an ellipse in the middle | half of its height | half of its length |
| `HoleCorner` | a quarter where a hole meets a face | along the bore | from the bore |
| `HoleSurface` | half an ellipse in a bore | half along the bore | from the bore |
| `Through` | straight, both ends inside | - | half of it |
| `Edge` | straight, from one side | - | all of it |
| `HoleThrough` | straight, from a bore | - | from the bore |

One at a hole may be there twice, on both sides. A curved crack that has grown
through the wall goes on as the straight one of its kind (`Shape::through`).

## Stress

The stress is that of the wall without the crack, square to it: a part that is
even through the wall and one that bends it (`Split`), or a course of values
over the depth (`Stress::Course`). Of a course the straight line that fits best
over the depth of the crack counts, so a peak beside a notch is seen by a small
crack and not smeared over the wall.

## In a part

`Stressed` reads a part that was computed without the crack. The place is the
node of the picked faces with the largest pull, or the point of the skin next to
a given one. The crack lies square to the largest principal stress there, or to a
given axis, and goes straight into the wall. A ray through the part measures the
thickness, two more in the middle of the wall the width. The stress at 33
depths, closer together near the face, is a straight course fitted to the 16
nodes around each, the nearest counting most; its part square to the crack is
the `Stress::Course`.

## Crack Growth

The study without a mesh: `kangal_model::analysis::CRACK_GROWTH` with the load Crack
Place (`CRACK_PLACE`); computed in `kangal-cmd-analysis/src/forms/crack/growth/`.
The stress is that of a case that goes in, times its factor, or typed. The
formulas for cracks at a hole know the stress beside the hole themselves, so
they take a typed stress far from it only. A crack from the side of a wall
counts with the largest stress along its way, on the safe side.

A crack at a face less than 1 mm deep grows from the threshold of a high load
ratio on, as the rules of the American Bureau of Shipping (2022) want it.

It says whether the part holds, the critical size, the cycles until it is
through the wall and until it breaks, and whether the cycles wanted are
reached; with the growth as table and chart, K along the front and the failure
assessment diagram. Limits: one crack for each case; nothing is drawn on the
part.

### Pressure in the crack

Both studies can let a pressure stand on both faces of the crack (`forms/crack/pressure.rs`): typed, or that of the case that goes in
on the faces of Crack Place. That has to be one size on all of them; a liquid differs from place to place and is refused.

* Without a mesh it is an even pull more across the wall (`Stress::opened_by`): what opens a crack is the stress that would act on its
  plane without it, less what does act on it (H. F. Bueckner 1958). It counts for the reference stress too, on the safe side.
  At a hole the formulas take the stress far from it, so it is not asked for there.
* In the mesh it is a load on the sides of the elements that are the faces of the crack (`Cracked::sides`, `Load::Opened`). The
  integrals along the front would then need a part over these faces. Instead an even stress of the size of the pressure, the same
  in all directions, is added to the state found: the faces are free then, and an even stress has no K.

Without it, both say when the case that goes in has a pressure or a liquid on faces (`forms/crack/words.rs`): it is not
counted on the faces of the crack, which it would press apart. Not said for a crack inside the wall, nor for a stress that is typed.

## Crack

The study with the crack in the mesh: `kangal_model::analysis::CRACK_CASE`, computed
in `kangal-cmd-analysis/src/forms/crack/case/` and
`kangal_analysis::structure::crack`. It goes on from a static case, whose
restraints, loads and joints it takes, and shares its mesh. The stress of that
case finds the place and the direction, as above; then the case is solved again
with the crack. Bodies and joints are those of any structure; the crack is in one
of them.

Shapes: an ellipse around the place, one inside, right through the wall, or so
deep all along it; the plane can be turned about the way into the wall and lean
to the face. The engine takes any closed flat outline (`Contour::new`), but the
window has no way yet to give it a sketch: a form cannot take a list of points or
a reference to one.

It says K1, K2, K3 and J along the front, the safety against the toughness, the
angle at which the crack would turn (Erdogan and Sih 1963), and with a load
that comes and goes the growth step by step. The largest stress of the picture
is at the front, where it depends on the elements only; the result says so.
Yielding of what is left of the wall is judged only against a reference stress
that is given: a part of any form has no formula for it.

Temperatures that go into the static case strain the part here too, also where
they differ along the crack; their strain is carried from the mesh without the
crack to that with it.

Limits, all said in the result or the help: the crack starts flat; faces that
are pressed together do not bear on each other; no materials that differ from
place to place; parabolic elements only; the picture is of the crack as it was
found, not of its growth.

### Yielding

`case/metal.rs` and `compute_yielding_crack_on`. The loads rise in even parts,
and that of the case is always one of them; the bodies yield by their curves,
for small displacements. J is read at each part. It is the energy of a metal
that reached its strain straight on (J. R. Rice 1968), so the stress and the
work of yielding at the front come from the strain found and the curve
(`front::Yields`), not from what the elements remember; both are the same while
nothing unloads. K is that of an elastic part with the same energy,
`sqrt(J E / (1 - nu^2))`, for there are no three modes in metal that yields. The
safety is the load at which it reaches the toughness, or the last load that
found its balance, or at least the last one asked for. Not for loads that come
and go.

### Tearing

`growth::Tearing`. A tough metal holds `J = C da^m` once its crack has torn by
da mm. The person types C, m and how far the tests went: there are no usual
values. The crack is computed at some sizes up to there, each place of its front
moving by what the curve lets it at the same load, `(J / largest J)^(1/m)`. The
part is elastic, so J goes with the square of the load, and a crack of each size
rests at `sqrt(C da^m / J)` times the load. The largest of these is where it goes
at once (NBSIR 86-3045, 1986). Between the sizes the logarithm of J follows a
smooth line. Beyond the tests nothing is said: the answer is "at least".

### What is left out

Stresses that were locked into the part before (they have to be in balance
before the crack is put in); a load on the faces of the crack that is not even;
creep at the front; a given path or layer; yielding with loads that come and
go, with tearing or by a formula of the reference stress; friction of faces that
are pressed together.

## In the mesh

`put_in` takes the finished mesh of a part, so a crack never remodels it. Bricks,
wedges and pyramids are cut into tetrahedra first (`meshed/split.rs`), all of
the body and not only near the crack; no corner is added. An element too skew
for that is refused:

1. *Smaller elements*: around the front the longest edges are divided (Rivara
   1984) until they are of the size asked for; it grows by 0.4 of the distance.
2. *The plane*: nodes near it move onto it, on the skin only along the skin;
   other edges that cross it are divided there. Dividing an edge divides all
   elements around it, so the mesh never has a gap.
3. *The front*: the same with the outline in the plane. An edge from front to
   front through the crack gets a node, or it could not open there.
4. *Smoothing*: nodes around the front move while the worst element becomes
   better.
5. *Opening*: the nodes in the crack are doubled, those of the front are not.
6. *Parabolic elements*, with the middle nodes at the front drawn to 0.27 of
   the way. At a quarter the strain grows as it should (Barsoum 1976; Henshell
   and Shaw 1975) but has no value at the front itself, where the program gives
   a stress to every node; at 0.27 K is the same within 0.1 %.

Curved edges of the skin keep their curve when they are divided; a middle node
that would fold its element goes back into line. The sets of the faces are
written again, so loads and supports go on to work. The rings around the front
are tubes in space through these elements, not rows of bricks.

## Glued joints and laminates

What parts between two bodies is not a crack in one of them. A layer of glue
with the work it takes to tear and to shear off gives way little by little as a
cohesive layer (docs/design/mesh-connections.md, "Glue"); two bodies joined so
also stand for two groups of plies that come apart, in a known plane.
Delamination inside one laminated shell is not computed: such a shell has one
middle surface, and its plies cannot move apart. It needs shells one over the
other with such a layer between them (docs/design/composites.md).

## Along the front

At up to 41 places of each line of the front the energy a small growth sets
free is an integral over the volume of a tube around it (F. Z. Li, C. F. Shih
and A. Needleman 1985). The growth is 1 in the middle of the tube, falls to 0 at
its outside and to both sides along the front. Four tubes of 1.5 to 3 sizes of
the elements give four values: J is their mean. K1, K2 and K3 come from the work
between the state found and Williams' state for a K of 1 in each mode, with the
terms of a front that is bent (M. Gosz and B. Moran 2002). Weight, turning and
even warming of the body are in both.

In theory all tubes give the same. How far they are apart, as a part of their
mean, is the measure of the mesh; above 0.05 the result asks for smaller
elements. Where the front comes out of a face the known states do not fit, and
K there is taken from J. The person can ask for 2 to 8 tubes, each half a size
wider than the last.

A body that is warmer in one place than in another adds the work of the stress
on the rise of the free strain along the growth, `(s11 + s22 + s33) d(a T)/dx1`;
for K the stress is that of the known state. Without it J still looks right in
small tubes and drifts away in larger ones, by 11 % at 0.6 of the crack.

## Growth in the mesh

`growth::follow` solves, moves each place of the front outwards by its share of
the largest growth of the step, and starts again from the mesh without a crack.
Between the solutions the rate is taken to rise evenly on a logarithmic scale.
The front takes the shape the part gives it, and becomes two fronts when it
breaks through a wall.

### Turning

Each place of the front goes on where the stress around it pulls most (Erdogan
and Sih 1963), at `2 atan(-2 K2 / (K1 + sqrt(K1^2 + 8 K2^2)))` from its plane, and
grows by the K of a small kink that way (Cotterell and Rice 1980), with K3 added
on the safe side. The angles are smoothed over the neighbours, for the shape of
the front should not follow the scatter of single places.

The crack is then the flat one it began as and a strip of triangles for each
step (`meshed/fold.rs`). `Contour` answers with it as before: how high a point is
above the crack, how far beyond the front, and which way is out. Beyond the front
it is taken to go on straight. The mesh is always made again from that without a
crack. All tubes have to lie beside the last strip, so a step is at least 3.3
elements with four tubes; a shorter one is made longer, and that is said.

Unless the person lets it turn, a crack that wants to by more than 10 degrees is
not followed further. One that turns by more than 75 degrees is not either: its
front was not read well. With K3 above 0.3 K1 the front goes on in small steps,
for which there is no rule; the shape is called a guess.

## Start

`start::starts`, asked for in Crack Growth with the strength of a smooth piece.
A peak of the stress alone does not start a crack: over twice the length
`L = (Kc / strength)^2 / pi` the mean has to reach the strength (D. Taylor,
P. Cornetti and N. Pugno, Engineering Fracture Mechanics 72, 2005), and a crack
as deep has to have the energy to go on; the higher of the two loads counts.
The strength is that of a smooth piece for brittle materials only; for tough ones
it is above the tensile strength and has to be found from tests of notched
pieces. In a wall thinner than six times L the rule is refused.

## By formula

Curved cracks: the equations of J. C. Newman and I. S. Raju, NASA TM-85793
(1984), for pull and bending, with their conversion from two cracks at a hole to
one. They were compared with the scan of the report equation by equation. Where
the report has none for bending (inside a wall, in a bore) the largest stress
over the crack counts as pull, on the safe side, and the answer says so.

Straight cracks: Tada, Paris and Irwin, The Stress Analysis of Cracks Handbook;
the formulas were compared with papers and a NASA primer that print them, and
at a hole with the numerical results of Newman (NASA TN D-6376): within 2.5 %.
The width is counted up to 6 % too much there once hole and crack take more
than half of it. Test pieces: ASTM E399 for the compact
one, Sneddon for the round crack in an endless body.

Outside the range a formula was made for, the answer carries a `Doubt`.

## Collapse

A thin rest of wall may yield through before anything breaks. The reference
stress is the load over the load at which that happens, times the yield
strength: BS 7910:2005, annex P, as printed in annex A of the paper
PVP2011-57255. One of a bent wall counts two thirds of the bending.

## Diagram

The failure assessment diagram takes both together. Across: how much of the
yield strength the reference stress uses (`Lr`); up: how much of the toughness
K uses (`Kr`). The line between safe and not is that of option 1 of BS 7910 as
printed in the Guidance Notes on Fracture Analysis of the American Bureau of
Shipping (2022), section 6. The safety is the factor on the load at which the
point reaches the line. Without a yield strength `Kr` alone counts.

The critical size keeps shape and proportions and makes the crack larger until
it breaks or is through the wall.

## Growth

In each cycle a crack grows by `C dK^m` (Paris and Erdogan 1963) where `dK` is
the range of K. Added to it:

* a load ratio R above zero, after Walker (1970) with his weight, or after
  Forman (1967), whose law also rises near the toughness;
* a threshold below which nothing grows, falling in a straight line from R = 0
  to R = 0.5;
* only the part of a cycle that pulls the crack open counts, unless
  `counts_closing` says that something holds it open, as beside a weld.

Depth and length grow each with its own K, so the shape changes on the way.
The step is by size, not by cycles (Runge-Kutta, fourth order, about one percent
of growth), so a million slow cycles cost as much as ten fast ones. Blocks of
cycles repeat as a whole. It ends when it breaks, rests, or the
repeats asked for are over; the moment it is through the wall is kept.

### Unlike loads

`Growing::blocks` is one repeat. In the study it comes from a Load Blocks (cycles, largest and smallest load) or from a
course by table, whose cycles are counted by rainflow (`kangal_fatigue::rainflow::repeating`) and come in the order they close.
Cycles that never pull are left out and said.

`Growing::slowing`, off unless asked for, is the model of O. E. Wheeler (1972). A load leaves a zone of
`(K / yield)² / (2 pi)` before the front: to where the stress `K / sqrt(2 pi r)` has fallen to the yield strength (Irwin), as in a thin
part. Inside a thick one it is smaller, but no open source for its factor was found; it counts only after rare large loads, for of loads
that come again soon only the ratio of the zones slows. The result says so. A cycle whose own zone `r` ends before the edge
`E` of the furthest grows `(r / E)^m` of its own; over a block that is integrated exactly. The growth of a step takes the repeat
that finds the edge it leaves, so a repeat has to be short against the step; `History::coarse` says from when on it is not, and the
study warns. The exponent is of the person: there is none that holds for every mix. The result says that the life is longer by it.

## Material

`Property::FractureToughness` and `Property::CrackGrowth` (factor and exponent
of Paris, weight of Walker, two thresholds) in `kangal-matdata`. Tables print C for
metres and MPa·√m, and so is it typed; `Material::crack_growth_at` gives it for
millimetres. The plain "Steel" has neither: a study of cracks asks for a grade.
Sources: docs/design/material-data.md.

## Checked against

`crates/kangal-crack/tests/without_mesh`:

* round and elliptic crack in an endless body (Sneddon, Irwin); a long scratch,
  1.1215; a deep groove against the crack at the side of a strip;
* finite element results for a bent corner crack, table 2 of the NASA report.
  Its rows for a depth twice the length are left out: they lie above the
  report's own equation by far more than it claims, and above what a wall that
  bends allows at that depth;
* cracks at a hole, short (3 times 1.1215) and long;
* the diagram at a point worked out by hand; collapse of simple walls;
* growth in a wide plate against the integral of the law; blocks, thresholds,
  load ratios; through the wall and on; a large cycle before a hundred small ones,
  which stay in its zone and do `(r/E)^m` of their work.

`crates/kangal-crack/tests/in_mesh`: volume, faces, area and front of a mesh with a
crack; a block whose sides move as Williams' solution says gives back its K1 and
K2 and J within 3 %, also when it is warmer on one side; growth of a round front
against the integral of the law; a front that leaves its plane.

Beside the code: the strip that is pulled apart, whose J is its height times the
work (206.38 N/mm with yielding); a wide plate that tears, which goes after 5 mm at
859 MPa; the angles of a kink; the start at a hole of 5 mm at 195.4 MPa.

`kangal-verify` (physics "Fracture"):
crack in the middle and from the side of a plate, leaning crack, compact
specimen, round crack square to the pull and leaning, half ellipse against
Newman and Raju, growth of a round crack, a leaning crack that turns.
