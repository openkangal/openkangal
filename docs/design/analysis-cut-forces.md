# Force and moment through a cut

Pull, shear, bending and torque in a section of a solved part, as numbers and as
curves along it. An option of Values along a Path, not a command of its own: the
path says where the planes stand and which way they look, and it is kept, opened
again and put into the report like any other. Results tells the same for the plane
that cuts its picture open.

| What | Where |
|---|---|
| Sum of the stress over a plane, pieces of a cut | `kangal-post`: `sums.rs`, `pieces.rs` |
| One body with its solution, cut in many places | `kangal-analysis/src/cut_forces.rs` |
| Sum of the forces at the nodes | `kangal-analysis/src/cut_nodes.rs`, `kangal-fe/src/node_forces.rs` |
| Cuts along a path, tables, charts, words | `kangal-cmd-analysis/src/cut_forces.rs` |
| Balance with the restraints | `kangal-cmd-analysis/src/cut_forces/held.rs` |
| Rows of the dialog | `kangal-cmd-analysis/src/commands/results/cuts.rs` |
| What is kept | `kangal-model/src/analysis/kept.rs`, `Cuts` |

## Method

Told is what the material ahead on the path does to the material behind; the normal
n of the plane looks along the path, so a positive pull is tension.

### Forces at the nodes

An element e pushes with `f_a = ∫ B_aᵀ σ dV` at its node a. In every element these
forces, and their moments, add up to nothing: the shape functions add up to 1, and
a turn makes no strain. At a node those of all its elements add up to the load on it, as the
solver left it. So:

1. a node is behind the plane when it is so by more than rounding; one in the plane is in front;
2. for the elements with nodes on both sides, force = − Σ f_a over their nodes behind,
   and moment = − Σ (x_a − p) × f_a;
3. weight and turning lie between these nodes and the plane too: of each crossed
   element add its load on its nodes behind and take off what of it really lies behind
   the plane.

This holds on any mesh to the remainder of the solver. With 0.01 N/mm³ on a beam of
six cells the second step alone gives 63.889 N where 63 N hang, with the third it is 63.

An element belongs to the piece it is cut in. Where the plane runs along the
outside of a body that lies in front, the nodes in the plane stand for what is behind; when
another body ends there, that one alone is counted.

It needs what an element is made of, so it is there for linear cases and their
combinations, evenly warm or not. The stress is summed instead after yielding, creep and
large displacements, with a material that changes with the place, and with residual stress;
the window then says so.

### The stress

force = ∫ σ n dA, moment = ∫ (x − p) × σ n dA over the cut, exact for the stress as it
stands at the nodes (`result-tools.md`, "Sums"). That stress is the mean of the elements
around a node and is not in balance: on a beam 2.3 %, 5.6 % and 1.3 % off on three finer and
finer meshes. Beside the forces of the nodes it only judges the mesh: more than
5 % apart of the largest force (or of the moment over the root of the area), and a line says that the mesh is coarse for the stress.

**Directions.** Along the path the first is n. The second is, at the first cut, the
next axis of the part made square to n (Y for a path along X, Z for Y, X for Z), and
from there it is carried along: made square to the next n, never chosen anew. So the
curves of a bent path do not jump. The third is n × the second. The window tells both.

**Pieces.** A plane often meets a part more than once. The triangles of a cut that
share a corner are one piece. "Only the piece at the path" takes the one nearest to
the point of the path, over all bodies.

## Balance

The number is held against another one: when no load stands on one side of the plane, the restraints there carry all that passes through it. This is known
only in a static case, for the whole part, and not when

- a load has no face (weight, turning), or stands on both sides,
- a restraint or a connection stands on both sides: a bolt across the cut carries
  a part of the force that is not in the solids,
- another study goes in, except temperatures.

Then the columns are left out, or have a dash in that cut.

## Limits

- Largest values of a response, and mode shapes, have no stress that adds up:
  they are refused.
- After large displacements the cut is that of the part as designed.
- A load or a restraint on faces the plane goes through counts up to the nearest nodes,
  not to the plane, and so does a joint between bodies that it cuts at a slant.
- The inertia that balances a part let free counts up to the nearest nodes as well.
- The area lies in the triangles between the nodes of the cut, flat in one element.

## Checks

- A beam of six cells pulled and bent: force and moment to the remainder of the solver;
  the same under its weight at three places (`kangal-fe/src/node_forces_tests.rs`).
- A stress that is known everywhere: pull and bending to ten digits
  (`cut_forces_tests.rs`).
- Two legs under a web give two pieces with their own areas (`kangal-post/tests/cuts.rs`).
- A cantilever with a force at its end, through the commands: shear the same all along,
  bending force times distance, and both beside the restraint
  (`session_cut_forces_tests.rs`).

Source: the internal forces of a section are in every text on the strength of
materials, for instance Timoshenko and Gere, *Mechanics of Materials*.
