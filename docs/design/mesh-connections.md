# Connections between meshes

Code: `crates/kangal-fe/src/coupling/`. Several bodies, each with its own mesh, material, supports and loads (`Body` holds the
`Problem` of the single-mesh solver), joined into one problem: linear, unless faces can part. No geometry, no documents, no window.

## Equations

A connection is a set of linear equations between freedoms, `Σ c u = value`, in named groups (`ConstraintSet`). `resolve` turns
them into `u = T q + g`:

- Equations are taken one after the other. Rows found before are put in first (chains), then one freedom becomes dependent: the
  one asked for, if it is still there with a usable coefficient, else the largest.
- Nothing left: the equation is **redundant**, or a **contradiction**, an error that names all groups involved.
- A freedom that was dependent already is noted (**constrained twice**) and another one is taken. A ring of "a follows b" is
  noted (**cycle**) and solved together.

`Tᵀ K T` keeps a symmetric positive definite matrix so, and the lower half is mirrored, so the result is exactly symmetric. The
same `Transform` serves mass, geometric stiffness or conduction; freedoms are plain numbers. `Model::assemble` gives stiffness,
load and transform to a study that needs more than a static solution.

`multipliers` splits the constraint forces `K u - f` over the equations by undoing the elimination. So each support, tie and link
knows its own force and moment, also in chains. Of equations that say the same, the first gets the force.

Order: supports, ties, links, supports of points.

## Tied faces

Rows `Σ w x = 0` over nodes, valid for each component of any nodal field.

| | Points | Mortar (default) |
|---|---|---|
| Idea | each node of one face follows the point under it | equal weighted averages over the common area |
| Linear displacement | exact | exact |
| Uniform pressure through a face that does not match | wrong: the point forces are not those of a uniform pressure on the other mesh | exact |
| Stress error, two blocks, 3x3 on 2x2 cells | 9 to 18 % | 1e-14 |

The figures come from a separate prototype of the same method (Tet4 and Tet10, either side finer). The mortar form is the default
because a method that fails this test does not get better with a finer mesh near the joint.

- The common area is cut exactly: each flat facet of the following face is clipped with those of the other face, six Gauss points
  per triangle (degree 4). Curved 6-node faces are cut into four facets.
- The multiplier functions are dual to the shape functions, so each node stands alone in its row and `T` stays sparse. On 6-node
  faces the corner functions first get a fifth of the mid functions, or their average would be zero (Popp, Wohlmuth, Gee, Wall
  2012).
- A face covered by less than 95 % uses the plain functions. A node with less than 5 % of its weight covered gives its row to its
  neighbours. The functions always sum to one, which is what passes a uniform pressure.
- A node held by a support, or by an earlier tie, gives its row in that direction to its free neighbours. Else the row would bind
  the other face to the support and stiffen the rim.
- **Which face follows**: the one that lies completely on the other, else the one with the smaller element faces.
- **Gaps**: nodes of the following face are moved so that the positions satisfy the same rows. Then a turn strains nothing and no
  moment is lost, also between two polygons of one curved face. `TieReport::moved` says how far. Parts further apart than
  `max_gap` (a tenth of the element size) are not tied.
- **Sliding** ties along the normal only. One smooth face per connection; a face with an edge is refused. On a round face the
  direction turns within a row (`turned.rs`): each node takes part along its own normal, changed by as little as it takes that the
  row says nothing about the three shifts, the three turns and an even widening. The nodes of the following face take the normals of
  the places where closing the gap puts them, averaged like those places, also through rows that hold several such nodes. So a pin turns freely and presses evenly. On a
  flat face that is the one normal.

A sliding or bonded face also pulls. Faces that may part are a contact (below).

The forces of a tie or contact at the nodes of each face, spread with functions that are nowhere negative (`interface.rs`), give
the **pressure at the nodes** of both faces. An even pressure comes out even, also on 6-node faces, whose corners get no force
from it.

## Contact

`contact/`. The faces are cut as for the mortar tie. For each node of the following face the *average* gap counts, weighted with a
function that is nowhere negative, so an average pressure cannot hide a pull. On 6-node faces the plain functions would be
negative near the corners; the blend described above is used without the dual step.

The directions of an average turn with the face from point to point (`plan.rs`). With one normal for each node an even widening of
a round face comes out smaller for a corner node, which has more of the face around it, than for a mid node. That is a quarter of
a percent of the overlap of a press fit, and enough to make the pressure jump by half of itself from node to node. The start gap is
averaged with the same weights. Both faces get the same traction, so force and moment pass exactly.

At each node the pressure is `max(0, λ + s g)`: a multiplier plus a stiff spring on what overlaps (augmented Lagrange). Friction is
the same along the face, cut at a bound.

1. A **round** keeps the multipliers and the bound of the friction. What is left to solve is convex, so Newton steps with an exact
   line search always end.
2. After the round the pressure and friction become the multipliers, and the bound the friction number times the pressure. From the
   tenth round the bound moves by halves.
3. It has settled when no pressure changes by more than 1e-4 of the largest one. At most 300 steps and 60 rounds; then
   `NotSettled` with the name of the contact and the number of steps.
4. The springs start soft and grow with the rounds, those along the face more slowly (`SPRINGS` in `settle.rs`). Soft ones find
   what touches and what slides in few steps, stiff ones then settle in few rounds. With soft springs along the face to the end,
   a flange with four bolts and friction does not settle within 60 rounds; growing them, it takes 14 and 11.

The bodies answer the steps in one of two ways (`bodies.rs`); both lead to the same state.

**With a full matrix the steps see only the contact** (`condensed.rs`, `between.rs`), up to 14,000 lines. What touches and what slides depends on nothing but the motions between the
faces: one line per node, three with friction, each a sum over the unknowns. The stiffness is reduced to these lines once, and
every step solves a full system of a few hundred to a few thousand rows.

- With `A` the lines, `C = A K⁻¹ Aᵀ` says how far each line gives way. The lines are the last rows of the factorisation, a border
  that is not eliminated: what is left there is `-C`, in much less time than one solution for each line takes
  (`Analysis::bordered`, [simulation-core.md](simulation-core.md)). `C⁻¹` is the stiffness between the lines.
- A body that only contacts hold would make `K` nearly singular. While `K` is reduced it stands on springs to the ground at three
  of its nodes (`ground.rs`). They are lines too, so their stiffness is taken away again exactly; so is that of the bolts while
  they are tightened. One factorisation serves both phases.
- **A step** (`newton.rs`) adds the springs of the nodes that touch to the stiffness between the lines. The factor of an earlier
  step is used again when few lines changed (one in sixty), with conjugate gradients for the difference; else it is made anew.
- **At the end** the bodies follow with one solution, and the forces on all unknowns are checked against the tolerance as before.
  What rounding left is solved for again (at most 8 times), so the reduction decides about the time, not about the result.
- Lines that say the same (two contacts at one edge) or cannot move get `1e-10` of the largest value more on the diagonal of `C`;
  the correction at the end takes the effect out.
- The full matrices take `32 n²` bytes for `n` lines and count towards the memory limit.

**With more lines the steps work on all unknowns** (`whole.rs`, `touching.rs`). What the touching nodes add to the stiffness is as
sparse as the bodies, so no matrix is full.

- The structure of the matrix with every node of the contacts touching is worked out once; every factor uses it.
- One sparse factor serves many steps: conjugate gradients on the present matrix, with the factor of an earlier one, make up for
  nodes that parted or slide since. When the iterations made with a factor have cost as much as a new one (`Analysis::worth`,
  from its multiplications), or one step takes more than 60, the factor is made anew.
- No springs to the ground are needed: the weak springs of bodies that float are in the matrix.
- A model whose factor does not fit into the memory limit is refused in words.

The springs `s` are 2000 times as stiff as the elements beside them: with 50 times the press fit took 34 rounds, with 2000 five.

Measured with `contact/timing_tests.rs` (a block on a plate, four preloaded bolts, a bar glued on top), four threads on a busy
machine, so the times are rough. The reduction was chosen over correcting the factor of the whole model for each line that
changes, which is in the columns "by factor". Force, pressure, area, displacement and bolt tensions came out the same to
9 digits or more where both ran.

| Nodes | Case | Steps by factor / reduced | Time by factor | Time reduced |
|---|---|---|---|---|
| 2,169 | rough | 55 / 48 | 91 s | 2.0 s |
| 2,169 | friction | - / 68 | ended unfinished | 2.6 s |
| 8,719 | touching | 43 / 43 | 70 s | 5.0 s |
| 8,719 | friction | - / 73 | ended after 120 s | 16 s |
| 23,677 | touching | - / 50 | not measured | 30 s |
| 2,169 | ten modes | | 33 s by iteration | 1.9 s with a factor |
| 8,719 | ten modes | | ended after 120 s | 8.1 s |
| 23,677 | ten modes | | not measured | 52 s |

Models above 24,000 nodes were not measured.

- **Start**: touching, an even gap or overlap, or a gap for each node measured on the exact surfaces. An overlap is a press fit.
- **Bodies held only by contact** get springs of 1e-7 of their own stiffness, or the first step would have no solution. What they
  carry in the end is reported (`BodySolution::kept`); the caller refuses a result in which they carry a load.
- **Bolts** are tightened in a phase of their own: their tension is given, their length free, nothing else acts. Then they keep
  the length they got and the loads act.
- Directions and arms are those of the undeformed shape. The faces may slide by a part of an element, not over each other.

### Glue

`bond.rs`: `ContactLaw::Glued`. A thin layer between the faces, a spring across and along at each node, that lets go.

- How much of its strength a node uses is `sqrt((pull / Sn)² + (shear / St)²)`.
- **Brittle**: once a state has settled, the nodes that use at least nine tenths of the worst one's share, and more than 1, break;
  then it settles again. So the edge of the layer goes first and may save the rest.
- **Tough**: with the work it takes to tear and to shear off a square millimetre the stress falls along a line after its top. The
  part that is gone only grows; the state is found with the stiffness that is left. The result does not depend on the size of the
  elements once these resolve the zone that gives way.
- Pull and shear together: by default the parts of the two works add up to 1. With `mix`, the exponent `m` of Benzeggagh and Kenane
  (1996), the work is `tear + (shear - tear) b^m`, `b` the share of the shear in the work done. Plies that come apart are two glued bodies.
- What went touches like other faces, with the friction of the glue.
- The loads act at once, not little by little. A layer that would hold on one way of loading and not on another is not told apart.

## Joints between points

`point_joint.rs`. The motion of one point against another, or against the ground, is measured at a place of the joint as if both
were rigid up to there, so force and moment balance wherever the points lie. For each of the six motions along axes of its own the
joint can be

- **elastic**, with a full symmetric 6 x 6 matrix that gives no energy away; a force at rest stands for a spring that is tight;
- **held** or **driven** by a value: an equation, no stiff spring. Hinge, ball, slider, sleeve and fixed are made of these;
- **free**.

`spring` pulls along the line between two places. `joint_motions` tells how the joints move in given shapes, for dampers. Motions
are small: the axes do not turn with the parts.

## Seams

`seam.rs`. A weld is a row of pieces along its line, none longer than four throats. Each piece is a joint between two points, one
on either body, linked by a spreading link to what of the face lies within the width of the leg (`Zone`). Its stiffness is that of
a strip as thick as the throat and as high as the weld reaches between the parts
(`Seam::height`: the throat of a fillet; of a butt weld the gap between the plates, which are often drawn up to its middle). So the force of each piece over its length is the force along the seam, and the sum of all
pieces is the load exactly. A spot weld is one piece with the stiffness of a short round bar.

Pieces shorter than the elements beside them are allowed. Their moments about the seam then jump about the true course by what the
elements cannot show, on a coarse mesh by as much as they are, and also in sign; the largest would go into the rating and the life.
So the bending is **averaged along the seam** (`seam_average.rs`): each piece's moment is spread evenly over one element to either
side, the mean size of the elements that carry the seam, on the face where they are larger. What would pass an end of the seam is
turned back there, a corner of the path parts, a closed path has no ends. So the moment of the whole seam stays exactly as it was,
and an even bending stays even. The forces are not averaged: they run smoothly, and their rise at a seam's end is real. The result
says over which length (`WeldResult::averaged_over` and a note). Half that width left a fifth too much on the bracket of the tests.

The average moves moments along the seam and adds none, so it does not mend their sum: on the bracket both seams together bend with 631 N·mm
at elements of 10 mm and with 1498 at 5 mm.

### The mesh beside a seam

A series of meshes shows why, and that only the mesh mends it. It was made apart from the program, on the section of the same bracket
(plane strain, parabolic triangles, the same links and stiffness; plate 10, ground plate 12, throat 4, 33.3 N/mm at 60 mm). Bending of
both seams for each mm along them, and, in the last column, with the links reaching at least one element:

| Elements | as linked | linked over one element at least |
|---|---|---|
| 10 | 14.6 | 45.1 |
| 5 | 24.6 | 33.2 |
| 2.5 | 27.1 | 27.1 |
| 1.25 | 26.2 | 26.2 |
| 10, and 5 beside the seams | 25.3 | |
| 10, and 4 beside the seams | 25.3 | |
| 10, and 3 beside the seams | 30.1 | |
| 10, and 6 beside the seams | 41.3 | |

The 5 and 10 mm rows agree with the program in three dimensions (1498 and 631 N·mm over 60 mm: 25.0 and 10.5). What bends a seam is how the
two plates turn against each other within a few millimetres, 5e-5 rad here. An element larger than that does not have the motion, so no other
link can find it: a wider one is as wrong the other way. A few small elements beside the seam are enough, however coarse the rest is.

So a weld asks for them itself (`WeldValues::fine`, on unless it is switched off; `weld_sizes.rs`): as large as the throat for a fillet, half
the throat for a butt weld, up to two throats from the seam, on both bodies. A long seam gets larger ones, so that all seams of a
connection have a thousand at most along them. The window says when the elements are larger than 1.25 throats.

**Against a fillet that is drawn and meshed** (same section, elements of an eighth of the throat): the forces of a seam agree
within 4 %. Its own bending does not in general:

| Plate, ground, throat, height of the load | Drawn, N·mm/mm | As pieces |
|---|---|---|
| 10, 12, 4, 60 | 27.0 | 13.2 |
| 6, 12, 3, 60 | 57.3 | 23.0 |
| 12, 20, 5, 30 | 11.0 | 11.8 |
| 10, 12, 4, 15 | 1.2 | 7.1 |

A piece is a strip in the throat, and a real fillet is a wedge that holds to the whole of both legs and is pressed at its root. Wider or narrower
zones move all four the same way and mend none of it. In the second row the stress in the throat from pull and bending together is a
fifth too low. Where a thin plate bends a seam strongly, draw the weld and mesh it.

## Springs

`PointSpring`: six stiffnesses along x, y and z between two points, or between a point and the ground. The points follow their faces
through links.

## Modes

`Model::modes`: the same `T` reduces the mass matrix, `Tᵀ M T`, so a tie holds for a vibration as for a load. Motions that nothing
holds are given by the caller, kept out of the search, and shifted so that the matrix has a factor. A contact is refused here: the
caller decides whether it stands closed or open. `Prestress` adds the geometric stiffness of a static state.

## Links and bolts

A `Point` has three displacements and three rotations.

- **Rigid link**: every node of the face moves with the point.
- **Spreading link**: the point follows the average displacement and rotation of the face, weighted with the nodal forces of a
  unit traction. A force at the centre is a uniform traction; any force and moment arrive exactly. Nodes on one line are refused.
  With a bolt or a support on the point all nodes of the face are coupled, so the matrix gets a dense block of (3 n)² entries:
  link the face under the head, not a whole flange.
- **Zone** (`zone.rs`): a link can take only the part of its face inside a cylinder. Facets across the border are cut into small
  pieces, so the pressed ring does not depend on where the mesh has its edges. `kangal-analysis` uses it for every bolt end: a ring of
  the bearing radius around the axis (0.8 times the diameter when nothing is said), or, in a threaded hole, one diameter of thread
  to either side of the end. Bolts on one flange then press on rings of their own. Against the cone-of-pressure estimate the
  clamped parts of two flanges came out 17 % softer.
- **Bolt**: a beam with shear between two points (closed form, exact for end loads), usually with a spreading link at the head
  and at the nut (`bolt_between`).
- **Preload** is the tension after tightening with no load acting. All bolts are tightened together: one solution per bolt with
  the same factor, then a small system for the free lengths. The bolts keep that length, so a load raises the tension by
  `P k_b / (k_b + k_p)` as in the hand calculation.

## Large models

`reduced.rs`. Above `ModelOptions::direct_nodes` a parabolic model without contact is solved by the iteration of a single mesh
(simulation-core.md, "Iterative solution"). The factor of two flanges with 174,000 nodes would need more than 6 GiB.

- `Tᵀ K T` is written over all freedoms again, in blocks of three; a dependent freedom gets the equation `x = 0`.
- The coarse motions are the linear functions of the corner nodes. A corner node that depends on others moves as its connection
  says, through `T`, and takes the mid-side nodes beside it along; else a joint would be rigid or torn in the coarse space.
- Modes take some tens of solutions with one matrix. They use a factor up to four times as many nodes, as long as it takes no more
  than half of the memory limit.
- One solution is needed for the loads and one for each preload; they run at the same time (`together.rs`). The modes solve
  the vectors that wait in the Lanczos basis together too, up to four.

Measured on two bonded flanges with four preloaded bolts, the solver crates at `opt-level = 3`, on a busy machine:

| Nodes | Statics with four preloads | Six modes | Iterations | Memory of the program |
|---|---|---|---|---|
| 101,315 | 36 s | 199 s | not recorded | 2.4 GB during the modes |
| 173,667 | 72 s | not measured | 23 to 24 | 3.9 GB during the statics |

Several solutions at once wait for the memory, not for the processors. One pass over the matrix for all of them is not built.

## Refusals

`CouplingError` names the connection, body or freedom: contradiction, faces that do not touch or lie twice over each other, sharp
sliding face, link on a line, bolt without length, preload held by nothing, freedom without stiffness, body that can still move,
forces out of balance. "Still moves" is checked by one step of inverse iteration, because a singular matrix can pass the
factorisation with a tiny pivot.

## Tests

In `*_tests.rs` beside the code: equations against the system with multipliers; patch test (both kinds, two materials, Tet4 and
Tet10) and its failure with the point method; two bonded layers against one bar in bending; sliding layers against two beams; a
rigid turn and the balance of moments through a curved face with a gap; partly covered face; exact resultants of both links;
centred force against a traction; beam against its closed form; bolted sleeves of two materials against the hand formula; four
bolts at different preloads; each refusal. Contact: the law against its derivative; an even pressure through meshes that do not
match for every law; a pulled contact. On solids, in `kangal-analysis/tests/structure`: glued stack, bending with and without glue,
bimetal strip, bolt and sleeves, gap, press fit, friction on a slope, tilted block, opened flange, welded bar against a whole one.

## Before the run

`Model::look` (`look.rs`) meets the faces of all ties and contacts and resolves the equations, but solves nothing. For each contact it
gives the common area and its part of either face, the size of the element faces, and for each following node the gap the study
begins with and that of the meshes as they lie. The notes name equations that two connections or supports ask of the same nodes.

`look_at_joints` (`kangal-analysis`, `structure/look.rs`) tells it by the joints of a structure. When one of them cannot be met,
each is met by itself, so the others are still told. Checked on two plates with a known gap, a known overlap and half their faces
over each other. In the window it is Check Contacts ([analysis-bodies.md](analysis-bodies.md)).

## Limits

- Contact with large sliding: here the pairs of faces are found once, on the undeformed shape. The nonlinear case with large
  displacements finds them anew before each step ([nonlinear.md](nonlinear.md), "Joints").
- Prestressed modes keep the closed faces of the static state; a face that opens further during the vibration is not seen.
- Faces with curved edges in a plane are cut into straight facets, which leave out the slivers at a round rim. Ties and contacts
  take the place of a point in the facet; a linear motion passes because gaps are closed. The cuts of a wheel, whose gaps are not,
  take the true place in the element (`Patch::with_true_places`). In a joint that makes an even pressure more uneven at the rim: on
  a ring pressed by a bolt the largest was 5.2 % too high instead of 3.3 %, with a finer mesh 4.2 % instead of 2.5 %. True places
  on faces cut along their round edges would do both.
- A tie carries over to nodes with one freedom (temperature) through the same rows; there is no entry point for it yet.
