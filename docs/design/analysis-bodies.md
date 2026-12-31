# Analysis of several bodies

Static and frequency studies of a real assembly, from the product to the report. Builds
on [connections.md](connections.md), [mesh-connections.md](mesh-connections.md),
[material-data.md](material-data.md) and [analysis-options.md](analysis-options.md).

## What the user does

1. New Analysis of a part or a product. Every solid becomes an analysed body
   with the material it has in its part.
2. The faces that touch are found at once and listed under **Connections**:
   bonded where nothing else is known, bolts recognised. The user goes through
   the list, changes the behaviour, joins or separates faces by hand.
3. Material, mesh size and "left out" are set for each body.
4. Mesh, look at it, compute, read the results of the whole or of one body, and
   what each connection carries.

A part with one solid keeps the short way: no list of bodies, no connections. OK in Bodies lists
it after all (`Source::list_every_body`), since the axes of its material, its small holes, its
stiffness by place and its stress before the loads stand in that list. It is then computed as a
structure of one body.

## Layers

| Layer | Holds |
|---|---|
| `kangal-model/src/analysis` | bodies, connections and materials of the document; faces by their persistent names |
| `kangal-connect` | finds contacts and bolts on the placed solids |
| `kangal-analysis/src/structure` | the interface below: meshes the bodies, joins them, computes |
| `kangal-fe/src/coupling` | equations of ties, bolts and contact |
| `kangal-cmd-analysis` | commands, results, report |

## The interface of the engine

`compute_structure(&Structure, &[Load], &mut Watch)` and
`compute_structure_modes(&Structure, modes, &mut Watch)`. A `Structure` is a
list of bodies at their places, joints between groups of faces, and
restraints. The result is one field over all bodies with the range of each
body in it, so pictures, sections, probes and the report need no second way.

| Behaviour of touching faces | Slides | Parts | Solves |
|---|---|---|---|
| Bonded | no | no | one |
| Sliding | yes | no | one |
| Touching | yes | yes | several |
| Friction | above a limit | yes | several |
| Rough | no | yes | several |

Frequencies are linear: a joint that can open counts as it stands without
load, and a note says so.

`mesh_structure` gives the mesh of each body alone; `compute_structure_on`, `compute_structure_modes_on` and
`compute_loaded_modes_on` take such meshes, so a study that shares them meshes once. `compute_loaded_modes_on` gives the
frequencies under the loads of a static result: tension raises them, pressure lowers them, and faces that parted stay apart.

### Welds and connectors

`structure/fastener.rs` has the joints that stand for a part of their own; `StructureResult::fastened` says what passes along them.

- `Weld`: a fillet or a butt weld along a line, or spots. Only the weld joins the bodies; where they also touch, a joint between
  faces is added beside it. The result has force and bending for each piece. `fastening::seam_forces` hands them to the rules
  ([fastening.md](fastening.md)).
- `Connector`: between the middles of two groups of faces, or a group and the ground. Each of the six motions along its axes is
  free, held, driven or elastic; `hinge`, `ball`, `slider` and `sleeve` are the usual ones.
- `Strut`: a spring along the line between two places that lie apart, also a tight one.
- `FaceJoint::Glued`: a layer of glue that lets go at its strength. Studies that are linear take it as bonded.
- A shrink or press fit is `StartGap::Set` below zero or `AsDrawn`; a gap set by hand is `Set` above zero.

### Dampers

`damper_ratios` gives what dampers between faces add to the damping ratio of each mode, `c r² / (2 w)` with `r` how far the mode
moves their ends against each other; it goes into `kangal_response::Damping::per_mode`. That dampers tie modes to each other is left
out: right for light damping and modes well apart. In a static case a damper does nothing.

## What can move

Before anything is meshed, every body is one rigid piece with six motions, and restraints and joints take some away
(`loose.rs`; the directions come from the exact faces).

- A body without any joint or restraint is refused by its name.
- Motions of the whole that no restraint holds are refused with their number, as for a single part.
- A motion of some bodies that a load drives is refused with the body, the direction and what would hold it.
- A motion nothing drives is allowed, with a note: a lid on a table slides freely, but nothing pushes it.
- A body that only touching faces hold may turn out to be loose after the computation; it is then refused by its name.

## Frequencies

The mass of bolts does not count, enforced displacements count as zero, and elastic supports count. A free assembly shows no rigid
motions. Bodies that can move against each other without resistance are named in a note.

## In the document

`Analysis::bodies` lists the solids by their place: the components from the
product down to the part, and the body in that part. No list means the one
solid of a part. In the view of the analysis a solid of a component is drawn and
picked under an id made from that path (`shown_id`), so restraints, loads and
local sizes take faces of any body without knowing about products.

| What | Taken from, the first that is given |
|---|---|
| Material | the body, the study, the part |
| Element size | the body, its own mesh, the mesh of the study |
| Local sizes | its own mesh and the mesh of the study |
| Order of the elements | always the mesh of the study: one field, one kind |

The stamp of a study is made from the bodies that take part, their places,
materials and meshes, and the connections. Names, reasons and what was measured
are not in it: they change no value.

## Connections

A connection has two sides of faces, a behaviour, how the sides stand at the
start (just touching by default, whatever small gap the shapes have) and where
it comes from: found, found and changed, or made by hand.

A **bolt** is a beam in place of its solids. Its line is kept in the part with
the shank and so moves with the component. The solids it stands for take no part
while the connection is on and is a bolt; with another behaviour or turned off
they are bodies again. A bolt made by hand runs between the middles of its sides
and needs a diameter. When the holes moved away from the line the study is
incomplete until the connections are found again.

### Finding

`analysis_connect.rs` gives the solids of the bodies that are on to
`kangal_connect` and compares what it proposes with the document: a bolt by its
shank, the others by their faces: the same ones, or, after a search with another
tolerance, some of them on both sides (`joined_before.rs`). Untouched ones whose
faces another has taken over go; one the user set or switched off stays, and gets
none beside it. A connection known already keeps its id, and
what the user set; an untouched one follows the proposal. One that is no longer
found stays and is listed. Bolts are found as beams or, when asked, as solids
bonded to what they press on and hold in. What looks wrong (a loose part, an
overlap, a very small contact) is shown in Find Connections and in Compute.

## Meshes

Every body has a mesh of its own, kept under a stamp of its shape, place and
settings (`analysis_body_meshes.rs`). Studies in which these are the same share
it, and a run makes only those that are missing: a changed load, material or
connection meshes nothing, a moved component only itself. What cannot be computed
is refused before anything is meshed.

Where the faces of a connection can part (touching, friction, no sliding) both
sides are meshed with the smaller of their two sizes, since the pressure is only
as good as the coarser side (`kangal_analysis::match_sizes`). Bonded and sliding
faces are joined well with unlike elements, so there it is off: a small bracket on
a large plate would make the whole face of the plate fine. More in the Connection
dialog switches it either way.

Make Mesh and Mesh Quality work on all bodies together or on one: the meshes are
looked at as one (`Meshed::joined`), never computed on so. The Mesh dialog sums
the estimate over the bodies with its settings and proposes sizes from the
smallest thing of any of them.

A vibration is small: faces that can part count as staying together, sliding
where they have no friction. The Compute dialog says so for a frequency case
before anything is meshed, and the result keeps it as a remark; another behaviour
of the connection is the way out. For a static case it tells of connections with
friction, which take many steps on large faces.

## Groups

A face group has a name, the picked faces and a rule that adds others on the
same bodies: of the same size, cylinders of the same radius (a hole is not a
pin), the same face of every copy a pattern made, or **all faces that meet
conditions** (`FillRule::Asked` with `FaceGroup::asks`). A group in use cannot be
deleted.

**Conditions** are a `Rule` of `kangal-simulation/src/selection/`: tests that all or any
have to hold, each also turned round. The dialog (`commands/group_rule.rs`) shows a
list of them; a rule of another make, from a file or a script, is kept and shown in
words. `kangal-core/src/analysis_rules/host.rs` answers a test from the triangles of the
faces: places to 1e-3 mm, so a part drawn in inches loses nothing. A round face counts
as looking along a direction only when all of it does; those that do in part
are counted and told. Touching is the least distance of the triangles, with their
edges. A rule may ask for a group that has no rule itself, so nothing goes round in
a circle.

Members are what the rule finds without the faces left out (`dropped`), and the picked
ones whatever the rule says. In the view a click on a found face leaves it out.

**After a change.** The faces found are stored, so an edited part does not silently
move a load. `analysis_rules::changes` asks every rule again when the part or the groups
have changed (the answer is kept in `Source`); the tree says "2 new, 0 gone", a study
that stands on the group says so in Compute, and one button there takes them. A group
with `by_itself` takes them when a study is computed, as an undo step of its own:
for templates and rounds of design. A group that would become empty keeps its faces.

## In the window

- The tree has Bodies, Connections and Face Groups below the document.
  Connections that differ only in their place stand under one row.
- Selecting a connection, or running its dialog, draws the first side orange,
  the second blue and everything else translucent.
- Bodies left out are not drawn, except while Bodies runs.
- Bodies and Connection change several items at once: marked in the list, or
  selected in the tree before Edit.

## Welds and connectors in the window

A connection is any of them: the behaviours Weld, Glued, Joint, Spring and Damper stand beside Bonded, Touching, Bolt and the others in
the one dialog Connection. Bolt, Weld, Joint and Spring and Damper are also commands of their own that open it with that behaviour.
The values are in `analysis/fastener_values.rs`, their rows in `commands/joining_values.rs`, the joints of the engine in
`joint_kinds.rs`. A seam has small elements beside it unless that is switched off (`weld_sizes.rs`; mesh-connections.md, "The mesh
beside a seam").

**Where a weld runs** (`kangal-model/src/welds/lines.rs`, shared with the welds of a product, welds.md). It is found: along every edge of one side that lies on the other. The faces that touch are
enough, so a contact that was found becomes a weld with one choice. Rules:

- A fillet needs a corner: of the two faces along the edge the one that stands up from the other part is taken, and that part must go on
  under the leg. An edge that is flush with the end of the other plate is left out.
- Edges that go on in each other are one line, closed where they come back. Lines that do not meet are one joint each for the engine,
  with their own results: `Weld (1)`, `Weld (2)`.
- A butt weld runs in the middle between the two long edges of the end of the first plate; for a tube the direction across turns with it.
- Spots stand in one row beside the longest edge, spread evenly, and only where both sheets are.
- With the number of a weld of the product (`WeldValues::seam`) kind and size are that one's; one in pieces is refused.
- Edges can be chosen instead (`Connection::line`). The view draws the line or the spots while the dialog is open, and the row Runs says
  how long it is or why there is none.

**A joint** has six motions, each free, held, driven or elastic, along its axis and two directions square to it and about them. The kinds
(hinge, ball, slider, sleeve, bushing) are names for patterns of them; nothing else is kept. The second direction is as near to X as it
can be, or to Y for an axis along X.

**A strut** without a stiffness is a damper: no joint for the engine, and it holds no body. `case_of` gives the dampers apart; the four
response cases take them as more damping of each mode and say how much. Everywhere else a warning says that they do nothing.

**Results.** `JointValue::detail` keeps the pieces of a weld, the motion of a joint, the areas of glue; `demands` what the rules of
`kangal-fasten` ask of welds and bolts, judged when the case is computed (`joint_rating.rs`). The strengths it reads are part of the stamp. What
cannot be judged says why in `remarks`. Results, the report and Solution Quality show them (`joint_tables.rs`).

- Seams between parts of steel with a known tensile strength: the stresses in the throat after EN 1993-1-8, with the correlation factor of
  what the library says the steel is; others against the yield strength of the weaker part over 1.5.
- Joints with motions: their forces are told and that no pin, key or bearing is judged. Bolts of studies in steps say that they are not judged.
- Bolts: the strengths of the property class the preload was chosen by, else of the bolt's material. What the parts press on each other is
  read from the connection between their faces; without one no friction is counted and the shank carries the shear. The pressure under the head is held
  against the yield strength of the weaker part, on the safe side.
- What the factors rest on, and what no rule covers, is in [fastening.md](fastening.md), "Sources"; the results say it where it matters.

Not computed: heat through a weld (said in the notes of a study of heat); a joint that is driven in the Drop and Impact cases, since it
does not say how fast (refused by name). The Nonlinear, Drop and Impact cases know all the others and give the same tables.

## Check Contacts

`ana_contact_check` (`commands/contact_check.rs`, `analysis_pairs.rs`) looks at the connections on the meshes a study is computed
on, before it is computed: held together, touching, apart or in each other; common area; gap at the start and as meshed; nodes that
touch; element sizes. It lists bodies without a connection and what holds the same nodes twice, and draws the gap in colours on
the faces. The meshes it makes are those of Compute. A single part has nothing to look at.

Friction can have a limit (`Connection::most_friction`, MPa); absent, it has none.

## Warnings before computing

A body nothing holds, a solid of the product that is not listed yet, and a
connection that joins nothing or whose sides are further apart than it reaches. They do not stop Compute; a lost
face, body or material does.
