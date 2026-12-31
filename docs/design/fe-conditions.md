# Loads and supports in the element layer

Code: `crates/kangal-fe/src/conditions/`. Works on Tet4 and Tet10 meshes, curved
ones too. It knows meshes, nodes and faces, no documents and no names.

Units: mm, N, MPa, s, K, kg; density in kg/mm³, acceleration in mm/s²
(`NEWTON` = 1e-3 turns kg·mm/s² into N). The other parts of `kangal-fe` take any
consistent units; this module does not.

## Loads

Every load is a `LoadVector`: three forces per node, integrated with the shape
functions (4 Gauss points per direction: degree 5 in an element, 6 on a face).
Its sums are exactly the force and moment of the load, so
`LoadVector::resultant` serves the window and the balance check alike.
Vectors add with factors, for load cases and combinations.

| Load | How |
|---|---|
| gravity, acceleration, rotation | force per volume; rotation is `ω² r` outward and against the spin-up |
| pressure, traction | any function of the place; linear and hydrostatic ready made |
| force and moment on faces | traction `a + b × r` about the centre of area; exact resultant about any point, also for a remote force |
| bearing | pressure `max(0, q · e)`, `q` radial into the material; `e` by Newton steps, and where these go to and fro on coarse elements by halving its angle in, so the resultant is exact on part of a cylinder too |
| edge, point | along the curve; at a point by the shape functions of its element |
| heat | from node temperatures |

**Cut faces.** The liquid surface and the border of the pressed side of a
bearing run through elements. The face is divided and cut along the border,
exactly for straight faces and a linear field.

**Heat.** An element follows a strain one degree below its displacements. So
the temperature is fitted to that degree (mean in Tet4, linear in Tet10), for
the load and for the stress. In straight elements this leaves the load as it is
and keeps false stresses out of the result. The load is summed at the points of the
stiffness (27 in a bent element), not at the 64 of the other loads: only then do the two
cancel where a part can take the strain freely.

## Supports

`Supports` collects directions and displacements per node; several supports
may hold one node. They are made perpendicular per node; supports that
contradict each other are refused. Directions come from an `AxisSystem`
(cartesian or cylindrical). `Reduction` then makes the free movements the
unknowns (`u = enforced + Z q`). It works on any symmetric matrix with three
rows per node, so mass and geometric stiffness can use it.

Springs and foundations are stiffness terms (`Springs`). They act both ways: a
foundation also pulls.

### Supports that only press

`Rests` (`pressing.rs`) is a foundation whose springs let go. Every integration point of
the faces is a spring; it presses where the point moves out of the part's own side
(`n · u >= 0`), and only then acts, against the support and along it.

* Linear (`solve_conditions`, `Model::solve`): rounds. Solve with the springs that press,
  look at each again, until none changes. This is Newton's method on a convex energy; a
  step that overshoots is cut at the least energy on the way (the slope of the energy
  along it needs only the points), so no round comes twice. Where contacts part as well
  the whole step is taken.
* On a stiff floor the edge of what presses goes on by one spring a round. When 8 rounds
  do not settle it, the floor is first taken a million times softer, then 1e-4 and 1e-2 of
  its stiffness, then all of it, each from where the last one ended. That takes some 30
  rounds whatever the mesh. If the last 80 rounds do not settle it either, that is an error.
* Nonlinear: force and stiffness at every iteration, as for a contact.
* A spring that let go keeps 1e-12 of its stiffness; 1e-9 of a stiff floor took 3 % off
  the lift of a slender beam. In a round in which the part would fly off it keeps 1e-6.
  When these carry over a thousandth of what acts, the part is lifted off: refused.
* Directions are those of the undeformed shape. No friction.
* `kangal-analysis` gives a support that does not give way 100 times Young's modulus over
  the size of its element faces: it sinks in by a hundredth of what one element does.

Tests (`pressing_tests.rs`): a heavy beam on a bed, soft and stiff, lifted at its end leaves
it over `2 F / q - λ` with `λ = (4 E I / k b)^¼` and rises there by
`q (a⁴ + 4 λ a³ + 6 λ² a² + 6 λ³ a) / 24 E I`; a block under a force beyond the middle third
stands on `3 (l / 2 - e)`; linear, joined and nonlinear alike.

`isostatic` holds three far apart corner nodes in 3, 2 and 1 directions. That
stops the six motions and allows free expansion. The loads must balance:
its reactions show what is missing.

`free_motions` counts what supports and springs leave free, over all pieces of
the mesh; `solve_conditions` refuses anything but 0.

## Limits

- Expansion does not depend on temperature: give the mean value.
- The force under a point or edge gives a stress without limit as the mesh gets
  finer.
- In a linear mesh a coarse curve can have a chord as an element edge; then
  `edge_segments` may take it for a piece of the curve. Parabolic meshes cannot
  be mistaken.
- The number of a rigid turn is for small angles.

## Tests

`load_tests.rs` (resultants by hand), `support_tests.rs`, `solve_tests.rs`:
hanging bar, end moments, rotating ring and disc, free expansion, bar between
walls, two materials, ring on a pin, block on a foundation, three springs.
