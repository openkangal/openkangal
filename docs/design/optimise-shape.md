# Design note: Optimise Shape

Optimise Shape takes away the material of a body its loads do not need, and puts
the shape that is left into the part. Optimise Heat Path does the same for heat
that has to get out. The method:
[topology-optimisation.md](topology-optimisation.md); from densities to a body:
[geometry-from-results.md](geometry-from-results.md). How the kind is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md).

## Use

The body of the analysis is the design space. It is held and loaded on faces as
in a static case; Compute gives the shape as a picture with displacements and
stresses for each load case; **Shape into Part** adds it to the part.

## Decisions

* **Loads act as in a static case.** Each is worked out on the mesh of the part
  (`placed_loads`) and carried to the nodes of the grid near its faces, spread
  over one and a half elements. A turning field over these nodes puts right what
  this turns, so sum and moment stay exact (`Space::force`).
* **Supports** hold grid nodes along X, Y and Z only. A clamp works on any face,
  a slider on faces square to an axis, a bearing about an axis along X, Y or Z.
  Others are refused with the reason before the mesh is made. One layer of nodes
  stands for a face along an axis; oblique faces get no gaps.
* **Material stays** under loads and supports, at least a layer of voxels, and
  where Keep Material says so.
* **Load cases.** Together, or each load a case of its own. Each then counts the
  same: its weight is that of the largest over its own work on the full body.
* **Four aims.** The stiffest for a volume; the lightest that is so many times
  as soft as the full body, which needs no number the user does not know; the
  lightest under a stress, which often uses all rounds, and the row says that it
  is less sure; the highest natural frequencies for a volume.
* **Its own mass** (`placed_actions`). Acceleration and Rotation pull at what is
  left of the material and at Carried Masses. A load case with nothing but that is
  refused unless something is marked to stay: no part at all would be best.
* **Natural frequencies** need a Carried Mass or Keep Material for the same reason.
  Loads do not count. A Carried Mass is spread over its faces; one with a place of
  its own or moments of inertia is refused, as they would be lost.
* **Copies** along an axis change the voxel a little, so that each copy has a whole
  number of them (`Made::cell`). Copies about an axis go about the middle of the
  body. With copies the grid stands close about the body (`Made::bounds`); else about
  the box of its distance, which is some of its size larger.
* **Voxels.** About 60 000 in the box when no size is given, at least four across
  its thinnest side, at most two million.
* **The verdict** is that of `Outcome::quality`, and of the finished body computed
  once more on the same voxels: smoothing that costs more than a tenth, a stress
  that is passed, pieces that hang on nothing.
* **Into the part.** The solution keeps the surface as a stored grid of distances
  (`FormValues::body`). The feature is `grid0 ∩ in0`, with `in0` the body of the
  part: outer faces and bores are exact. It says which study it came from
  (`GridOrigin`). The workspace adds it (`workspace_given_feature.rs`); undo works
  from either document.

## Heat

**Optimise Heat Path** (`forms/heat_path`) has the same room, shape and way into the
part. Faces with a temperature are cold, all with the same one; Heat Flow and Heat
Flux come in through faces, spread over the grid like a force along X; a Heat
Source is spread over the whole room, whatever stays of it. The mean temperature
where heat comes in, each place counted by its heat, is made least. Films and
radiation are not taken, as their faces move with the shape; materials that conduct
by direction are refused.

## Limits

* One body. Parts only: a shape worked out in a product stays in the analysis.
* No warming: it changes with the shape.
* The greatest thickness takes the outside of the body for empty. Half a part cut
  at its plane of symmetry would be judged as if it ended there.
* Heat: one temperature, conductivity at room temperature, steady.
* The part has changed once the shape is in it, so the case is out of date then.
* Stresses are those of voxels. Compute the finished part in a static case.
* The densities of single rounds are not shown while it runs; Results has the
  curve of the rounds.

## Tests

`kangal-generate` `space.rs` (sum and moment of carried loads), `kangal-analysis`
`structure/on_grid.rs` (what can be held), `forms/shape/{asked,made}.rs` (settings),
`commands/shape_to_part.rs` (the expression), and in the window
`crates/kangal-commands/tests/analysis/session_shape_tests.rs`: a pulled bar against
its elongation by hand, then into the part and back; a mass on a beam; heat along a
bar.
