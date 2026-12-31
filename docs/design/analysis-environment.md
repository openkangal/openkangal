# The Analysis environment: one place for every analysis

How analysis is put together and why. The parts have notes of their own:
[analysis-document.md](analysis-document.md), [study-map.md](study-map.md),
[study-kinds.md](study-kinds.md), [analysis-options.md](analysis-options.md),
[analysis-bodies.md](analysis-bodies.md), [simulation-core.md](simulation-core.md),
[simulation-jobs.md](simulation-jobs.md).

## 0. Summary

- One entry, **Analysis**, on the Start menu. No workbench per kind of analysis.
- One document holds many **studies**. A study is a static, frequency, heat, buckling ...
  computation. Studies share geometry, material and mesh, and one study can take the
  results of another as input.
- The document is a directed graph without cycles. The **tree** of a study and the
  **study map** are two views of it.
- The **mesh** is an item of its own, with settings, quality and pictures, that can be made
  and judged before anything is solved.

## 1. The document

### 1.1 Items and links

| Item | Holds | Takes from |
|---|---|---|
| Geometry | link to a part or product, the bodies | the part document |
| Material | "as in the part" or its own values | Geometry |
| Mesh | sizes, local sizes, order of the elements | Geometry |
| Study | kind, restraints, loads, settings, inputs | Mesh, Material, other solutions |
| Solution | stamp, extremes, reactions; fields in the results file | Study |

Meshes and materials stand in the document once and studies point at them. This is the only
sharing mechanism; nothing is copied behind the user's back.

Two kinds of link: a study **uses** a geometry, a material and a mesh, and a solution
**feeds** another study. `analysis/graph.rs` holds the rules, checked when a link is made
and when a file opens: no cycles, every id exists, and a feed joins kinds that fit. A
result that goes from node to node needs both studies on the same mesh, so that the
transfer is exact; otherwise the link is refused with that reason.

### 1.2 What can feed what

A kind says which results it can take ([study-kinds.md](study-kinds.md), "Feeds"), for
example the stresses of a static case for buckling or for frequencies under load, its
stresses over the nodes for fatigue, the modes of a frequency case for a harmonic or random
response, and the temperatures of a study of heat for a static case. A feed also stores
**which** result travels (the step or moment, the factor). A feed is shown among the inputs
of the receiving study, so it can be seen and edited in the tree as well.

### 1.3 States and partial recompute

Each study has a stamp: the hash of its own input and the stamps of what it takes. The
state is always worked out and never stored
([analysis-document.md](analysis-document.md), "States").

| Change | Out of date |
|---|---|
| a load value | that solution, and the studies fed by it |
| density | solutions that read it: frequencies, loads of the mass |
| elastic values | every solution using them; not the mesh |
| a mesh size | the mesh, its solutions, what they feed |
| the part's shape | everything on that geometry |
| a picture, a probe, a path, a name | nothing |

So a study's stamp holds only the values its kind reads. **Compute** on a study computes
what goes into it first and only what is not up to date; **Compute All** runs the whole
map. A mesh is made once for all studies using it. A failure stops its dependants, not the
independent ones. Cancel keeps the steps already finished: each finished solution is valid
by itself. Studies are computed one after the other, since parallel studies would multiply
memory.

### 1.4 The file

One counter gives every item a permanent id. Inputs, the results file and other programs
refer to these ids. Places of cards on the study map are optional view data: missing ones
are laid out automatically, so scripts and agents never handle them. Results stay outside
the document; the results file holds them by study and stamp, with steps for time, mode and
frequency ([kresults.md](../format/kresults.md)).

The kinds of study differ in what they accept, so each has a description of its own and an
engine of its own ([study-kinds.md](study-kinds.md)). A new kind touches few places.

### 1.5 Reuse

The canvas of the Artisan block editor gives pan, zoom, selection and wires to the study map
too. Only the canvas is shared. The engine is not: studies have permanent identity and an
explicit Compute, and do not evaluate on every edit.

## 2. The window

The Start menu opens the one workbench on its study map; a study opens into the 3D view and
a tree in the order of work ([study-map.md](study-map.md)). The map is for seeing and making
relations. Restraints, loads and values are edited in the usual dialogs, so there is no
second way to give the same input.

Every action is a session command or a map edit, so agents and macros have them.

A user with one static study never needs the links: New Analysis, a clamp, a force,
Compute. The proposed mesh is used without opening its dialog.

## 3. The mesh

The mesh has a dialog for sizes and More settings, local sizes on faces, edges and regions,
thin layers, Make Mesh without solving, and Mesh Quality
([analysis-options.md](analysis-options.md), [mesh-sizing.md](mesh-sizing.md),
[mesh-quality.md](mesh-quality.md), [proximity-sizing.md](proximity-sizing.md),
[mesh-layers.md](mesh-layers.md)). Thin parts can be computed as shells
([shells-and-beams.md](shells-and-beams.md)). A mesh that fails names the face and shows it.

General all-hexahedral meshing of any shape is not planned: there is no dependable method.
Parabolic tetrahedra already give good answers on solid parts, so shells come before swept
meshes of prisms and hexahedra: for this program's parts they gain more.

## 4. The static study in full

Restraints, loads, combined cases, pictures, probes, paths, sensors and reactions are in
[analysis-options.md](analysis-options.md) and
[analysis-results-kept.md](analysis-results-kept.md). Connections between the bodies of a
product are in [analysis-bodies.md](analysis-bodies.md).

Rules for material values: they come from public standards or are marked as examples; an
empty value is "missing", never a silent zero.

## 5b. Apart from design

- **Direction of knowledge**: analysis reads a part or product; design never knows about
  analysis. Design documents stay free of restraints, loads, meshes and results.
- **Code**: how far the code follows this, and what is left, is in
  [analysis-separation.md](analysis-separation.md).
- **Changes of the part**: a changed part marks its studies out of date.
- **Compute**: in a process of its own on the desktop, so a long or failed solution cannot
  freeze or close the design. The browser build computes in place.
- **Build**: a design-only build without the analysis commands stays possible (cargo
  feature `analysis`).

## 6. Risks

| Risk | Answer |
|---|---|
| A plausible wrong number | verification per kind of study, error estimate, warnings for linear elements and singular corners |
| The mesher fails on real parts | robustness is tested on realistic parts, not cubes |
| The graph confuses simple use | the simple path needs no wire made by hand beyond what New Analysis asks |
| Memory with many studies | one factorisation at a time; a limit per document |
| Edits in the part break supports | persistent face names and a list of lost faces; a fed study names the study that failed |
| Browser: memory and one thread | lower limits; large solutions are refused with a clear reason |

## 7. Decisions taken

| Decision | Reason |
|---|---|
| One Analysis entry | the kinds share mesh, material and result tools |
| A graph is the model, a tree shows one study | relations are needed, but most work is one study |
| Shared items by reference only | one change reaches all users of a mesh; copying is explicit |
| Compute stays explicit | solving can take minutes; editing must stay instant |
| Same mesh for node-to-node feeds | exact transfer, no silent interpolation error |
| Canvas shared with Artisan, engine not | different identity and update rules |
| Study kinds as separate files behind one description | small files; a new kind touches few places |
| Tetrahedra first, shells next, swept meshes after | shells gain more than hexahedra for this program's parts |

## Not built

- An envelope over several studies (the worst value point by point).
- Swept meshes of prisms and hexahedra.
- Distributed solving, two-way coupling and material models defined by scripts.
