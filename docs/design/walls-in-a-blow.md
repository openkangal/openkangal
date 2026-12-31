# Walls in a blow

Thin parts that are struck, or fly against something, and fold: the Thin Part Blow study.
Code: `crates/kangal-sheet` (one triangle, one fold), `crates/kangal-impact` (`wall.rs`, `walls.rs`,
`wall_contact.rs`), `crates/kangal-analysis/src/thin/blow/`,
`crates/kangal-model/src/analysis/forms/thin_blow.rs`,
`crates/kangal-cmd-analysis/src/forms/thin_blow/`.

The motion is followed as in [impact.md](impact.md): small explicit steps, each as short as a wave
needs through the smallest triangle. A thin solid mesh would need steps for its thickness; a wall
needs those for its triangles only.

## Triangle

A triangle without turning unknowns after Flores and Oñate (2005, the element EBST), the one
[sheet forming](sheet-forming.md) uses. Every node has three displacements; the bending of a triangle
follows from the places of its three neighbours. So there is no inertia of turning to invent, and
the step is not made shorter by it.

* **Drawn curvature.** The part is not flat. A neighbour is turned into the plane of the triangle
  about their common side, the weights are found there, and the metric and curvature of the drawing
  are taken off. As drawn the triangle has neither strain nor force.
* **Weights of the curvature.** Those of the paper come from the slopes at the three sides. On uneven
  triangles they mix bending with twist: a plate got 4 to 28 % too high a frequency, however fine the
  mesh. Here the weights are those of the surface of the second degree through the six places. Every
  even curvature is then found exactly. The plate comes to 3 % at 12 by 10 rows and gets better with
  finer ones. Where the six places do not decide such a surface the weights of the paper stay.
* On a square grid whose diagonals change their way the plate is up to 17 % too soft, so the study
  takes triangles from the mesher and never pairs of a grid.
* **Through the thickness** 3 to 9 points, each with logarithmic strain, plane stress and the
  hardening curve of the metal. The thickness in the arm of the bending stays the drawn one: one that
  followed the strain would do work no force of the triangle gives, and the energy would not balance.
* **A side that cannot turn** goes on as its mirror image behind the plane it had when drawn.

## Folds

Where two walls meet at more than about 45 degrees, or more than two walls share a side, there is no
curved surface through both. The triangle has a free side there and a hinge stands for the strip
between the middles of the two triangles: `E h³ / (12 (1 - nu²)) length / reach`, the reach being the
mean of both heights. It yields at the moment of a wall plastic all through, `2 / sqrt 3 Y h² / 4` for
each length, with the hardening of that strip.

## Step

`0.7 / sqrt(1 + (h / height)²) height / c`, together with what the hinges add at each node. The true
limit, found from the largest frequency of assembled meshes, was 1.6 to 8 times that.

## Contact

Nothing lies inside a wall, so there is no depth with a sign. What counts is the way from a node to
the middle of a wall: below the sum of both half thicknesses it is pushed off along that way.

* A node can lie between up to three walls at once, as in a stack of folds.
* A wall that touches itself leaves out what lay within twice the thickness when drawn.
* Walls drawn closer than their thicknesses keep the way they had.
* Springs give back what they took, wherever in a step two things met (impact.md, "Contact").
* The springs share the room each node has for them with those of solids and floors, so the step
  stays sure.
* A node that got through the middle of a wall within one step would be pushed out on the other side.
  That needs a speed of about `c h / height`: 500 m/s and more for steel with triangles ten times as
  high as the wall is thick.
* An edge against an edge is not seen: only nodes against triangles.

## Joints

Where a wall ends on another one, and where two walls are welded face to face, a point is fixed to a
triangle of the other wall ([thin-part-case.md](thin-part-case.md) finds them; `fixed.rs`). It keeps
its place in the plane of that triangle and its height above it along the mean normal of the triangles
around, so it turns with the wall. Its forces go to those corners with their moment. So two sheets
welded flat bend as one of twice the thickness. The normal of the one triangle would not do: it jumps
from triangle to triangle, and the upper sheet would seem stretched by that.

The turning of a wall that **stands** on another one is handed on by a spring along its rim
(`kangal-sheet/src/joint.rs`), as stiff as half the height of the triangle that ends there. It
compares that triangle with one corner of the other wall on each side of the rim and takes the mean
of both angles: that changes when the other wall turns under the joint, and not when it bends alike
to both sides. It yields like a fold. `joints.rs` looks for the corners and adds what springs and
arms do to the step.

The mass of a fixed point goes to the three corners as if it lay in their plane.

**Solids** stand beside walls (`thin/blow/joins.rs`). The end of a wall is fixed to the triangle of the
solid's skin under it, with the spring for its turning; where a wall and a solid lie on each other the
finer one is fixed to the other. Two solids are bonded as in an impact. A joint of which nothing can
be fixed, since all of it is held or fixed already, is refused by name.

## Bars and ropes

A bar is the line through the middle of its sections, in straight pieces between points that move and
turn (`kangal-impact/src/{rod,bars}.rs`). Its lines, joints and supports are those of the model of
beams ([frame-case.md](frame-case.md)); `thin/blow/bars.rs` cuts them into sixteen pieces or more.

* **Strains** are seen from the section midway between those of both ends (E. Reissner 1981,
  J. C. Simo 1985), so any turning is allowed. Forces and torques are the exact slopes of the energy;
  they keep momentum and its moment.
* **No locking.** One place in the middle of each piece. What the bending between its ends adds goes
  into the shear stiffness, `1 / (1 / G A_s + L² / 12 E I)` (R. H. MacNeal 1978): a straight elastic bar
  is right at its points for any number of pieces.
* **Yielding.** The section is cut into small parts, each with the logarithmic strain along the bar and
  the hardening curve. Together they have the area and the second moments of the section exactly.
  Torque and shear stay elastic; the equivalent stress counts the torque.
* **Turning.** A point has the inertia of half of each piece beside it, with the length of the piece:
  `m (L² / 12 + I / A)`. The step then is that of a wave along a piece.
* **Ropes** have one stress, only pull, and do not turn anything.
* **Joints.** Points of bars that are one move and turn as one stiff piece; the mass of all is at the one
  that leads. The end of a bar on a wall or a solid is fixed to a triangle as the points of walls are,
  and its turning is that of the triangle. That is one triangle, so right beside it the wall gives way
  more than under the real section.
* **Touching.** The points of a bar touch walls, solids, the block and the flat wall, as round as the
  area inside its outline.

## Study

The parts **fly against a flat wall** without end, or a **rigid flat block** with a mass strikes them.
The block is wider than the parts and is held across its way. Speed, way, friction, how long, and
whether the walls yield are asked for; the mesh is that of the study, as triangles.

Results: the way everything went, von Mises stress and lasting strain on both sides of the walls,
force over time and over the way of the block, its mean over that way, where the energy is, and how
much of it is missing. Above 1 % that is a warning and above 5 % the result is not to be used.

Each body is taken as thin walls, a bar, a rope or the solid it is; one at least is of walls or a bar.

Refused with a reason: a wall that is not thin, plies, rubber, supports that move or give way,
parts that fly and are held, joints other than bonded ones.

## Known answers

| Test | Answer | Off |
|---|---|---|
| ring struck outward, ideal plastic (`tests/impact/walls.rs`) | radius `exp(e + Y / E)` from its energy | 0.1 % in a model of the same equations |
| square plate swinging in its first shape | `2 pi² / a² sqrt(D / (rho h))` | 3 % way, 4 % time |
| strip clamped at one end | `(1.8751 / L)² sqrt(E h² / (12 rho))` | 0.2 % |
| folded sheet that flies and turns | momentum, energy and angle stay | |
| plate that falls flat | comes back with its speed, push `2 m v` | 0 |
| two equal plates | the speed goes over | 1 % |
| strip of two halves, one hung on the other | the beam of one piece | |
| two strips welded flat | a beam of both thicknesses | |
| bar clamped at one end, whole, of two bars, and on a block (`tests/impact/rods.rs`) | `(1.8751 / L)² sqrt(E I / (rho A))` | 0.4 % way, 0.5 % time |
| corner of two bars that flies and turns | momentum, energy and shape stay | |
| rope thrown off its held end | `sqrt(E rho) v` on the section; towards it nothing | |
| block against a strip, half solid and half wall (`kangal-analysis/tests/mixed.rs`) | `sqrt(E rho) v` on the section before and after the joint | |
| block against the end of a strip (`kangal-analysis/tests/thin.rs`) | `sqrt(E rho) v` on the section | |

The numbers in the last column come from a separate small model of the same equations. The tests
allow a little more.

## Not built

* Walls that tear, and metal that is stronger when strained fast (said when the material has it).
* A yield limit that moves (said when the material has it), plies, rubber.
* Bars that touch bars, and walls that touch a bar between its points.
* The warping of open sections, a shear centre beside the middle, sections that change along a bar,
  yielding by torque and shear.
* Bolts, springs and glue on walls in the study.
* Edges against edges, blocks that tilt, strikers of another shape.
* Loads beside the blow. The engine takes forces and pressures by a course of time.
* The mean force of a folding tube is written down as a long test and not yet run
  (`tests/impact/folding.rs`, `--ignored`): 48.5 mm across, wall 1.5 mm, yielding at 200 MPa. It has to
  lie between `6 s t sqrt(D t)` = 15.4 kN (J. M. Alexander 1960, folds outwards only, known to be low)
  and `72.3 (D / t)^0.32 s t² / 4` = 24.7 kN (S. R. Guillow, G. Lu, R. H. Grzebieta 2001, a line through
  70 slow tests on a metal that hardens a little).
