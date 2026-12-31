# Design note: Thin Part

Parts of thin walls (sheet metal, covers, housings, welded plates) computed on
the middle of their walls. The shells, how the middle is found, and what holds
and loads mean on them: [shells-and-beams.md](shells-and-beams.md). How the kind
is described: [../patterns/study-kinds.md](../patterns/study-kinds.md).

## Use

Nothing is drawn or picked for the shells: restraints and loads stand on the
faces of the solid, as in every other case, and can be copied from a static
one. The case looks for one of three things: stresses, natural frequencies or
load factors of buckling. Its result has the picture `Wall thickness` and a
table of the walls of each body, so that what was found can be checked.

## Decisions

* **One kind, three questions.** They share restraints, loads and mesh. A
  setting says which one is asked; a setting that is not asked for does not put a
  result out of date.
* **Several bodies.** Each is meshed, held and loaded as its own shell
  (`kangal_shell::Model::append` puts them together). Where the analysis bonds
  faces, the points of one side follow the middle of the wall across, over the
  way between both middles as a stiff arm; a wall that stands with its end on
  another one hangs on it. The points of a weld need not meet. A point follows
  when the middles are nearer than 0.65 times both thicknesses. Points that are
  held, or that carry others already, are left out of the weld.
* **Walls of plies.** The walls can come from the Layup of the part instead of its
  material ([composites.md](composites.md), "A study takes over a layup"). The
  verdict on such a body is the reserve of its weakest ply, not the von Mises
  stress. What the heat since hardening leaves is computed once more without the
  loads, so that the reserve counts the loads alone; way that a restraint
  prescribes counts with the heat.
* **Connections that are not bonded** are refused with their name: contacts,
  bolts and springs need the volume mesh of a static case.
* **Forces over several bodies** are shared by the area of their faces on the
  shells. A remote or bearing load must be on one body.
* **The verdict** compares the largest von Mises stress of each body with its
  yield strength. Of buckling the first factor is told, and whether the
  material yields before it.
* **The mesh** has the size of the study's Mesh (or that of the body); its order
  does not count, the shells have one of their own.

## Walls by choice

What is found can be overruled, wall by wall, with the item Chosen Wall
(`forms/chosen_wall.rs`; it stands among the loads because it is picked on faces like
one, but it loads nothing: `Study::acting_loads`). The faces picked are one side of the
wall and lead, whatever their width. The thickness is found, read at every place, typed
or taken from a table over place; the middle lies in that of the wall as drawn, half a
thickness under the picked side, or as deep as typed.

* The points of the mesh stay in the middle of the wall as drawn, so that walls keep
  meeting; the wall that counts stands beside them (`kangal_shell::Layers::offset`).
* Read at every place takes a pad on a sheet as a thicker place of the sheet, flush on the
  picked side. The volume is still judged; typed thicknesses are not, but the notes
  name them.
* A wall chosen on a body of plies, or on one computed as a bar or a solid, is refused
  with its name.
* `Bonds between walls go over gaps up to` lets bonded bodies follow each other over a
  gap by a stiff arm. A gap inside one body stays a gap.

## Seen before the run

Make Mesh and Mesh Quality make the walls of a Thin Part study with the code of the
run (`forms/thin/seen.rs`) and show them (`commands/wall_mesh.rs`). Each element is judged
by `Midsurface::judged`:

| | look | do not run |
|---|---|---|
| Smallest angle, 3 / 4 corners | 20 / 30 deg | 5 / 10 |
| Largest angle, 3 / 4 corners | 130 / 150 deg | 170 / 175 |
| Longest over shortest side | 5 | 50 |
| Warp | 5 deg | 20 |
| Turn of the wall within the element | 15 deg | 45 |
| Shortest side over thickness | below 1 | never |

The limits are our choice, on the careful side. More faults than by all angles are
found by two other things: a body whose walls fall into pieces, and sides that end
nearer than 1.5 thicknesses to another piece. The walls are not kept: the run makes them
again.

## Walls, bars and solids in one study

The list `Bodies` says of each body what it is computed as; walls are the usual.
`kangal_analysis::thin::mixed` puts all kinds into one `kangal_shell::Model`, each
body made as its own kind makes it: walls by `several.rs`, bars as in a
[Frame study](frame-case.md), pipes with the stress of their oval bends and their inner pressure
too, solids with the mesh of the study. When all bodies
are walls nothing changes.

Joints are where the analysis bonds faces of two kinds:

| Meets | How it is joined |
|---|---|
| End of a wall on a solid | Each point of the rim moves with the mean of the solid under its part of the end, over the thickness of the wall or the width asked for. A moment arrives as a pair of forces; the solid is not stiffened |
| End of a bar on a solid, or on the side of a wall | The same over the area of its end |
| Side of a wall on a solid | The nodes of the solid follow the wall, over half its thickness |
| Side of a bar on a wall, on a solid, on the end of a wall | What lies on it follows, over the way between both middles; a stiffener follows its wall |
| End of a wall on the end of a bar | The rim follows the end of the bar |
| Solid on a solid | The nodes of the finer one follow the triangles under them |

The mean is the one of least squares: the displacement is the mean of the places
by their shares, the turn is `J⁻¹ Σ w r × u` with `J = Σ w (r² I - r rᵀ)`; by virtue
of work the forces go the other way with the same shares. What is held, follows
already or carries others is not tied again; when nothing is left the bond is
refused with its name.

* The thick side is chosen by the user, not found: what is thin depends on the
  question.
* Where the wall lies is not asked: its solid says it.
* The stress beside a joint of two kinds is that of the joint. One thickness
  away it is that of the part.
* Supports of a solid here are on faces; edges and corners are refused as for walls.

## Bends far

A switch of the study with the stresses, off as usual. On, the loads grow in steps and the
part is followed ([shells-and-beams.md](shells-and-beams.md), "Bent far"). The rows below it
are shown only where they do something: the largest step (0.2 of the loads), *Walls yield*
with the places through the thickness, *Walls only pull*. The result has the states as steps,
a table of them, the line of the loads over the displacement, the part of the loads that was
reached and the one at which it gave way. It is drawn in true size.

* A linear result whose walls move further than half their thickness says so and names the
  switch.
* A metal without a stress-strain curve yields at its yield strength and never carries more;
  one without either stays elastic, and both are told.
* Refused with the reason: bodies as bars or solids beside the walls, plies that are warmer
  or colder than when cured. Plies stay elastic; their reserve is that of the last state.
* Rows of the picture that hold for the last state alone (reserve of the plies) are on that
  step.

## Bends as they were made

*Bends of sheet metal as they were made*, off as usual. `Source::bends` finds the bends of the sheet's record on the solid
(round faces about the axis of the bend). Each counts with the wall that is left, `t1 = sqrt(R^2 + 2 t (R + K t)) - R`
(its volume stays), as a chosen wall of its own; a wall chosen by hand comes first.

With *Walls yield* every place through the thickness of a bend begins with the plastic strain the bending gave it,
`2/sqrt(3) |ln((R + y) / (R + K t))|` at the height y over its inner skin, so the stress-strain curve is entered there further on (`Walls::Hardened`: a law for each
place). A skin strained past the end of a curve that is not carried on is refused.

Not counted, and said in the notes: the stress the bending leaves behind, so a bend that is opened again may yield sooner.
Springback is told by the sheet metal check, not here. The bends of parts in an analysed product are not known.

## Limits

* A body with a thick region is refused, not computed in part. Split the region off, take it
  as a solid and bond both.
* Welds have no elements of their own and no softer zone beside them.
* A restraint on an edge or a corner is refused with its name, as in a frame case: the
  middle of a wall has no edge of the solid. The face of the end is held instead.
* A weld holds over the whole faces that lie on each other, not along a seam.
* Buckling is that of a part without faults.
* Nothing moves in time here: a blow is a study of its own ([walls-in-a-blow.md](walls-in-a-blow.md)).
* Pictures show the walls with sharp ends and without the rounds between them.

## Tests

`crates/kangal-analysis/tests/thin.rs` (formulas for beams and plates, two strips
welded flat, a strip bent far and yielding), `crates/kangal-shell` (benchmarks of shells), joints of the three
kinds: `crates/kangal-analysis/tests/mixed.rs` (a strip of three kinds in every order
against beam theory, a portal on solid feet), window:
`crates/kangal-commands/tests/analysis/session_thin_part_tests.rs`, bends: `session_thin_bends_tests.rs` beside it. Chosen walls and
the judging: `crates/kangal-midsurface/tests/chosen.rs` and `src/judged_tests.rs`.
