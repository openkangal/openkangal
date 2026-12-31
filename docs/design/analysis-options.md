# Options of structural analysis

What every command of the Analysis workbench accepts, offers and remembers. The document itself: [analysis-document.md](analysis-document.md).
The physics: [fe-conditions.md](fe-conditions.md), [mesh-sizing.md](mesh-sizing.md),
[error-estimate.md](error-estimate.md).

## Rules

- **The simple case stays short.** Clamp, a pressure, Compute:
  the same clicks as before. Further rows stand below the usual ones, or under More.
- **Selection before or after.** Faces selected in the part fill the box; an
  empty box waits; a second click takes a face out; a wrong face is refused
  with the reason, the rest stays.
- **Usual values are not written.** A setting left alone is absent from the
  file.
- **Everything typed is read back**: Definition opens the dialog that made the
  item with every row as it was left.
- **What cannot be computed says why** before anything is meshed.
- Dialogs start from the usual values each time; none remembers those of the
  last use. The case that was used last stays the current one.

## The commands

"Again" is Definition or a double-click in the tree.

| Command | Takes | Options and usual values | Again | Particular to it |
|---|---|---|---|---|
| New Analysis | the active part, or one of the open ones | the part | Analysed Part | one Analysis entry for every kind of case; the part need not be saved first |
| Analysed Part | an open part | the part | is itself the edit | a lost face is named, the others stay |
| Mesh | a body from a list | size (1/16 of the longest side), sag (0.16 of the size), order. Fineness (medium) sets size, circle and growth together. More: smallest size (1/8), elements around a circle (8), growth (1.5), elements across walls (off), details left out (none); Proposed values; From the smallest features; For this kind of study; Make Mesh | yes | sizes proposed from the part, also from its thinnest wall and smallest radius; about how many elements, before a mesh is made; stability of the proposal said in words |
| Local Mesh Size | faces and edges | size (half of the mesh), or elements along each edge with ratio and place of the short ones | yes | one command for faces and edges |
| Mesh Size in a Region | a click on a corner, edge or face, or typed values | ball, box (turned when wanted), cylinder, another body and so far beyond it; size (half of the mesh) | yes | placed by a click on the part, a cylinder about a round face; drawn while it is changed |
| Thin Layers | faces | first height (1/6 of the size), growth (1.4), number (3) | yes | thinner where they do not fit, and says so |
| Make Mesh | a case | nothing: makes and shows the mesh | nothing stored | no restraint or load needed; a failure names the face and shows it |
| Mesh Quality | a case | verdict, counts, colours by size or measure with histogram, limits of one's own, worst elements zoomed to, mesher's notes, only doubtful ones, section | the limits that were changed | shows the mesh that Compute uses, never another one; a study on a mesh of its own is refused |
| Analysis Material | the library, or as in the part | - | yes | taken from the part without asking |
| Static | name | copy from a case; refinement (off; 5 %, at most 4 meshes) | yes | copying, linked studies |
| Natural Frequencies | name | modes (10), copy restraints | yes | a free part is computed, its rigid motions left out |
| Load Combination | static or combined cases on one mesh | a factor for each (1), 0 leaves out | yes | becomes out of date with its cases |
| Clamp | faces, edges, corners | none: complete, it holds everything | yes | - |
| Surface Slider | faces | none: complete; on a flat face a plane of symmetry | yes | - |
| Displacement | faces, edges, corners | axes of the part or of the first face; each direction free or held, by how much (held, 0); or from a point: six motions free, held, driven or elastic | yes | one command for hinge, guide, roller and a given motion |
| Elastic Support | faces | stiffness off the face (100 N/mm³) and along it (0) | yes | - |
| Pressure | faces | MPa, or the total force square to the faces | yes | the total force |
| Distributed Force | faces | X, Y, Z in N | yes | - |
| Force and Moment | faces | force, moment; at the middle of the faces or a point; axes of the part, of the first face or turned; keeps its direction or turns along |
| Pair of Forces | faces | N that pulls two sides together | yes | one command for a remote force and for a moment alone |
| Bearing Load | one cylinder | X, Y, Z in N; the part along the axis does not count | yes | says why a flat face cannot take it |
| Liquid Pressure | faces | density (1000), height of the surface, up (Z) | yes | - |
| Acceleration | nothing | own weight filled in; X, Y, Z in m/s² | yes | no face asked for; a button for the weight |
| Rotation | a round face, or nothing | speed, gain of speed, axis along X, Y or Z through a point | yes | - |
| Temperature Change | nothing | K (0, which warns) | yes | - |
| Compute | all cases, or one | lists what is missing and doubtful | - | cases that are up to date are not computed again; Cancel; runs beside the window |
| Results | a case | picture, amplification, labels by click; More: extremes, range of colours, section, movement | nothing stored | the deformed part replaces the body at once; values hidden when out of date |
| Sensor | a value of a case | one of the list | no: delete and make another (S) | shown in the tree only while up to date |
| Report | all cases, or one | pictures | - | one file without links, the same from the window, an agent and the browser |
| Definition | what is selected in the tree | - | - | the same command for every item |

## Restraints

All of them give prescribed displacements or springs at the nodes of the faces.
**Displacement** along the first face takes, on a cylinder or cone, radial,
tangential and axial at each node, not one direction for the face: with
tangential free the part turns about the axis. When two restraints hold the
same node in directions that contradict each other, the case is refused. The
free rigid motions are counted along the directions really held, springs
included.

**Elastic Support** has a stiffness per area, so its result does not depend on
the mesh. It counts in frequency cases and in the wheel cases that list it; a study
that cannot take one names it.

**Only presses.** A choice of Surface Slider and Elastic Support (`Restraint::Resting`): the
faces lift off where they are pulled. Static and nonlinear studies count it
([fe-conditions](fe-conditions.md), "Supports that only press"); all others are solved at
once and refuse it, in the dialog when they are chosen there. A sum of cases with such a
support, or with connections that open, says that it is not exact.

### Half and quarter models

**Half Model** (`commands/symmetry.rs`) gives the flat faces of a cut what the other half would do,
one restraint for each plane in every study that takes it. When the loads of the other half are
the mirror image, no point leaves the plane: a Surface Slider. When they are the mirror
image turned round, none moves along it: a Displacement along the face with the normal free. Any load of a
linear study is half of the one plus half of the other, `F = (F + F')/2 + (F - F')/2`. The part is
cut in the design. Forces, mass and energy are told for the part as drawn; the dialog says so, and that
natural motions and buckling of one sort miss those of the other.

### From a point

**Displacement** can hold its faces from one point, on them or away from them (`Restraint::Point`,
`conditions/point_hold.rs`), and a **Force and Moment** acts at one. Both take directions: those of the
part, of the first face (for a plane, a cylinder or a cone, its normal or axis is the third) or of the part turned about
X, then Y, then Z. A face says other directions from place to place for a displacement, but one set for a
point: a point on the axis has no radial direction.

The engine knows it as a joint to the ground (`point_holds.rs`; `JointKind::Connector` with an empty second
end), behind the joints of the connections; its force is the reaction of the restraint. Along and about
the three directions each motion is free, held, driven or elastic. The faces are linked to the point in one of two ways:

* **They stay free to deform** (usual): the mean motion of the faces, weighted by area, is held. The
  reaction spreads as an even traction and one that turns, so a round shaft twisted by its end has the
  shear of the textbook up to that end. All six held this way do not clamp the face: it may bulge.
* **They move as one stiff piece**: for a thing outside that is stiffer than the part. The stress at
  the rim of the faces grows with every finer mesh and is no result.

"Within this distance" takes the part of the faces beside the line through the point along the third direction, as
the head of a bolt does. Refused by name: a point farther away than 100 times the size of its faces (the rows
of the equations then differ too much), faces of several bodies, edges, faces whose nodes lie on one
line. Static, nonlinear, frequency and response studies know it; the response of one support that moves
alone, impact, motion over time, walls, bars and the adjoint do not and say so. With large displacements the
directions stay in space, and the stiff link is refused by the engine.

**Edges and corners.** Clamp and Displacement also stand on them (`Support::edge`; a name of three faces or more is a corner). The mesh has
sets for faces only, so the nodes of an edge are those both of its faces have (`narrow.rs`), and where the two faces share several edges the
ones nearer to this one. A clamped edge is a hinge, which the check before meshing counts like the other free motions. There is no slider and
no elastic support on them: both need a face with a normal and an area. The stress beside them has no limit under refinement, and the tool help
says so. A thin part is computed as the middle of its walls, which has no edge of the solid: there the engine refuses them and names the face to
take instead.

## Loads

Loads are integrated over the elements, not lumped, so an even pressure gives an
even stress on every mesh. **Force and Moment** spreads its force over the faces
so that force and moment about the point are exact and the faces stay free to
deform. **Bearing Load** presses with a cosine over the half that the force
points at. **Liquid Pressure** falls to nothing at the surface and does not
pull above it. The loads of the mass need the density of the material, heat its
expansion; what is missing is listed with the other gaps, or warned of.

**Edges and corners.** Distributed Force and Force and Moment also stand on them,
not together with faces in one load: a force has no share between a length and an
area. Along edges it is spread by length, over corners evenly; the moment comes as
forces that turn about the point (`kangal-analysis/src/structure/edges.rs`). Walls,
bars and the search by adjoint refuse such a load by name.

**Directed Pressure** acts along one direction whatever way the faces look, on
their whole area or on the area seen along it, then only on faces that look
against it.

**A force that turns along** (`follows` of Force and Moment) counts only where displacements are large
([nonlinear](nonlinear.md), "Forces that turn along").

**Pair of Forces** is two even forces against each other on the line between the middles of the first face
and of the others (`force_pair.rs`): nothing of it reaches the supports. With large displacements both keep
their direction, so they no longer lie on one line once the part has turned far.

**Masses and free parts:** [carried-masses.md](carried-masses.md),
[free-parts.md](free-parts.md). They stand below Loads and push nothing.

**One table.** All Connections and Loads (`commands/all_items.rs`) shows every connection, restraint and
load, those switched off too. It holds nothing of its own. The filter takes a text with `*` or the name of a face
group, and what is filtered out loses its mark. The rows below the table are those the marked items
share; the ones that differ are named, and only what is written changes.

**Switched off.** A restraint or load switched off moves to lists of its own
(`Study::off`, `kangal-model/src/analysis/off.rs`). Whatever reads a study to compute,
compare or report sees those that count, so it needs no rule of its own, and the
state of the solution is that of a study without them. What another study gave to
it is kept beside it and comes back unless that study is gone.

## Mesh

The numbers under More reach the mesher as they are. A mesh with settings it
could not fully follow (a wall with fewer elements across than wanted, because
of the smallest size) says so in Mesh Quality. The mesh is shared by the cases on
it. A refined case makes its own finer ones from it and therefore cannot go
into a combined case.

**One mesh.** Make Mesh, Mesh Quality and Compute share the mesh. It is kept
until something it is made from changes: the part, the mesh settings, or a
local size. Loads and restraints do not count.

**Fineness** sets the usual values together: the size to 2, 1.4, 1, 0.7 or 0.5
of the proposed one, 6, 8, 8, 12 or 16 elements around a circle, a growth of
1.8 to 1.3. Choosing it lets typed values go; a value typed afterwards counts
before it. **From the smallest features** measures the thinnest wall and the
smallest radius: two elements across the wall, a twelfth of a circle at the
radius, and a size of at most four times the wall that grows until about
60 000 elements are enough. **For this kind of study** takes what suits the
current study and says why (`mesh_for_study.rs`): parabolic elements and two
across the walls where parts bend; linear ones of even size for a blow, whose
steps go with the shortest edge; six parabolic elements along the shortest wave
where the part is shaken up to a known frequency (the speed is then wrong by
0.08 %), the wave being the one that bends the thinnest wall or sound along a
bar; the usual mesh for heat and flow. It is a proposal: nothing is changed
before OK, and never by itself.

All bodies of a study have elements of one order, for the fields hold one kind
(`mesh_of_body`).

**Refinement.** Off by default. The error is estimated from the jump between
the stress of the elements and a smoothed one; elements get a new size so that
the error is spread evenly, until the target is reached or the meshes are used
up. Each mesh is listed in Results with elements, error, displacement and
stress; a row under the list and the report put the error wished beside the one reached
(`wished_error.rs`), and the remarks say why it ended before. A sharp inner corner has no finite stress: there the error falls while
the largest stress grows, which the list shows, a chart draws and a sentence says
(docs/design/solution-quality.md, "Has it settled?").

Several bodies are refined together (`structure/refined.rs`): the error is that
of all of them, and `plan_parts` spreads it over their elements with one rule,
so a body that carries little keeps its coarse mesh. How well the two sides of
a connection fit is not in the estimate.

Static, Nonlinear Static, Natural Frequencies, Buckling and both studies of
heat refine. One loop serves them all (`kangal-analysis/src/finer.rs`): a study
is a closure that computes on given meshes and says how wrong each element is
and which values have to stand still. The static case brings its own closure;
for the others `engines/finer.rs` calls the engine as it is, mesh after mesh,
and then `OnMesh::judge`. The meshes of several bodies are put in place of
those of the plan while it runs (`BodyMeshes::put_instead`), and a study that
takes temperatures from a refined study of heat gets the meshes that one ended
with, also in another process.

| Row | Meaning |
|---|---|
| Error to reach | of the energy norm, all bodies together |
| Change allowed in the result | from one mesh to the next; 0: not looked at. An error that is small already is halved until the value stands |
| Meshes at most, Nodes at most | the mesh with too many nodes is not computed, and Results says how many it would have |
| Larger elements where nothing happens | up to 8 times the size of the mesh, 3 when the refinement is switched on, 1: never; at most twice per mesh and a fifth of the diagonal of the body; small places keep their sizes. A study saved without it never gets larger ones |

| Study | Its error | Must stand still |
|---|---|---|
| Static | of the stress | the largest displacement, or the largest stress when chosen |
| Nonlinear Static | of the strain, in the last state and the one that moves farthest | the same, and how far the loads came |
| Natural Frequencies | of the shapes, each counting alike | every frequency asked for |
| Buckling | the same | the lowest factor above zero |
| Heat | of the flux; over time at up to eight moments together | highest and lowest temperature against the difference between them, and the heat of each load against the largest |

A mesh is planned for 0.95 of the error it is to have. From the third mesh on
a round that takes away less than a tenth of the error is the last one.

A nonlinear case that goes by load steps, and studies computed in rounds with
each other, refuse a refinement by name: the error is told of loads that grow
alike, and what comes back is compared node by node.

What each mesh gave is kept with the solution (`Solution::rounds`; a static
case has its own list). When it ends before the wish is met, a remark says why
and what error is left. The mathematics is in
[error-estimate.md](error-estimate.md), "Shapes and states".

Fields and waves refine too, with the same loop but without an error in percent:
[electro.md](electro.md), "A mesh that refines itself". Their rows are the change allowed,
meshes at most and nodes at most.

Not there: a value at a chosen place as the one that must stand still; sizes
that follow the slope from an Adjoint study; the prebuckling stress in the
error of a buckling case (its factor is watched instead). An Adjoint study
refuses a study that refines, because it follows one mesh.

## Results

| Value | Notes |
|---|---|
| von Mises, principal stresses, largest less smallest | on the skin or a section |
| stress components | along the part's axes |
| safety factor | yield strength over von Mises; absent without a yield strength |
| displacement and components, deformed mesh | |
| estimated error, strain energy | not of a combined case: they do not add up |
| reactions | force and moment of each restraint about the middle of its faces, and their sum against the loads; on an edge two restraints share each has what is along the directions it holds, on solids, slices, walls and bars alike (`reactions.rs`) |

A combined case adds stresses component by component and then works out von
Mises; adding von Mises values would be wrong.

Pictures, points and paths that stay, components in the axes of a face, peaks,
two cases side by side, tables as files and the report are in
[analysis-results-kept.md](analysis-results-kept.md).

How the values ran over earlier computations: the same note, "Over the
computations".

Open: components in an axis system of the part (S).

## Units

Units are those of the rows (MPa, N, N·m, m/s²); each quantity has a kind of its own in
the document.

## Checks

`crates/kangal-analysis/tests/conditions.rs` holds each condition against statics or
a closed form: a stretched bar, a bar on a soft bed, moments about the origin for
a remote force, the triangle of water pressure, weight and turning of a bracket,
free and hindered expansion, falling error under refinement, the area of a
section. `kangal-verify` has the hanging bar, the spinning disc and the heated bar
as solved problems. `crates/kangal-commands/tests/analysis/session_conditions_tests.rs`
does the same from the dialogs on a bracket with a fillet and two holes.

## Not built

- Hexahedra; a region of mesh size that follows the part; a sag of its own for a local
  size; elements of another order in single bodies.
- A stiff link for a force at a point (it would stiffen the part whether the load acts or not); faces
  that all move alike along one direction with that motion free; a pair of forces that follows its two sides.
- A support that only presses (contact
  between bodies is a connection).
- A range of frequencies to search in.
- The largest of several cases, point by point.
- A choice of the solver and a limit of memory.
- Editing a sensor (delete it and make another), a sensor at a point or of a reaction.
