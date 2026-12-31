# Shells and beams

Thin parts as shells of three- and four-sided elements, frames as beams, and
both joined with solids. Crates: `kangal-shell` (elements, models, solutions,
results; no kernel), `kangal-midsurface` (from a solid to a shell).

## Model

A point has six unknowns: a displacement and a turn, both in global axes. A
model holds points, shells (corners, layers, direction of the material *per
element*), beams (ends, section, offset), solids (meshes of `kangal-field` with
three unknowns per node), holds and links.

Links are eliminated, not punished with a large stiffness:

- `Follow`: a place moves as a stiff piece with some points, by shares. For walls
  that end on another wall, for shells that go on as solids, for stiff ends.
- `Mean`: a point moves with the mean of some places and does not stiffen them.

A place can be tied once; a second tie is refused by name.

## Shell element

Strain of a surface with shear: `e(z) = e + z k`, eight numbers `e11 e22 g12 k11
k22 k12 g13 g23` in the axes of the material. The top is on the side of the
normal, from which the corners run anticlockwise.

- *Bending and shear*: discrete shear along each side (Katili 1993, DKMT and
  DKMQ). Each side gets a bow that follows from its shear stiffness. For a thin
  plate the shear vanishes by itself, so nothing locks; a thick plate keeps it.
- *Stretch, four sides*: two by two stations with inner modes (Wilson, Taylor),
  condensed; warped elements take the change of the normal into account, so a
  rigid turn gives no strain.
- *Stretch, three sides*: Felippa's triangle with turns about the normal (Alvin
  and others 1992, Felippa 2003), with the numbers of its table 2 for the optimal
  element and the weight of its section 5.3, so laminates have theirs too.
  Rectangles with triangles along both diagonals bend in their plane as a beam
  (0.1 % at five times as long as high). Along one diagonal only it takes four
  cells over the height for 0.3 %.
- *Where both kinds meet*: a side with a triangle on it bows with the turns at
  its ends, a side of four-sided elements stays straight. A side they share is
  straight for both, so even strains are met in any mix (`parts.rs`). A pull on a
  free side (`Load::OnEdge`) brings the moments that go with the bow; forces at
  the points alone disturb the first row of cells by several per cent.
- *Turn about the normal, four sides*: tied weakly (`1e-3 A66`) to that of the
  surface. In the plane this makes long cells a little too stiff, by
  `1e-3 G / E (a / h)² / 4`: 0.24 % when five times as long as high.
- *Shear through the thickness*: from the energy of the parabola the bending
  makes, layer by layer; `5/6` for an even plate.

## Layers

`Layers` is a list from bottom to top: thickness, a `Ply` with nine numbers,
angle about the normal, free strain of the ply (from heat or moisture, in its own
axes). Names, sequences and failure criteria belong to `kangal-composite`. Results
per layer: strain and stress at its bottom, middle and top, and the shear between
layers from the equilibrium of the layers below.

## Beam

Exact for a straight even beam with shear (Timoshenko) under loads at its ends or
even loads along it. Sections (I, U, T, L, box, tube, flat, round) are outlines;
area, second moments, principal axes and centroid are exact integrals, twist and
the shear centre are formulas for thin walls. Stress along the beam at every
point of the outline.

*Warping.* A twist that changes along a beam moves the points of an open section
along it, by `W φ'`. The rate of twist at both ends is an unknown of its own,
after those of points and solids. `E Iw φ'''' - G J φ'' = m` is solved exactly
between the ends (`twist.rs`), so one element per member is enough here too. `W`,
`Iw` and the shear of a torque carried by warping follow from the middle lines of
the walls (`warp.rs`), for I and U; in angles, tees and closed sections warping is
small and left out. An end is free to warp, stays flat, or goes on into the next
beam (`Warp`): the user has to say which, and `judge` points at beams where it
matters. A channel whose walls are computed as shells twists as the beam with flat
ends does (0.0061; without warping it would be 0.0735).

*Sideways.* The matrix for buckling has the whole stress in the section and the
part of the displacements that is of second order: sideways buckling of beams
under moments, with loads above or below the shear centre, struts of one-sided
sections that bow and twist at once, and torque. Turns are vectors, so moments go
around corners of a frame rightly.

### Hinges

An end of a beam that is let go is a point of its own (`Hinge`): its displacement and turn
are those of the point it is joined to, without the directions let go, plus an amount
along each of these. The amounts are unknowns of a third point, so all solutions take
them like any other; a stiffness acts on the amount less what the joined point does along
its direction.

### Bent bars

`Section::bent` gives a section the bend of its line. The neutral line lies at
`n = A / ∫ dA/r`, the integral taken along the outline, and a moment in the plane of the
bend gives `M (n - r) / (A (R - n) r)` in place of `M z / I`. Displacements stay those of
straight pieces: at a radius of 3 heights they are 0.7 % off.

## Solutions

- *Rest*: direct solution, several load cases at once; reactions, the balance of
  forces, the remainder and the energy are part of the result.
- *Vibration*: lowest frequencies with their remainders and effective masses.
- *Beds*: springs between the ground and places of the material (`Spring`), with an
  arm where the springs hold a face and not the middle of a wall.
- *Heat*: free strains of layers, bars and solids, through one load.
- *Buckling*: load factors around the state at rest, linear. In solids it is
  the stress in the elements that softens them, as in `kangal-fe`. Real thin cylinders buckle at a third of such a value or less.

## Bent far

`Model::bend_far` (`kangal-shell/src/far`) follows walls, bars and ropes as they turn
and move by any amount.

- *Elements*: the same as for small motions, each in a frame that is carried along
  with it (after Felippa and Haugen 2005). The frame takes the turn and the motion as a
  whole; what is left is small as long as an element does not bend much in itself, and
  goes to the element as it was drawn. The force is exact for that description and
  always in balance; the stiffness is its slope for shells, and for bars as far as
  their strain is small, which costs a round now and then but no accuracy. An element
  that is folded or bent too far in itself ends the run with its number.
- *Balance* is a remainder below a millionth of the forces, or below what rounding of the
  places and turns makes of the stiffness: where nothing acts yet, that is all there is.
  In a round the share of a motion lies between one that goes too short and one that goes
  too far, so that a rope that is suddenly taut is found.
- *Yielding walls*: each place of an element looks at 3 to 9 Gauss points through the
  thickness, with the plane-stress answer of `kangal-fe`'s laws. Both surfaces are
  looked at too, with no share, so that their stress is known. Shear across the wall
  stays elastic. The stress is not carried on to the corners, where it would be above
  the strength.
- *Cloth*: pressed one way it folds (after Roddeman 1987): the strain of the folds is
  such that nothing is left across them, and the pull has no shear beside it. The
  stiffness counts that the folds turn with the strain. 1e-4 of
  the stiffness stays so that the equations have an answer. Its small bending stiffness
  stays as it is. The sides of its triangles stay straight.
- *Sides that bow*: a triangle has sides that bow with the turns about its normal, which
  bends it right in its plane. Neighbours that lean have different normals; taken by each
  its own, the bow of the shared side would differ, and a pull through it pushes them
  over: in a foil the middle of a round sheet folded at 0.035 of its load. So the bow is
  taken from how the direction across the side, carried by the turn of an end, points
  along the side, the same for both (`far/bow.rs`). For small turns nothing changes.
  Pulled flat sheets then stand up to a pull times the square of the side over the
  bending stiffness of 2700 and more (56 to 160 before), at strains of some percent. The
  study says so from 2000 on (`far/foils.rs`).
- *Ropes*: one element from joint to joint, exact for its own weight. A slack one
  without a load keeps 1e-6 of its stiffness.
- *Loads*: they grow together with the held values. Pressure stays square to the wall
  as it is now; the rest keeps its direction. Heat grows with them.
- *Steps*: Newton's rounds until what is left is 1e-6 of the forces. A step that finds
  its balance easily is followed by a longer one, one that does not is cut to 0.3.
  No round turns a point by more than 0.5 rad. Where three cuts do not help the load
  may be at its largest: then the unknown that moves most is led and the load is found,
  with a spring at that unknown so that the matrix stays positive. A balance that lies
  far off the way is a jump and not taken. The end is always the whole load itself: a
  led step that goes past it is made shorter. Where the way back after the largest load
  turns against the led unknown too it is not followed, and the study says it gave way.
- *To the side*: a balance is only gone on from when the matrix is positive there, else a
  straight bar would stay straight under any load. Where it stops being so, and the
  softest motion is one the loads do not push to, the model leaves its way by that motion
  (which of the two sides is chance): a straight bar bows, a flat arch sways.
- *Result*: the state reached last as a `Rest`, seen from the frames, so tables, plies
  and reactions work as for small motions; up to 20 states on the way; the load at
  which it gave way first. The remark about large turns falls away, and the estimate of
  the error where something yields or folds.

`far/slope_tests.rs` holds the stiffness of walls under pressure and heat, of yielding
walls, of cloth and of springs on turned arms against differences of the forces;
`carried_tests.rs`, `turn.rs` and `rope.rs` do so for the frame, the turns and the rope.

Not followed: solids and joints of the kind *Mean*, yielding of bars, bars and walls
that touch each other on the way, layers that part, breaking.

## How far to trust a result

`Model::judge` gives the balance of the forces, what is left of the equations, an
estimate of the error of the shell elements (energy of the difference to strains
averaged between neighbours, Zienkiewicz and Zhu 1987) with the share of each
element, and remarks in plain words: elements too large, large turns (a linear
solution is no longer enough), torque in open beams.

## Results for everything made for solids

`view::shells_as_solid` makes two slabs of tetrahedra out of a shell, with nodes
on the bottom, in the middle and on the top. The strain is straight through the
thickness, so for one material the fields in between are exact. For layers of
several materials the stress jumps from layer to layer: use the results per
layer.

## Midsurface

1. The faces are meshed with the sizes of the volume mesher; neighbours share
   the points of their edges (`kangal_volmesh::surface_mesh`).
2. A ray into the solid from each triangle finds the face across, and the exact
   surfaces give the thickness: a coarse mesh of a thin curved wall misses by more
   than the wall is thick. A face whose width is at least 2.5 times that is the
   side of a wall.
3. Of both sides of a wall one leads, the same side along connected walls.
4. Leading faces with four sides (bends, rounds, walls, pressed corners) get a
   grid of cells with four corners. Opposite sides need equal numbers of pieces;
   those are raised in turns until all faces fit (`grids.rs`). Elsewhere triangles
   are joined in pairs, only where the cell comes out well, and points inside the
   faces move for better cells (`pairs.rs`, `even.rs`). The rest stays triangles.
5. The points move in by half the thickness of all walls they lie on: at a corner
   that is where the middles meet.
6. Rims that run up to another wall are tied to it.

What the grids are worth, points of the mesh for an error under 1 %:

| Part | Triangles | Four corners |
|---|---|---|
| Hemisphere with a hole, 250 times as wide as thick | 899 | 120 |
| Pressed cover 160 x 100 x 20, 0.8 thick, rounded | 3079 | 1557 |

Pairs of triangles alone bring nothing there: with equally many points they are
no better than the triangles they are made of. It is the evenness of the grid.
`Midsurface::shape` reports angles, aspect and warp of the cells.

The volume of the shell over that of the solid judges the result. Beyond 10 % the
part is refused, with the faces that are no side of a wall.

### Walls by choice

`midsurface_with` takes what the user says of walls (`Chosen`): the faces that lead, the
thickness and where the middle lies. `drawn` keeps the thickness as drawn, by which the
points lie, `thickness` and `offsets` what counts.

### Judged before the run

`Midsurface::judged` grades every cell and finds where the shell ends, where it ends just
before another piece of itself, and into how many pieces it falls. The limits are in
[thin-part-case.md](thin-part-case.md), "Seen before the run".

Known limits: tapered walls get a thickness per element, not per corner; rounds
between walls are walls themselves when they are wide enough, otherwise they are
left out and listed.

## Doors

In the window: [thin-part-case.md](thin-part-case.md) and
[frame-case.md](frame-case.md).

`kangal_analysis::thin` takes a thin part as the solid it is, with restraints and
loads on its faces, as every other case does: `mesh_thin`, then `compute_thin_on`,
`compute_thin_modes_on`, `compute_thin_buckling_on`. The results are the usual
ones, on the walls with their thickness.

- A face is a side of a wall or its end. A round between walls that carries no
  shell takes no restraint and no load; the refusal says so.
- An end held along `d` stops the displacement along `d` and the turn about
  `normal × d`: the whole thickness is held. Slides and directions of their own
  go to the shell as rails (`kangal_shell::Rail`), solved out of the unknowns.
- An end held along its own normal does not turn in the surface either: the wall
  goes on behind it as its mirror image.
- A remote force becomes a pull that is even for the force and grows with the way
  from the middle for the moment.
- A bed of springs holds the material at the face, so a push along it also bends
  the wall.
- A bearing presses as in solids: `max(0, q · e)` over the side of the hole, `e`
  found so that the whole is the force.
- A laminate warms by the expansion of its own layers; without it such a load is
  refused.
- The walls are of one material, of one laminate, or have layers cell by cell
  (`Wall::Laid`), as they come from a layup with its draped directions. For those
  the faces the layers are laid on are meshed as they are
  (`kangal_midsurface::on_faces`) and the wall stands beside them (`Layers::offset`).

`kangal_analysis::thin::frame` takes points, members with a profile, supports and
loads, and gives forces and the largest stress of each member. Members are exact
at rest; frequencies and buckling cut them into pieces.

## Verification

Unit tests: even strains, rigid turns, a strip in its plane, beams, heated
layers, warping against its equation, sideways buckling against the formulas for
narrow bars, rolled beams and channel struts. Bent far (`far/tests.rs`): a strip rolled
to a ring, a cantilever under a force across up to `P L² / (E I)` = 10, a flat arch that
snaps, kept from swaying and free to, a straight strip pushed past its load, a cylindrical roof under a point load, a round cloth under pressure (Hencky), a
strip that yields through its thickness, ropes against the catenary. In `kangal-verify`: roof under its weight, pinched cylinder, hemisphere with
a hole, twisted strip, thin plate (sag, frequency, buckling), portal frame.

Several published values are in use for the same problems. We compare with

| Problem | Taken | Others in use | Why |
|---|---|---|---|
| Roof, middle of the free edge | 0.3020 | 0.3006, 0.3024, 0.3086 | limit of fine meshes with shear; 0.3006 is without it, 0.3086 for shallow shells, 0.3024 has no derivation |
| Pinched cylinder, under the force | 1.8248e-5 | 1.853e-5 | series without shear; with shear there is no limit under a point |
| Hemisphere with hole, under the force | 0.0936 | 0.093, 0.0940 | the only one with a computation behind it; 0.0924 belongs to the ball without a hole |
| Twisted strip, end | 5.424e-3, 1.754e-3 | within 0.5 % | the first published ones |

Sources: Krysl and Chen 2022 (doi 10.1007/s11831-022-09798-5), arXiv 1906.06136,
arXiv 2612.19918. The papers of 1985 were not at hand; that of the triangle (2003)
was read.
