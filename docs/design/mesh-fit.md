# From a mesh: datums, place, section, deviation, free-form shapes

- **Code:** `crates/kangal-mesh/src/fit/` (regions, shapes, ways), `crates/kangal-mesh/src/best_fit/` (the
  motion onto a body), `crates/kangal-mesh/src/section/` (cut, lines and arcs),
  `crates/kangal-voxel/src/triangle_tree.rs` (nearest triangle, inside or outside), `crates/kangal-model/src/mesh_tools/`
  (datums, align, best fit, section, deviation, free-form shapes, bare points), `crates/kangal-cmd-texture/src/commands/from_mesh/` (Fit to Mesh, Align Mesh, Mesh
  Deviation, Patch from Mesh, Curve on Mesh, Pull to Mesh).
- **Tests:** beside the code, and `crates/kangal-commands/tests/texture/session_from_mesh_tests.rs` with a noisy, open scan and
  `session_free_mesh_tests.rs` with a dome.
- **The way before it:** [voxel-grid.md](voxel-grid.md), *From a mesh*, makes a closed body of a scan.

A mesh has no faces to name. What later features rest on is therefore made once from it and then keeps its own place.

## Fit

One click gives a region, never a triangle number:

1. A patch of 40 triangles around the click, over no sharp edge, gives a first shape: the axis from the directions of the mesh
   (all square to it, for a cone all at one angle), the centre from where they meet.
2. The region becomes all triangles that hang together with the click, lie within the distance tolerance of the shape and look
   its way within the angle tolerance.
3. The shape is fitted to the corners of the region by least squares of the true distance, weighted by area; back to 2 until
   the region stays.

The same is tried from patches of 160, 640, 2560 and 10 240 triangles, because a small patch of a noisy cylinder tells little
of its axis and a large one may reach over a round. The largest region wins. *Automatic* takes the simplest shape (plane,
cylinder, sphere, cone) that covers at least 85 % of the largest region.

- **Noise.** The median distance of a point from the middle of its neighbours gives the scatter. The distance tolerance is five
  times that, at least 0.0002 of the size. The directions of noisy facets are averaged with those within 60 degrees of
  them, six times; a clean mesh keeps its own.
- **Gaps.** Points on open edges that lie no farther apart than an open edge is long (median) count as neighbours, so a region
  goes over the torn seams of a scan.
- **Datums** are `Explicit` planes, lines and points without a link: no new kind of feature and no change of the format. They
  do not follow the mesh by themselves; Align moves them with it.

The deviation shown is that of the region, so it cannot exceed the tolerance. A wrong shape shows in a large mean and a small
area.

## Align

Three datums in order. The first is turned exactly along its axis, the second as near to its own as that allows. Then each
fixes what is left of the place (a second datum within 5 degrees of the first gives no turn and is refused: fitted directions
are up to 0.002 rad off, which would turn the mesh by chance): a plane along its normal, a line the two directions across it, a point all three. The points of
the imported mesh themselves are moved, with the datums beside it in its geometrical set, in one undo step. What is made from
the mesh follows. A mesh made in the part cannot be moved; its source can.

### Best fit

*Laid on a body* needs no datums. 10 000 places spread evenly over the mesh look for the nearest place of the body (its exact
faces); all move towards the planes there by a small turn and shift, found by least squares of six numbers, and again until
they rest. What does not count: a place whose direction differs by more than 60 degrees (the other side of a wall), one beside
an open border, one farther than typed, one whose nearest place is not on the faces picked.

- **Foreign points.** Of the places sorted by distance the first `j` count, where `root(mean square of the first j) / (j/n)^3`
  is least, at least a third. So a table under the part does not pull; a box with a sixth of foreign points comes back within
  0.01 mm. It can be switched off.
- **Start.** Without picks the middles and main directions are laid on each other in all ways that are no mirror: four, or 24
  where the body extends alike along two of them. Each goes ten rounds with 2000 places, the best go on. Ends that fit within
  10 % as well but lie elsewhere (a part with two like ends) are kept: the dialog tells how many and shows the next. Else the
  search begins where the mesh lies, or with three pairs of places or more (the turn is the eigenvector of a 4 by 4 matrix).
- **What the shape does not hold.** Motions whose stiffness is below a thousandth of the stiffest are left out of the step and
  told: a tube turns and slides.
- A fit over all shares out the wear of one side. *Fit on these faces only* takes the good ones.

## Patch

The region is all that hangs together with the clicks over no edge sharper than typed, turns no more than typed from the mean
direction of the clicks, and lies no farther than typed. The patch through its points is that of
[surface-fitting.md](surface-fitting.md#9-scattered-points-fit_scatter). It is a rectangle a little larger than the region: past
the region it is a guess, to be trimmed with Split. It is kept as a dead `Surface.n` (`DatumShape`) and does not follow the mesh.

## Curve

*The shortest way*: along the edges of the mesh, then every point moves to the middle of its neighbours and back onto the mesh,
with few points first (every eighth of the way) and all last. On a ball it becomes a great circle. *One smooth curve*: a spline
through the places, its points put on the mesh. Both are fitted with few knots within half the tolerance, and the largest
distance from the mesh is told. Kept as a dead `Curve.n`.

## Pull

A face that lies near the mesh becomes a surface of its own (a trimmed face is rebuilt whole, a rational one fitted without
weights), gets spans enough, and its control points move ([surface-fitting.md](surface-fitting.md#9-scattered-points-fit_scatter)).
The border keeps nothing, its place, its tangent planes or its curvature. The face it was made from stays.

## Bare points

1. More than 300 000 points are thinned by cubes; the point nearest to the middle of a cube stays, so they are true points.
2. The plane of each point's 12 neighbours gives its direction. Directions are turned to one side from point to point over the
   least bends first, from the highest point, which looks up. A file with directions says the side itself.
3. Each point stands for the area `pi r^2 / 12.5`, `r` the distance of its twelfth neighbour. As triangles of that area the
   points go round what they enclose, and the winding number parts inside from outside, also with gaps between them.
4. A lattice as wide as the points lie apart, only about the points, gets a corner in every cell the surface goes through. Each
   corner then moves onto the quadric through its 24 nearest points, twice. A plane there would lie outside a round skin.
5. Triangles farther than 1.6 distances from all points are dropped, so a cloud seen from one side stays open.

2000 points of a ball of radius 20 with noise 0.02 give a closed mesh whose corners lie less than half the noise off. Edges come
out rounded by about one distance between points.

## Section

Intersection takes a mesh on one side and a plane or planar face on the other. Points in the plane count as above it, so a cut
through corners or along a flat face gives one closed chain. Chains whose ends lie beside each other are joined.

Through a chain go as few lines and arcs as the tolerance allows (four times the noise, at least 0.0001 of the size): from each
end the longest line or arc that fits, an arc only when it goes 1.3 times as far; then every break moves to where the pieces on
both sides fit best. A chain round enough is one circle. Chains shorter than eight tolerances are dropped.

## Deviation

Measured at every point of the mesh: the nearest triangle of a fine tessellation finds the faces that may be nearest, and the
distance is that to their exact surfaces. Inside or outside comes from the winding number, for an open surface from its normal.
Mean and share go by area. It is a picture while the dialog is open; nothing is stored.

## Open

- A region is grown from the click, not painted or boxed in.
- The section of a free-form scan is a chain of arcs, not one spline.
- The deviation goes from the mesh to the body only: a face the scan never saw is not reported.
- A patch has no drawn borders: a region that turns by more than 60 degrees needs two, and they meet by Blend or Match only.
- A curve does not run along an edge of the scan by itself.
- A hole is still closed flat; one that follows the slope of its rim is not made.
- Colours of points and corners are not read.
- One net of patches over a whole scan is not made.
