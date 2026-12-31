# The `.kanalysis` file format

Specification of OpenKangal's native analysis file, **format version 1**.

The field reference (section 4) and the JSON Schema
([kanalysis.schema.json](kanalysis.schema.json)) are generated from
`crates/kangal-model/src/analysis_format.rs` and `analysis_format_structure.rs`; a test fails while they are not up
to date. The rest is hand written. The design is in
[docs/design/analysis-document.md](../design/analysis-document.md). The key
words MUST, SHOULD and MAY are used as in RFC 2119.

## 1. Identity of the format

| | |
|---|---|
| Name | OpenKangal analysis |
| File extension | `.kanalysis` |
| Media type | `application/vnd.openkangal.analysis+json` |
| Uniform type identifier (Apple) | `org.openkangal.analysis`, conforming to `public.json` |
| Encoding | UTF-8 text, one JSON document (RFC 8259) |
| Magic | `"format": "kanalysis"` as a member of the top-level object |

The constants are in `kangal_core::analysis`.

## 2. Conventions

The conventions of the part format hold ([kpart.md](kpart.md) §2), and its
envelope. Units: mm, N, MPa, kg; energy in J, frequency in Hz. A file whose
`version` is greater than the reader's MUST be refused.

**Unknown members.** A reader MUST keep members of `document` and of the
envelope it does not know, and write them back unchanged.

## 3. The model

An analysis is a set of **items** that refer to each other by id: materials,
meshes and **studies** (the cases of the tree). A study names its mesh and,
when it does not use the part's, its material; several studies can share both.
An analysis may have no study. `open` of a study lists what it was not given
yet: such a study cannot be computed, and a reader MUST NOT compute it on the
mesh or material it names. `sources` only says how the study map is drawn.
A study can name other studies whose results go into it (`inputs`); studies and
inputs form a graph without circles. There is one input, `solution`:
a `Combined` study adds up the displacements and stresses of the static and
combined studies it names, each times its `factor`. They MUST be on its own mesh
and have no `refine`; other kinds of study take no input.

- An id is given once from `next_id`. It is never changed and never given
  again, also after its item is deleted: other studies, results files and
  programs refer to it.
- A reader MUST refuse a file in which an id is given twice, is 0 or is not
  below `next_id`; in which a study names a mesh, a material or a study that
  is not there; in which inputs form a circle; or which has an input it cannot
  compute.

**Bodies.** `documents` points to a part or to a product. Without `bodies` one
solid is analysed: that of `Mesh.body`, else the first one. With them every
entry that is on takes part, except the bodies a `Bolt` connection stands for;
together they are held by the `connections` that are on. A body is named by
the path of components to its part and its feature id there, and so is a face
(`Support`). The material of a body is its own, else the study's, else that of
its part. Its mesh settings are those of its own mesh, else of the study's; the
local sizes of both count. A connection with a side on a body that takes no
part joins nothing. A body named by `simpler` is computed on without the faces
listed there, or as a plain body whose density is raised so that the mass stays;
the volume that decides this is the one it is drawn with. A reader that cannot
make the simpler shape MUST say so, or not compute the study.

A reader MUST also refuse a file in which a body is listed twice (in `bodies` or in `simpler`), in which a
body, connection, restraint, load or local size names a material, mesh or
group that is not there, or in which a part is analysed and a body has a path.

**Solutions.** A solution holds only while its `stamp` is the stamp of the
document and the part now. The stamp is a hash of the part's geometry, the
body, the elastic values, the mesh settings, the restraints and the loads; for
a frequency case also of the density and the number of modes; of the stamps of
the studies that go into it and their factors; and of `detail`, `refine`, density and expansion only where they are there. A reader that cannot work the stamp out MUST
NOT show the values as current.

**Fields.** Displacements and stresses at the nodes are not in this file. They
MAY be in a results file beside it ([kresults.md](kresults.md)), which is
never needed to open the document.

## 4. Field reference

<!-- BEGIN GENERATED FIELD REFERENCE -->

#### Envelope

The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the analysis. The envelope members are those of a part file.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `format` | string |  | yes | Always `"kanalysis"`. A file with another value is not an OpenKangal analysis. |
| `version` | integer >= 0 |  | yes | The format version the file was written in. This specification describes version 1. |
| `id` | string |  | no | The permanent id of the document: a UUID in text form, given when the analysis is created and never changed by Save. The results file beside the document names it. |
| `origin` | string |  | no | The `id` of the document this one was copied from. Absent for a document that is not a copy. |
| `written_by` | [WrittenBy](#writtenby) |  | no | The program that wrote the file. Informational. |
| `created` | string |  | no | When the document was created: RFC 3339 UTC. Absent when the creating platform had no clock. |
| `modified` | string |  | no | When the file was last written, in the same form. |
| `revision` | [Revision](#revision) |  | no | Reserved for a data management system. Readers keep it verbatim and never interpret it. |
| `document` | [Analysis](#analysis) |  | yes | The analysis. |

#### WrittenBy

The program that wrote the file.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `application` | string |  | yes | Program name, `OpenKangal` for this program. |
| `version` | string |  | yes | Program version. |

#### Revision

Revision metadata, reserved for a data management system; every member is optional text, kept verbatim.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | no | Revision label. |
| `author` | string |  | no | Who made the revision. |
| `date` | string |  | no | When, RFC 3339. |
| `comment` | string |  | no | Change comment. |
| `content_hash` | string |  | no | Hash of the document content. Reserved. |

#### Analysis

The analysis: the part it is about, and its materials, meshes and studies as separate items that refer to each other by id.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The analysis' name. A reader that opens the file names the analysis after the file instead. |
| `part_number` | string |  | no | The document's number, when it is not the name. |
| `description` | string |  | no | A description. |
| `properties` | object: string to string |  | no | User properties (name to text). Default: none. |
| `units` | string |  | no | The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen. |
| `documents` | array of [Link](#link) |  | no | The part or product analysed: at most one entry. Default: not chosen yet. |
| `bodies` | array of [AnalysedBody](#analysedbody) |  | no | The bodies of an assembly or of a part with several. Default: none, a single solid is analysed (`Mesh.body`). |
| `simpler` | array of [Simpler](#simpler) |  | no | Bodies computed on without their small detail, or as plain ones; at most one entry for a body. The part does not change. Default: every body as it is drawn. |
| `connections` | array of [Connection](#connection) |  | no | How the bodies hold on to each other. Default: not at all. |
| `groups` | array of [FaceGroup](#facegroup) |  | no | Faces with a name. Default: none. |
| `materials` | array of [OwnMaterial](#ownmaterial) |  | no | Materials of the analysis' own. Default: none, the part's count. |
| `temperature` | number |  | no | The temperature in °C the values of the materials are taken at. Default: room temperature. |
| `meshes` | array of [Mesh](#mesh) |  | yes | The meshes; at least one. |
| `studies` | array of [Study](#study) |  | yes | The studies (cases) in tree order; none in a new analysis. |
| `sources` | array of [SourceCard](#sourcecard) |  | no | What stands on the study map for studies to be computed on. It says where a wire is drawn from; what a study uses is in the study. Default: nothing. |
| `next_id` | integer >= 0 |  | yes | The id the next item gets: greater than every id in use. Materials, meshes, studies, restraints, loads, local sizes, sensors, bodies, connections, groups, parameter studies, hand calculations and source cards share the counter; an id is never 0, never changed and never given again after its item is gone. |
| `counters` | object: string to integer >= 0 |  | no | Per base name (`Clamp`), how many were made: the next one is `Clamp.n+1`. Default: none. |
| `parameter_studies` | array of [ParameterStudy](#parameterstudy) |  | no | The cases computed for several values of parameters of the analysed document. Default: none. |
| `hand_checks` | array of [HandCheck](#handcheck) |  | no | Simple calculations the studies are held against. Default: none. |
| `mesh_limits` | array of [OwnLimit](#ownlimit) |  | no | Limits of mesh quality that were changed; the others are the reader's usual ones. Default: none. |
| `report` | [ReportSetup](#reportsetup) |  | no | The report as the user set it. Absent: the usual one. |
| `templates` | array of [StudyTemplate](#studytemplate) |  | no | Studies kept to be used again. Default: none. |

#### AnalysedBody

A solid of the analysed product, or of a part with several, and how it takes part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | What it was called when it was found (`Pump.1\Flange.2`). |
| `component` | array of integer >= 0 |  | no | The ids of the components from the analysed product down to the part of the body, the outermost first (product format, `Component.id`). Absent when a part is analysed. |
| `body` | integer >= 0 |  | yes | The feature id of the body in its part. |
| `on` | boolean |  | no | `false`: left out of the computation. Default: `true`. |
| `material` | integer >= 0 |  | no | The id of a material of the analysis' own. Absent: the study's, else the one the body has in its part. |
| `mesh` | integer >= 0 |  | no | The id of a mesh whose settings count for this body. Absent: those of the study's. |
| `size` | number | mm | no | The element size in place of that of its mesh. |
| `grain` | [Grain](#grain) |  | no | Where its material points, for a material whose values differ by direction. Absent: along the axes of the document; studies of strength then take the values along x for every direction. |
| `stiffer` | [Varies](#varies) |  | no | How many times as stiff its material is at each place, above 0; without `sums`. Only in static, nonlinear, frequency, buckling and response studies. Absent: once. |
| `locked` | array of number | MPa | no | The stress in it before anything loads it, along the axes of its material. In the same studies. Absent: none. |
| `flaws` | [Flaws](#flaws) |  | no | The small holes a scan shows in it, which make it softer and lighter. In static, frequency, buckling and response studies. Absent: none. |

#### Grain

The material axes of a body.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | [GrainFrom](#grainfrom) |  | yes | The three directions they are counted from. |
| `first` | integer >= 0 |  | yes | Which of these the material's x axis lies along, 0 to 2; its y and z axes lie along the ones after it in turn. |
| `angle` | number | deg | no | Then turned about the material's z axis, x towards y. Default: 0. |

#### GrainFrom

Three directions, in the axes of the analysed document.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Part` | `"Part"` | Those of the document. |
| `System` | `{"System": ...}`, value: array of array of number | Three unit vectors square to each other. |
| `Round` | `{"Round": {...}}`, members below | Outwards, round and along a line, so they turn with the place. |

Members of `Round`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `through` | array of number | mm | yes | A point of a line. |
| `along` | array of number |  | yes | Its direction, any length above 0. |

#### Flaws

Small holes in a body as a scan showed them, in cubes of a grid along the axes of its part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `scan` | string |  | yes | What the scan was called. Informational. |
| `voxel` | number | mm | yes | The side of a cube, above 0. |
| `from` | array of number | mm | yes | The middle of the cube 0, 0, 0. |
| `holes` | array of array of array of integer >= 0 |  | yes | Of each hole its rows of cubes along x: the three numbers of the first cube, and how many there are. |
| `slim` | integer >= 0 |  | no | Flat or long holes that were left out. Default: 0. |
| `small` | integer >= 0 |  | no | Holes that were too small to count. Default: 0. |

#### Simpler

How a body is computed on in a simpler shape than it is drawn in.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | array of integer >= 0 |  | no | The ids of the components from the analysed product down to the part of the body, the outermost first (product format, `Component.id`). Absent when a part is analysed. |
| `body` | integer >= 0 |  | yes | The feature id of the body in its part. |
| `away` | array of array of any JSON value |  | no | The persistent names (`FaceName` of the part format) of the faces taken away, step by step: the faces of a step go together and those beside them are carried on over the gap; a later step is of what the ones before it left. A face the body no longer has is passed over. Default: none. |
| `below` | number | mm | no | The size up to which its detail was looked for. Informational. Absent: not known. |
| `stand_in` | [StandIn](#standin) |  | no | A plain body in its place, of the same mass; `away` then does not count. Absent: none. |

#### StandIn

A plain body in place of another.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Box` | `"Box"` | The smallest box around it along its own directions. |
| `Cylinder` | `"Cylinder"` | The smallest round bar around it. |

#### Connection

How two groups of faces hold on to each other.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name (`Flange.1 - Gasket.1`). |
| `first` | [Side](#side) |  | yes | The faces of the first side; of a bolt those under its head. |
| `second` | [Side](#side) |  | no | The faces of the second side; of a bolt those under its nut, or the threaded hole. A spring or a joint of a mechanism without them stands on the ground. |
| `behaviour` | [Behaviour](#behaviour) |  | yes | What the sides can do to each other. |
| `line` | array of [Support](#support) |  | no | The edges a weld runs along. Default: found, where edges of one side lie on the other. |
| `start` | [Start](#start) |  | no | Where they stand before any load. Default: `Closed`. |
| `reach` | number | mm | no | Parts of the faces further apart than this are not joined. Absent: in proportion to the elements. |
| `same_size` | boolean |  | no | `true`: the faces of both sides are meshed with the smaller of their element sizes. Default: `true` for `Touching`, `Friction` and `Rough`, else `false`. |
| `same_mesh` | boolean |  | no | `true`: the two bodies are meshed at once, and faces of them that lie on each other with the same outline get the same elements. Default: `false`. |
| `heat` | [HeatPass](#heatpass) |  | no | How heat passes between the sides in a study of heat; not of a bolt or a spring. Default: `Perfect`. |
| `contact_resistance` | number | Ω·mm² | no | The electrical resistance of 1 mm² of its faces, above 0, where a current makes heat. Absent: none. |
| `most_friction` | number | MPa | no | Of `Friction`: it holds no more than this, above 0, however hard the faces are pressed. Absent: no limit. |
| `wear` | [Wearing](#wearing) |  | no | Of `Touching` and `Friction`, in nonlinear statics: what its faces lose where they rub. Absent: nothing. |
| `enters` | number |  | no | Of `Touching`, `Friction` and `Rough`, in nonlinear statics: a pressure on the faces beside it enters where it is pressed with less than this, above 0, times that pressure. Absent: it stays out. |
| `on` | boolean |  | no | `false`: kept, but not computed with. Default: `true`. |
| `origin` | [Origin](#origin) |  | yes | Where it comes from. |
| `reason` | string |  | no | Why it was proposed, in words. |
| `measured` | [Measured](#measured) |  | no | What was measured when it was found. |
| `bolt` | [FoundBolt](#foundbolt) |  | no | The bolt it was found for; kept when the behaviour is another one. |
| `alike` | integer >= 0 |  | no | The same number (the id of one of them) in all connections that differ only in their place, such as the bolts of a flange. It need not be in use any more. |

#### HeatPass

How heat passes between two faces.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Perfect` | `"Perfect"` | Both have one temperature. |
| `Conductance` | `{"Conductance": ...}`, value: number | W/(m²·K), 0 or more; 0: none passes. |
| `Air` | `{"Air": ...}`, value: number | Through still air in the gap as drawn and this much more for the roughness, mm, 0 or more. |
| `Radiation` | `{"Radiation": {...}}`, members below | By radiation across the gap as drawn, as between wide plates. |
| `Filled` | `{"Filled": {...}}`, members below | Through a paste, a glue, a pad, paint or scale between the sides, which is not drawn. |
| `Pressed` | `{"Pressed": {...}}`, members below | Bare metal pressed on bare metal: through the tips that touch and what is between them. |

Members of `Radiation`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `emissivity` | array of number |  | yes | Of the first and the second side, above 0 and up to 1. |
| `air` | boolean |  | yes | Still air fills the gap; else nothing does. |

Members of `Filled`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `thick` | number | mm | yes | How thick, above 0. |
| `conducts` | number | W/(m·K) | yes | How well it conducts, above 0. |

Members of `Pressed`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `pressure` | number | MPa | yes | On the area that is drawn, above 0. |
| `hardness` | number | MPa | yes | Of the skin of the softer metal, above 0. |
| `roughness` | array of number | mm | yes | Root mean square of the first and the second side, above 0. |
| `slope` | number |  | yes | The mean slope of the flanks of that roughness, above 0. |
| `air` | boolean |  | yes | Still air between the tips; else nothing. |

#### Wearing

What the faces of a connection lose where they rub: depth over pressure and way.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sides` | array of number |  | yes | Of the first and the second side, in 1e-6 mm³ for each N and m; 0 or more, and one above 0. |
| `repeats` | number |  | no | How often the way of the study is gone; above 0. Default: 1. |

#### Side

The faces of one side of a connection.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [Support](#support) |  | no | Faces picked or found. Default: none. |
| `groups` | array of integer >= 0 |  | no | The ids of face groups whose faces belong to it too. Default: none. |

#### Behaviour

What the two sides of a connection can do to each other.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Bonded` | `"Bonded"` | They move as one. |
| `Sliding` | `"Sliding"` | They slide on each other and never part. |
| `Touching` | `"Touching"` | They slide without friction and may part. |
| `Friction` | `{"Friction": ...}`, value: number | They may part; while they touch they slide only when pushed along harder than this many times the pressure. |
| `Rough` | `"Rough"` | They may part; while they touch they do not slide. |
| `Bolt` | `{"Bolt": {...}}`, members below | A beam from side to side in place of the solids of the bolt. |
| `Spring` | `{"Spring": {...}}`, members below | A spring between the middles of the sides. |
| `Weld` | `{"Weld": {...}}`, members below | A weld between the faces; what else touches is another connection. |
| `Glued` | `{"Glued": {...}}`, members below | A layer of glue: it holds until it lets go, then the sides may part. |
| `Joint` | `{"Joint": {...}}`, members below | A joint of a mechanism or a bushing between the middles of the sides. |
| `Strut` | `{"Strut": {...}}`, members below | A spring and a damper along the line between the middles of the sides. |

Members of `Bolt`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `preload` | number | N | no | The tension after tightening. Absent: none. |
| `diameter` | number | mm | no | Of the shank. Absent: that of `bolt`. |
| `head` | number | mm | no | The diameter of the ring that is loaded at both ends. Absent: that of `bolt`, else 1.6 times the shank. |
| `tightened` | [Tightened](#tightened) |  | no | How it is tightened. Default: `Torque`. |
| `engaged` | number | mm | no | How much of its thread is in the part. Absent: it has a nut, or it is not known. |
| `breaks` | [BreakValues](#breakvalues) |  | no | When it breaks in a drop or an impact. Absent: never. |

Members of `Spring`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `stiffness` | array of number | N/mm | yes | Along X, Y and Z. |
| `turning` | array of number | N·m/rad | no | About X, Y and Z. Default: 0. |

Members of `Weld`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `form` | [WeldForm](#weldform) |  | yes | Its shape. |
| `repeats` | number |  | no | How often the loads come and go in the life of the part. Absent: its life is not judged. |
| `fine` | boolean |  | no | Elements as small as its throat beside a seam, whatever the size of the mesh. Default: true. |
| `seam` | integer >= 0 |  | no | The `number` of the weld of the product it stands for: `form` is as last taken from that. Absent: typed. |
| `breaks` | [BreakValues](#breakvalues) |  | no | When it breaks in a drop or an impact. Absent: never. |

Members of `Glued`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `thickness` | number | mm | yes | Of the layer. |
| `young` | number | MPa | yes | Of the glue. |
| `poisson` | number |  | yes | Of the glue, from 0 to below 0.5. |
| `strength` | array of number | MPa | yes | Two values: the pull and the shear it stands. |
| `toughness` | array of number | N/mm | no | Two values: the work to tear and to shear off each mm². Absent: it breaks at once. |
| `mix` | number |  | no | The exponent, above 0, of the law of Benzeggagh and Kenane for pull and shear together. Absent: their parts of the work add up to 1. |
| `friction` | number |  | no | Where it let go. Default: 0. |

Members of `Joint`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `motions` | array of [Motion](#motion) |  | yes | Six values: along its axis and the two directions square to it, then about them. |
| `axis` | array of number |  | no | The direction of its axis. Absent: that of the first round face of its sides. |

Members of `Strut`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `stiffness` | number | N/mm | yes | 0: a damper only. |
| `tension` | number | N | no | How hard it pulls before any load acts; below zero it pushes. Default: 0. |
| `damping` | number | N·s/mm | no | The force for each speed between its ends, in studies of shaken parts. Default: 0. |

#### WeldForm

The shape of a weld.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Fillet` | `{"Fillet": {...}}`, members below | In the corner between two faces. |
| `Butt` | `{"Butt": {...}}`, members below | Between the ends of two plates. |
| `Spots` | `{"Spots": {...}}`, members below | Round spots in a row beside an edge. |

Members of `Fillet`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `throat` | number | mm | yes | The height of its triangle. |

Members of `Butt`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `throat` | number | mm | no | Absent: as thick as the plate. |

Members of `Spots`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number | mm | no | Of a nugget. Absent: 5 times the root of the thickness of the thinner sheet. |
| `pitch` | number | mm | yes | From spot to spot. |
| `inset` | number | mm | yes | From the edge to the row. |

#### Motion

What a joint does with one of its six motions.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Free` | `"Free"` | Nothing. |
| `Held` | `"Held"` | It cannot move. |
| `Driven` | `{"Driven": ...}`, value: number | The second side is moved by this much against the first, mm along an axis, rad about one. |
| `Elastic` | `{"Elastic": ...}`, value: number | It gives way: N/mm along an axis, N·m/rad about one. |

#### Tightened

How a bolt is tightened, which says how far its preload may be from the wanted one.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Torque` | `"Torque"` | With a torque wrench, friction estimated. |
| `TorqueMeasured` | `"TorqueMeasured"` | With a torque wrench, friction measured or well known. |
| `Yield` | `"Yield"` | Until the bolt starts to yield. |
| `Length` | `"Length"` | By the length the bolt gains. |
| `Impact` | `"Impact"` | With an impact wrench. |

#### BreakValues

When a bolt or a weld breaks: when the squares of its shares of these limits add up to 1. At least one is above 0.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `pull` | number | N | yes | Along its axis; 0: not by this one. Of a seam N/mm, the force on each mm of it whichever way it goes, and the only limit it has. |
| `across` | number | N | no | Across its axis. Default: 0, not by this one. |
| `bending` | number | N·m | no | Bending moment. Default: 0, not by this one. |
| `twisting` | number | N·m | no | Moment about its axis. Default: 0, not by this one. |
| `energy` | number | J | no | Taken while it lets go; of a seam J/m. Default: 0, it is gone at once. |

#### Start

Where the sides stand before any load.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Closed` | `"Closed"` | They just touch, whatever small gap or overlap the shapes have. |
| `AsDrawn` | `"AsDrawn"` | As the shapes are: a gap has to close, an overlap presses. |
| `Gap` | `{"Gap": ...}`, value: number | This gap everywhere, mm; below zero a press fit. |

#### Origin

Where a connection comes from. Finding again brings a found one up to date and leaves the others as the user set them.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Found` | `"Found"` | Found, and not touched since. |
| `Changed` | `"Changed"` | Found, then changed by the user. |
| `User` | `"User"` | Made by hand. |

#### Measured

What was measured when a connection was found.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `area` | number | mm² | yes | The area that touches. |
| `gap` | array of number | mm | yes | Two values: the smallest and the largest gap; below zero where the bodies are in each other. |

#### FoundBolt

The bolt a connection was found for. Its line is in the coordinates of the part of the first of `fasteners`, so it moves with that component.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | array of number | mm | yes | On the axis, where the head presses. |
| `axis` | array of number |  | yes | The direction from there to the other end; of length 1. |
| `diameter` | number | mm | yes | Of the shank. |
| `clamped_length` | number | mm | yes | From the head to the nut or to the threaded hole. |
| `bearing` | array of number | mm | no | The outer radius of the ring that presses at the head and at the other end; of a threaded hole its radius. Absent: not measured. |
| `fasteners` | array of [BodyPlace](#bodyplace) |  | yes | The bodies it stands for: the one with the shank, then its nuts. |

#### BodyPlace

A body by its place.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | array of integer >= 0 |  | no | The ids of the components from the analysed product down to the part of the body, the outermost first (product format, `Component.id`). Absent when a part is analysed. |
| `body` | integer >= 0 |  | yes | The feature id of the body in its part. |

#### FaceGroup

Faces with a name, used by restraints, loads, local sizes and connections.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name. |
| `picked` | array of [Support](#support) |  | yes | The faces picked for it. |
| `rule` | [FillRule](#fillrule) |  | no | Which other faces were taken. Default: `Picked`. |
| `found` | array of [Support](#support) |  | no | The faces the rule found besides. Default: none. |
| `asks` | any JSON value |  | no | With the rule `Asked`: what the faces have to be, as one test, `{"test": ...}`, or tests put together with `all_of`, `any_of` and `except`. `found` holds what it found, so a reader need not ask it. |
| `dropped` | array of [Support](#support) |  | no | Faces the rule finds that are left out. Default: none. |
| `by_itself` | boolean |  | no | What the rule finds after a change of the part is taken without a question. Default: false. |

#### FillRule

How a group was filled. The faces are stored: a reader need not apply the rule.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Picked` | `"Picked"` | The picked faces only. |
| `SameSize` | `"SameSize"` | Faces of the same kind and size on the bodies of the picked ones. |
| `SameRadius` | `"SameRadius"` | Cylinders of the same radius on them. |
| `Pattern` | `"Pattern"` | The same face of every copy a pattern or mirror made. |
| `Asked` | `"Asked"` | What `asks` of the group finds, on all bodies. |

#### Link

The part or product. Its identity is `id`; `path` only says where it was last found (the product file's link).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | string |  | yes | The permanent `id` of its file. |
| `kind` | string |  | yes | `part` or `product`. |
| `name` | string |  | yes | The part's name when the analysis was last saved (its file name without the extension). |
| `part_number` | string |  | no | The part's part number when it is not `name`. |
| `path` | string |  | no | Where the file was when the analysis was last saved: relative to the folder of the analysis file, with `/` between folders; absolute only when no relative path exists. Absent while the part was never saved. |
| `revision` | [LinkRevision](#linkrevision) |  | no | The revision of the part the analysis was saved against, as in the product file's link. Written by a vault at check-in. |

#### LinkRevision

The revision a link was saved against.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | yes | The revision and iteration label of the document pointed to: `B.2`. |
| `content_hash` | string |  | no | The content hash of that document then, with its algorithm prefix. |

#### OwnMaterial

A material studies can use in place of the part's.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `material` | any JSON value |  | yes | The `Material` of the part format (docs/format/kpart.md). |

#### Mesh

How a body is meshed. Studies that refer to the same mesh are computed on one mesh.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name in the tree (`Tetrahedron Mesh.1`). |
| `body` | integer >= 0 |  | no | The feature id of the body meshed. Absent: the first solid of the part. |
| `size` | number | mm | no | The edge length of the elements. Absent: proposed by the reader from the size of the part. |
| `sag` | number | mm | no | The largest distance between an element edge and the curve it stands for. Absent: in proportion to the size. |
| `order` | [ElementOrder](#elementorder) |  | no | Default: `Parabolic`. |
| `local_sizes` | array of [LocalSizeItem](#localsizeitem) |  | no | Smaller sizes on faces and edges. Default: none. |
| `detail` | [MeshDetail](#meshdetail) |  | no | Finer settings. Default: all as usual. |

#### MeshDetail

Finer settings of a mesh. An absent member leaves the matter to the reader.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `fineness` | [Fineness](#fineness) |  | no | How fine the mesh is where nothing else says it. Default: `Medium`. |
| `min_size` | number | mm | no | The smallest size that curved faces and thin walls may ask for. Usual: an eighth of the size. |
| `per_circle` | integer >= 0 |  | no | Elements around a full circle, 3 to 90. Usual: 8. |
| `growth` | number |  | no | How many times larger the next element may be, 1.05 to 5. Usual: 1.5. |
| `across` | integer >= 0 |  | no | Elements across walls and narrow gaps, 1 to 10. Usual: walls are not looked at. |
| `leave_out` | number | mm | no | Edges and faces of the part smaller than this are left out of the mesh. Usual: none. |
| `join_slivers` | boolean |  | no | Slivers, short edges and thin ends of faces are joined with what lies beside them where the surface goes on smoothly; what carries a load stays. Usual: false. |
| `filling` | [Filling](#filling) |  | no | With what the body is filled. Default: `Tetrahedra`. |
| `in_any_case` | boolean |  | no | Where the part cannot be meshed as asked for, a mesh that follows it only nearly is made, with notes that say how far it is off. Usual: false. |
| `close_gaps` | number | mm | no | Gaps narrower than this are filled in that mesh. Usual: none. |

#### OwnLimit

From which value of a measure of quality an element counts as doubtful, and from which as bad.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `measure` | string |  | yes | `smallest_angle` and `largest_angle` (between two sides, degrees), `aspect_ratio`, `shape`, `scaled_jacobian`, `volume` (mm³), `edge_ratio`, `condition`, `edge_to_volume`, `corner_jacobian`, `size_jump` or `middle_offset`. One that is not known is kept. |
| `doubtful` | number |  | no | Doubtful from here on. Absent: none is. |
| `bad` | number |  | no | Bad from here on, on the same side as `doubtful` or further. Absent: none is. |

#### Fineness

The usual element size, elements around a circle and growth, taken together.

| Alternative | JSON form | Meaning |
|---|---|---|
| `VeryCoarse` | `"VeryCoarse"` | Twice the size proposed for the part. |
| `Coarse` | `"Coarse"` | 1.4 times the size. |
| `Medium` | `"Medium"` | The size proposed for the part. |
| `Fine` | `"Fine"` | 0.7 of the size. |
| `VeryFine` | `"VeryFine"` | Half the size. |

#### Filling

The kind of elements a body is filled with.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Tetrahedra` | `"Tetrahedra"` | Tetrahedra. |
| `SweptWherePossible` | `"SweptWherePossible"` | Layers of bricks and wedges where the body can be swept from one face to another, else tetrahedra. |
| `Swept` | `"Swept"` | Layers of bricks and wedges; a body that cannot be swept is refused. |

#### ElementOrder

The order of the elements.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Parabolic` | `"Parabolic"` | Ten-node tetrahedra. |
| `Linear` | `"Linear"` | Four-node tetrahedra. |

#### LocalSizeItem

An element size on faces and edges.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name in the tree (`Local Size.1`). |
| `supports` | array of [Support](#support) |  | yes | The faces and edges; none for a region. |
| `groups` | array of integer >= 0 |  | no | The ids of face groups whose faces it stands on too. Default: none. |
| `what` | [LocalSize](#localsize) |  | yes | The size. |

#### LocalSize

An element size.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `size` | number | mm | yes | Greater than 0. |
| `divisions` | [Divisions](#divisions) |  | no | On edges: so many elements along each instead of the size. |
| `region` | [SizeRegion](#sizeregion) |  | no | The size holds inside this region of space, not on supports. |
| `layers` | [ThinLayers](#thinlayers) |  | no | On faces: thin layers instead of the size. At most one of these six is given. |
| `joined` | [JoinedFaces](#joinedfaces) |  | no | On faces and edges: what the mesh makes of the details there, instead of the size. |
| `swept` | [SweptLayers](#sweptlayers) |  | no | On one face: the body is filled with layers from there to the face across. |
| `rings` | [HoleRings](#holerings) |  | no | On the walls of holes: rings of ordered elements round them. |

#### HoleRings

Rings of ordered elements round a cylindrical hole.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `around` | integer >= 0 |  | yes | Elements round the hole, 8 to 360. |
| `width` | number | mm | no | From the rim outwards. Default: as wide as the radius. |
| `count` | integer >= 0 |  | no | How many rings, 1 to 30. Default: so many that the elements are nearly square. |

#### SweptLayers

Layers of bricks and wedges from one face of a body to the one across from it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `count` | integer >= 0 |  | no | How many, 1 to 500. Default: by the element size. |
| `ratio` | number |  | yes | The thickest over the thinnest, 1 to 100. |
| `short` | [ShortAt](#shortat) |  | yes | Where the thin ones are, seen from the face. |

#### JoinedFaces

What the mesh makes of the details on some faces and edges. The part keeps them.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Together` | `"Together"` | The faces are one for the mesh: slivers, short edges and thin ends among them go. A face alone goes with whatever is beside it. |
| `Below` | `{"Below": ...}`, value: number | What is smaller than this, mm, is left out. Greater than 0. |
| `Kept` | `"Kept"` | Every detail stays, whatever the rest of the mesh does. |

#### SizeRegion

A region of the part's space.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Ball` | `{"Ball": {...}}`, members below | A ball. |
| `Box` | `{"Box": {...}}`, members below | A box along X, Y and Z, or turned. |
| `Cylinder` | `{"Cylinder": {...}}`, members below | A cylinder between two points. |
| `Body` | `{"Body": {...}}`, members below | Another body: inside of it. |

Members of `Ball`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | array of number | mm | yes | Its centre. |
| `radius` | number | mm | yes | Greater than 0. |

Members of `Box`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | array of number | mm | yes | Its middle. |
| `sides` | array of number | mm | yes | Its whole sides, each greater than 0. |
| `turned` | array of number | rad | no | Turned about its middle by so much about X, then Y, then Z, axes that stay. Default: not turned. |

Members of `Cylinder`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ends` | array of array of number | mm | yes | The two ends of its axis. |
| `radius` | number | mm | yes | Greater than 0. |

Members of `Body`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | yes | The id it is shown under: that of its feature, in a product a number made from the components and the feature. |
| `beyond` | number | mm | no | It holds so far beyond the body too, 0 or more. Default: 0. |

#### ThinLayers

Layers of thin elements along faces, the thinnest at the face.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | number | mm | yes | The height of the first layer. |
| `growth` | number |  | yes | How many times as high the next one is, 1 to 5. |
| `count` | integer >= 0 |  | yes | How many, 1 to 30. |

#### Divisions

Elements along an edge.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `count` | integer >= 0 |  | yes | How many, 1 to 500. |
| `ratio` | number |  | yes | The length of the longest over that of the shortest, 1 (all even) to 100. |
| `short` | [ShortAt](#shortat) |  | yes | Where the short ones are. |

#### ShortAt

Where the short elements of an edge are.

| Alternative | JSON form | Meaning |
|---|---|---|
| `BothEnds` | `"BothEnds"` | At both ends. |
| `Middle` | `"Middle"` | In the middle. |
| `Start` | `"Start"` | At the start of the edge. |
| `End` | `"End"` | At its end. |

#### Support

A face of the part something stands on. A reader that does not find the face MUST keep the support and report it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | array of integer >= 0 |  | no | The ids of the components from the analysed product down to the part of the body, the outermost first. Absent when a part is analysed. |
| `body` | integer >= 0 |  | yes | The feature id of the body whose solid holds the face. |
| `face` | any JSON value |  | yes | The face's persistent name: the `FaceName` of the part format (docs/format/kpart.md), with `seen` where the name rests on a number. |
| `label` | string |  | yes | The name it was shown with when it was picked (`Pad.1\EndCap.1`). |
| `edge` | any JSON value |  | no | The edge meant, when it is not the whole face: its persistent name as in the part format, the names of the faces that meet there. `face` is then one of them. A local size, a clamp, a displacement, a distributed force and a force with a moment stand on edges and corners. |

#### Study

A case: what is computed, on which mesh, with which material, restraints and loads, and what came out.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id: other studies and the results file name it. |
| `name` | string |  | yes | Its name in the tree (`Static.1`). |
| `number` | integer >= 0 |  | yes | The number of its sets in the tree (`Restraints.2`), given once. |
| `kind` | [StudyKind](#studykind) |  | yes | What it computes. |
| `mesh` | integer >= 0 |  | yes | The id of its mesh. |
| `place` | array of number |  | no | Where its card stands on the study map: two numbers, right and down. Absent: it is laid out by its links. |
| `material` | integer >= 0 |  | no | The id of its material. Absent: the material of the part. |
| `open` | array of [StudyBase](#studybase) |  | no | What it was not given yet: it cannot be computed, and `mesh` or `material` then say nothing. Default: none, it has everything. |
| `restraints` | array of [RestraintItem](#restraintitem) |  | no | What holds the part. Default: nothing. |
| `loads` | array of [LoadItem](#loaditem) |  | no | What loads it. Default: nothing. |
| `off` | [SwitchedOff](#switchedoff) |  | no | Restraints and loads that are kept but do not count. Absent: none. |
| `sensors` | array of [Sensor](#sensor) |  | no | The values watched in the tree. Default: none. |
| `inputs` | array of [Input](#input) |  | no | Results of other studies that go into this one. Default: none. |
| `back` | array of [Back](#back) |  | no | Results of studies made with this one that come back into it: all of them are computed again and again until they agree. Default: none. |
| `curve` | array of array of number |  | no | Of a response case: the table of its shaking, points `[x, size]` by rising `x`. Two points at one `x` are a jump. Of a fatigue case with `Levels`: `[size, cycles]`, how many times the loads and how many of them in one repeat, both above 0, in any order; with `History`: `[moment, times the loads]` by rising moment. Default: none. |
| `recording` | [Recording](#recording) |  | no | Of `judged_sound` whose `source` is `recording`: the sound file. Absent: none, and the study cannot be computed. |
| `courses` | object: string to array of array of number |  | no | Tables over time of a kind described by a form, by the names of its settings that stand at `table`: points `[hours, size]` by rising hours, two or more, the last after hour 0; two at one hour are a jump. Of `creep_life`: `loads`, how many times the loads, and `heat`, °C. Of `weld_fatigue`: `comes`, moments in any unit of time and how many times the loads. Of `fast_warmth`: `power`, s and how many times the power of the run it learns from. Of `board`: `course`, °C. Default: none. |
| `entries` | array of [EntrySettings](#entrysettings) |  | no | Of a described kind with a list, what is asked for each line, such as a joint of a mechanism. Default: everything as usual. |
| `scheme` | [HeldScheme](#heldscheme) |  | no | Of a `flame` whose setting `scheme` is on: the steps it burns by; of a `cylinder` whose setting `knock` is `scheme`: those its gas may ignite by. Without that setting it is kept and does not count. Absent: none. |
| `steps` | array of [LoadStep](#loadstep) |  | no | Of a nonlinear case with the way `Steps`: what happens one after the other, 200 at most. With another way they are kept and do not count. Default: none. |
| `diagram` | any JSON value |  | no | Of `blocks`: what is drawn, a graph as an Artisan feature of a part holds it (docs/format/kpart.md): `graph` with `nodes` and `wires`, and `layout`. Its types of blocks are those that begin with `time.` (docs/design/block-diagrams.md); its wires may go round. 1000 blocks at most. Absent: nothing is drawn. |
| `swings` | array of [LoadSwing](#loadswing) |  | no | Of a harmonic case shaken by its loads: those that do not swing as the others do. Another kind keeps them and they do not count. Default: none, all together. |
| `refine` | [Refinement](#refinement) |  | no | Of a static, nonlinear, frequency, buckling or heat case, and of the fields `electric`, `magnetic`, `alternating`, `conductors`, `resonator`, `wave_ports` and `antenna`: meshes made finer where the solution is wrong. Absent: computed on the one mesh. |
| `slice` | [Slice](#slice) |  | no | A slice of the bodies it is computed on instead of the whole of them, of a static case or a study of heat; then it has no `refine`. A reader MUST NOT compute the study without it. Absent: the whole bodies. |
| `solution` | [Solution](#solution) |  | no | The numbers of its last solution. Absent: never computed. |
| `runs` | array of [StudyRun](#studyrun) |  | no | The numbers of its computations, the oldest first and the last one's at the end; 100 at most. Default: none. |
| `kept` | array of [Kept](#kept) |  | no | Pictures and values kept of its results. They say what is shown, not the values. Default: none. |

#### Recording

A recorded sound, as the recorder wrote it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name of the file. |
| `data` | string |  | yes | The bytes of the WAV file (PCM of 8 to 32 bits, or floating point), base64 (RFC 4648, padded); at most 48 MB before base64. |

#### SwitchedOff

What is switched off in a study: it is computed as if this were not there.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `restraints` | array of [RestraintItem](#restraintitem) |  | no | Default: none. |
| `loads` | array of [LoadItem](#loaditem) |  | no | Default: none. |
| `inputs` | array of [Input](#input) |  | no | What other studies gave to them, each with its `to`. Default: nothing. |

#### StudyBase

Something a study is computed on.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Geometry` | `"Geometry"` | The bodies, with what joins them. |
| `Material` | `"Material"` | The material. |
| `Mesh` | `"Mesh"` | The mesh. |

#### SourceCard

A card of the study map with things that studies are computed on. Several can show the same.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `place` | array of number |  | no | Where it stands on the map: two numbers, right and down. Absent: left of all others. |
| `rows` | array of [SourceRow](#sourcerow) |  | yes | What is on it. |

#### SourceRow

One thing on a source card.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `what` | [Source](#source) |  | yes | What it is. |
| `to` | array of integer >= 0 |  | no | The ids of the studies whose wires leave from here, where several cards show the same. Default: none; a study that no card names is wired from the first card that shows what it uses. |

#### Source

What a study can be computed on.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Geometry` | `"Geometry"` | What is analysed. |
| `Material` | `{"Material": ...}`, value: any JSON value | The id of a material of the analysis, or `null`: the materials of the parts. |
| `Mesh` | `{"Mesh": ...}`, value: integer >= 0 | The id of a mesh. |

#### StudyKind

The kind of a study.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Static` | `"Static"` | Displacements and stresses under loads that stand still. |
| `Frequency` | `{"Frequency": {...}}`, members below | The lowest natural frequencies. Loads count when a static case goes into it. |
| `Buckling` | `{"Buckling": {...}}`, members below | How many times the loads of the static case that goes into it can grow until the part gives way. It has no restraints and loads of its own. |
| `HeatSteady` | `"HeatSteady"` | The temperatures when they no longer change. It has loads of heat and no restraints. |
| `HeatOverTime` | `{"HeatOverTime": {...}}`, members below | The temperatures while they change. |
| `Fatigue` | `{"Fatigue": {...}}`, members below | How often the loads of the static or combined case that goes into it can come. It has no mesh and no restraints of its own, and takes the loads of the forms `load_event` (only when `comes` is `Events`) and `judged_faces` (the faces its verdict goes by). |
| `Rotor` | `{"Rotor": {...}}`, members below | The whirling of a turning shaft on its bearings, or its twisting. It takes the restraints `ShaftBearing` and `Wheel`; one that twists also the loads of the forms `coupled_machine` and `swinging_torque`, others no loads. |
| `Harmonic` | `{"Harmonic": {...}}`, members below | Everything swings steadily, at one frequency after the other. `curve` of the study is the size over the frequency (Hz); without it the size is 1. |
| `Random` | `{"Random": ...}`, value: [Shaking](#shaking) | Shaking without order. `curve` is its spectral density over the frequency (Hz), straight between its points in a diagram with logarithmic axes: g²/Hz, or of loads the square of times their size per Hz. |
| `Shock` | `{"Shock": ...}`, value: [Shaking](#shaking) | A response spectrum; `by` is not `Loads`. `curve` is the acceleration (g) over the natural frequency (Hz), straight between its points in a diagram with logarithmic axes. |
| `MotionOverTime` | `{"MotionOverTime": {...}}`, members below | The part moves while the shaking comes and goes. `curve` is the size over the time (s); without it the size is 1 from the start. |
| `Nonlinear` | `{"Nonlinear": ...}`, value: [Loading](#loading) | Displacements and stresses on the way of loads under which the part yields, bends far or is of rubber. |
| `Drop` | `{"Drop": ...}`, value: [Fall](#fall) | A fall onto a hard floor. |
| `Impact` | `{"Impact": ...}`, value: [Hit](#hit) | Bodies that fly against a wall or against each other. |
| `FlowThrough` | `{"FlowThrough": ...}`, value: [ThroughFlow](#throughflow) | A gas or liquid in the hollow of the bodies. It takes the loads `Inlet` and `OpenEnd`, those of heat except `Radiation`, and `MovingWall`; no restraints. |
| `FlowAround` | `{"FlowAround": ...}`, value: [StreamAround](#streamaround) | A stream around the bodies. It takes the loads of heat except `Radiation`, and `MovingWall`; no restraints. |
| `Form` | `{"Form": ...}`, value: [StudyForm](#studyform) | A kind that is described by a form: its name and its settings. |
| `Combined` | `"Combined"` | The solutions of its inputs, each times its factor, added up. It has no restraints and loads of its own. |

Members of `Frequency`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `modes` | integer >= 0 |  | yes | How many modes, 1 to 100. |

Members of `Buckling`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `factors` | integer >= 0 |  | yes | How many load factors, 1 to 50. |
| `turned` | boolean |  | no | Also those of the loads turned round. Default: no. |

Members of `HeatOverTime`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `end` | number | s | yes | How long it runs, from 0; above 0. |
| `start` | number | °C | yes | The even temperature the part starts at, when no temperatures go into the study. |
| `accuracy` | number | K | yes | The error a step may make; above 0. |
| `kept` | integer >= 0 |  | yes | So many moments are kept, evenly spread, 2 to 200. |
| `settles` | number | K | no | It ends when no temperature would change by more than this any more, above 0. Default: it does not end so. |
| `until` | number | °C | no | It ends when the warmest place gets here, from below or above. Default: it does not end so. |

Members of `Fatigue`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `comes` | [Repeats](#repeats) |  | yes | How the loads come and go. |
| `wanted` | number |  | yes | The repeats the part has to stand, 1 or more. |
| `by_strain` | boolean |  | no | `true`: by local strains, for few cycles. Default: by the S-N curve. |
| `made` | [AsMade](#asmade) |  | no | Surface, size and scatter of the parts. Default: like the polished bars of the curve. |
| `judged` | [Judging](#judging) |  | no | The rules it counts by. Default: those the material and the loads ask for. |
| `notch` | [NotchRule](#notchrule) |  | no | The stress that counts at a sharp notch; `Peak` when `by_strain`, and without a `size` in `made` when not `Peak`. Default: `Peak`. |
| `meet` | [EventsMeet](#eventsmeet) |  | no | What the load events do to each other; only when `comes` is `Events`. Default: `Worst`. |
| `clean` | number |  | no | Turns smaller than this share of the range of a history are left out, 0 to 0.5; only when `comes` is `History`. Default: 0. |

Members of `Rotor`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `most` | number | 1/min | yes | From rest up to this speed; above 0. |
| `running` | number | 1/min | no | The speed it is made for; 0: not said. Default: 0. |
| `motions` | integer >= 0 |  | yes | How many motions are followed, 1 to 20. |
| `also` | number |  | no | Besides once a turn it is driven so many times a turn. Default: 0, nothing. |
| `twisting` | boolean |  | no | `true`: the shaft twists about its axis instead of bending across it. Default: no. |
| `running_to` | number | 1/min | no | It runs at every speed from `running` up to this one. Default: 0, at one speed. |
| `apart` | number |  | no | How far the critical speeds should be from where it runs, as a part of the running speed. Default: 0, not said. |
| `harmless` | number |  | no | A critical speed whose peak is no more than so many times as high as at rest may be anywhere. Default: 0, none may. |
| `map` | [StiffnessRange](#stiffnessrange) |  | no | The critical speeds are worked out for bearings of every stiffness in this range too. Default: they are not. |

Members of `Harmonic`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shaking` | [Shaking](#shaking) |  | yes | What shakes the part. |
| `from` | number | Hz | yes | The lowest frequency; 0 or above. |
| `to` | number | Hz | yes | The highest one; above `from`. |
| `full` | boolean |  | no | Worked out by the full equations, with every damper and the loss of every body as they are, instead of by natural motions; one support that moves alone cannot be taken so. Default: `false`. |
| `looked` | [Looked](#looked) |  | no | The frequencies looked at. Default: `Even` 200. |
| `rate` | number |  | no | It runs through the range so fast, octaves in a minute, 0 or above; `from` is then above 0. The values are those of a slow run; the cycles are kept for the life. Default: 0, it stays as long as is needed. |

Members of `MotionOverTime`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shaking` | [Shaking](#shaking) |  | yes | What shakes the part. |
| `end` | number | s | yes | How long it is followed, from 0; above 0. |

#### StudyForm

A kind of study that is described by a form.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `form` | string |  | yes | The name of the form (`bladed_wheel`). A reader that does not know it refuses the file. |
| `settings` | object: string to any JSON value |  | no | By their names: a number, `true` or `false`, or the name of what is chosen. A reader refuses a name or a value it does not know. What is not said is as usual. |

#### Shaking

What shakes a part, and how it loses the motion.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `by` | [ShakenBy](#shakenby) |  | yes | What moves. The sizes are g for a base, times their size for loads. |
| `modes` | integer >= 0 |  | yes | So many of the lowest natural motions are taken, 1 to 100. |
| `damping` | number |  | yes | The damping of each motion as a part of the critical one, between 0 and 1. |
| `only` | integer >= 0 |  | no | The id of the only restraint that moves; the others stand still. Absent: all move. |
| `link` | number |  | no | How much random loads know of each other, 0 (each goes its own way) to 1 (together). Absent: 1. |
| `by_material` | boolean |  | no | `true`: each motion is damped by the materials it strains; `damping` is that of a material without its own. Default: `false`. |
| `sum` | [Together](#together) |  | no | How the largest values of the motions in a shock make one. Default: `ByNearness`. |
| `stiff` | [Stiff](#stiff) |  | no | How the parts of stiff motions, which go with the ground, add up in a shock. Default: `ByChance`. |
| `beside` | [SupportsGo](#supportsgo) |  | no | How the supports shake beside each other, of a random vibration or a shock of a base. Default: `AsOne`. |
| `ground` | number | mm | no | Of a shock whose supports do not shake as one: the largest way of the ground. Default: 0, not said: it cannot be computed. |
| `second` | [TwoDampings](#twodampings) |  | no | The damping changes with the frequency as a sum of parts of the mass and the stiffness: `damping` holds at its first frequency. It does not count with `by_material`. Absent: the same at all frequencies. |

#### Stiff

How the parts of motions add up that are much stiffer than the shaking is fast.

| Alternative | JSON form | Meaning |
|---|---|---|
| `ByChance` | `"ByChance"` | As those of all others. |
| `ByFrequency` | `"ByFrequency"` | In step with the ground, more and more of them between two frequencies the spectrum has. |
| `ByGround` | `"ByGround"` | In step with the ground by the ground's acceleration over that of the motion. |

#### SupportsGo

How the supports of a part shake beside each other, all along one axis and with one strength.

| Alternative | JSON form | Meaning |
|---|---|---|
| `AsOne` | `"AsOne"` | As one. |
| `Apart` | `{"Apart": ...}`, value: number | Each by itself, and between every two of them this part in common, 0 to 1. |
| `Wave` | `{"Wave": ...}`, value: [Running](#running) | A wave runs from one to the other. |
| `Worst` | `"Worst"` | Of a shock only: nothing is known of it, and what each support does by itself adds up. |

#### Running

A wave that runs along the ground.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `along` | integer >= 0 |  | yes | The axis it runs along: 0 X, 1 Y, 2 Z. |
| `speed` | number | mm/s | yes | So fast it is seen to run; negative: against the axis. Not 0. |
| `loss` | number |  | yes | How much of its likeness it loses on the way, 0 to 10: over the distance `d` and at `w` rad/s `exp(-(loss w d / shear)²)` of it is left. |
| `shear` | number | mm/s | yes | The speed of shear waves in the ground, above 0. |

#### TwoDampings

Two frequencies with their damping; neither the part of the mass nor that of the stiffness may come out negative.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | number | Hz | yes | Where the damping of the case holds. |
| `to` | number | Hz | yes | Where `ratio` holds; above `from`. |
| `ratio` | number |  | yes | A part of the critical damping, between 0 and 1. |

#### Looked

The frequencies of a sweep, 1 to 2000 steps; there are always more round the natural ones.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Even` | `{"Even": ...}`, value: integer >= 0 | So many even steps. |
| `PerOctave` | `{"PerOctave": ...}`, value: integer >= 0 | So many in each octave; the range begins above 0. |

#### LoadSwing

A load of a harmonic case that does not swing as the others do.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `load` | integer >= 0 |  | yes | The id of the load; each at most once. |
| `times` | number |  | yes | So many times its size. |
| `degrees` | number | ° | yes | So far it runs ahead of the loads that are not named, -360 to 360. |

#### HeldScheme

The steps a gas burns by, as the text of the file they were read from: the sections ELEMENTS, SPECIES, THERMO and REACTIONS in the usual columns. A reader MUST NOT compute with a scheme it does not understand wholly.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | What it is called, such as the name of its file. |
| `text` | string |  | yes | The text; both together are 8 MiB at most. |
| `heats` | string |  | no | The text of a second file with the heats of its gases (THERMO). Default: none, the first one has them. |

#### Loading

What may happen to the part, and how its loads go.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `way` | [Way](#way) |  | yes | The way of the loads. |
| `times` | number |  | yes | They grow to so many times their size; above 0. |
| `yields` | boolean |  | yes | Metals yield along the curve of their material. |
| `large` | boolean |  | yes | Balance on the deformed shape, however far it moves. |
| `kept` | integer >= 0 |  | yes | So many states are kept on each way from one end to the next, 1 to 50. |
| `hours` | number | h | no | So long the largest load stands while metals creep. Absent: they do not. |
| `beyond` | [Falling](#falling) |  | no | It is followed beyond the largest load it carries. Only with `Up` and without `hours`. |
| `bent` | [Bent](#bent) |  | no | It is a little bent before any load, as it would buckle. |
| `damped` | boolean |  | no | Weak damping leads it over a snap to its next balance. Not with `beyond` or `hours`. Default: no. |
| `itself` | number |  | no | Bodies touch themselves where they fold, with this friction, 0 or more. Only with `large`. Absent: they go through themselves. |
| `eased` | boolean |  | no | Overlaps of faces that can part come little by little, over the first way or step. Default: at once. |
| `drawn` | [DrawnLoaded](#drawnloaded) |  | no | The part is drawn as it is under its loads, and the shape before them is looked for. Only with `Up` or `Steps`, without `beyond` and `bent`. Absent: it is drawn without load. |
| `puts_right` | boolean |  | no | The nodes inside a body go to better places when its elements get bad on the way. Only with `large`; not with `beyond`, `damped`, `drawn` or the way `Steps`. Default: no. |

#### Fall

A fall onto a hard floor.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `blow` | [Blow](#blow) |  | yes | How it hits. |
| `height` | number | mm | yes | From where it is let go; above 0. |
| `floor` | array of number |  | no | The way out of the floor: three numbers, not all 0, of any length. Default: straight against the fall. |

#### Hit

Bodies that fly against a wall, or one of them against the others.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `blow` | [Blow](#blow) |  | yes | How it hits. |
| `speed` | number | m/s | yes | At the start; above 0. |
| `flies` | integer >= 0 |  | no | The id of the analysed body that flies against the others. Absent: all fly against the shields, or without any against a hard wall. |
| `shields` | array of integer >= 0 |  | no | The ids of the analysed bodies that should hold what flies, 8 at most. Absent: none. |
| `thrown` | [Thrown](#thrown) |  | no | What flies was let go by a body that turned; `speed` and the way and turning of `blow` do not count then. |

#### Thrown

The turning of what flies until it was let go: each place starts with the speed it had there.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `about` | [Toward](#toward) |  | yes | The way of the axis. |
| `along` | array of number |  | no | Another way than along an axis of the part: three numbers, not all 0, of any length. |
| `through` | `[x, y, z]` | mm | yes | A point of it. |
| `turns` | number | 1/min | yes | Right-handed about its way; not 0. |
| `piece` | [Piece](#piece) |  | no | Only this piece of the body flies, and the rest of it turns on. Absent: all of it flies. |

#### Piece

The piece that breaks off a turning body: what lies beyond a plane.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y, z]` | mm | yes | A point of the plane. |
| `toward` | array of number |  | yes | Square to the plane, toward the piece: three numbers, not all 0, of any length. |
| `of` | `[x, y, z]` |  | no | Of all beyond the plane only what hangs together with this place, mm. Absent: all of it. |

#### Blow

What a drop and an impact have in common.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `toward` | [Toward](#toward) |  | yes | The way it goes. |
| `along` | array of number |  | no | Another way than along an axis: three numbers, not all 0, of any length. |
| `turns` | number | 1/min | no | What flies turns about its centre of mass, right-handed about `about`. Absent: 0. |
| `about` | [Toward](#toward) |  | no | The axis it turns about. Absent: `NegZ`. |
| `friction` | number |  | yes | The friction of all that touches. |
| `sliding` | [FrictionOfSliding](#frictionofsliding) |  | no | It is less while faces slide. Default: always the same. |
| `itself` | boolean |  | no | A body touches itself where it folds. Default: it goes through itself. |
| `rigid` | array of integer >= 0 |  | no | The ids of the analysed bodies that do not bend, 8 at most. Default: none. |
| `added` | number |  | no | Small elements get up to this part of the mass of their body more, for longer steps: 0 to 0.05. Default: 0. |
| `filter` | integer >= 0 | Hz | no | The force is also told through the filter of this channel class: 60, 180, 600 or 1000. Default: 0, only as it is. |
| `yields` | boolean |  | yes | Metals yield along the curve of their material. |
| `breaks_at` | number |  | yes | An element breaks at this plastic strain; 0: nothing breaks. |
| `breaks_pull` | number | MPa | no | An element also breaks at this largest pull; for brittle materials. Default: 0, not by it. |
| `breaks_step` | number |  | no | An element that allows less than this part of the first step in time is taken out, 0 to 0.5. Default: 0, none is. |
| `follow` | number | ms | yes | How long it is followed; 0: until it is clear of the floor. |
| `kept` | integer >= 0 |  | yes | So many moments are kept, 2 to 100. |

#### FrictionOfSliding

Friction falls from that at rest to this one with the speed v, as exp(-falls v).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `friction` | number |  | yes | Of fast sliding, no more than at rest. |
| `falls` | number | s/mm | yes | How soon it falls. |

#### Toward

The way a body goes, along an axis of the part.

| Alternative | JSON form | Meaning |
|---|---|---|
| `X` | `"X"` | Along X. |
| `Y` | `"Y"` | Along Y. |
| `Z` | `"Z"` | Along Z. |
| `NegX` | `"NegX"` | Against X. |
| `NegY` | `"NegY"` | Against Y. |
| `NegZ` | `"NegZ"` | Against Z. |

#### ThroughFlow

A flow through the hollow of the bodies.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `flow` | [Flowing](#flowing) |  | yes | The fluid and how it is computed. |
| `is_fluid` | boolean |  | yes | The body is not the wall but the fluid itself. |

#### StreamAround

A stream around the bodies.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `flow` | [Flowing](#flowing) |  | yes | The fluid and how it is computed. |
| `speed` | number | m/s | yes | Far away; 0 only when warm fluid rises. |
| `toward` | [Toward](#toward) |  | yes | The way it goes. |
| `stands_on` | [StandsOn](#standson) |  | yes | What the bodies stand on. |
| `angles` | array of number |  | no | How far its way is turned from `toward`, degrees, below 90: up, away from `down`, and then to its left with `down` below. Of a stream along `down` up is the next axis. The first is 0 when the bodies stand on something. Default: [0, 0]. |
| `mirror` | [Toward](#toward) |  | no | The bodies are one half; the other is their mirror image beyond this side of them. The stream goes along that side, and nothing falls or stands across it. Absent: the bodies are whole. |

#### StandsOn

What the bodies in a stream stand on, on the side `down` points to. It is square to the stream's way only for `Nothing`.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Nothing` | `"Nothing"` | The stream is all around. |
| `Floor` | `"Floor"` | A floor that is still. |
| `Road` | `"Road"` | A floor that goes with the stream. |

#### Flowing

What both kinds of flow have in common.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `medium` | [Medium](#medium) |  | yes | What flows. |
| `shear` | [FlowShear](#flowshear) |  | no | Its viscosity follows how fast it is sheared, and that of `medium` does not count. Only of `Own`, laminar and steady, without `fast` and `grains`. |
| `temperature` | number | °C | yes | The temperature its values are taken at, which a stream has. |
| `pressure` | number | Pa | yes | The absolute pressure its density is taken at; above 0. |
| `fast` | boolean |  | no | Its density follows its pressure, as it must near the speed of sound and beyond. Only of air and of own values of a gas. Default: false. |
| `gas` | [FlowGas](#flowgas) |  | no | With `fast`: by which law, and what its open ends do. Default: a thin gas whose ends hold their pressure. |
| `swirls` | [Swirls](#swirls) |  | yes | Does it swirl? |
| `eddies` | [FlowEddies](#floweddies) |  | no | Where it swirls: by which equations. Default: the usual ones and nothing more. |
| `heat` | [FlowHeat](#flowheat) |  | yes | What is computed of the heat. |
| `follows` | boolean |  | no | With heat: the values of a fluid of the library are those at the temperature it has in each place, its density too. Without `fast` and `burns`. Default: false. |
| `rubs_warm` | boolean |  | no | With heat: what its friction costs warms it. Without `fast` and `burns`. Default: false. |
| `shine` | [FlowShine](#flowshine) |  | no | With heat: warm walls shine at each other too. Without `fast` and `burns`, and only with the `section` `Whole`. Absent: they do not. |
| `in_solid` | boolean |  | yes | With heat: it runs through the bodies too. |
| `down` | [Toward](#toward) |  | yes | The way things fall. |
| `cells` | [FlowCells](#flowcells) |  | yes | How fine the cells are, when `cell_size` is 0. |
| `cell_size` | number | mm | yes | 0: told by the size of the openings or the bodies. |
| `at_walls` | integer >= 0 |  | yes | How often the cells at walls are halved, 0 to 4. |
| `across` | integer >= 0 |  | no | Cells across a narrow gap, 2 to 40. Absent: six, with cells halved once more for it. |
| `bending` | [FlowBending](#flowbending) |  | no | Smaller cells where faces bend. |
| `refine` | [FlowRefine](#flowrefine) |  | no | Cells get smaller where the flow wants it. Does nothing with `time` and `burns`. |
| `section` | [FlowSection](#flowsection) |  | no | What it is computed on. Default: `Whole`. |
| `closing` | [FlowClosing](#flowclosing) |  | no | In the hollow of bodies: their gaps are closed. |
| `layers` | [FlowLayers](#flowlayers) |  | no | Which thin layers of flat cells stand on the walls. Not with `fast`, `in_solid` and `burns`. Default: `Mesh`. |
| `rounds` | integer >= 0 |  | yes | Rounds at most, 10 to 20000. |
| `begins` | [FlowBegins](#flowbegins) |  | no | What the steady flow begins from, when no input `begun` says it. Default: `Rest`. |
| `ends` | [FlowEnds](#flowends) |  | no | When its rounds may end before all balances. Default: `Stands`. |
| `short_steps` | boolean |  | no | Shorter steps from round to round, and a simple scheme until little is out of balance: for a flow that blows up. Default: false. |
| `time` | [FlowOverTime](#flowovertime) |  | no | How it is followed over time. Absent: the steady flow. |
| `carries` | number | m²/s | no | It carries a substance that spreads by itself so fast. |
| `grains` | [FlowGrains](#flowgrains) |  | no | Small grains it carries. |
| `ice` | [FlowIce](#flowice) |  | no | Around bodies: it carries a cloud of cold drops that leaves ice on them. |
| `burns` | [FlowFire](#flowfire) |  | no | A fuel burns in it. Only of `Air` through bodies, with heat, and without `fast`, `in_solid`, `time`, `carries`, `gases`, `age` and `people`. |
| `gases` | [FlowGases](#flowgases) |  | no | Gases that mix into it. Only of `Air` without `fast` and `burns`. |
| `age` | boolean |  | no | How long ago the fluid in each place came in is computed. Only through bodies, without `fast` and `burns`. Default: false. |
| `people` | [FlowPeople](#flowpeople) |  | no | People who have to feel well in it. Only of `Air` through bodies, with heat, without `fast` and `burns`. |

#### Medium

A gas or liquid.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Air` | `"Air"` | Air as a perfect gas. |
| `Water` | `"Water"` | Water. |
| `TurbineOil` | `"TurbineOil"` | Oil for gas turbines, MIL-PRF-23699. |
| `Kerosene` | `"Kerosene"` | Kerosene, Jet A. |
| `Own` | `{"Own": {...}}`, members below | Its values as typed, the same everywhere. |

Members of `Own`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `density` | number | kg/m³ | yes | Above 0. |
| `viscosity` | number | Pa·s | yes | Above 0. |
| `conductivity` | number | W/(m·K) | yes | Above 0. |
| `heat_capacity` | number | J/(kg·K) | yes | Above 0. |
| `expansion` | number | 1/K | yes | How much its volume grows with the temperature. |

#### Swirls

Does a flow swirl?

| Alternative | JSON form | Meaning |
|---|---|---|
| `Told` | `"Told"` | Told by its Reynolds number. |
| `Laminar` | `"Laminar"` | No. |
| `Turbulent` | `"Turbulent"` | Yes. |
| `Frictionless` | `"Frictionless"` | It has no friction: walls let it slide by. Without heat, `fast` and `burns`. |

#### FlowEddies

How the turbulence of a flow is told, where it has any.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `model` | [FlowModel](#flowmodel) |  | yes | The equations of the turbulence. |
| `bends` | boolean |  | yes | Swirl and bent walls damp it or feed it. Does nothing with `Stresses`. |
| `corners` | boolean |  | yes | It drives the flow into the corners of ducts. Does nothing with `Stresses` and `fast`. |
| `warm_layers` | boolean |  | yes | Warm layers over cold ones damp it. Does nothing but with `Rising` heat, and nothing with `Quick`, `Stresses` and `fast`. |
| `compared` | boolean |  | yes | A steady flow is computed again by other equations, to see how much hangs on them. Does nothing with `time` and `burns`. |
| `onset` | [FlowOnset](#flowonset) |  | no | Of bodies in a stream: where their layers turn turbulent. Does nothing but with the `Usual` model, and nothing with `fast`, `in_solid` and `burns`. Default: `AtOnce`. |

#### FlowShine

Warm walls of a flow shine at each other, alike at all wave lengths and evenly to all sides.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `walls` | number |  | yes | The part of a black body's light that walls send out and take up, 0 to 1, where no load `shining_wall` says otherwise. |
| `swallows` | number | 1/m | no | The part of the light the fluid swallows on each metre, 0 or more. Default: 0, it is clear. |
| `around` | number | °C | no | How warm is what walls see through openings or far away. Absent: as what would come in from there. |
| `sun` | [FlowSun](#flowsun) |  | no | The sun shines on the walls. Does nothing where `swallows` is above 0. Absent: it does not. |

#### FlowSun

The sun on the walls of a flow. It stands still.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `by` | [SunBy](#sunby) |  | yes | Where it stands and how strong it is. |
| `takes` | number |  | yes | The part of its light that walls take up, 0 to 1, where no load `shining_wall` says otherwise. |
| `through` | number |  | no | The part of it that comes through glass before the bodies, 0 to 1. Default: 1. |

#### SunBy

Where the sun stands and how strong it is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Given` | `{"Given": {...}}`, members below | As it is typed. |
| `Place` | `{"Place": ...}`, value: [SunHere](#sunhere) | Under a clear sky at a place and a time, with the light of the sky and of the ground. |

Members of `Given`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `towards` | `[x, y, z]` |  | yes | The way to it along the axes of the bodies: not all 0, of any length. |
| `strength` | number | W/m² | yes | Square to that way; 0 or more. Sky and ground add nothing. |

#### SunHere

A place on earth and a time.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `latitude` | number | ° | yes | -90 to 90, north positive. |
| `longitude` | number | ° | yes | -180 to 180, east positive. |
| `day` | array of integer |  | yes | Year (1950 to 2050), month and day by the clock there. |
| `hour` | number | h | yes | By the clock there, 0 to 24. |
| `zone` | number | h | yes | By how much that clock is ahead of Greenwich, -12 to 14. |
| `height` | number | m | no | Above the sea, 0 to 5000. Default: 0. |
| `north` | [Toward](#toward) |  | yes | The axis of the bodies that points north. Where it stands upright by `down`, the next axis does. |
| `clouds` | number |  | no | The part of all its light that clouds keep away, 0 to 1. Default: 0. |

#### FlowGas

A gas that is pressed together.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `law` | [GasLaw](#gaslaw) |  | yes | How its density follows its pressure. |
| `quiet` | number |  | no | With `time`: open ends let waves out, and hold their pressure by this part of what a wave across the room would do, 0 or more. Absent: they hold it at once, and throw waves back. |

#### GasLaw

How the density of a gas follows its pressure and its temperature.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Thin` | `"Thin"` | Pressure over density grows evenly with the temperature. Below 20 kg/m³. |
| `Dense` | `{"Dense": ...}`, value: [Critical](#critical) | A cubic law, for gas under pressure and near boiling, below 400 kg/m³. The heat capacity of the fluid is that of the thin gas. |

#### Critical

The point above which no pressure makes a gas a liquid.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `temperature` | number | K | yes | Above 0. |
| `pressure` | number | Pa | yes | Above 0. |
| `acentric` | number |  | yes | The acentric factor: how far its molecules are from balls; -0.5 to 1. |

#### FlowOnset

Where the layers on bodies in a stream turn turbulent.

| Alternative | JSON form | Meaning |
|---|---|---|
| `AtOnce` | `"AtOnce"` | At the front edge. |
| `Behind` | `{"Behind": ...}`, value: number | So far behind the foremost place of the bodies, mm. |
| `Found` | `{"Found": ...}`, value: [FlowStir](#flowstir) | Found, by two equations more. |
| `FoundInPlace` | `{"FoundInPlace": ...}`, value: [FlowStir](#flowstir) | Found, by one equation more. |

#### FlowStir

How stirred a stream arrives at the bodies.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `percent` | number | % | yes | How much its speed goes up and down, of the speed; above 0, 50 at most. |
| `ratio` | number |  | yes | The viscosity its eddies add over that of the fluid; above 0. |

#### FlowModel

The equations of the turbulence of a flow.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Usual` | `"Usual"` | Two, k and omega, with a limit to the shear stress. |
| `Quick` | `"Quick"` | One, for bodies in a stream. Not with `burns`. |
| `Tunable` | `{"Tunable": {...}}`, members below | Two with free factors, none of which changes the layer on an even wall. |
| `Stresses` | `"Stresses"` | One for each of the six stresses, for strong swirl. Not with `fast` and zones that turn. |
| `Followed` | `{"Followed": {...}}`, members below | None: the large eddies are followed in time, those smaller than a cell told by a formula. Does nothing but with `time` in even steps, without `heat`, `fast`, `carries`, `grains`, `gases`, `age` and `burns`, and in the `section` `Whole`: there it is `Usual`. |

Members of `Tunable`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `leaves` | number |  | yes | 0.7 to 2.5: the larger, the sooner a flow leaves its wall. |
| `wall_heat` | number |  | yes | -2 to 2: heat at walls where a flow comes back to them. |
| `mixes` | number |  | yes | -0.2 to 1: how strongly free layers mix. |
| `jets` | number |  | yes | 0 to 1.2: how far that is taken back in round jets. |

Members of `Followed`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `small` | number |  | yes | How far eddies smaller than a cell mix, over its size, 0.1 to 0.6. |
| `long` | number | mm | yes | Of the eddies that enter: the length over which their speed goes together. 0: that of the averaged flow computed before. |
| `seed` | integer >= 0 |  | yes | Another one makes other eddies, 0 to 9999. |

#### FlowLayers

Which thin layers of flat cells stand on the walls of a flow.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Mesh` | `"Mesh"` | Those of its mesh (`layers` of a LocalSize), on their faces. |
| `Film` | `"Film"` | On all walls, the middle of the first about 1 from the wall in wall units, by a friction estimated before. |
| `Law` | `"Law"` | The same with about 40, where the law of the wall holds. |

#### FlowSection

What a flow is computed on.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Whole` | `"Whole"` | The whole room. |
| `Flat` | `{"Flat": {...}}`, members below | A section square to an axis, for what goes on alike along it. What passes and pushes is that of 1 m. |
| `Round` | `{"Round": {...}}`, members below | A slice around an axis, for what is round. |

Members of `Flat`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `axis` | integer >= 0 |  | yes | 0, 1 or 2 for x, y and z. |
| `at` | number | mm | yes | The place on the axis. |

Members of `Round`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `axis` | integer >= 0 |  | yes | 0, 1 or 2 for x, y and z. |
| `through` | array of number | mm | yes | A point of the axis. |

#### FlowRefine

Cells get smaller where a steady flow wants it, until its numbers stand.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rounds` | integer >= 0 |  | yes | How often at most, 1 to 8. |
| `within` | number |  | yes | It ends when no number moves by more than this part, twice running; above 0 and below 1. |
| `numbers` | boolean |  | yes | For forces and losses, not for the picture as a whole. |

#### FlowBending

How small cells are at faces that bend.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `angle` | number | ° | yes | The face turns by no more in one cell; above 0, 90 at most. |
| `least` | number | mm | yes | None is made smaller for it; above 0. |

#### FlowClosing

Gaps in the bodies that are closed, so that a flow does not run out.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `gap` | number | mm | yes | Up to this width; above 0. |
| `inner` | array of number | mm | yes | A place in the room the fluid has. |

#### FlowShear

A viscosity over the rate of shear, with the numbers its law asks for.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `law` | [ShearLaw](#shearlaw) |  | no | Default: `Powers`. |
| `exponent` | number |  | no | The power of the rate the stress follows: 0.1 to 2 of `Powers`, 0 to 1 of the others. Default: 0.5. |
| `factor` | number | Pa·sⁿ | no | Of `Powers`; above 0. Default: 1. |
| `yields` | number | Pa | no | Of `Powers`: below this stress it does not flow. Default: 0. |
| `slowest` | number | 1/s | no | Of `Powers`: sheared slower than this it gets no thicker; above 0. Default: 0.01. |
| `rest` | number | Pa·s | no | Of `Melt` and `Between`: the viscosity at rest, above 0. Default: 1000. |
| `limit` | number | Pa | no | Of `Melt`: the stress of the viscosity at rest at which it is half as thick; above 0. Default: 25000. |
| `fast` | number | Pa·s | no | Of `Between`: the viscosity it falls to. Default: 0.001. |
| `time` | number | s | no | Of `Between`: it begins to thin at one over this; above 0. Default: 1. |
| `halves` | number | K | no | With heat: this much warmer it is half as thick at rest; a melt also begins to thin at twice the rate then. 0: warmth changes nothing. Default: 0. |

#### ShearLaw

How a viscosity follows the rate of shear.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Powers` | `"Powers"` | The stress is `yields` plus `factor` times the rate to the power `exponent`. |
| `Melt` | `"Melt"` | `rest / (1 + (rest rate / limit)^(1 - exponent))`. |
| `Between` | `"Between"` | `fast + (rest - fast) (1 + (time rate)²)^((exponent - 1) / 2)`. |

#### FlowBegins

What a steady flow begins from.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Rest` | `"Rest"` | Rest, or the stream around the bodies. |
| `Coarse` | `"Coarse"` | The same flow in cells four times and then twice as large, as far as these are not too few. |
| `Last` | `"Last"` | The result the study had before it was changed; from rest where there is none. |

#### FlowEnds

When the rounds of a steady flow may end before all balances.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Stands` | `"Stands"` | Forces and pressure losses changed by less than 0.01 % for long. |
| `Rough` | `"Rough"` | They are known to 1 %: what they still have to creep and the doubt of their mean together are less. |
| `Usual` | `"Usual"` | They are known to 0.3 %. |
| `Careful` | `"Careful"` | They are known to 0.1 %. |
| `Settled` | `"Settled"` | Never. |

#### FlowHeat

What is computed of the heat in a flow.

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | Nothing. |
| `Carried` | `"Carried"` | The flow carries heat and is not changed by it. |
| `Rising` | `"Rising"` | Warm fluid also rises. |

#### FlowCells

How fine the cells of a flow are.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Coarse` | `"Coarse"` | 0.7 times as fine as usual. |
| `Usual` | `"Usual"` | About ten cells across the narrowest opening, or sixteen along the bodies, before those at the walls are halved. |
| `Fine` | `"Fine"` | 1.4 times as fine. |

#### Amount

How much fluid enters; a negative amount leaves.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Speed` | `{"Speed": ...}`, value: number | The mean speed, m/s. |
| `Volume` | `{"Volume": ...}`, value: number | All faces together, l/min. |
| `Mass` | `{"Mass": ...}`, value: number | All faces together, kg/s. |

#### FlowZone

What a flow meets in the bodies of a zone.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Filter` | `{"Filter": {...}}`, members below | A filter or packing: each metre of it takes `linear` v + `square` v² of pressure, v the mean speed. |
| `Fan` | `{"Fan": {...}}`, members below | A fan without its blades. |
| `Rotor` | `{"Rotor": {...}}`, members below | The walls inside turn. |
| `Heater` | `{"Heater": ...}`, value: number | It makes so much heat, W. |
| `Bed` | `{"Bed": {...}}`, members below | A bed of grains: its loss follows from both and from the fluid (Ergun). |
| `Plate` | `{"Plate": {...}}`, members below | A thin plate with sharp holes: `((sqrt((1 - open) / 2) + 1 - open) / open)²` times the dynamic pressure before it over the whole thickness of the body. |
| `Honeycomb` | `{"Honeycomb": {...}}`, members below | Narrow passages along one way. |
| `Curve` | `{"Curve": {...}}`, members below | A fan by its curve: `rise (1 - (Q / most)²)`, at `turns` with `turns²` times the pressure and `turns` times the flow. |

Members of `Filter`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `linear` | number | Pa·s/m² | yes | 0 or more. |
| `square` | number | Pa·s²/m³ | yes | 0 or more. |

Members of `Fan`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rise` | number | Pa | yes | What it adds to the pressure. |
| `toward` | [Toward](#toward) |  | yes | The way it blows. |

Members of `Rotor`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `turns` | number | 1/min | yes | By the right hand about the axis of its first round face. |
| `positions` | integer >= 0 |  | no | Positions of the wheel the flow is computed in, 1 to 12, spread over the way from one blade to the next. Default: 1, as drawn. |
| `blades` | integer >= 0 |  | no | Blades of the wheel, 1 to 200; counts with more positions than one. Default: 1. |

Members of `Bed`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `grain` | number | mm | yes | The size of the grains, 0 or more; 0: nothing is there. |
| `open` | number |  | yes | The part of it that is empty, between 0 and 1. |

Members of `Plate`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `open` | number |  | yes | The part of its area that is holes, 0.02 to 0.95; 1: nothing is there. |
| `toward` | [Toward](#toward) |  | yes | The way through it. |

Members of `Honeycomb`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `linear` | number | Pa·s/m² | yes | As of a filter, along the passages. |
| `square` | number | Pa·s²/m³ | yes | The same. |
| `across` | number |  | yes | So many times as much across them, 1 or more. |
| `toward` | [Toward](#toward) |  | yes | The way of the passages. |

Members of `Curve`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rise` | number | Pa | yes | What it adds to the pressure when nothing passes, 0 or more. |
| `most` | number | l/min | yes | What passes when it adds nothing, 0 or more. |
| `turns` | number |  | yes | It runs at so many times the speed these were measured at, above 0. |
| `toward` | [Toward](#toward) |  | yes | The way it blows. |

#### FlowOverTime

How a flow is followed over time.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `runs` | number | s | yes | How long; above 0. |
| `steps` | integer >= 0 |  | yes | Steps, 2 to 100000: all alike, or with `pace` where they begin to be looked for. |
| `kept` | integer >= 0 |  | yes | Moments kept for pictures, 1 to 60. |
| `from_rest` | boolean |  | yes | It begins at rest, not from the steady flow. |
| `bodies_at` | number | °C | no | Where heat runs through the bodies: how warm they are at the start. Absent: as the steady flow makes them, or from rest as warm as what flows. |
| `pace` | [FlowPace](#flowpace) |  | no | How long the steps are. Default: `Even`. |
| `crossed` | number |  | no | Cells the flow may cross in a step that is found; above 0. Default: 5. |
| `means_from` | number | s | no | Means and swings are taken from here on. Absent: over the later half. |
| `tone` | number | Hz | no | How far the pressure swings at this frequency is shown everywhere; above 0. |
| `place` | array of number | mm | no | Pressure and speed are followed here. |
| `listener` | [FlowListener](#flowlistener) |  | no | Around bodies: who hears the force that swings on them. |

#### FlowPace

How long the steps in time of a flow are.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Even` | `"Even"` | All alike. |
| `Rough` | `"Rough"` | Each may do 0.001 of the speed of the flow wrong. |
| `Usual` | `"Usual"` | 0.0003. |
| `Careful` | `"Careful"` | 0.0001. |

#### FlowListener

Somebody far away who hears the force that swings on a body.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | array of number | mm | yes | The place. |
| `sound` | number | m/s | yes | Speed of sound in the fluid; above 0. |
| `slice` | [FlowSlice](#flowslice) |  | no | Only a slice of a long body is computed. |

#### FlowSlice

A slice of a long body in a flow.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `width` | number | mm | yes | Of what is computed; above 0. |
| `long` | number | mm | yes | Of the real body; above 0. |
| `alike` | number | mm | yes | Eddies go alike over this width; above 0. |

#### FlowGrains

Small grains or drops a flow carries.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number | µm | yes | Above 0. With `spread` the size 36.8 % of the mass is coarser than. |
| `spread` | [GrainSpread](#grainspread) |  | no | They differ in size. Absent: all are alike. |
| `density` | number | kg/m³ | yes | Above 0. |
| `count` | integer >= 0 |  | yes | How many are followed, 1 to 5000. |
| `sinks` | boolean |  | yes | They sink by their weight. |
| `eddies` | boolean |  | no | The eddies of a turbulent flow throw them about. Default: false, they feel the mean flow alone. |
| `at_walls` | [GrainAtWall](#grainatwall) |  | no | What walls do with them that no load `grain_wall` says more of. Default: `Sticks`. |
| `seed` | integer >= 0 |  | no | Another one gives another run of chance. Default: 0. |
| `acts` | [GrainActs](#grainacts) |  | no | What they do beside flying. Absent: they go along and nothing feels them. |

#### GrainSpread

Grains of many sizes: of the mass exp(-(d / `diameter`)^`evenness`) is coarser than d.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `evenness` | number |  | yes | The larger, the more alike; 0.3 to 20. |
| `least` | number | µm | yes | None is smaller; above 0. |
| `most` | number | µm | yes | None is larger; above `least`. |

#### GrainAtWall

What a wall does with a grain that hits it.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Sticks` | `"Sticks"` | It stays there. |
| `Bounces` | `{"Bounces": {...}}`, members below | It keeps these parts of its speed. |
| `HardOnMetal` | `"HardOnMetal"` | It keeps the parts quartz keeps on an aluminium alloy, by how steeply it hits. |
| `Wets` | `{"Wets": {...}}`, members below | Drops join a film on it. |

Members of `Bounces`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `square` | number |  | yes | Square to the wall, 0 to 1. |
| `along` | number |  | yes | Along it, 0 to 1. |

Members of `Wets`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `splashes` | number |  | yes | The Weber number, by the speed square to the wall, from which a drop splashes; 0 or more. |
| `thrown` | number |  | yes | The part of such a drop that comes back, 0 to 1. |

#### GrainActs

What the grains of a flow do beside flying.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `amount` | number | kg/kg | yes | So much of them for each kg of fluid that enters; above 0. A load `spray_nozzle` tells its own amount. |
| `pushes` | boolean |  | yes | The flow feels them. |
| `capacity` | number | J/(kg·K) | yes | Heat a solid grain holds; above 0. |
| `wear` | [GrainWear](#grainwear) |  | no | They eat the walls away. Absent: not told. |
| `drops` | [GrainDrops](#graindrops) |  | no | They are drops. Absent: they are solid. |

#### GrainWear

What a wall struck by hard grains is like.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `hardness` | number | GPa | yes | After Vickers; above 0. |
| `constant` | number |  | yes | Of the pair of materials; above 0. With 1 the wear is told for each unit of it. |

#### GrainDrops

What drops in a flow do.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `liquid` | [DropLiquid](#dropliquid) |  | yes | What they are of. |
| `dries` | boolean |  | yes | They dry and boil; the flow then has heat. |
| `breaks` | boolean |  | yes | Fast gas breaks them. |
| `joins` | number |  | no | Two that meet below this Weber number are one after; above 0. Absent: they do not meet. |

#### DropLiquid

The liquid of drops.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Water` | `"Water"` | Water near 25 °C. |
| `Own` | `{"Own": ...}`, value: [OwnLiquid](#ownliquid) | Its values as typed. |

#### OwnLiquid

A liquid of one kind; all but `boils_at` above 0.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `viscosity` | number | Pa·s | yes | Of the liquid. |
| `tension` | number | N/m | yes | Of its surface. |
| `heat_capacity` | number | J/(kg·K) | yes | Of the liquid. |
| `latent` | number | J/kg | yes | Heat of evaporation. |
| `boils_at` | number | °C | yes | At one atmosphere. |
| `molar_mass` | number | g/mol | yes | Of its vapour. |
| `vapour_capacity` | number | J/(kg·K) | yes | Heat its vapour holds. |
| `spreads` | number | m²/s | yes | How fast its vapour spreads in the gas. |

#### FlowIce

The cloud of cold drops a stream carries, and what is asked of its ice.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number | µm | yes | Half of the water is in smaller drops; above 0. |
| `evenness` | number |  | no | The drops differ in size, after Rosin and Rammler: the larger, the more alike, 0.3 to 20. Absent: all are alike. |
| `water` | number | g/m³ | yes | Liquid water in the air; above 0. |
| `moist` | number |  | yes | Vapour in the air, as a part of what it takes over water, 0 to 1. |
| `minutes` | number | min | yes | How long it lasts; above 0. |
| `shots` | integer >= 0 |  | no | The shape is renewed after each, 1 to 20. Default: 1. |
| `nose` | number | mm | no | The exchange of heat on what faces the stream is that at the front line of a round nose of this diameter; above 0. Absent: that of the flow. |
| `body_at` | number | °C | no | The bodies are kept so cold; below 0. Absent: they take no heat. |

#### FlowFire

A gaseous fuel that burns in a flow of air. The `share` of what enters is the stream of fuel.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `fuel` | [FlowFuel](#flowfuel) |  | yes | What burns. |
| `by` | [BurnsBy](#burnsby) |  | yes | How fast. `OneStep` only of `Methane` and `Propane`, `TwoSteps` only of `Methane`. |
| `idle` | number |  | yes | Nitrogen in the stream of fuel, as a part of its mass, 0 to 0.95. |
| `oxygen` | number |  | yes | Oxygen in the air by amount, 0.05 to 1. |
| `shine` | number |  | no | The part of the light of the gas its walls take up, 0.01 to 1. Absent: the gas gives off none. |

#### FlowFuel

A fuel, as a gas.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Methane` | `"Methane"` | Natural gas is mostly this. |
| `Propane` | `"Propane"` | Propane. |
| `Hydrogen` | `"Hydrogen"` | Hydrogen. |
| `Kerosene` | `"Kerosene"` | The vapour of kerosene, as one substance. |

#### BurnsBy

How fast gases burn.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Mixing` | `"Mixing"` | As soon as they are mixed. |
| `OneStep` | `"OneStep"` | No faster than one reaction to carbon dioxide and water. |
| `TwoSteps` | `"TwoSteps"` | No faster than two reactions, the first to carbon monoxide. |

#### FlowGases

Gases that mix into the air of a flow. A load form `gases_in` on the faces where air enters says how much of each it brings.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kinds` | array of [CarriedGas](#carriedgas) |  | yes | Three; the first is not `None`, those that are stand last, and no other stands twice. |
| `weighs` | boolean |  | yes | The mixture is as heavy as it is: light gases rise. |

#### CarriedGas

A gas beside the air.

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | Nothing. |
| `Water` | `"Water"` | Water vapour. With heat it settles on walls colder than its dew point. |
| `CarbonDioxide` | `"CarbonDioxide"` | Carbon dioxide. |
| `CarbonMonoxide` | `"CarbonMonoxide"` | Carbon monoxide. |
| `Methane` | `"Methane"` | Methane. |
| `Propane` | `"Propane"` | Propane. |
| `Hydrogen` | `"Hydrogen"` | Hydrogen. |
| `Helium` | `"Helium"` | Helium. |
| `Ammonia` | `"Ammonia"` | Ammonia. |
| `Oxygen` | `"Oxygen"` | Oxygen beyond that of the air. |
| `Argon` | `"Argon"` | Argon beyond that of the air. |

#### FlowPeople

The people in a room, for how warm they feel.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `met` | number | met | yes | What a body makes of heat, 0.8 to 4; 1 met is 58.15 W/m². |
| `work` | number | met | no | What of it goes into outward work. Default: 0. |
| `clo` | number | clo | yes | The clothes, 0 to 2; 1 clo is 0.155 m²·K/W. |
| `humidity` | number |  | yes | The relative humidity, 0 to 1, where no water vapour mixes into the air. |
| `draught` | [FlowDraught](#flowdraught) |  | no | Which numbers tell of the draught. Default: `Usual`. |

#### FlowDraught

The numbers of the formula for how many a draught troubles.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Usual` | `"Usual"` | 3.413, 0.369 and the power 0.622. |
| `Older` | `"Older"` | 3.14, 0.37 and the power 0.62. |

#### Way

The way of the loads.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Up` | `"Up"` | From nothing to the largest. |
| `UpAndOff` | `"UpAndOff"` | The same, and off again. |
| `ToAndFro` | `"ToAndFro"` | Up, to the opposite and up again. |
| `Steps` | `"Steps"` | Each load and bolt as `steps` of the study says; `times`, `kept` and `hours` of the loading do not count. |

#### Falling

The way beyond the largest load.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `down_to` | number |  | yes | It ends when the load has fallen to this part of its largest value, 0 to 0.95. |
| `step` | number | mm | yes | No place moves further in one step; 0: a hundredth of the size of the part. |

#### Bent

A buckling shape the part has before any load.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shape` | integer >= 0 |  | yes | Which buckling shape under its loads, 1 to 10. |
| `by` | number | mm | yes | How far the place that is off most is from the part as designed; above 0. |

#### DrawnLoaded

How the shape before the loads is looked for.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `within` | number | mm | yes | No place ends further than this from where it is drawn; 0: a ten thousandth of the size of the part. |
| `rounds` | integer >= 0 |  | yes | The study is run so many times at most in each way it is tried, 2 to 60. |

#### LoadStep

A step of a nonlinear case. What it does not name stays as the step before left it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name in the table. |
| `hours` | number | h | no | So long it takes, while metals creep. Default: 0, at once. |
| `kept` | integer >= 0 |  | no | So many states of it are kept, 1 to 50, the last at its end. Default: 1. |
| `moved` | number |  | no | How many times the displacements the restraints ask for, at its end. Absent: as before, at first 0. |
| `cells` | array of [StepCell](#stepcell) |  | no | What changes, each item once. Default: nothing. |
| `changes` | array of [StepChange](#stepchange) |  | no | What comes or goes at its start, each item once. Default: nothing. |

#### StepCell

What a step does with one load or bolt; it goes there straight.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `item` | integer >= 0 |  | yes | The id of a load of the study or of a bolt among the connections. 0: what other studies and analyses load it with. |
| `times` | number |  | yes | A load goes to so many times its size, a bolt to so many times its `preload`; at 0 it is loose. A bolt a later step does not name keeps the length it came to; one no step names is tightened before the first. |

#### StepChange

A body, a connection between faces or a restraint that is there from a step on, or no longer. What comes in the first change that names it was not there before.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `item` | integer >= 0 |  | yes | The id of a body, of a connection or of a restraint of the study. |
| `there` | boolean |  | yes | It comes; else it goes. |
| `free_at` | number | °C | no | Of a body that comes: the temperature at which it is without stress. Default: that of its places then. |

#### ShakenBy

What moves.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Loads` | `"Loads"` | The loads of the study, all together. |
| `X` | `"X"` | What holds the part, along X. |
| `Y` | `"Y"` | The same along Y. |
| `Z` | `"Z"` | The same along Z. |

#### Together

How the largest values of motions make one.

| Alternative | JSON form | Meaning |
|---|---|---|
| `ByNearness` | `"ByNearness"` | The complete quadratic combination. |
| `Squares` | `"Squares"` | The root of the sum of the squares. |
| `Within10` | `"Within10"` | The squares and the products of those within 10 % of each other. |
| `AllAtOnce` | `"AllAtOnce"` | The sum of the sizes. |

#### Refinement

When the refinement of the mesh ends.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `target` | number |  | yes | The estimated error to reach, percent of the energy norm. Of a field it does not count. |
| `passes` | integer >= 0 |  | yes | The most meshes, the first one included, 2 to 8. |
| `settles` | number |  | no | How much the value the study is about may still change from one mesh to the next, percent, above 0 and below 100. Absent: only the error counts; of a field, whose numbers have to change by less twice running: 1. |
| `by_stress` | boolean |  | no | Of a static or nonlinear case: that value is the largest von Mises stress, not the largest displacement. Default: false. |
| `most_nodes` | integer >= 0 |  | no | No mesh with more nodes, all bodies together, is computed. Absent: no limit of its own. |
| `coarser` | number |  | no | Where nothing happens elements may become so many times as large as the mesh asks for, above 1 and up to 8. Absent: never larger. |

#### Slice

A slice that stands for the bodies: a cut across them, or half the section of a round one.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `way` | [SliceWay](#sliceway) |  | yes | What the slice stands for. |
| `toward` | array of number |  | yes | Across the plane of the slice, of a round one along its axis: three numbers of any length, not all 0. |
| `point` | array of number |  | no | Of a round one: a point of its axis, mm. Default: the origin. |
| `off_middle` | number |  | no | Of a flat one: how far its plane lies from the middle of what all bodies have in common, mm, along `toward`. Default: 0. |
| `depth` | number |  | no | Of `FlatStrain` and `FlatEnds`: the length its loads are for, mm, above 0. Absent: as drawn. |

#### SliceWay

What a slice stands for.

| Alternative | JSON form | Meaning |
|---|---|---|
| `FlatStress` | `"FlatStress"` | A thin plate: no stress across it. |
| `FlatStrain` | `"FlatStrain"` | A long body between ends that do not give: no strain across. |
| `FlatEnds` | `"FlatEnds"` | A long body whose ends stay flat, but move and tilt. |
| `Round` | `"Round"` | All the way round an axis. |

#### Varies

A value for each place of the part as drawn.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `by` | [VariesBy](#variesby) |  | yes | Where the values come from. |
| `axes` | [PointAxes](#pointaxes) |  | no | The directions places are told along. Default: `Part`. |
| `at` | array of number | mm | no | The point they are counted from. Absent: the origin of the part. |
| `sums` | array of number |  | no | Of a pressure: six numbers, the force in N and the moment about that point in N·m, along the directions, that it has to come to. A reader changes the values as little as it can for that. Absent: what the values give. |

#### VariesBy

Where values that differ from place to place come from.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Formula` | `{"Formula": ...}`, value: string | A formula in the language of the parameters. It may name `x`, `y`, `z` (the place), `r` (how far it is from the third direction through the point), all lengths, and `angle` (the way round that direction, from the first one). |
| `Points` | `{"Points": {...}}`, members below | Values at points. |

Members of `Points`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rows` | array of array of number |  | yes | Rows of four: the place, mm, and the value there. At least one, at most 100000. |
| `between` | [Spreading](#spreading) |  | no | How values go on between them. Default: `Distance`. |
| `beyond` | [OffPoints](#offpoints) |  | no | What holds where none of them is near. Default: `Refused`. |

#### Spreading

How values go on between points.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Nearest` | `"Nearest"` | That of the nearest one. |
| `Distance` | `"Distance"` | A mean of those around, the nearer the more. |
| `Linear` | `"Linear"` | Straight, in triangles between points of one plane. |
| `Smooth` | `"Smooth"` | A smooth surface through all of them. |

#### OffPoints

What holds farther from every point than twice what the points are apart, or outside their triangles.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Refused` | `"Refused"` | Nothing: the study is not computed. |
| `Nearest` | `"Nearest"` | The value of the nearest point. |
| `Nothing` | `"Nothing"` | 0. |

#### Input

A result of another study that goes into this one. The studies and their inputs form a graph without circles; what leads back stands in `back` of the study. A reader MUST refuse a file that has an input it cannot compute.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | integer >= 0 |  | yes | The id of the study the result comes from. |
| `what` | string |  | yes | Which result. `solution`: the displacements and stresses, of a static or combined case that is on the same mesh and not refined, into a combined case, or of any such case into a fatigue case; `second` and `constant`: the same into a fatigue case, as the other end of its cycle and as stresses that are always there; `third` and `fourth`: two more for the load events of a fatigue case, which for all four also takes the stresses of thin parts that are not of plies, and of frames; `loaded`: a static case with its loads, on the same mesh and not refined, whose state a buckling, frequency or response case is about, with its temperatures when it has some; `temperature`: the temperatures of a study of heat, on any mesh, as strain into a static case, as the start of a study of heat over time, as those of the walls of a flow, or as the mean of each body into an `alternating` field; `losses`: the heat an alternating field, an electromagnetic wave or a leaking insulator makes in the bodies, into a study of heat; `residual_stress`: the stresses left in a printed part cut off its plate, on any mesh into a static case and on the same mesh into a fatigue case; `left`: the unbalance an impact leaves in a body that let pieces go, into an unbalance case; `swinging`: a harmonic case whose part sends out sound; `sounding`: a study of sound whose result is judged; `warmth`: the temperatures of the metal of a burst or fatigue case, of a study of heat on the same mesh; `course_of_heat`: the temperatures over time of a creep life case; `film`: the film coefficients and the temperatures of the fluid at the walls of a flow computed with heat, into a study of heat; `solved`: a study of any kind that is computed from the shape, into an `adjoint`, which works out how a result of it changes with the shape; `mean_push` and `hardest_push`: what the grains of a bulk flow case or the liquid of a splashing case did to the walls, on any mesh, as forces into a static case, one of the two; `flow_push`: the pressure over that around and the friction of a flow on the walls (of a free surface case at the moment they bore most), on any mesh, as forces into a static case; `begun`: the speeds and pressures of a flow, whatever its cells, into another flow, whose rounds begin from them instead of from what its `begins` says; `bearing`: the stiffness and damping of a calculated bearing over the speed, into a `ShaftBearing` of a rotor or unbalance case, whose own stiffness then does not count and whose damping is added; `bearing_heat`: the heat such a bearing makes at its running speed, times `factor`, into a `HeatFlow` of a study of heat, whose own value then does not count; `cut_from`: the displacements of a static case that sees this detail roughly, on any mesh, for the faces `AsInStudy` of a static case; `condensed`: a condensed part, into a `mechanism`, whose body then bends, or into a rotor or unbalance case, whose bearings then stand on it; `condensed_second` and `condensed_third`: two more into a `mechanism`; `course`: a line over time of a study of a network, named by `course`, into a load or a table of this study, whose own value then does not count: a study through time follows it, another one has its value at `moment`. No other value is defined. |
| `factor` | number |  | no | How many times it counts; of a `course` into a table of loads: the value of the line at which they act once (the stresses of turning go with the square of the speed). Default: 1. |
| `moment` | [Moment](#moment) |  | no | Of a result over time, which moment goes in. Default: `Last`. |
| `free_at` | number | °C | no | Of temperatures: the temperature at which the part is free of stress. Absent: 20. |
| `by_place` | boolean |  | no | Of `temperature` into a static case or a `bladed_wheel`: the stiffness and the strength of the materials are those of the temperature at each place, not of one for a whole body; the strain always follows the place. No other study has it. Default: false. |
| `both_ways` | boolean |  | no | Of `film` into a steady heat case: the flow is computed again with the temperatures of the walls until both agree. Default: false. |
| `to` | integer >= 0 |  | no | Of `bearing` and `bearing_heat`: the id of the restraint or load of this study whose values it gives. MUST be there for these two; of `course`: the load that follows it, absent when it goes into a table. No others have it. |
| `course` | [CourseFrom](#coursefrom) |  | no | Of `course`: which line it is. MUST be there for it and for no others. |

#### Back

A result that comes back into a study it was made with. The study it comes from takes, directly or not, a result of this one by `inputs`. A reader MUST refuse a file where it does not, where `inputs` give the same result too, or where an input of that study has `both_ways`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | integer >= 0 |  | yes | The id of the study the result comes from. |
| `what` | string |  | yes | Which result: `temperature`, of a `HeatSteady` case, into a study that is not over time. No other value is defined. |
| `limit` | number |  | no | They agree when a round changes the result by less than this part of its size, above 0 and below 1; temperatures are measured from that of the materials. Default: 0.001. |
| `most` | integer >= 0 |  | no | The most rounds, 2 to 500. Default: 30. |
| `way` | [BackWay](#backway) |  | no | How the values of the next round follow. Default: `Found`. |
| `part` | number |  | no | Of `Part`: how much of the change is taken in each round; of `OneNumber` and `Rounds`: in the first one. Above 0, 1 at most. Default: 0.5. |
| `goes_on` | boolean |  | no | The first round has the values of the last run. Default: false, it has none. |

#### BackWay

How the values a round starts with follow from those before.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Found` | `"Found"` | As they came while that is fast, else as in `Rounds`. |
| `AsItIs` | `"AsItIs"` | As they came. |
| `Part` | `"Part"` | A part of the change. |
| `OneNumber` | `"OneNumber"` | A part of the change that is found from the last two rounds (Aitken). |
| `Rounds` | `"Rounds"` | From all rounds before, by least squares. |

#### CourseFrom

A line of a chart over time. Lines of `temperature` and `metal` are K, of `pressure` MPa against vacuum, of `speed` turns per minute, of `flow` kg/s, all over s. A load takes one line of each of these quantities at most.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `chart` | string |  | yes | The name of the chart: one of these five. |
| `line` | string |  | yes | The name of the line, that of a component or point. |
| `into` | string |  | no | The setting of this study whose table over time it gives. Absent: it goes to the load `to` of the input. |

#### Moment

A moment of a result over time.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Last` | `"Last"` | The only one, or the last. |
| `At` | `{"At": ...}`, value: number | The one at this time, s. |

#### RestraintItem

A restraint on faces.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name in the tree (`Clamp.1`). |
| `supports` | array of [Support](#support) |  | yes | The faces. |
| `groups` | array of integer >= 0 |  | no | The ids of face groups whose faces it stands on too. Default: none. |
| `what` | [Restraint](#restraint) |  | yes | What it does. |
| `over_time` | array of array of number |  | no | Of `Directions` in an impact: factors on its displacements at times, each `[s, factor]`, by rising time; straight between them, the last one from then on. Default: it holds at rest. |

#### Restraint

What a restraint does to its faces.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Clamp` | `"Clamp"` | No point moves. |
| `SurfaceSlider` | `"SurfaceSlider"` | Points slide along the face, not off it. |
| `Directions` | `{"Directions": {...}}`, members below | Points are held or moved along chosen directions. |
| `Elastic` | `{"Elastic": {...}}`, members below | The faces rest on springs, which also pull. |
| `Resting` | `{"Resting": {...}}`, members below | The faces lie on something that presses but does not pull. Only in static and nonlinear studies. |
| `ShaftBearing` | `{"ShaftBearing": {...}}`, members below | A round seat turns in a bearing. Only in a rotor or unbalance study. |
| `Wheel` | `"Wheel"` | The bodies of its faces turn along as rigid wheels. Only in a rotor or unbalance case. |
| `AsInStudy` | `"AsInStudy"` | The faces are a cut through a larger body: each point moves as in the static study that goes in as `cut_from`. Only in a static study of a single part. |
| `Point` | `{"Point": {...}}`, members below | The faces are held at one point, on them or away from them. Only in static, nonlinear, frequency and response studies. |

Members of `Directions`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `axes` | [SupportAxes](#supportaxes) |  | yes | What the directions are. |
| `values` | any JSON value | mm | yes | Three values: the displacement of every point along each direction, 0 to hold it, `null` to leave it free. |

Members of `Elastic`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `across` | number | N/mm³ | yes | The pressure that moves the faces by 1 mm square to them, 0 or more. |
| `along` | number | N/mm³ | yes | The same along them. |

Members of `Resting`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `across` | number | N/mm³ | no | As in `Elastic`. `null` or absent: what they lie on does not give way. |
| `along` | number | N/mm³ | yes | The same along them, where they are pressed. |

Members of `ShaftBearing`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `stiffness` | number | N/mm | yes | The force that moves the shaft by 1 mm square to its axis. |
| `damping` | number | N·s/mm | yes | The force at 1 mm/s square to the axis, 0 or more. |
| `faster` | [BearingAt](#bearingat) |  | no | Other values at a higher speed. Absent: they stay the same. |
| `uneven` | [UnevenBearing](#unevenbearing) |  | no | Other values down than across; `stiffness` and `damping` are then those across. Not together with `faster`. |

Members of `Point`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | array of number | mm | no | The point. Absent: the middle of the faces. |
| `axes` | [PointAxes](#pointaxes) |  | no | The directions of the motions. Default: `Part`. |
| `motions` | array of [Motion](#motion) |  | yes | Six: along the three directions, then about them. What is `Driven` moves the faces by so much. |
| `stiff` | boolean |  | no | The faces move with the point as one stiff piece. Default: false, they stay free to deform and their mean motion is held. |
| `within` | number | mm | no | Only what lies this near to the line through the point along the third direction is held. Absent: all of the faces. |

#### BearingAt

What a bearing does at a speed; up to it the values change evenly from those at rest, beyond it they stay.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `speed` | number | 1/min | yes | The speed, above 0. |
| `stiffness` | number | N/mm | yes | As at rest. |
| `damping` | number | N·s/mm | yes | As at rest. |

#### UnevenBearing

What a bearing does down when that is not what it does across. Across is a quarter turn on from down, the way the shaft turns.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `down` | [DownAxis](#downaxis) |  | yes | Which axis goes down. |
| `stiffness` | number | N/mm | yes | Its stiffness down. |
| `damping` | number | N·s/mm | yes | Its damping down. |
| `coupled_stiffness` | array of number | N/mm | no | The force down for a way across and the force across for a way down. Default: none. |
| `coupled_damping` | array of number | N·s/mm | no | The same for speeds. Default: none. |

#### DownAxis

The axis that goes down across a shaft.

| Alternative | JSON form | Meaning |
|---|---|---|
| `X` | `"X"` | The x axis. |
| `Y` | `"Y"` | The y axis. |
| `Z` | `"Z"` | The z axis. |

#### StiffnessRange

The stiffnesses the bearings of a rotor are tried with.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `least` | number | N/mm | yes | The smallest one, above 0. |
| `most` | number | N/mm | yes | The largest one. |

#### SupportAxes

Three directions square to each other.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Part` | `"Part"` | X, Y and Z of the part. |
| `Face` | `"Face"` | Those of the first face: radial, tangential and axial of a cylinder or a cone; of a plane two directions in it (the X and Y of its frame) and the one square to it. |

#### PointAxes

The three directions of what acts at a point.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Part` | `"Part"` | X, Y and Z of the part. |
| `Face` | `"Face"` | Those of the first face: of a cylinder or a cone X and Y of its frame and its axis, of a plane X and Y of its frame and the direction square to it. |
| `Turned` | `{"Turned": ...}`, value: array of number | Those of the part turned about its X, then its Y, then its Z, rad. |

#### LoadItem

A load on faces or on the whole body.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name in the tree (`Pressure.1`). |
| `supports` | array of [Support](#support) |  | yes | The faces, for a force also edges or corners; none for a load on the body. |
| `groups` | array of integer >= 0 |  | no | The ids of face groups whose faces it stands on too. Default: none. |
| `what` | [Load](#load) |  | yes | What it does. |
| `over_time` | array of array of number |  | no | Of a load of heat in a study over time: its main value at times, each `[s, value]`, by rising time; straight between them, two at one time are a jump. The main value is the only one, or `around`. Of another load in a blow: factors on it. Default: the value does not change. |
| `rows` | array of array of number |  | no | Of a `Form`: the table typed for it, all rows of the length its form says. Default: none. |
| `varies` | [Varies](#varies) |  | no | Of a `Pressure`, `HeatFlux`, `Convection` or `FixedTemperature`: how it differs from place to place. The number of a pressure (values in MPa) and of a heat flux (W/m²), and the film coefficient of a convection (W/(m²·K)), is then how many times these values act. To a fixed temperature the values are added, K. Numbers over time are those numbers. A reader MUST NOT compute the study without it. A pressure only in static cases of whole bodies, nonlinear and response studies; the others only in studies of heat of whole bodies. Absent: the same everywhere. |

#### Sees

What radiating faces see.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Surroundings` | `"Surroundings"` | Surroundings much larger than the part. |
| `EachOther` | `"EachOther"` | Each other and all faces of the study with this setting, and the surroundings past them. |
| `Closed` | `"Closed"` | Each other only: together they close a space. |

#### Moving

A spot of heat that moves, with a bell-shaped spread.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `power` | number | W | yes | What the part takes in, 0 or more. |
| `radius` | number | mm | yes | 86 % of it lies within this radius; above 0. |
| `speed` | number | mm/s | yes | Above 0. |
| `begins` | number | s | yes | When it sets off, 0 or more. Before that and after its end it gives no heat. |
| `from` | array of number | mm | yes | Where its way starts, when no edges are picked for it. |
| `to` | array of number | mm | yes | Where that ends. |

#### Load

What a load does.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Pressure` | `{"Pressure": ...}`, value: number | MPa, square to the faces; positive pushes into the part. |
| `DistributedForce` | `{"DistributedForce": ...}`, value: array of number | The total force over all the faces together: x, y, z in N along the part's axes. |
| `NormalForce` | `{"NormalForce": ...}`, value: number | The total force in N, as an even pressure over all the faces together; positive pushes into the part. |
| `Remote` | `{"Remote": {...}}`, members below | A force and a moment at a point, carried to the faces, which stay free to deform. |
| `Bearing` | `{"Bearing": ...}`, value: array of number | The total force in N of a pin on one side of a cylinder, square to its axis (the part along the axis does not count). |
| `Liquid` | `{"Liquid": {...}}`, members below | The pressure of a liquid at rest on the faces below its surface. |
| `Acceleration` | `{"Acceleration": ...}`, value: array of number | The pull on the whole body, x, y, z in m/s². Its weight is 9.80665 the way it falls. |
| `Rotation` | `{"Rotation": {...}}`, members below | The whole body turns about a line: the axis of its face, else the line given. |
| `Temperature` | `{"Temperature": ...}`, value: number | How many K the whole body is warmer than when it was free of stress. |
| `FixedTemperature` | `{"FixedTemperature": ...}`, value: number | Heat: the temperature of the faces, °C. |
| `HeatFlow` | `{"HeatFlow": ...}`, value: number | Heat: W through all the faces together; positive goes into the part. |
| `HeatFlux` | `{"HeatFlux": ...}`, value: number | Heat: W/m² through the faces; positive goes into the part. |
| `Convection` | `{"Convection": {...}}`, members below | Heat: a gas or liquid passes the faces. |
| `Radiation` | `{"Radiation": {...}}`, members below | Heat: the faces radiate. |
| `StillAir` | `{"StillAir": {...}}`, members below | Heat: air rises or sinks along the faces by itself; the film follows from their size and place. |
| `HeatSource` | `{"HeatSource": ...}`, value: number | Heat: W made inside the bodies its faces are on, together; without faces in all of them. |
| `FrictionHeat` | `{"FrictionHeat": ...}`, value: number | Heat: W made where the faces rub on those of another body, together, 0 or more. |
| `HeatSymmetry` | `"HeatSymmetry"` | Heat: the flat faces lie in planes of symmetry, at which radiation between faces is mirrored. |
| `MovingHeat` | `{"MovingHeat": ...}`, value: [Moving](#moving) | Heat over time: a spot that runs over the faces, along their edges listed with them or straight. |
| `Voltage` | `{"Voltage": ...}`, value: number | Heat of a current: the voltage of the faces, V. |
| `Current` | `{"Current": {...}}`, members below | Heat of a current. |
| `Inlet` | `{"Inlet": {...}}`, members below | Flow: fluid enters through all holes of its flat faces, and through the ends of the passages its other faces are walls of. |
| `OpenEnd` | `{"OpenEnd": {...}}`, members below | Flow: such ends open into still surroundings. |
| `MovingWall` | `{"MovingWall": {...}}`, members below | Flow: walls that move or are rough. |
| `Form` | `{"Form": ...}`, value: [LoadForm](#loadform) | A load only the kinds described by forms have. |
| `Zone` | `{"Zone": ...}`, value: [FlowZone](#flowzone) | Flow: the bodies of these faces are no walls but mark a part of the room. |

Members of `Remote`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `force` | array of number | N | yes | The force. |
| `moment` | array of number | N·m | yes | The moment about the point. |
| `at` | array of number | mm | no | The point. Absent: the middle of the faces. |
| `axes` | [PointAxes](#pointaxes) |  | no | The directions of both. Default: `Part`. |
| `follows` | boolean |  | no | With large displacements both turn along with the faces. Default: false, they keep their direction in space. |

Members of `Liquid`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `density` | number | kg/m³ | yes | The density of the liquid. |
| `level` | number | mm | yes | How far its surface is from the origin along `up`. |
| `up` | array of number |  | yes | The direction out of the liquid; of any length but zero. |

Members of `Rotation`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `speed` | number | 1/min | yes | How fast it turns. |
| `spin_up` | number | rad/s² | yes | How fast it gains speed. |
| `point` | array of number | mm | yes | A point of the line it turns about, when it stands on no face. |
| `direction` | array of number |  | yes | The direction of that line; of any length but zero. |

Members of `Convection`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `film` | number | W/(m²·K) | yes | The film coefficient, 0 or more. |
| `around` | number | °C | yes | The temperature of the gas or liquid. |
| `film_over_time` | boolean |  | no | `over_time` of the load is that of the film and not of `around`. Default: false. |

Members of `Radiation`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `emissivity` | number |  | yes | 0 to 1. |
| `around` | number | °C | yes | The temperature of the surroundings. |
| `sees` | [Sees](#sees) |  | no | What the faces see. Default: `Surroundings`. |

Members of `StillAir`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `around` | number | °C | yes | The temperature of the air away from the faces. |
| `up` | array of number |  | yes | The direction away from the ground; of any length but zero. |

Members of `Current`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `amps` | number | A | yes | Into the part through all the faces together. |
| `one_voltage` | boolean |  | yes | The faces have one voltage; else the current is even over their area. |

Members of `Inlet`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `amount` | [Amount](#amount) |  | yes | How much enters through all the faces together. |
| `temperature` | number | °C | yes | Of what enters. |
| `share` | number |  | no | The part of it that is the substance the flow carries or the stream of fuel, 0 to 1. Default: 0. |
| `stir` | number |  | no | How far its speed wavers, as a part of it, above 0 to 0.5; the eddies are 0.07 of the bore. Absent: 0.05 with eddies of ten times the own viscosity. |
| `swirl` | number | ° | no | It turns about the middle of each opening, by the right hand about the way in: so steeply it goes, -75 to 75. Default: 0. |

Members of `OpenEnd`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `pressure` | number | Pa | yes | Of the still surroundings, over that around. |
| `temperature` | number | °C | yes | Of what comes in. |
| `share` | number |  | no | The part of it that is the substance the flow carries or the stream of fuel, 0 to 1. Default: 0. |
| `loss` | number |  | no | A grille there takes so many times the dynamic pressure of what passes, 0 or more. Default: 0. |
| `even` | boolean |  | no | `pressure` is the mean of the static pressure over each opening, which differs from place to place as the flow brings it; `loss` then does not count. Default: `false`. |

Members of `MovingWall`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `slides` | array of number | m/s | yes | How the walls move along themselves. |
| `turns` | number | 1/min | yes | How fast they turn about the axis of their first round face. |
| `roughness` | number | mm | yes | The height of their sand grains; 0: smooth. |
| `slips` | boolean |  | no | They are no walls for the flow, but the plane it is mirrored at: it slides along without friction. The other members then do not count. Default: false. |

#### LoadForm

A load that is described by a form.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `form` | string |  | yes | The name of the form (`sector_cuts`). A reader that does not know it refuses the file. |
| `settings` | object: string to any JSON value |  | no | By their names: a number, `true` or `false`, or the name of what is chosen. A reader refuses a name or a value it does not know. What is not said is as usual. |

#### Sensor

A value watched in the tree. The value itself is not stored here.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name in the tree (`Energy.1`). |
| `what` | [SensorKind](#sensorkind) |  | yes | What it watches; it must fit the kind of the study. |

#### SensorKind

What a sensor watches.

| Alternative | JSON form | Meaning |
|---|---|---|
| `MaxDisplacement` | `"MaxDisplacement"` | The largest displacement of a static, nonlinear or response case. |
| `MaxVonMises` | `"MaxVonMises"` | The largest von Mises stress of a static, nonlinear or response case. |
| `Energy` | `"Energy"` | The strain energy of a static case. |
| `Mass` | `"Mass"` | The mass of the body. |
| `Frequencies` | `"Frequencies"` | The frequencies of a frequency case. |
| `Safety` | `"Safety"` | The yield strength of the material over the largest von Mises stress. |
| `VonMisesAway` | `"VonMisesAway"` | The largest von Mises stress away from false peaks (`StressPeaks`). |
| `SafetyAway` | `"SafetyAway"` | The yield strength of the material over that stress. |
| `Error` | `"Error"` | The estimated error of a static case. |
| `Highest` | `"Highest"` | The highest temperature. |
| `Lowest` | `"Lowest"` | The lowest temperature. |
| `HeatIn` | `"HeatIn"` | The heat that goes in: W, over time J. |
| `FatigueSafety` | `"FatigueSafety"` | The smallest factor on the loads of a fatigue case at which the wanted life is just reached. |
| `FatigueLife` | `"FatigueLife"` | The shortest life of a fatigue case. |
| `PlasticStrain` | `"PlasticStrain"` | The largest plastic strain of a nonlinear case, a drop or an impact. |
| `LoadReached` | `"LoadReached"` | How many times its loads could act in a nonlinear case. |
| `FloorForce` | `"FloorForce"` | The largest force of the floor or wall in a drop or an impact. |
| `PressureLoss` | `"PressureLoss"` | The most total pressure a flow loses between its ends. |
| `FlowRate` | `"FlowRate"` | All that enters a flow. |
| `Fastest` | `"Fastest"` | The largest speed of a flow. |
| `FlowForce` | `"FlowForce"` | The force of a flow on its walls. |
| `DragNumber` | `"DragNumber"` | The drag number of bodies in a stream. |
| `MaxAcceleration` | `"MaxAcceleration"` | The largest acceleration of a response case, g. |
| `CriticalSpeed` | `"CriticalSpeed"` | The first speed at which unbalance shakes a rotor. |
| `LoadFactor` | `"LoadFactor"` | How many times the loads can grow until the part buckles. |
| `Form` | `{"Form": ...}`, value: string | A number of a kind described by a form: the name of the form, a point and the name of the number (`bladed_wheel.lowest`). |

#### Solution

The numbers of a solution. They hold only while `stamp` equals the stamp of the document and the part now; a reader that cannot work the stamp out MUST NOT show them as current.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `stamp` | string |  | yes | What it was computed from, as a hash (section 3). |
| `nodes` | integer >= 0 |  | yes | The number of nodes of the mesh. |
| `elements` | integer >= 0 |  | yes | The number of its elements. |
| `values` | [Values](#values) |  | yes | What came out, by the kind of the study. |
| `bodies` | array of [SolvedBody](#solvedbody) |  | no | Which nodes belong to which body. Default: none, there is one. |
| `joints` | array of [JointValue](#jointvalue) |  | no | What each connection carries. Default: nothing known. |
| `notes` | array of string |  | no | What the computation has to say, in words. Default: nothing. |
| `peaks` | [StressPeaks](#stresspeaks) |  | no | The highest stresses and what is known of them. Absent: they were not looked at. |
| `made_of` | array of [MadeOf](#madeof) |  | no | What `stamp` is of, one by one, to say what changed. It never makes a solution hold: only `stamp` does. Default: not known. |
| `rounds` | array of [RoundValue](#roundvalue) |  | no | What each mesh of a refinement gave, the last one that of the solution; a static case has them in its values. Default: none. |

#### RoundValue

What one mesh of a refinement gave a study that is no static case.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `nodes` | integer >= 0 |  | yes | The number of nodes, all bodies together. |
| `elements` | integer >= 0 |  | yes | The number of elements. |
| `error` | number |  | no | The estimated error, percent of the energy norm. Absent: it could not be told. |
| `value` | number |  | no | What the study is about: the lowest frequency (Hz), the lowest load factor, the highest temperature (°C), the largest displacement (mm) or, with `by_stress`, stress (MPa); of a field its energy (J), of a `resonator` its lowest frequency (Hz). Absent: there is none. |
| `change` | number |  | no | The largest change since the mesh before of what is watched, percent. Absent for the first mesh. |

#### StressPeaks

The highest von Mises stresses of a solution. A false peak belongs to the model and not to the part: it grows with every finer mesh.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `highest` | array of [HighPlace](#highplace) |  | yes | The highest places over all bodies, the highest first. |
| `away` | array of [AwayValue](#awayvalue) |  | yes | The largest stress away from false peaks, for each body that has such a place. |

#### HighPlace

A place of a high stress.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `von_mises` | number | MPa | yes | The largest of all steps. |
| `at` | array of number | mm | yes | Where, on the part as designed. |
| `step` | integer >= 0 |  | yes | The step it is of, from 0. |
| `body` | integer >= 0 |  | no | The id of the analysed body. Absent: the only solid. |
| `false_by` | [FalseBy](#falseby) |  | no | Why it may be false. Absent: nothing says so. |
| `trial` | [PeakTrial](#peaktrial) |  | no | What finer meshes made of it. Absent: not tried. |

#### FalseBy

What lies where a stress may have no limit.

| Alternative | JSON form | Meaning |
|---|---|---|
| `InnerCorner` | `{"InnerCorner": ...}`, value: number | A sharp inner corner: the angle of its material, degrees. |
| `SupportBorder` | `"SupportBorder"` | The border of a support. |

#### PeakTrial

A place computed again on meshes made finer only there.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `meshes` | array of array of number |  | yes | For each mesh the size of the elements there in mm and the stress in MPa, `[mm, MPa]`, coarse to fine. |
| `found` | [Tried](#tried) |  | yes | What they say. |

#### Tried

What a stress does on finer meshes.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Settled` | `{"Settled": {...}}`, members below | It is real. |
| `Changing` | `"Changing"` | It still changes with the mesh. |
| `Endless` | `"Endless"` | It grows with every finer mesh. |
| `Unknown` | `"Unknown"` | The meshes were too alike to tell. |

Members of `Settled`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `value` | number | MPa | yes | What it goes to. |
| `band` | number | MPa | yes | Give or take so much. |

#### AwayValue

The largest von Mises stress of a body away from false peaks.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | no | The id of the analysed body. Absent: the only solid. |
| `von_mises` | number | MPa | yes | The largest of all steps. |
| `at` | array of number | mm | yes | Where, on the part as designed. |
| `left_out` | number | mm | yes | So far around the false peaks nothing was looked at; 0: there is none. |
| `settled` | boolean |  | yes | False: the value still falls when more is left out. |

#### MadeOf

One of the things a solution was computed from, as it was then. Two stand for the same thing when `what` and `item` are the same.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `what` | [MadeKind](#madekind) |  | yes | What it is. |
| `item` | integer >= 0 |  | no | The id of the body, restraint, load, connection or study it is, or of the body whose material or mesh it is. Absent: there is one of its kind. |
| `name` | string |  | yes | What it was called. |
| `print` | string |  | yes | All that counts of it, as a hash (section 3). It is compared with one worked out in the same way, never read. |
| `value` | string |  | no | Its main value in words, for people (`100 N`). Default: it has none. |

#### MadeKind

What one of the things a solution was computed from is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Geometry` | `"Geometry"` | The analysed part, or one body of several with its place. |
| `Material` | `"Material"` | The values of the material that count. |
| `Mesh` | `"Mesh"` | The settings of the mesh. |
| `Restraint` | `"Restraint"` | A restraint. |
| `Load` | `"Load"` | A load. |
| `Connection` | `"Connection"` | A connection between bodies. |
| `Settings` | `"Settings"` | The settings of the study itself. |
| `Input` | `"Input"` | The result of another study, whose id `item` is. |

#### SolvedBody

Which part of the fields belongs to a body.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | yes | The id of the analysed body. |
| `nodes` | array of integer >= 0 |  | yes | Two values: its first node and the one after its last. |
| `skin` | array of integer >= 0 |  | yes | The same of its skin triangles. |

#### JointValue

What a connection carries: the force and the moment on its first side. A weld on several lines has one for each of them.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `connection` | integer >= 0 |  | yes | The id of the connection. |
| `at` | array of number | mm | yes | The point the moment is about. |
| `force` | array of number | N | yes | The force. |
| `moment` | array of number | N·m | yes | The moment. |
| `area` | number | mm² | no | The area that touches. Default: 0. |
| `pressure` | number | MPa | no | The largest pressure between the faces. Default: 0. |
| `gap` | number | mm | no | The largest distance the faces parted. Default: 0. |
| `tension` | number | N | no | The tension of a bolt with all loads acting. |
| `state` | [JointCondition](#jointcondition) |  | yes | How it stands. |
| `detail` | [JointDetail](#jointdetail) |  | no | What a weld, a joint of a mechanism or a layer of glue carries besides. |
| `demands` | array of [Demand](#demand) |  | no | What rules ask of a weld or a bolt. Default: not judged. |
| `remarks` | array of string |  | no | What to know of the demands, in words. Default: nothing. |

#### JointCondition

How a connection stands under the loads.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Holding` | `"Holding"` | All that touched still does, and nothing slides. |
| `Sliding` | `"Sliding"` | Some or all of it slides. |
| `PartlyOpen` | `"PartlyOpen"` | Some of it parted. |
| `Open` | `"Open"` | Nothing touches any more. |

#### JointDetail

What a weld, a joint of a mechanism or a layer of glue carries besides its force and moment.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Weld` | `{"Weld": {...}}`, members below | A weld. |
| `Motion` | `{"Motion": {...}}`, members below | A joint of a mechanism, a bushing or a strut. |
| `Glue` | `{"Glue": {...}}`, members below | A layer of glue. |

Members of `Weld`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `pieces` | array of [WeldPieceValue](#weldpiecevalue) |  | yes | Along the seam, or one for each spot. |
| `averaged_over` | number | mm | no | The length over which the bending of a seam is averaged. |

Members of `Motion`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `axes` | array of array of number |  | yes | Its three directions, of length 1. |
| `motion` | array of number | mm, rad | yes | Six values: how the second side moved against the first, along the axes and about them. |
| `force` | array of number | N, N·m | yes | Six values: what acts on the first side, along the axes and about them. |

Members of `Glue`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `holds` | number | mm² | yes | The area that holds. |
| `gone` | number | mm² | yes | The area that let go. |
| `used` | number |  | yes | How much of its strength it uses where it holds, as a share of 1. |

#### WeldPieceValue

What passes through a piece of a seam or a spot, on the first side.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | array of number | mm | yes | Its middle. |
| `length` | number | mm | yes | 0 for a spot. |
| `force` | array of number | N/mm | yes | Of a spot in N. |
| `bending` | number | N·mm/mm | yes | The moment about the seam; of a spot in N·mm. |
| `used` | number |  | no | How much of what is allowed is used here, as a share of 1. |

#### Demand

One demand of a rule on a weld or a bolt.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `what` | string |  | yes | What is asked, in words. |
| `acting` | number |  | yes | What acts. |
| `allowed` | number |  | yes | What is allowed. |
| `of` | [DemandOf](#demandof) |  | yes | What both are. |

#### DemandOf

What a demand compares.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Stress` | `"Stress"` | MPa. |
| `Force` | `"Force"` | N. |
| `Share` | `"Share"` | Plain numbers. |

#### Values

What a study gave.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Static` | `{"Static": {...}}`, members below | Of a static or combined case. |
| `Frequency` | `{"Frequency": {...}}`, members below | Of a frequency case. |
| `Buckling` | `{"Buckling": {...}}`, members below | Of a buckling case. |
| `Fatigue` | `{"Fatigue": {...}}`, members below | Of a fatigue case. |
| `Rotor` | `{"Rotor": {...}}`, members below | Of a rotor case. |
| `Nonlinear` | `{"Nonlinear": {...}}`, members below | Of a nonlinear case. |
| `Impact` | `{"Impact": {...}}`, members below | Of a drop or an impact. |
| `Flow` | `{"Flow": {...}}`, members below | Of a flow. |
| `Form` | `{"Form": {...}}`, members below | Of a kind that is described by a form. |
| `Response` | `{"Response": {...}}`, members below | Of a response case. Largest values; they need not come at one moment. |
| `Heat` | `{"Heat": {...}}`, members below | Of a heat case or a study of heat over time. |

Members of `Static`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `max_displacement` | number | mm | yes | The largest displacement. |
| `max_displacement_at` | array of number | mm | yes | Where, on the part as designed. |
| `max_von_mises` | number | MPa | yes | The largest von Mises stress. |
| `max_von_mises_at` | array of number | mm | yes | Where. |
| `energy` | number | J | no | The strain energy. Absent of a combined case. |
| `reaction` | array of number | N | yes | The resultant of the restraints. |
| `reactions` | array of [Reaction](#reaction) |  | no | What each restraint carries. |
| `applied` | array of number | N | no | The resultant of the loads. |
| `error` | number |  | no | The estimated error, percent of the energy norm. |
| `passes` | array of [Pass](#pass) |  | no | What each mesh of a refinement gave; the last one is that of the solution. |
| `safety` | number |  | no | How many times larger the stresses could be before the material yields somewhere, with its strength at the temperature of each place. Absent: one strength holds for each body, or none is known. |

Members of `Frequency`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mass` | number | kg | yes | The mass of the mesh. |
| `modes` | array of [Mode](#mode) |  | yes | By rising frequency. |

Members of `Buckling`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `factors` | array of [Factor](#factor) |  | yes | Those above zero by rising size, then those below zero, of the loads turned round. |
| `max_von_mises` | number | MPa | yes | The largest von Mises stress of the loads as they are. |
| `complete` | boolean |  | yes | Were all that were asked for found? |

Members of `Fatigue`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `life` | number |  | no | Repeats until it cracks at the worst place. Absent: endless. |
| `damage` | number |  | yes | The share of the life used after the wanted repeats; failure at 1. |
| `safety` | number |  | yes | The factor on the loads at which the wanted life is just reached; no more than 100. |
| `at` | array of number | mm | yes | Where the safety is smallest, on the part as designed. |
| `shortest` | number |  | no | The life with stresses larger by the estimated error of the static case. |
| `longest` | number |  | no | The life with smaller ones. |
| `uncertain` | boolean |  | no | The error of the stresses decides whether the part holds. Default: no. |
| `over_load` | array of array of number |  | no | The life there with so many times the loads: `[times, life]` by rising times, without endless ones. Default: none. |
| `cycles` | array of [CycleCount](#cyclecount) |  | no | Of a load spectrum or a history: the cycles counted there, the largest range first. Default: none. |
| `turns` | number | rad | no | The most the direction of the largest pull turns where the part is loaded hard. Absent: with these loads it cannot. |
| `temperature` | number | °C | no | The temperature there, when those of a study of heat go in. |

Members of `Rotor`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `criticals` | array of [CriticalValue](#criticalvalue) |  | yes | The speeds at which a motion comes once a turn, rising. |
| `lines` | array of array of array of number | 1/min, Hz | yes | The motions over the speed: each a list of points `[speed, frequency]`. |
| `stable_up_to` | number | 1/min | no | From this speed on a motion grows by itself. Absent: none does. |
| `remainder` | number |  | yes | What is left of the equations over their parts. |
| `twist` | [TwistValues](#twistvalues) |  | no | Of a line that twists: `criticals` and `lines` are then of its twisting. Absent: it bends. |
| `map` | array of array of array of number | N/mm, 1/min | no | The critical speeds for bearings of other stiffnesses, the same all round and without damping: a line of points `[stiffness, speed]` for each motion. |

Members of `Nonlinear`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `states` | array of [StateValue](#statevalue) |  | yes | The states kept, in the order they came. |
| `joints` | array of array of [JointState](#jointstate) |  | no | What the connections that can part and the bolts carry, for each state. Default: there are none. |
| `curve` | array of array of number |  | no | Where the load was found step by step: `path` and `factor` of each step. Default: the states are all. |
| `steps` | array of string |  | no | The names of the steps when the loads went by a table; `factor` of a state and `reached` are then steps done. Default: they did not. |
| `rooms` | array of [RoomCourse](#roomcourse) |  | no | The pressure in the closed rooms over the `factor` of the states. Default: there are none. |
| `reached` | number |  | yes | The largest factor the loads came to in balance. |
| `ended` | string |  | no | Why they came no further, in words. Absent: they went their whole way. |
| `yielded` | number |  | yes | The part of the volume that has yielded at any time. |
| `reaction` | array of number | N | yes | At the end: the resultant of the restraints. |
| `applied` | array of number | N | yes | At the end: the resultant of the loads. |
| `free` | [FreeShape](#freeshape) |  | no | The shape before the loads, when `drawn` asks for it. Absent: it does not. |

Members of `Impact`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `speed` | number | m/s | yes | At the start. |
| `von_mises` | [Peak](#peak) | MPa | yes | The largest von Mises stress over all steps in time. |
| `stressed_at` | number | ms | yes | When it was reached. |
| `contact` | `[x, y]` |  | no | The first and the last time the floor or wall pushed, ms. |
| `rebound` | number |  | yes | The speed afterwards over that before; 0 when it stays. |
| `broken` | number |  | yes | The part of the elements that broke. |
| `quality` | [BlowQuality](#blowquality) |  | no | The verdict on the computation. |
| `shield` | [Shielding](#shielding) |  | no | Of the bodies that should hold what flies. |
| `left` | [LeftUnbalance](#leftunbalance) |  | no | Of the body that let go what flies. |
| `bearings` | array of [BearingPush](#bearingpush) |  | no | Of the shaft bearings in it. Absent: there are none. |
| `rooms` | array of [RoomCourse](#roomcourse) |  | no | The pressure in the closed rooms over the time (ms). Default: there are none. |
| `ended` | string |  | no | Why it was not followed to its end, in words. |
| `moments` | array of [BlowMoment](#blowmoment) |  | yes | The moments kept. |
| `history` | array of [BlowPoint](#blowpoint) |  | yes | Energies and force over the time. |

Members of `Flow`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ends` | array of [FlowEnd](#flowend) |  | no | What passes each inlet and opening. |
| `stream` | [StreamForce](#streamforce) |  | no | Of a stream around the bodies. |
| `force` | array of number | N | yes | Of the fluid on all walls. |
| `friction` | array of number | N | yes | What of it is friction. |
| `moment` | array of number | N·m | yes | About the zero of the part. |
| `mach` | number |  | no | The largest speed over that of sound. Only of a gas that is pressed together. |
| `fastest` | number | m/s | yes | The largest speed. |
| `fastest_at` | array of number | mm | yes | Where. |
| `pressures` | `[x, y]` | Pa | yes | The lowest and the highest pressure on the walls. |
| `heat` | number | W | no | From the walls into the fluid. Absent without heat. |
| `temperatures` | `[x, y]` | °C | no | The coldest and the warmest place of the walls. |
| `temperatures_on` | array of string |  | no | The names of the bodies those two are on. Absent for a single body. |
| `density` | number | kg/m³ | yes | Of the fluid, as computed with. |
| `viscosity` | number | Pa·s | yes | The same. |
| `reynolds` | number |  | yes | The Reynolds number. |
| `turbulent` | boolean |  | yes | Was it computed as swirling? |
| `quality` | [FlowQuality](#flowquality) |  | yes | How far it can be trusted. |
| `rounds` | array of array of number |  | yes | What did not balance after some of the rounds, evenly picked: mass, forces, heat. |
| `course` | [FlowCourse](#flowcourse) |  | no | How it went over time. The other numbers are those of its end, but drag and lift are of the mean force. |
| `grains` | [GrainValues](#grainvalues) |  | no | Where the grains went. |
| `fire` | [FireValues](#firevalues) |  | no | Of a fuel that burns in it. |
| `ice` | [IceValues](#icevalues) |  | no | Of a cloud that leaves ice. |
| `air` | [AirValues](#airvalues) |  | no | Of the air of a room, where it was asked for. |

Members of `Form`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `form` | string |  | yes | The name of the form of the study. |
| `numbers` | object: string to array of number |  | yes | By their names, each a list; most have one number. |
| `tables` | object: string to array of array of number, or string |  | no | By their names, each a list of rows. Default: none. |
| `charts` | object: string to array of array of any JSON value |  | no | By their names, each a list of lines: a pair of the name of the line in words and its points `[x, y]`. Default: none. |
| `said` | array of [Said](#said) |  | no | What it means, the most important first. Default: nothing. |
| `step` | integer >= 0 |  | no | The step a picture shows first, counted from 0. Default: 0. |
| `body` | [StoredGrid](#storedgrid) |  | no | The surface of a body that was worked out. Absent: none, or it was too large to be kept. |

Members of `Response`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `frequencies` | array of number | Hz | yes | Of the natural motions taken. |
| `taken` | number |  | yes | The part of the mass, or of the load at rest, that they take. |
| `reach` | number |  | yes | The highest of them over the highest frequency of the shaking. |
| `enough` | boolean |  | yes | Are they enough for the shaking? |
| `mass` | number | kg | yes | The mass of the mesh. |
| `displacement` | [Peak](#peak) | mm | yes | The largest displacement, from what holds the part. |
| `von_mises` | [Peak](#peak) | MPa | yes | The largest von Mises stress. |
| `acceleration` | [Peak](#peak) | g | yes | The largest acceleration as a sensor on the part feels it. |
| `is_rms` | boolean |  | no | The values are roots of the mean square. Default: no. |
| `worst` | number |  | no | Where the largest displacement comes: Hz, over time s. Absent: at no one place. |
| `chart` | array of array of number |  | no | How far the node that moves most goes: points `[Hz or s, mm]`, for random vibration `[Hz, mm²/Hz]`. Default: none. |
| `remainder` | number |  | yes | What is left of the equations of the natural motions over their parts. |
| `brings` | array of array of number |  | no | Of the place that moves most: natural motions with the part each brings, `[Hz, part]`, the largest first, ten at most. Default: none. |
| `full` | boolean |  | no | Worked out by the full equations: the natural motions do not count for the values. Default: `false`. |
| `damped` | array of [DampedMotion](#dampedmotion) |  | no | The motions of the full equations, with their damping, up to the highest frequency of the shaking. Default: none. |
| `room` | [Room](#room) |  | no | Of a harmonic response: the room the part needs, seen from where its displacements are seen from. Absent: not known. |

Members of `Heat`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `highest` | number | °C | yes | The highest temperature; over time that of all moments. |
| `highest_at` | array of number | mm | yes | Where, on the part as designed. |
| `lowest` | number | °C | yes | The lowest temperature. |
| `lowest_at` | array of number | mm | yes | Where. |
| `max_flux` | number | W/m² | no | The largest heat flux. Absent over time. |
| `max_flux_at` | array of number | mm | no | Where. |
| `flows` | array of [HeatFlowValue](#heatflowvalue) |  | no | The heat each load brings in. |
| `electric` | [ElectricValues](#electricvalues) |  | no | The current that makes heat. Absent: there is none. |
| `quality` | [HeatQuality](#heatquality) |  | yes | What speaks for and against the solution. |
| `moments` | array of [MomentValue](#momentvalue) |  | no | The moments kept, by rising time; at least one of a study over time. |

#### Repeats

How the loads of a fatigue case come and go.

| Alternative | JSON form | Meaning |
|---|---|---|
| `ZeroToMax` | `"ZeroToMax"` | From nothing to the case and back. |
| `Reversed` | `"Reversed"` | From the case to its opposite and back. |
| `Ratio` | `{"Ratio": ...}`, value: number | Between the case and so many times of it; below 1. |
| `Levels` | `{"Levels": ...}`, value: number | Cycles of many sizes after `curve` of the study, each down to so many times its size; below 1. |
| `History` | `"History"` | As `curve` of the study says, counted by rainflow. |
| `Between` | `"Between"` | From the case to the one that goes in as `second`, and back. |
| `Events` | `"Events"` | As the loads of the form `load_event` of the study say: each a row of states, how many times each of `solution`, `second`, `third` and `fourth`, that comes `times` in one repeat. |

#### AsMade

How the part differs from the small polished bars a curve is measured with.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `finish` | [Finish](#finish) |  | no | The surface. Default: `Polished`. |
| `size` | number | mm | no | The diameter or thickness that is bent, up to 254. Absent: as small as a test bar, or pulled evenly. |
| `reached` | [Reached](#reached) |  | no | The share of parts that reach the life. Default: `Half`. |
| `factor` | number |  | no | A factor of one's own on the endurance limit, for a treatment or corrosion; above 0, up to 3. Default: 1. |

#### Finish

The surface of a part.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Polished` | `"Polished"` | Like the test bars. |
| `Ground` | `"Ground"` | Ground. |
| `Machined` | `"Machined"` | Machined or cold drawn. |
| `HotRolled` | `"HotRolled"` | As rolled. |
| `Forged` | `"Forged"` | As forged. |
| `Rough` | `{"Rough": ...}`, value: number | The mean roughness depth Rz in µm, above 0. |

#### Reached

The share of parts that reach a life.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Half` | `"Half"` | The middle of the tests. |
| `Percent90` | `"Percent90"` | 90 %. |
| `Percent95` | `"Percent95"` | 95 %. |
| `Percent99` | `"Percent99"` | 99 %. |
| `Percent999` | `"Percent999"` | 99.9 %. |
| `Percent9999` | `"Percent9999"` | 99.99 %. |

#### NotchRule

The stress a fatigue case counts at a sharp notch.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Peak` | `"Peak"` | The peak at the skin. |
| `Line` | `{"Line": ...}`, value: number | The mean from the skin to twice this length below it, mm, 0 to 100; 0: the length of the material. |
| `Point` | `{"Point": ...}`, value: number | The stress at half of this length below the skin, mm, 0 to 100; 0: the length of the material. |

#### EventsMeet

What the load events of a fatigue case do to each other.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Worst` | `"Worst"` | The highest top of one follows the lowest bottom of another, as often as both come. |
| `Never` | `"Never"` | Each is counted by itself. |
| `InOrder` | `"InOrder"` | They come in the order they stand, each as often as it does before the next. |

#### Judging

By which rules a fatigue case counts stresses and cycles.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `stress` | [CountedStress](#countedstress) |  | no | The number made of a state of stress. Default: `Proposed`. |
| `mean` | [MeanRule](#meanrule) |  | no | What the mean stress of a cycle does against an S-N curve. Default: `Proposed`. Not with `by_strain` or `PlaneByShear`. |
| `strain_mean` | [StrainMeanRule](#strainmeanrule) |  | no | The same by local strains; only with `by_strain`. Default: `LargestStress`. |
| `below` | [BelowCurve](#belowcurve) |  | no | What cycles below the last point of the S-N curve do. Default: `AsCurve`. Not with `by_strain`. |
| `reserve` | [Reserve](#reserve) |  | no | What the safety is a factor on. Default: `Loads`. Not with `by_strain` or `PlaneByShear`. |

#### CountedStress

The one number a fatigue case makes of a state of stress.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Proposed` | `"Proposed"` | By the material and the loads: brittle ones by the pull, ductile ones by von Mises, or by the shear of planes between two cases. |
| `VonMises` | `"VonMises"` | Von Mises with a sign. |
| `LargestPull` | `"LargestPull"` | Along the principal stress farthest from zero. |
| `Direction` | `{"Direction": ...}`, value: array of number | Along this direction, three numbers in the axes of the part, not all 0. |
| `PlaneByPull` | `"PlaneByPull"` | The plane on which the pull does the most damage. |
| `PlaneByShear` | `{"PlaneByShear": ...}`, value: number | The plane on which the shear and so many times the pull across it do the most damage; 0 to 2. |

#### MeanRule

What the mean stress of a cycle does against an S-N curve.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Proposed` | `"Proposed"` | By the best data the material has for it. |
| `Ignored` | `"Ignored"` | Nothing. |
| `Goodman` | `"Goodman"` | A line to the tensile strength. |
| `Soderberg` | `"Soderberg"` | A line to the yield strength. |
| `Gerber` | `"Gerber"` | A parabola to the tensile strength. |
| `LargestStress` | `"LargestStress"` | By the largest stress (Smith, Watson and Topper). |
| `Walker` | `{"Walker": ...}`, value: number | By the largest stress with this exponent, above 0 up to 1. |
| `Sensitivity` | `{"Sensitivity": ...}`, value: number | By this mean stress sensitivity, 0 to below 1. |

#### StrainMeanRule

What the mean stress does by local strains.

| Alternative | JSON form | Meaning |
|---|---|---|
| `LargestStress` | `"LargestStress"` | By the largest stress (Smith, Watson and Topper). |
| `Morrow` | `"Morrow"` | It lowers the fatigue strength. |
| `Ignored` | `"Ignored"` | Nothing. |

#### BelowCurve

What cycles below the last point of an S-N curve do.

| Alternative | JSON form | Meaning |
|---|---|---|
| `AsCurve` | `"AsCurve"` | What the curve says: nothing below an endurance limit, else its last slope goes on. |
| `NoDamage` | `"NoDamage"` | No damage. |
| `SameSlope` | `"SameSlope"` | The last slope goes on. |
| `Flatter` | `"Flatter"` | With the last slope k, one of 2 k - 1 goes on. |

#### Reserve

What the safety of a fatigue case is a factor on.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Loads` | `"Loads"` | The loads as a whole. |
| `Amplitude` | `"Amplitude"` | The amplitude of every cycle; its mean stress stays. |

#### CycleCount

Cycles of one size in one repeat of the loading.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `range` | number | MPa | yes | Largest less smallest value of the stress that counts. |
| `mean` | number | MPa | yes | The middle between them. |
| `count` | number |  | yes | How many come in one repeat. |
| `share` | number |  | no | The share of the damage they do, 0 to 1. Absent by local strains. |

#### Peak

The largest value of a field.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `value` | number |  | yes | The value. |
| `at` | array of number | mm | yes | Where, on the part as designed. |

#### DampedMotion

A motion with its damping.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `frequency` | number | Hz | yes | How often it swings; 0 for a motion that only creeps back. |
| `rate` | number | 1/s | yes | How fast it dies out: `exp(-rate t)` of it is left after the time `t`. |

#### Room

The room a swinging part needs.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `still` | array of array of number | mm | yes | The box round it at rest: its lowest and its highest corner. |
| `swinging` | array of array of number | mm | yes | The box with every place at its farthest to each side. |

#### StateValue

A state in balance on the way of the loads.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `factor` | number |  | yes | How many times the loads act. |
| `displacement` | [Peak](#peak) | mm | yes | The largest displacement. |
| `path` | number | mm | yes | How far the place that moves most of all states is out along the way it goes there; negative: on the other side. |
| `von_mises` | [Peak](#peak) | MPa | yes | The largest von Mises stress, of the true stress. |
| `plastic_strain` | [Peak](#peak) |  | yes | The largest plastic strain, all that was gathered. |
| `hours` | number | h | no | The time since the start, when the largest load stands. |
| `creep_strain` | [Peak](#peak) |  | no | The largest creep strain, all that was gathered. Absent: nothing creeps. |

#### JointState

What a connection that can part, or a bolt, carries in one state.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `connection` | integer >= 0 |  | yes | The id of the connection. |
| `state` | [JointCondition](#jointcondition) |  | yes | How it stands. |
| `force` | number | N | yes | The size of the force it carries. |
| `tension` | number | N | no | Of a bolt; negative: it is pressed. |
| `area` | number | mm² | no | The area that touches. Default: 0. |
| `pressure` | number | MPa | no | The largest pressure between the faces. Default: 0. |
| `gap` | number | mm | no | The largest distance the faces parted. Default: 0. |
| `worn` | [WornValue](#wornvalue) |  | no | What its faces have lost up to here. Absent: they do not wear. |
| `entered` | [EnteredValue](#enteredvalue) |  | no | How far a pressure came between them. Absent: none can enter. |

#### WornValue

What the first and the second side of a connection have lost by rubbing.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `depth` | array of number | mm | yes | The deepest place of each. |
| `volume` | array of number | mm³ | yes | Of each. |

#### EnteredValue

How far a pressure came between the sides of a connection.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `area` | number | mm² | yes | Where it stands. |
| `force` | number | N | yes | With which it pushes them apart. |
| `through` | boolean |  | no | It came out at another edge, or filled the joint. Default: `false`. |

#### FreeShape

The shape a part has before its loads when it is drawn under them.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `away` | [Peak](#peak) | mm | yes | How far the place that is furthest is from where it is drawn, `at` there. |
| `misses` | array of number | mm | yes | What each run missed the drawn shape by at most; the last one is that of the solution. |

#### RoomCourse

The pressure in a closed room over the run.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | What the room is called. |
| `points` | array of array of number |  | yes | How far the run was, then the pressure above that outside (MPa). |

#### BlowMoment

A moment of a drop or an impact that is kept.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `time` | number | ms | yes | Since the start. |
| `displacement` | [Peak](#peak) | mm | yes | The largest displacement. |
| `von_mises` | [Peak](#peak) | MPa | yes | The largest von Mises stress at a node, of the true stress. |
| `plastic_strain` | [Peak](#peak) |  | yes | The largest plastic strain. |

#### BlowPoint

Where the energy is at one time, and how hard the blow is.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `time` | number | ms | yes | Since the start. |
| `motion` | number | J | yes | Of the motion. |
| `elastic` | number | J | yes | Kept by elastic strain. |
| `taken` | number | J | yes | Taken for good by plastic strain, friction and breaking. |
| `force` | number | N | yes | Of the floor or wall, or of what holds the body that is hit. |
| `filtered` | number | N | no | The largest since the point before of the force through the filter asked for. |

#### Shielding

How the bodies that should hold what flies came out of an impact.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `each` | array of [ShieldValues](#shieldvalues) |  | yes | Those that were reached. |
| `left` | number | m/s | yes | The speed of the fastest body that flew at the end. |
| `over` | boolean |  | yes | Hardly anything was taken for good any more at the end. |

#### ShieldValues

What an impact did to a body that should hold what flies.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Of the body. |
| `verdict` | [ShieldVerdict](#shieldverdict) |  | yes | How it came out of it. |
| `bulge` | number | mm | yes | How far its places moved until the end, the largest. |
| `strain` | number |  | yes | Its largest plastic strain. |
| `broken` | number |  | yes | The part of its elements that broke. |
| `passed` | number |  | yes | The largest part of a body that flew which is on its other side. |
| `hole` | [ShieldHole](#shieldhole) |  | no | The largest one through it. Absent while it is closed. |
| `taken` | number | J | no | The energy its lasting strain took. Default: 0. |

#### ShieldHole

The largest opening through a shield.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `area` | number | mm² | yes | Along the wall. |
| `width` | number | mm | yes | Its longest way across, along the wall. |

#### BearingPush

The hardest a shaft bearing was pushed in an impact.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Of the bearing. |
| `force` | number | N | yes | Square to the shaft. |
| `time` | number | ms | yes | When. |

#### ShieldVerdict

How a shield came out of an impact.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Held` | `"Held"` | It has its old shape again. |
| `Bulged` | `"Bulged"` | It keeps a dent, but is whole. |
| `Torn` | `"Torn"` | Some of it broke; what flew stayed on its side. |
| `Through` | `"Through"` | What flew is on the other side. |

#### LeftUnbalance

What a body that was in balance is without the pieces it let go.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mass` | number | kg | yes | Of all pieces. |
| `at` | `[x, y, z]` | mm | yes | The middle of their mass. |
| `offset` | number | mm | yes | From the axis to there. |
| `turns` | number | 1/min | yes | When they were let go. |

#### FlowEnd

What passes an inlet or an opening.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `item` | integer >= 0 |  | yes | The id of the load. |
| `area` | number | m² | yes | Its open area. |
| `volume` | number | m³/s | yes | Into the region; negative: out of it. |
| `mass` | number | kg/s | yes | The same as mass. |
| `pressure` | number | Pa | yes | Mean over the area. |
| `total_pressure` | number | Pa | yes | With that of the motion, mean over what passes. |
| `temperature` | number | °C | no | Mean over what passes. Absent without heat. |
| `share` | `[x, y]` |  | no | Of the carried substance or the stream of fuel the mean over what passes, and how far it is off that on the average. |
| `gases` | array of number |  | no | The part of the mass that is each of the gases mixed in, mean over what passes. |

#### StreamForce

The force of a stream beside its speed.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `seen` | number | m² | yes | The area that stands in its way. |
| `drag` | number |  | yes | The force along the stream over the pressure of the motion and that area. |
| `lift` | number |  | yes | The force square to the stream, the same way. |

#### FlowQuality

How far the numbers of a flow can be trusted.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `grade` | [FlowGrade](#flowgrade) |  | yes | In one word. |
| `settled` | boolean |  | yes | The rounds ended by themselves. |
| `rounds` | integer >= 0 |  | yes | How many there were. |
| `mass` | number |  | yes | What does not balance of the mass, over what passes. |
| `momentum` | number |  | yes | Of the forces, over those at work. |
| `heat` | number |  | yes | Of the heat, over what passes. |
| `y_plus` | number |  | yes | The mean distance of the first cells from the walls in wall units. |

#### FlowGrade

How far the numbers can be trusted, in one word.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Good` | `"Good"` | Everything balances and the cells are fine. |
| `Usable` | `"Usable"` | For comparing designs. |
| `Doubtful` | `"Doubtful"` | The notes of the solution say why. |

#### EntrySettings

The settings of one line of the list a kind of study asks for.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `of` | string |  | yes | What the line is about; of a mechanism the id of the joint in its product. |
| `set` | object: string to any JSON value |  | yes | The settings that are not as usual, by their names as in `StudyForm`. |

#### Said

A sentence about a result.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `weight` | [Weight](#weight) |  | yes | How much it weighs. |
| `text` | string |  | yes | In words. |

#### Weight

How much a sentence weighs.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Good` | `"Good"` | All is well. |
| `Note` | `"Note"` | To know. |
| `Warning` | `"Warning"` | To look at. |
| `Critical` | `"Critical"` | It must not stay so. |

#### FlowSwing

A number once the start of a flow over time is forgotten.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mean` | number |  | yes | Its mean. |
| `half` | number |  | yes | Half the way between its extremes. |
| `beats` | number | Hz | no | How often it swings. Absent: it does not. |

#### FlowCourse

How a flow went over time.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `force` | array of [FlowSwing](#flowswing) |  | yes | The force on the walls along X, Y and Z, N. |
| `history` | array of array of number |  | yes | Of steps evenly picked: the time (s), the force along X, Y and Z (N), and the loss of total pressure from the first inlet to the first opening (Pa). |
| `moments` | array of number |  | yes | The time of each picture, s. |
| `averages` | array of [FlowAverage](#flowaverage) |  | no | The pictures before those of the moments. |
| `from` | number | s | no | When the means begin. |
| `doubt` | array of number | N | no | How far the means of the force may be off, because the course is no longer. |
| `steps` | [FlowSteps](#flowsteps) |  | no | Of steps that were found. |
| `place` | [FlowPlace](#flowplace) |  | no | What was followed at one place. |
| `spectrum` | [FlowSpectrum](#flowspectrum) |  | no | How strongly the numbers swing at each frequency. |
| `noise` | [FlowHeard](#flowheard) |  | no | What is heard far away. |

#### FlowAverage

What a picture of the whole course shows.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Mean` | `"Mean"` | The mean flow. |
| `Swing` | `"Swing"` | How far the pressure goes up and down (root of the mean square). |
| `Tone` | `{"Tone": ...}`, value: number | How far it does at this frequency, Hz. |

#### FlowSteps

Steps in time that were found from their error.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `taken` | integer >= 0 |  | yes | How many. |
| `thrown` | integer >= 0 |  | yes | Those computed again with a shorter one. |
| `shortest` | number | s | yes | The shortest. |
| `longest` | number | s | yes | The longest. |

#### FlowPlace

What was followed at one place in a flow over time.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | array of number | mm | yes | The place. |
| `pressure` | [FlowSwing](#flowswing) |  | yes | Pa. |
| `speed` | [FlowSwing](#flowswing) |  | yes | m/s. |

#### FlowSpectrum

How strongly the numbers of a flow over time swing at each frequency.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `width` | number | Hz | yes | Of a line. |
| `doubt` | number |  | yes | The part by which each value may be off. |
| `lines` | array of array of number |  | yes | The frequency (Hz), the force along X, Y and Z (N²/Hz), and the pressure at the place that is followed (Pa²/Hz; 0 without one). |
| `tone` | array of number |  | no | The strongest tone in the force along X, Y or Z: its frequency (Hz) and the root of the mean square (N). |

#### FlowHeard

What is heard of a flow far away.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `far` | number | m | yes | How far away. |
| `level` | number | dB | yes | Over 20 µPa. |
| `tone` | array of number |  | no | Of the strongest tone alone: its frequency (Hz) and its level (dB). |
| `power` | number | dB | yes | Of the power given off all around, over 1 pW. |
| `holds_to` | number | Hz | yes | It holds up to this frequency: beyond, the body is not small beside the wave. |

#### GrainValues

Where the grains in a flow went, as parts of all.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `caught` | number |  | yes | They met a wall. |
| `left` | number |  | yes | They left with the fluid. |
| `lingers` | number |  | yes | They were still on their way. |
| `dried` | number |  | no | Drops that dried away. Default: 0. |
| `hits` | number |  | no | Of a stream: those that meet the bodies over those that fly towards them. |
| `stay` | number | s | no | The mean time of those that left. |
| `bounces` | number |  | no | How often one came back from a wall, on the average. Absent: all stay where they hit. |
| `by_size` | array of [GrainGroup](#graingroup) |  | no | Of grains that differ in size, the smallest first: groups of the same mass. Default: none. |
| `done` | [GrainsDone](#grainsdone) |  | no | What they did beside flying. Absent: it was not asked for. |

#### GrainGroup

Where grains of nearly the same size went.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sizes` | array of number | µm | yes | The smallest and the largest. |
| `caught` | number |  | yes | The part of them that met a wall. |
| `left` | number |  | yes | The part that left with the fluid. |

#### GrainsDone

What the grains or drops of a flow do, for each second of it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `amount` | number | kg/s | yes | How much flies in. |
| `push` | array of number | N | yes | On the flow, along X, Y and Z. |
| `heat` | number | W | yes | Into the flow. |
| `vapour` | number | kg/s | yes | Into the flow. |
| `mean_left` | number | µm | no | The drop with the mean of volume over skin of those that leave. |
| `worn` | [GrainWorn](#grainworn) |  | no | What they eat off the walls. |
| `film` | [DropFilm](#dropfilm) |  | no | The film drops leave on walls. |

#### GrainWorn

What grains eat off the walls of a flow in 1000 hours.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `volume` | number | mm³ | yes | Of all walls. |
| `deepest` | number | mm | yes | Where it is worst. |
| `at` | array of number | mm | yes | That place. |
| `hardness` | number | GPa | yes | Of the wall it holds for. |

#### DropFilm

The film drops leave on walls.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `lands` | number | kg/s | yes | On walls that are wetted. |
| `gathers` | number | kg/s | yes | Where no way leads on: at edges, ends and flat floors. |
| `thickest` | number | mm | yes | The film where it is thickest. |
| `fastest` | number | m/s | yes | The mean over its thickness where it runs fastest. |

#### IceValues

The ice a cloud leaves on the bodies of a stream, in the whole time.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `lands` | number | kg | yes | Water that strikes. |
| `ice` | number | kg | yes | What of it freezes. |
| `dries` | number | kg | yes | What of it dries. |
| `stays` | number | kg | yes | What comes to places it does not leave, still liquid. |
| `share` | number |  | yes | What strikes the clean bodies over what flies towards them. |
| `largest_share` | number |  | yes | The same of the place that catches most. |
| `thickest` | number | mm | yes | The ice where it is thickest. |
| `at` | array of number | mm | yes | That place. |
| `heat` | number | W | no | Of the heated faces. |
| `coldest` | number | °C | no | Their coldest place. |
| `force` | array of number | N | no | On the bodies with the ice of all shots but the last, along X, Y and Z. Absent: there was one shot. |

#### FireValues

What came of a fuel that burns in a flow.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `fed` | number | W | yes | The heat of the fuel that enters. |
| `power` | number | W | yes | What burning gives of it. |
| `unburnt` | number |  | yes | The fuel that leaves, as a part of that which enters. |
| `monoxide` | number |  | yes | Carbon monoxide in the dry gas that leaves, by amount. |
| `oxygen` | number |  | yes | Oxygen in the dry gas that leaves, by amount. |
| `hottest` | number | °C | yes | The hottest gas. |
| `hottest_out` | number | °C | yes | The hottest gas that leaves. |
| `uneven` | number | K | yes | How far what leaves is off its mean temperature on the average. |

#### AirValues

What came of the air of a room.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `age` | [AirAge](#airage) |  | no | How long ago the air came in. |
| `dew` | number | kg/s | no | Water that settles on the walls. |
| `wettest` | number |  | no | The highest relative humidity; above 1 mist would form. |
| `felt` | array of [AirFelt](#airfelt) |  | no | How people feel, by height above the floor. |
| `poor` | number |  | no | The part of the air up to 1.8 m above the floor in which more than a tenth of the people is not content. |

#### AirAge

How long ago the air of a room came in.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mean` | number | s | yes | Of the whole room. |
| `leaves` | number | s | yes | Of the air that leaves. |
| `oldest` | number | s | yes | Of the oldest. |
| `oldest_at` | array of number | mm | yes | Where that is. |
| `changes_in` | number | s | yes | All air is changed in this time: twice the mean age. |
| `worth` | number |  | yes | The least time that needs over that: 1 of a plug, 0.5 of stirred air. |

#### AirFelt

How people feel at one height above the floor, from the means of the air there.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `height` | number | m | yes | Above the floor. |
| `air` | number | °C | yes | The temperature of the air. |
| `speed` | number | m/s | yes | Its speed. |
| `humidity` | number |  | yes | Its relative humidity. |
| `vote` | number |  | yes | The mean vote: -3 cold, 0 neither, 3 hot. |
| `dissatisfied` | number | % | yes | So many people are not content. |
| `draught` | number | % | no | So many are troubled by the draught. Absent outside 20 to 26 °C and 0.5 m/s. |

#### StoredGrid

A voxel grid, in the coordinates of the part, as a part file keeps one (docs/format/kpart.md).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [GridKind](#gridkind) |  | yes | What its numbers are. |
| `data` | string |  | yes | Its bytes, base64 (RFC 4648, padded): distances in the form `OXVG`, a field in the form `OXVF`; at most 48 MB before base64. |

#### GridKind

What the numbers of a voxel grid are.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Distance` | `"Distance"` | Signed distances from a surface in mm, below zero inside. |
| `Field` | `"Field"` | A number at every place. |

#### BlowTrust

How far a computation of a blow can be trusted.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Good` | `"Good"` | Nothing speaks against it. |
| `Fair` | `"Fair"` | Usable with care. |
| `Poor` | `"Poor"` | Not to be used. |

#### BlowQuality

The verdict on a blow, from the balance of its energy.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `trust` | [BlowTrust](#blowtrust) |  | yes | The verdict. |
| `off` | number |  | no | The energy too much (above zero) or missing where it is furthest off, J. Absent: it grew without bound. |
| `share` | number |  | no | The size of it as a part of all that was given. Absent: it grew without bound, or nothing was given. |
| `at` | number | ms | yes | When it was that far off. |
| `doubts` | array of string |  | yes | What speaks against the result, in words. |

#### CriticalValue

A speed at which unbalance meets a motion of the rotor.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `speed` | number | 1/min | yes | The speed. |
| `sense` | number |  | yes | 1: a circle with the turning, -1: against it. |
| `damping` | number |  | yes | The damping as a part of the critical one. |
| `order` | number |  | no | How many times a turn that comes which meets the motion. Default: 1. |

#### TwistValues

How a shaft line twists.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `frequencies` | array of number | Hz | yes | Its natural frequencies, rising. |
| `orders` | array of number |  | yes | How many times a turn it is driven, rising. |
| `torques` | array of [TorqueSwing](#torqueswing) |  | no | How far the torque swings in the shaft and in front of each disc of the machines. Absent: no torque drives it. |

#### TorqueSwing

The torque at one place of a shaft line, to each side of its mean.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | What it goes through. |
| `running` | number | N·m | no | At the running speed. Absent: that is not said. |
| `most` | number | N·m | yes | The most up to the highest speed. |
| `at` | number | 1/min | yes | The speed that comes at. |
| `shear` | number | MPa | no | The largest shear stress that goes with it in the plain shaft. Absent for what is no shaft. |
| `over_speed` | array of array of number | 1/min, N·m | yes | Points `[speed, torque]`, by rising speed. |

#### HeatFlowValue

The heat a load brings in.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `item` | integer >= 0 |  | yes | The id of the load. |
| `heat` | number |  | yes | W, over time J up to the end; negative: it takes heat out. |

#### ElectricValues

The current in the part; of a study over time that at its end.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `terminals` | array of [TerminalValue](#terminalvalue) |  | yes | Where it goes in and out. |
| `power` | number | W | yes | The heat it makes. |
| `density` | number | A/mm² | yes | The largest current density. |
| `density_at` | array of number | mm | yes | Where. |
| `made` | number |  | no | All the heat it made up to the end, J. Absent when steady. |

#### TerminalValue

What happens at a load of voltage or current.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `item` | integer >= 0 |  | yes | The id of the load. |
| `voltage` | number | V | yes | The mean over its faces. |
| `current` | number | A | yes | Into the part. |

#### MomentValue

The coldest and the warmest place at one time.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `time` | number | s | yes | The time. |
| `lowest` | number | °C | yes | The lowest temperature then. |
| `highest` | number | °C | yes | The highest. |

#### HeatQuality

How far a solution of heat can be trusted. Heat in W, over time in J.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `into` | number |  | yes | All that goes in. |
| `out` | number |  | yes | All that goes out. |
| `stored` | number |  | no | What the part took up. Default: 0. |
| `balance_error` | number |  | yes | What is missing between them, as a part of the largest. |
| `remainder` | number | K | yes | The change the last round of the equations still made. |
| `flux_error` | number |  | yes | The estimated error of the heat flux, as a part of it. |
| `view_error` | number |  | no | Of faces that see each other: the part of their views the numbers missed. |
| `step_error` | number | K | no | Over time: the largest error of a step. |
| `steps` | integer >= 0 |  | no | Over time: how many steps. |
| `critical` | array of array of number |  | no | The middles of the elements that follow the flux worst, mm. |

#### Factor

A way the part gives way under growing loads.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `factor` | number |  | yes | The loads times this make it buckle. |
| `remainder` | number |  | yes | What is left of the equations over their parts. |

#### Reaction

What a restraint carries: the force and the moment on the part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `item` | integer >= 0 |  | yes | The id of the restraint. |
| `at` | array of number | mm | yes | The middle of its faces, about which the moment is. |
| `force` | array of number | N | yes | The force. |
| `moment` | array of number | N·m | yes | The moment. |

#### Pass

What one mesh of a refinement gave.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `elements` | integer >= 0 |  | yes | The number of its elements. |
| `error` | number |  | no | The estimated error, percent. |
| `max_displacement` | number | mm | yes | The largest displacement. |
| `max_von_mises` | number | MPa | yes | The largest von Mises stress. |

#### Mode

A way the part vibrates.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `frequency` | number | Hz | yes | Its natural frequency. |
| `participation` | array of number |  | yes | The part of the mass that moves along X, Y and Z, 0 to 1. |
| `turning` | array of number |  | no | The part of the moment of inertia about X, Y and Z through the centre of mass that turns, 0 to 1. Absent: not known. |

#### Kept

A result kept in the tree. A reader reads its values from the solution, and only while that is up to date.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name in the tree (`Picture.1`). |
| `what` | [KeptResult](#keptresult) |  | yes | What it shows. |

#### KeptResult

What a kept result shows.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Picture` | `{"Picture": ...}`, value: [Picture](#picture) | The part in colours. |
| `Points` | `{"Points": ...}`, value: [PointValues](#pointvalues) | Values at points. |
| `Path` | `{"Path": ...}`, value: [PathValues](#pathvalues) | Values along a path. |
| `Limits` | `{"Limits": ...}`, value: [WallLimits](#walllimits) | Stresses through walls held against limits. |

#### Shown

The value a picture or a table shows.

| Alternative | JSON form | Meaning |
|---|---|---|
| `VonMises` | `"VonMises"` | Von Mises stress. |
| `Tresca` | `"Tresca"` | The largest principal stress less the smallest. |
| `PrincipalMax` | `"PrincipalMax"` | The largest principal stress. |
| `PrincipalMid` | `"PrincipalMid"` | The middle one. |
| `PrincipalMin` | `"PrincipalMin"` | The smallest one. |
| `Stress` | `{"Stress": ...}`, value: integer >= 0 | A component of the stress along the axes: 0 to 5 for xx, yy, zz, yz, xz, xy. |
| `Safety` | `"Safety"` | The yield strength of the material over the von Mises stress. |
| `Displacement` | `"Displacement"` | The length of the displacement. |
| `Along` | `{"Along": ...}`, value: integer >= 0 | The displacement along an axis, 0 to 2. |
| `Temperature` | `"Temperature"` | The temperature. |
| `HeatFlux` | `"HeatFlux"` | The size of the heat flux. |
| `Voltage` | `"Voltage"` | The voltage where a current makes heat. |
| `Current` | `"Current"` | The size of the current density. |
| `Life` | `"Life"` | Repeats of the loading until it cracks. |
| `Damage` | `"Damage"` | The share of the life used after the wanted repeats. |
| `FatigueSafety` | `"FatigueSafety"` | The factor on the loads at which the wanted life is just reached. |
| `PlasticStrain` | `"PlasticStrain"` | The equivalent plastic strain gathered so far. |
| `Speed` | `"Speed"` | The speed in the room of a flow, on a plane that cuts it. |
| `Mach` | `"Mach"` | The speed over that of sound, on a plane that cuts the room of a flow. |
| `Share` | `"Share"` | The part that is a carried substance, on a plane that cuts the room of a flow. |
| `Unburnt` | `"Unburnt"` | The part that is fuel not burnt yet, on a plane that cuts the room of a flow. |
| `Gas` | `{"Gas": ...}`, value: integer >= 0 | The part of the mass that is the first (0), second (1) or third (2) gas mixed into the air, on a plane that cuts the room of a flow. |
| `Age` | `"Age"` | How long ago the fluid came in, on a plane that cuts the room of a flow. |
| `Felt` | `"Felt"` | The mean vote of people, -3 cold to 3 hot, on a plane that cuts the room of a flow. |
| `FlowPressure` | `"FlowPressure"` | The pressure of a flow. |
| `WallShear` | `"WallShear"` | The pull of a flow along its walls. |
| `Film` | `"Film"` | The heat exchange at the walls of a flow. |
| `CreepStrain` | `"CreepStrain"` | The equivalent creep strain gathered so far. |
| `ContactPressure` | `"ContactPressure"` | The pressure between faces that can part, on one of the two. |
| `WornDepth` | `"WornDepth"` | What rubbing took off both faces of a pair together, on one of the two. |
| `Form` | `{"Form": ...}`, value: string | A field only a kind described by a form gives, by its name. |
| `Own` | `"Own"` | What the formula of the picture gives; only in a picture. |
| `Mesh` | `"Mesh"` | The mesh, without values. |
| `Part` | `"Part"` | The part as designed, without values. |

#### Picture

A picture of a result.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shown` | [Shown](#shown) |  | yes | What the colours stand for. |
| `own` | [OwnValue](#ownvalue) |  | no | The formula of `Own`; it may stay while something else is shown. |
| `step` | integer >= 0 |  | no | The mode, counted from 0. Default: 0. |
| `axes` | [Support](#support) |  | no | The face whose axes components are along: its own directions when it is flat; radial, tangential and axial when it is round. Absent: `system`, else the axes of the part. |
| `system` | [SystemAxes](#systemaxes) |  | no | Other axes components are along, when `axes` names no face. Absent: the axes of the part. |
| `amplify` | number |  | no | How many times the displacement is drawn, 0 or more. Absent: left to the reader. |
| `still` | boolean |  | no | The displacement is shown without the movement of all bodies as one. Default: false. |
| `colours` | [Colours](#colours) |  | no | How values become colours. Default: all as usual. |
| `each_element` | boolean |  | no | The values of each element, not averaged where elements meet. Default: false. |
| `faces` | array of [Support](#support) |  | no | Only these faces are coloured. Default: all. |
| `bodies` | array of integer >= 0 |  | no | The ids of the analysed bodies that are shown. Default: all. |
| `extremes` | boolean |  | no | The largest and the smallest value are marked. Default: false. |
| `peaks` | integer >= 0 |  | no | So many of the largest peaks are marked, 0 to 20. Default: 0. |
| `cut` | [CutAt](#cutat) |  | no | A plane that cuts the part open. |
| `beyond` | [Beyond](#beyond) |  | no | Only what lies above or below a value is shown. |
| `arrows` | [Arrows](#arrows) |  | no | Arrows on the picture. Absent: none. |
| `flow_lines` | integer >= 0 |  | no | Of a flow: so many lines the fluid follows, 0 to 200. Default: 0. |
| `dye` | boolean |  | no | Of a flow over time: the lines are what dye let in all the time would show. Default: false. |
| `grains` | boolean |  | no | Of a flow: the ways of its grains. Default: false. |
| `outline` | boolean |  | no | The part as designed is drawn as lines. Default: false. |
| `target` | number |  | no | The safety factor to reach, above 0. |
| `against` | [Against](#against) |  | no | Another study beside this one. |

#### Colours

How the values of a picture become colours.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `range` | array of number |  | no | Two values, rising: those of the first and the last colour, in the unit of what is shown. Absent: its smallest and largest value. |
| `bands` | integer >= 0 |  | no | So many bands of one colour each, 2 to 24. Absent: smooth. |
| `log` | boolean |  | no | Even steps of colour are even factors. Default: false. |

#### CutAt

A plane square to an axis of the part or to another direction.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `axis` | integer >= 0 |  | yes | 0 to 2 for X, Y, Z. |
| `at` | number | mm | yes | Where on it. |
| `far` | boolean |  | no | What lies on the far side stays, not the near one. Default: false. |
| `normal` | array of number |  | no | The direction the plane is square to instead of the axis: three numbers, not all 0, of any length; `at` counts along it from the origin. Absent: the axis. |

#### OwnValue

A value of one's own: a formula over the fields of the result.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The formula, such as `mises(S) / Yield`, up to 10000 characters. |
| `name` | string |  | no | What the scale is called. Absent: the formula itself. |
| `unit` | string |  | no | The unit it is told in, such as `MPa` or `1/s`. Absent: a number without one. |

#### Beyond

A limit of what is shown.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `value` | number |  | yes | The limit, in the unit of what is shown. |
| `above` | boolean |  | yes | What lies above it is shown, else what lies below. |

#### Arrows

What arrows on a picture show.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Displacement` | `"Displacement"` | The displacement. |
| `Principal` | `"Principal"` | The principal stresses in their directions. |
| `Velocity` | `"Velocity"` | The way the fluid goes, on the plane that cuts the picture open. |
| `Shown` | `"Shown"` | The value shown, along its direction. |

#### Against

Another study a picture is held against.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `study` | integer >= 0 |  | yes | Its id. |
| `step` | integer >= 0 |  | no | Its mode, counted from 0. Default: 0. |
| `how` | [AgainstHow](#againsthow) |  | yes | How the two are shown. |

#### AgainstHow

How two studies are shown.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Beside` | `"Beside"` | Next to each other in the same colours. |
| `Difference` | `"Difference"` | The values of this study less those of the other one; both on one mesh. |

#### PointValues

Values at points of the part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shown` | [Shown](#shown) |  | yes | Which value. |
| `step` | integer >= 0 |  | no | The mode, counted from 0. Default: 0. |
| `at` | array of array of number | mm | yes | The points, on the part as designed. A value is read at the nearest point of the mesh. |
| `system` | [SystemAxes](#systemaxes) |  | no | Other axes components are along. Absent: the axes of the part. |

#### PathValues

Values along a path.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shown` | [Shown](#shown) |  | yes | Which value. |
| `step` | integer >= 0 |  | no | The mode, counted from 0. Default: 0. |
| `course` | [Course](#course) |  | yes | Where it runs. |
| `count` | integer >= 0 |  | yes | How many points are read, 3 to 1000; with `cuts` how many cuts, 1 to 200. |
| `split` | boolean |  | no | The stress is split into membrane and bending. Default: false. |
| `system` | [SystemAxes](#systemaxes) |  | no | Other axes components are along. Absent: the axes of the part. |
| `cuts` | [Cuts](#cuts) |  | no | Not a value is read but the force and the moment through cuts square to the path. Absent: `shown` is read. |

#### Cuts

Which part of the cuts along a path counts, and how force and moment are told.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `bodies` | array of integer >= 0 |  | no | Only these bodies of the analysis count, by their ids. Default: all. |
| `piece` | boolean |  | no | Only the piece of each cut that is nearest to the path counts. Default: false. |
| `part_axes` | boolean |  | no | Along the axes of the part, not along the path and square to it. Default: false. |
| `about` | array of number |  | no | The point the moment is about, mm. Absent: the middle of each cut. |

#### Course

Where a path runs.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Points` | `{"Points": ...}`, value: array of array of number | Straight from point to point, mm; at least two. |
| `Edge` | `{"Edge": ...}`, value: [Support](#support) | Along an edge of the part: a support with `edge`. |
| `Sketch` | `{"Sketch": ...}`, value: integer >= 0 | Along the lines of a sketch of the part, by its feature id. |

#### SystemAxes

Directions of the components of a result.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `system` | integer >= 0 |  | no | The feature id of an axis system of the analysed document. Absent: the axes of the document. |
| `about` | integer >= 0 |  | no | 0, 1 or 2: radial, tangential and axial about X, Y or Z of it. Absent: along X, Y and Z of it. |

#### StudyRun

The numbers of one computation of a study. They tell how the values went; they say nothing of the part as it is now.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `number` | integer >= 0 |  | yes | Counted from 1. It stays when others are forgotten. |
| `stamp` | string |  | yes | The stamp of its solution. |
| `nodes` | integer >= 0 |  | yes | The number of nodes. |
| `elements` | integer >= 0 |  | yes | The number of elements. |
| `numbers` | object: string to array of number |  | yes | The values by the ids of what the kind of the study gives, such as `max_von_mises`, in the unit each is held in; `mass` in kg and `safety`, the yield strength over the largest stress, beside them. One value, or a list of 12 at most. |

#### ParameterStudy

The cases computed for several values of parameters of the analysed document, which stays as it is.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name in the tree (`Parameter Study.1`). |
| `varied` | array of [Varied](#varied) |  | yes | The parameters and their values. |
| `designs` | [Designs](#designs) |  | no | Which designs the values of several parameters make. Default: `Every`. |
| `plan` | [DesignPlan](#designplan) |  | no | A plan of designs, which takes the place of `designs`. Default: none. |
| `follow` | number |  | no | The designs get the mesh of the design as it is, moved to their shape, as long as its worst element keeps this part of its quality, 0 to 1. Default: each design is meshed anew. |
| `cases` | array of integer >= 0 |  | no | The ids of the studies computed. Default: all. |
| `goal` | [Goal](#goal) |  | no | A limit whose parameter value is looked for. |
| `limits` | array of [Goal](#goal) |  | no | More limits the designs are held against. Default: none. |
| `order` | array of [Wish](#wish) |  | no | The results that say which design is better. Default: none, the designs have no order. |
| `formulas` | array of [ResultFormula](#resultformula) |  | no | Results worked out from others. Default: none. |
| `scatter` | array of [InputScatter](#inputscatter) |  | no | How inputs scatter from part to part. Default: none does. |
| `relations` | array of [Relation](#relation) |  | no | What must hold between inputs; a design that breaks one is not computed. Default: nothing. |
| `measured` | [Measurement](#measurement) |  | no | What was measured on real parts, to find unknown inputs back. Default: nothing. |
| `outcome` | [DesignTable](#designtable) |  | no | What came out. Absent: not computed yet. |

#### Varied

A parameter and the values it gets.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `document` | string |  | yes | The permanent `id` of the part or product that has the parameter. Empty: a number of the analysis itself; `parameter` then has the id of the load, restraint, study, mesh, body, local size or connection in the place of the feature's, and as its path the place of the number in it (`Rotation.speed`, `size`), or `material`. |
| `parameter` | [ParamRef](#paramref) |  | yes | The parameter. |
| `name` | string |  | yes | Its name when it was chosen. |
| `kind` | any JSON value |  | yes | The `ParamKind` of the part format (docs/format/kpart.md). |
| `values` | [VariedValues](#variedvalues) |  | yes | Its values: mm, radians or the number; of a number of the analysis in the unit its quantity is held in, a temperature in K. |

#### VariedValues

The values of a varied parameter.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Range` | `{"Range": {...}}`, members below | Values at equal steps. |
| `List` | `{"List": ...}`, value: array of number | These values. |
| `Materials` | `{"Materials": ...}`, value: array of any JSON value | These materials, each a `Material` of the part format (docs/format/kpart.md). The value of a design is the place of one of them, from 0. |
| `Formula` | `{"Formula": ...}`, value: [Formula](#formula) | It follows from other inputs, and makes no designs of its own. |

Members of `Range`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | number |  | yes | The first value. |
| `to` | number |  | yes | The last value. |
| `count` | integer >= 0 |  | yes | How many values at equal steps, 2 to 100, both ends among them. |

#### ParamRef

A parameter as in the part format (docs/format/kpart.md).

| Alternative | JSON form | Meaning |
|---|---|---|
| `User` | `{"User": ...}`, value: integer >= 0 | A user parameter, by id. |
| `Feature` | `{"Feature": {...}}`, members below | A number of a feature. |

Members of `Feature`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | The feature. |
| `path` | string |  | yes | The path of the number in the feature. |

#### Designs

Which designs the values of several parameters make.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Every` | `"Every"` | Each value of one with each of the others. |
| `Together` | `"Together"` | The first values together, then the second ones; the shortest list ends it. |

#### DesignPlan

Which designs of the ranges are computed. A range counts from its first to its last value, whatever its `count`; a list has only its own values.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [PlanKind](#plankind) |  | yes | The plan. |
| `runs` | integer >= 0 |  | yes | How many designs, of `Even`; how many at least, of `PartCorners`. The others have their own number. |
| `seed` | integer >= 0 |  | no | Another one gives another even cover. Default: 0. |
| `middle` | boolean |  | no | Is the middle of all ranges one more design? `Star` and `CornersStar` always have it. Default: no. |

#### PlanKind

A plan of designs.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Star` | `"Star"` | The middle, and from there each input alone to both its ends. |
| `Corners` | `"Corners"` | Every end of one with every end of the others. |
| `PartCorners` | `"PartCorners"` | A part of the corners, chosen so that the inputs can still be told apart. |
| `CornersStar` | `"CornersStar"` | The corners, the middles of the sides and the middle; from five inputs on a part of the corners. |
| `EdgeMiddles` | `"EdgeMiddles"` | The middles of the edges, for three to seven inputs. |
| `Even` | `"Even"` | Spread evenly through the ranges. |

#### Goal

A limit of a result, whose value of a parameter is looked for within the values of that parameter.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `result` | [DesignResult](#designresult) |  | yes | The result. |
| `limit` | number |  | yes | The limit: the least safety factor, load factor or frequency, the largest stress (MPa), displacement (mm) or mass (kg); of any other number in the unit it is held in. |
| `side` | [LimitSide](#limitside) |  | no | Which side of the limit is good. Default: the usual one of the result, `AtLeast` for safety factors, frequencies, load factors and lives, `AtMost` for all others. |

#### DesignResult

A number of a design.

| Alternative | JSON form | Meaning |
|---|---|---|
| `VonMises` | `"VonMises"` | The largest von Mises stress. |
| `Displacement` | `"Displacement"` | The largest displacement. |
| `Safety` | `"Safety"` | The smallest safety factor. |
| `Frequency` | `"Frequency"` | The first natural frequency. |
| `LoadFactor` | `"LoadFactor"` | The smallest load factor at which the part buckles. |
| `Mass` | `"Mass"` | The mass. |
| `Number` | `{"Number": ...}`, value: [StudyNumber](#studynumber) | Any number of one study. |
| `Formula` | `{"Formula": ...}`, value: integer >= 0 | One worked out from others: the `id` of a `ResultFormula`. |

#### StudyNumber

A number of a study.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `study` | integer >= 0 |  | yes | The study. |
| `id` | string |  | yes | The id of the number, as in `StudyNumbers`. |
| `place` | integer >= 0 |  | no | The place in a list, from 0. Default: 0. |

#### LimitSide

The good side of a limit.

| Alternative | JSON form | Meaning |
|---|---|---|
| `AtMost` | `"AtMost"` | The result is the limit or less. |
| `AtLeast` | `"AtLeast"` | The result is the limit or more. |

#### Wish

A result that says which design is better.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `result` | [DesignResult](#designresult) |  | yes | The result. |
| `largest` | boolean |  | no | Is more of it better? Default: less is. |
| `weight` | number |  | yes | How much it counts beside the others, 0 or more. |

#### Formula

A formula of a parameter study.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The formula in the language of the part format, where `{u:0}` stands for the first of `reads`. |
| `reads` | array of [Reads](#reads) |  | yes | What the formula reads. |

#### Reads

Something a formula of a parameter study reads.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Input` | `{"Input": {...}}`, members below | The value of a varied parameter. |
| `Result` | `{"Result": ...}`, value: [DesignResult](#designresult) | A result, none of a formula. |

Members of `Input`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `document` | string |  | yes | That of the `Varied`. |
| `parameter` | [ParamRef](#paramref) |  | yes | That of the `Varied`. |

#### ResultFormula

A result worked out from others.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id within the parameter study. |
| `name` | string |  | yes | Its name. |
| `formula` | [Formula](#formula) |  | yes | The formula; it may read inputs and results. |

#### InputScatter

How an input scatters around the value a design has. Inputs scatter independently of each other.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `document` | string |  | yes | That of the `Varied`. |
| `parameter` | [ParamRef](#paramref) |  | yes | That of the `Varied`. |
| `kind` | [ScatterKind](#scatterkind) |  | yes | The kind. |
| `wide` | number |  | yes | Above 0, in the unit of the input: how far to each side for `Even`, one spread for `Normal` and `Skewed`; of `WeakestLink` its shape, a plain number. |

#### ScatterKind

A kind of scatter.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Even` | `"Even"` | Any value so far to each side is as likely as any other. |
| `Normal` | `"Normal"` | A normal distribution about the value. |
| `Skewed` | `"Skewed"` | Its logarithm is normal; the value is the mean. |
| `WeakestLink` | `"WeakestLink"` | The weakest of many places decides (Weibull); 63.2 % of the parts lie below the value. |

#### WallLimits

Lines through walls whose stresses are held against the limits of a file.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rules` | string |  | yes | The text of the file with the limits, itself JSON (docs/design/wall-limits.md). |
| `case` | string |  | no | The kind of case, one of those of the file. Default: empty, for a file without cases. |
| `lines` | array of [WallLine](#wallline) |  | yes | The lines, 200 at most. |
| `loads` | array of [WallLoad](#wallload) |  | yes | The static and combined studies that go into the sums. |
| `system` | [SystemAxes](#systemaxes) |  | no | With `about`: the wall is one of a body of revolution about this axis. Absent: it is not. |
| `never_empty` | boolean |  | no | The state without loads is not among those a range is taken over. Default: false. |

#### WallLine

A straight line from one side of a wall to the other.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ends` | array of array of number | mm | yes | Its two ends, x, y and z of each, on the part as designed. |
| `at_change` | boolean |  | no | It stands at a change of shape. Default: false. |

#### WallLoad

A study that goes into the sums of a check of walls.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `study` | integer >= 0 |  | yes | The id of the study. |
| `group` | string |  | no | The name the sums of the file have for it. Default: empty, the name of the study. |
| `secondary` | boolean |  | no | Its loads are warmth or ways that are forced. Default: false. |

#### Relation

What must hold between inputs: `less` is not more than `more`. Both read inputs only.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `less` | [Formula](#formula) |  | yes | The smaller side. |
| `more` | [Formula](#formula) |  | yes | The larger side. |

#### Measurement

Values measured on real parts.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `columns` | array of [Reads](#reads) |  | yes | What each column has: an input that was known, or a result. |
| `rows` | array of [MeasuredRow](#measuredrow) |  | yes | The measured rows. |

#### MeasuredRow

What was measured at once.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `values` | array of any JSON value |  | yes | A number for each column, in the unit it is held in, or null where nothing was measured. |
| `weight` | number |  | yes | How much it counts beside the others, 0 or more. |

#### DesignTable

The numbers of the designs.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `stamps` | array of string |  | yes | Short texts over what was computed, of the design as it was and of every row, for the program that wrote them. The rows hold while the analysis gives one of them. |
| `cases` | array of integer >= 0 |  | yes | The ids of the studies computed, in the order of `cases` of each row. |
| `sizes` | array of [DesignSize](#designsize) |  | no | The element sizes every design was meshed with where the analysis gives none. Default: each design had the size the program proposes for it. |
| `follow` | number |  | no | `follow` of the study when the rows were computed. Default: each design was meshed anew. |
| `rows` | array of [DesignRow](#designrow) |  | yes | A row for each design. |

#### DesignSize

An element size all designs have.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `of` | integer >= 0 |  | yes | The mesh, or the body of a structure. |
| `size` | number |  | yes | The size, mm. |

#### DesignRow

One design.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `values` | array of number |  | yes | The value of each varied parameter, in their order. |
| `outcome` | [DesignOutcome](#designoutcome) |  | yes | What came out. |
| `finer` | [DesignOutcome](#designoutcome) |  | no | What came out on meshes one step finer. Absent: not tried. |
| `mesh_kept` | number |  | no | Its mesh followed that of the design as it is, and its worst element keeps this part of its quality. Absent: it did not follow. |
| `meshed_anew` | string |  | no | Why its mesh, which was to follow, was made anew. Absent: it followed, or was not to. |

#### DesignOutcome

What a design gave.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Solved` | `{"Solved": {...}}`, members below | It was computed. |
| `Failed` | `{"Failed": ...}`, value: string | Why it could not be computed, in words. |

Members of `Solved`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mass` | number |  | no | The mass, kg. Absent: not known. |
| `cases` | array of [CaseNumbers](#casenumbers) |  | yes | The usual numbers of each study. |
| `numbers` | array of [StudyNumbers](#studynumbers) |  | yes | Every number of each study. |

#### CaseNumbers

The numbers of one study of a design; one it does not give is absent.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `von_mises` | number |  | no | The largest von Mises stress, MPa. |
| `displacement` | number |  | no | The largest displacement, mm. |
| `safety` | number |  | no | The smallest safety factor. |
| `frequency` | number |  | no | The first natural frequency, Hz. |
| `load_factor` | number |  | no | The smallest load factor at which the part buckles. |

#### StudyNumbers

The numbers one study gave for a design.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `study` | integer >= 0 |  | yes | The study. |
| `numbers` | object: string to array of number |  | yes | The values by the ids of what the kind of the study gives, such as `max_von_mises`, in the unit each is held in; `mass` in kg and `safety`, `safety_away` and `max_von_mises_away` beside them. A list has its first 12 values; of a longer one the largest, the smallest and the last stand beside it under its id with `.largest`, `.least` and `.last`. |

#### HandCheck

A simple calculation a study is held against. The numbers of both are not written: they are worked out when they are shown.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name in the tree (`Hand Calculation.1`). |
| `study` | integer >= 0 |  | yes | The id of the study. |
| `formula` | string |  | yes | The id of the formula: `bar`, `beam`, `beam_frequency`, `shaft`, `round_plate`, `rectangular_plate`, `hole`, `cylinder`, `press_fit`, `spinning`, `bolt`, `column`, `ball` or `one_mass`. One that is not known is kept. |
| `typed` | object: string to number |  | no | The inputs the user typed, by their ids: mm, N, N·m, MPa, turns per minute, kg, kg/m³, N/mm, or the number of a choice from 0. The others are proposed from the part and the study. Default: none. |
| `at` | array of number |  | no | Where the study is read: x, y, z in mm. Absent: its largest value. |

#### ReportSetup

What the report holds. The texts are the user's own.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `title` | string |  | no | Its title. Default: the name of the analysis. |
| `author` | string |  | no | Who made it. Default: not said. |
| `notes` | string |  | no | Notes of the user. Default: none. |
| `target` | number |  | yes | The safety factor the conclusion is drawn against, above 0. |
| `sections` | array of any JSON value |  | no | The sections in their order, each a pair of its name and whether it goes in: `["Mesh", false]`. The names are `Summary`, `Materials`, `Mesh`, `Connections`, `Restraints`, `Loads`, `Results`, `Forces`, `Pictures`, `Values` and `Trust`. A section not named goes in at its usual place. Default: all. |
| `by_itself` | boolean |  | no | The program writes the report beside the analysis after each run. Default: false. |

#### StudyTemplate

Studies kept to be used again: a copy with what they need, and the values whoever uses it is asked for.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name, not empty. |
| `comment` | string |  | no | What it is for. Default: empty. |
| `part` | string |  | no | The permanent `id` of the part or product whose faces its conditions stand on. In an analysis of another one they come without faces. Absent: of none. |
| `chain` | [StudyChain](#studychain) |  | yes | The studies and what they need. |
| `asked` | array of [Asked](#asked) |  | no | The values it asks for, in the order of the form. Default: none. |

#### StudyChain

The studies of a template. Its ids are its own: they have nothing to do with those of the analysis around it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `bodies` | array of [AnalysedBody](#analysedbody) |  | no | The bodies the studies can name, without mesh and material. Default: none. |
| `groups` | array of [FaceGroup](#facegroup) |  | no | The named faces the conditions stand on. Default: none. |
| `materials` | array of [OwnMaterial](#ownmaterial) |  | no | The materials of the studies. Default: none, the part's count. |
| `temperature` | number |  | no | The temperature in °C the values of the materials were taken at. Default: room temperature. |
| `meshes` | array of [Mesh](#mesh) |  | yes | The meshes; at least one. |
| `studies` | array of [Study](#study) |  | yes | The studies, at least one, without solutions. |
| `next_id` | integer >= 0 |  | yes | Greater than every id in the chain. |
| `counters` | object: string to integer >= 0 |  | no | Per base name, how many were made. Default: none. |

#### Asked

A value a template asks for.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | What the form calls it. |
| `study` | integer >= 0 |  | yes | The id of its study in the chain. |
| `item` | integer >= 0 |  | no | The id of the restraint or load of that study it belongs to, or of its mesh. Absent: it is a setting of the study. |
| `path` | string |  | yes | Where it stands in it: the names of the members that lead to it with points between, such as `Rotation.speed` or `size`. |
| `least` | number |  | no | The least the form takes, as the value is kept. Absent: no limit. |
| `most` | number |  | no | The most, not below `least`. Absent: no limit. |

<!-- END GENERATED FIELD REFERENCE -->

## 5. History

| Version | Change |
|---|---|
| 1 | First version. |

A reader MUST refuse a file of another version, and say so. The sample is
`crates/kangal-core/tests/samples/analysis.kanalysis`.
