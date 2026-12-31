# Slices: flat and round

State: Static, Steady Heat and Heat over Time can be computed on a slice (see "In the window"). Not run yet.

A slice is a plane cut through a long body, or half the section of a body that is round about an axis. It has
far fewer unknowns than the solid. It answers only for what is the same across the slice: long bodies with loads that do not
change along them, thin plates loaded in their plane, round bodies with loads that are round.

| Place | Holds |
|---|---|
| `kangal-field/src/flat/` | `FlatMesh` (nodes, triangles, bodies, named lines), `Triangle`, `Extent`, faults, test meshes |
| `kangal-fe/src/flat/` | strength: `FlatCase`, `solve`, `FlatSolution` |
| `kangal-heat/src/flat/` | heat: `SliceModel`, `steady`, `over_time` |
| `kangal-volmesh/src/flat/` | the mesher |
| `kangal-analysis/src/slice/` | from solids to a slice and back |
| `kangal-model/src/analysis/slice.rs` | `Study::slice` in the document |
| `kangal-cmd-analysis/src/engines/sliced.rs`, `commands/study_slice.rs` | the run, the rows of the dialog |

## The mesh

Triangles with six nodes, bent sides allowed. The slice lies in the plane of `x` and `y`; of a round body `x` is the distance
from the axis and `y` the place along it. `FlatMesh::new` takes what a mesher gives: points, triangles with three corners, the
body of each, and named chains of points. `kangal_volmesh::flat::mesh` makes one from outlines in the plane: the bodies of a slice alone, or one side of the
gap of a machine with the air around its bodies. It is the only flat mesher; `surface_mesh_of` meshes the skin of a solid on
its exact faces. Its middle nodes lie on the drawn curve; those of `FlatMesh::new` at the middles of the sides. Bodies that touch share their nodes. Named lines carry holds and
loads.

`Extent` is the thickness of each body or "all the way round": it turns areas into volumes and lengths into areas, so forces
and heat are those of the whole body.

## Strength

Strains and stresses have the parts `xx yy zz xy`; `zz` is across the plane, in a round body the hoop direction.

| `Slice` | Across the plane |
|---|---|
| `FlatStress` | no stress; the strain follows from the others |
| `FlatStrain` | no strain; the force the ends need is told |
| `FlatEnds` | the strain is `e + a (x - x0) + b (y - y0)`; each of the three is given or follows from its force or moment |
| `Round` | hoop strain `u / x` |

The three motions of `FlatEnds` touch every node. They are not put among the equations: the slice is solved once more for each of
them with the same factor, and three equations are left.

**On the axis** no integration point lies, so nothing is divided by 0. Nodes there cannot move outwards; their hoop strain is the
strain outwards, which it nears.

Warmth: a strain for each kelvin, by direction. A triangle takes the best even slope through its six temperatures, since
its strains are even slopes too; what is more would show as a false stress. The solid engine does the same.

Refused in words: pieces that can still move as a whole; on a round body forces outwards given as a sum, weight across the
axis, turning about another line; missing densities; a mesh over the axis. Stresses are means over the triangles **of one body** at a
node, so the jump between two materials stays.

The result says how large a force is left at nodes that are not held, as a part of what the strains make there, beside the sums of loads and reactions.

## Heat

Materials, curves, what acts on a line, sources and the settings of a computation over time are the types of the solid engine, so
a study can hand over the same description. On a slice are possible: temperature, flow, flux, convection and radiation to
surroundings, all over time and temperature. Natural convection, moving spots and films by place are refused by name.

A steady state is computed on the six-node triangles. Over time each is cut into four with three nodes, and heat is stored at
the nodes: a sudden change then does not swing beyond its neighbours. Steps and their error are those of
[heat.md](heat.md), "Over time".

## In the window

It is no new study: the row *Bodies taken as* of a study says whole bodies or one of four slices. The plane comes from a flat face
that is clicked, the axis from a round face or an edge; both can be typed. `Study::slice` is absent for whole bodies, so older
files mean what they meant.

- **The same words.** A study on a slice is turned into the same `Structure`, loads and `HeatStructure` as one on whole bodies.
  `slice/acting.rs` puts them on lines: a line of the slice is named by the body and the face it lies on. Whatever has no meaning
  there is refused by name (springs, bolts, slanted holds, forces across the axis, contact, floating parts). Only one hold is taken
  as done: flat strain already holds the ends of a long body.
- **Cutting** (`slice/cut.rs`, the machine study uses it too): what lies above the plane is taken away by a boolean, whose history says which face each side lies
  on. A face in the plane itself is refused, since it is not clear whether the body goes on there. Flat: the middle of the length
  all bodies have in common, or beside it. Round: half the section, on the side where the bodies are.
- **What the slice does not show.** The volume of each body is compared with that of its slice; more than 1 % apart is said
  with the result: holes, keyways, a body that is not the same over its length.
- **Bodies that touch** are one in the slice, and that is said. What passes between them is summed from the stresses of the first.
- **Drawn as bodies.** A flat slice is drawn over the length of each body, a round one turned by 270 degrees in steps of 5, its
  vectors and stresses turned along. The nodes of two bodies are never shared there, so jumps stay. Results, sensors, pictures
  and the report read it like any other field.
- **From study to study** only temperatures go, to a study on the same slice with the same mesh settings: then the nodes are the
  same ones, which is checked. The strain follows the expansion of each material at the temperature of the node
  (`FlatCase::grown`).


Constant strain on bent triangles; round bar pulled; tube under pressure (Lame), round, as a ring, as a long tube with
free and with held ends; error of the energy with the fourth power of the size; bar pulled and bent at flat ends; turning
ring and full disc; hole in a wide plate (Kirsch); free and held warmth; jump between two bodies. Heat: layered wall, hollow cylinder
round and flat with its order, rod that makes heat, radiating wall, conductivity over temperature, wall warmed suddenly
(Fourier), rod that cools as one. From solids (`kangal-analysis/tests/slices.rs`): the tube of Lame with free, held and closed ends,
a pulled bar in the three flat ways with the force of its ends, warmth free and held, a turning ring, heat through a round wall
both ways and over time.

## Not built

- Triangles with a law of plasticity, large displacements, contact between lines, springs, holds along a slanted line.
- Loads on a round body that go round as waves (bending, torque).
- Four-cornered elements. Stuff that keeps its volume (Poisson's ratio near 0.5) is not treated apart; in flat strain, on flat
  ends and round the triangles get stiffer towards it.
- A measure of the error of the stresses; contacts, rods and radiation between faces in heat.
- Loads and holds on edges and corners; materials with directions of strength; the axes of a round conductivity other than
  that of the slice; the temperature of the place in the stiffness; finer meshes by the error; nonlinear studies.
- Electric and magnetic fields on a slice, the open outside of a round field, values per length of a line, the ends of a wave guide.
- A result of a slice handed to a study on whole bodies.
- The machine study shares the mesher and the mesh; its elements stay its own, since sectors, magnets and the ring without elements
  are found nowhere else.
