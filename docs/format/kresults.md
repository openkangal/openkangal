# The `.kresults` file format

Specification of the results file OpenKangal writes beside an analysis,
**version 1**. Code: `crates/kangal-model/src/analysis_results.rs`.

## 1. What it is for

`Bracket.kresults` beside `Bracket.kanalysis` holds the fields of its
solutions, so that the pictures are there after a reopen without another
computation. It is a cache: the analysis is complete without it.

- Only a file that names the document and whose checksum fits is used.
- The fields of a study are used only for a solution with the same `stamp`
  that is itself up to date ([kanalysis.md](kanalysis.md) §3). Fields of an
  older state are never shown as current.
- A file that is missing, cut short, changed, of another version or of another
  document means "not computed". It MUST NOT be an error when the document
  opens.
- A writer MUST write a temporary file and rename it, so that a reader finds
  the old file or the new one, not a part of one.

It is not meant for exchange: the values are 32-bit. The exact extremes are in
the document.

## 2. Layout

Little endian throughout.

| Bytes | What |
|---|---|
| 8 | `KANRESLT` |
| 4 | version, unsigned: 1 |
| 4 | length of the header in bytes, unsigned |
| … | the header: a JSON object, UTF-8 |
| … | the arrays, in the order of section 4 |
| 8 | checksum of everything before it (section 5) |

## 3. The header

| Member | What |
|---|---|
| `document` | the permanent `id` of the analysis |
| `meshes` | per surface mesh: `nodes`, `triangles` (counts), `parabolic` (its triangles are cut from six-node faces, four per face), and optionally `faces`: which face of the solid the triangles lie on, as runs `[face, count]` in the order of the triangles. A file without it can be shown, but not face by face |
| `studies` | per study: `study` (its id), `stamp`, `mesh` (index into `meshes`), `steps` |
| `solids` | optional: the volume meshes (section 6), each with `of`, `stamp`, `form` and its length in `bytes` |

A study has **steps**: one for a static case, one per mode for a frequency
case, one per kept moment of a study over time, one per kept state of a
nonlinear case, one per kept height of a printed part. A step has `at` (Hz for a mode,
s for a moment, times the loads for a state, mm for a height, 0 for a static case) and `arrays`, each with a `name` and its number of
`components` per node:

| Array | Components | |
|---|---|---|
| `displacement` | 3 | mm; for a mode, a shape whose largest displacement is 1 |
| `von_mises` | 1 | MPa |
| `stress` | 6 | MPa: xx, yy, zz, yz, xz, xy |
| `temperature` | 1 | K |
| `heat_flux` | 3 | W/m² |
| `voltage` | 1 | V, where a current makes heat |
| `current_density` | 3 | A/mm² |
| `life` | 1 | repeats of the loading; 10¹² stands for endless |
| `damage` | 1 | share of the life used after the wanted repeats |
| `fatigue_safety` | 1 | factor on the loads, no more than 100 |
| `strength_reserve` | 1 | how many times larger the stress could be before the material yields, with its strength at the temperature of the place |
| `free_strain` | 1 | strain the temperatures that go into a static or combined case give the material without stress, the same in every direction |
| `plastic_strain` | 1 | equivalent plastic strain gathered so far |
| `printing_warmth` | 1 | K; how warm a place still is when the layer after its own begins |
| `flow_pressure` | 1 | Pa, of a fluid on the wall, over that around |
| `wall_shear` | 3 | Pa, the friction of a fluid on the wall |
| `film` | 1 | W/(m²·K), heat a fluid takes for each kelvin |

A step of a flow can have two more members, `walls` and `room`, each with
`arrays` of lists (`name`, `components`). Their numbers stand after all others
(section 4).

* `walls`: `pieces` flat pieces of the walls, in the units of a structural mesh:
  `centre` (3, mm), `area` (3, mm², towards the fluid), `pressure` (MPa), `shear`
  (3, MPa), `temperature` (K), `flux` (mW/mm²), `film` (mW/(mm² K)), `around` (K).
* `room`: an even grid, `origin` (mm), `step` (mm), `count` along x, y, z; x runs
  fastest. `depth` (mm, how far inside the fluid; 0 on a wall, negative
  outside: what the other lists say there was not computed), `velocity` (3, m/s),
  `pressure` (Pa), `temperature` (K), `share` (of a carried substance), `mach` (the
  speed over that of sound).
* `grains`, a member beside them: the number of points of each line a grain took.
* `losses`, also beside them, of an alternating field: the number of nodes and of
  elements in which it makes heat.
* `placed_heat`, also beside them, of an electromagnetic wave: the number of
  places at which it makes heat.
* `ways`, likewise, of any kind of study: ways through space such as rays of
  light, each with its number of `points` and its `colour` (red, green, blue, 0
  to 255).

A list without values is left out.

The last step of a nonlinear case that goes by a table of steps can have
`going_on`, the whole state it stands in, so that the case can go on with
other steps: `steps`, how many of the table are done; `stamp`, that of the study
with these steps alone, for which it holds; `bytes`, how long the state is. Its
bytes are those of the engine that wrote them and begin with the mark of their
form (`NLSTATE1`). Who does not know the form computes from the beginning.

A step can also have `hidden`: the triangles of its mesh that are not there in
it, because their elements broke or because they stand inside until others
break. They are rows `[first, count]` of triangle numbers from 0, rising and
apart from each other. Such a mesh has the triangles of all moments, and those
that come up inside lie on face 4294967295, which is no face.

A reader passes over arrays with a name it does not know; their size follows
from `components`. New arrays and new members of the header need no new
version.

## 4. The arrays

1. For each mesh, its nodes: three 32-bit floats each, mm, on the part as
   designed.
2. For each mesh, its triangles: three unsigned 32-bit node numbers each,
   counted from 0 in that mesh.
3. For each study, for each step, its arrays in the order of the header: one
   32-bit float per node and component, node by node. NaN stands for no value at
   that node: a wall beside grains has no speed. Readers MUST leave it out.
4. For each study, for each step, the bytes of its `going_on`. Then the volume
   meshes of `solids`, one after the other (section 6), which end where the lists
   of 5 begin.
5. For each study, for each step, the lists of its `walls`, then those of its
   `room`, in the order of the header: one 32-bit float per component, piece by
   piece or point by point. Before the lists of `walls` stand, for each piece,
   the number of its body and of its face, two unsigned 32-bit numbers. Then
   come the lines of `grains`: x, y, z (mm) and speed (m/s) of each point; then
   the `losses`: x, y, z (mm) of each node, five unsigned 32-bit numbers for each
   element (its four nodes and its body), and the heat of each (W/mm³); then
   the places of `placed_heat`: the number of the body of each, unsigned
   32-bit numbers, then x, y, z (mm) and heat (W) of each. Last come
   the `ways`: x, y, z (mm) of each point.

A reader finds the lists of 5 from the end of the file: they end where the
checksum begins, and the header gives their length. So one that does not know
`solids` reads everything else as before.

## 5. The checksum

FNV-1a with 64-bit words: start with `cbf29ce484222325`; for every 8 bytes (the
last ones filled up with zeros), then for the length in bytes, `sum = (sum xor
word) * 00000100000001b3`, modulo 2^64.

## 6. The volume meshes

They let a program cut the part, read values inside it and judge the solution
after a reopen. `of` says of what a mesh is: `"solid"` (the one solid analysed),
`"body"` (one of several), or `{"refined": {"study": id, "place": n}}` (body `n`
of what the refinement of that study ended with). `stamp` is what it was made
from: that of the mesh settings and the solid, or, of a refinement, that of the
solution. A mesh whose stamp is not the one of now is not used. A mesh with an
`of` or a `form` a reader does not know is passed over.

`form` 1, numbers little endian; a *count* is an unsigned number of seven bits a
byte, the lowest first, with the top bit set in all but the last byte; a *text*
is a count and as many bytes of UTF-8:

1. count of nodes, then x, y, z of each: three 64-bit floats, mm.
2. count of blocks; of each its type (count: tetrahedra with 0 four and 1 ten
   nodes, bricks with 2 eight and 3 twenty, wedges with 4 six and 5 fifteen, pyramids
   with 6 five and 7 thirteen; 3 to 7 since 2026-12-30), the count of its node
   numbers, and these (counts).
3. sets of nodes: how many, and of each its name (text), how many and the
   numbers (counts). Then sets of elements in the same way.
4. sets of sides: how many, and of each its name, how many, and for each side
   the element (count) and the face of it (one byte).
5. how the meshing went: four counts (nodes, elements, triangles of the
   boundary, elements with an angle below 10°), four 64-bit floats (smallest and
   largest angle, largest ratio of radius to edge, smallest ratio of the
   Jacobian), five 64-bit floats (seconds of the stages), how many notes and
   each (text).
6. how many places where the wanted elements across did not fit, and of each: one
   byte (1 a gap, 0 a wall), the thickness (64-bit float), two points (six 64-bit
   floats), two faces (counts), the elements wanted and to be expected (unsigned
   32-bit), one byte (1: the faces meet at an edge).
