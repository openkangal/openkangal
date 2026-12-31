# Design note: Improve Shape

A kind of study that moves chosen faces step by step along the changes of a
result with the shape ([adjoint.md](adjoint.md)), and puts the body that comes
out into the part. It needs no dimension that describes the faces. How the kind
is described: [../patterns/study-kinds.md](../patterns/study-kinds.md).

## Use

The body is held and loaded on faces as in a static case. **Moving Faces**, the
load of [even-out-stress.md](even-out-stress.md), says which faces may move.
Wanted is either the result as small as it gets within a mass, or the least mass
with the result at most as given. **Shape into Part** adds one feature to the
part, which can be switched off, edited or deleted.

## Method (`kangal_analysis::adjoint::reshape`)

* Each corner of the mesh on the faces has one number, its way along the normal
  of the face it was on. On a rim between two faces it has one for each, along
  directions of which each moves one face only.
* The change with these numbers is that of the adjoint on the mesh of the last
  step. It is spread over the hump `(1 - (d/r)²)²` and so is the movement: the
  same mean, once back and once forth, so the way is still downhill and no mesh
  shows (M. Hojjat, E. Stavropoulou, K.-U. Bletzinger, "The Vertex Morphing
  method for node-based shape optimization", CMAME 268 (2014)).
* The step goes down the goal along the limit (J. B. Rosen, "The gradient
  projection method for nonlinear programming", J. SIAM 8 (1960)), with a part
  back to the limit where it is passed. A step that passes it is corrected once.
* Where the result is to become smaller only the first step is such a one. The
  steepest way flattens the place with the largest stress until its neighbours have
  as much, and then goes to and fro between them. The later steps use what the
  changes of the ones before showed (limited BFGS, J. Nocedal, Math. Comp. 35
  (1980)), along the limit. When that leads nowhere it begins afresh once.
* The mesh goes along by Laplace's equation: corners inside follow, corners of
  flat faces that stay slide in them, middle nodes stay in the middle. An
  element that would keep less than 15 % of its volume ends the step.
* Every step is computed anew and kept only when the goal is better and the
  limit holds within 0.1 %, else tried at 0.4 of the size. The first step is a
  quarter of an element, the largest 0.6.
* The largest stress jumps from node to node, so where it is to become smaller the
  steps are judged by the mean of the highest stresses that is followed. Of all kept
  shapes the one with the lowest largest stress is given. Where the stress is the
  limit it is the largest one that has to hold.

## What holds

* Faces that are held or loaded never move. Where a moving face meets one that
  stays smoothly or in a hollow the movement fades out (`MovingSurface`).
* The least wall: from every corner a line square to the face to the other
  side, and the same outwards for a gap. The room there is, less the wall, is
  how far it may go; half of it where the other side may move too.

## Into the part

The way of the faces is read at each voxel from the nearest place of the faces
as they were (`forms/improve/grid.rs`), and the change of the distance is kept as
a field, as for Even Out Stress: the feature is `in0 + grid0`, all other faces
stay exact.

## Limits

* One body, forces and pressures on faces, clamped or guided.
* The mesh is not made anew. For a large change put the shape into the part and
  begin again there.
* It finds the nearest best shape.
* Way and distance are the same only as long as the way changes little from
  place to place: with a smooth radius below the way the body in the part
  differs from the one computed. Check it in a static case.

## How much it finds

The round hole of the test, in a strip 28 wide pulled with 100 MPa, 2 mm to go. By a
plane computation of the same steps written apart, largest stress in MPa from 334:

| Steps | steepest, judged by the largest node | mean, steepest | mean, learnt |
|---|---|---|---|
| 14 | 273, ended after 9 | 271 to 272 | 249 to 260 |
| 25 | | | 219 to 236 |
| 40 | | 256 to 259 | 197 to 204 |

The ellipse of the same area that is 2 mm longer at each end has 205. So a stress
takes 30 to 40 steps.

## Tests

`kangal-analysis/tests/adjoint_depth.rs`: a hole in a pulled strip whose stress falls
at the same volume, a bent bar that gets lighter and stays as stiff, the least
wall. `forms/improve/{asked,grid}.rs`. In the window, then into the part and back:
`crates/kangal-commands/tests/analysis/session_improve_tests.rs`.
