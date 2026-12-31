# The analysis document

Behaviour: [analysis-behaviour.md](analysis-behaviour.md). Mesher and solver:
[simulation-core.md](simulation-core.md). File:
[kanalysis.md](../format/kanalysis.md). Results file:
[kresults.md](../format/kresults.md).

## Where it lives

An analysis is a document of its own (`.kanalysis`) that links a part. The part never holds restraints or loads, one part can have several
analyses, and opening a part does not load a solver.

| Layer | Holds |
|---|---|
| `kangal-field`, `kangal-linsolve`, `kangal-fe` | elements, assembly, solution |
| `kangal-volmesh` | tetrahedra from a B-rep |
| `kangal-analysis` | joins the two: a case on a solid with face numbers in, fields and extremes out; no documents, no names |
| `kangal-model`, `analysis*` | the document |
| `kangal-core`, `analysis*.rs` | states, symbols, tree, what the session holds |
| `kangal-cmd-analysis` | commands, computing, results, report |
| `kangal-app` | the tree and icons |

Compute (`kangal-cmd-analysis/src/analysis_run.rs` and `engines/`) meshes once per mesh,
then computes each case on it.

All kinds of analysis live in the one Analysis workbench and in one document.
There is no workbench per kind.

## What it stores

`DocState::analysis` (`kangal-model/src/analysis/mod.rs`), so Undo, "modified" and crash recovery
work as for every document. It is a graph of linked studies, stored as separate
items that refer to each other by id:

- the link to the part (permanent id, name, path hint);
- **meshes**: body, size, sag, element order, local sizes on faces;
- **materials** of its own; a study without one uses the part's;
- **studies** (the cases): kind, mesh, material, restraints, loads, sensors,
  the numbers of the last solution, and **inputs**: results of other studies
  that go into this one.

A new analysis has no study, and a new study is given nothing by itself:
`Study::open` lists what is still to be connected ([study-map.md](study-map.md)).

Studies that name the same mesh are computed on one mesh. A file with an input that
cannot be computed is refused with the reason (`analysis/graph.rs`: unknown study,
circle, kind that is not supported). A combined case takes whole solutions as
inputs, each times a factor. A study is only up to date when its inputs are.

Ids come from one counter, are never changed and never given again: inputs, the
results file and other programs refer to them.

A restraint, load or local size stands on **supports**: body, persistent face
name, and the label the face had when it was picked. The label is only used to
say which face was lost. Displacement and stress fields are not in the
document; it keeps the extremes, energy, reaction and frequencies.

`Sources` (`analysis_source.rs`, `Cx::analysis`) is what the session knows but
the document does not hold: the shapes and materials of the open part, the
fields and the mesh computed last, why a computation failed, and the current
study. The workspace refreshes it
(`workspace_analysis.rs`) whenever the part's session changed. The part's
shapes become the shapes of the analysis session, so picking, highlighting and
the selection boxes are the ones every command uses.

## States

`analysis_state.rs` works the state out each time; it is never stored.

| State | When |
|---|---|
| Incomplete | no part, part not open or not updated, no solid, no material, no restraint (static case), an input nothing is connected to, a face that is gone, or an input that is not up to date: all of them are listed |
| Failed | exactly this input was computed and failed; the reason is kept for the session |
| Out of date | never computed, or the stamp differs |
| Up to date | the stamp of the stored solution is the stamp of the document now |

Every study has its own state. The **stamp** is a hash of the part's geometry,
the body, the elastic values, the mesh settings, the restraints and the loads;
for a frequency case the density and the number of modes; and the stamps of its
inputs. Names are not in it, but that of a glass, by which light finds how it breaks. A
study that reads tables of the material has them in its stamp with the temperature of
the analysis, which says where they are read; so has a body with a grain or a state of
its own all that is read along its axes. `Kind::needing` names what a kind reads;
`session_stamp_tests.rs` changes one input after the other, and does not compile with a
new field nobody decided on. Values
are shown only while the state is Up to date, in the tree and in Results. Undo
back to what was computed makes the solution valid again without a run.

The print of the part is that of its features and parameters (`shape_text.rs`) without names and without what is hidden; colours were
never in it. A part that was only looked at in another way is not read again, for its layups alone take seconds each
(`analysis_source_read.rs`). Results stored under the longer print of before hold as long as the part is as it was then.
What shapes a part and stands in no feature is in the print as well: the play of its holes, and that its sheet metal is
shown flat.

### What changed

A hash says that something changed, not what. A solution therefore keeps, beside its
stamp, a list of what it was made of (`Solution.made_of`): the part or each body, the
material, the mesh, each restraint, load and connection, the settings of the study and
the studies that go into it, each with its name, a hash of its own and its main value in
words. When the stamp differs, the list is made anew and compared
(`analysis_made_of.rs`): "Out of date. Changed since it was computed: Pressure.1 (was
1 MPa, is 2 MPa)" stands in the tree, in Compute, in the report and on the study map,
there also at the step the change came by. The list never decides whether a solution
holds; where nothing in it differs, or there is none, the state only says that
something changed. A study behind a changed one says which it waits for. What changed
inside a part is not told apart: the part is named.

## Commands

What each one offers: [analysis-options.md](analysis-options.md).

| Command | Input |
|---|---|
| New Analysis, Analysed Part | one of the open parts; the active one is chosen |
| Mesh | body, size (1/16 of the longest side proposed), sag (0.16 of the size), Parabolic or Linear |
| Local Mesh Size | faces and edges, size or number of elements |
| Mesh Quality | case; the mesh, its measures and worst elements |
| Analysis Material | the library, or "As in the part" |
| Static | name, what it is computed on, a case to copy restraints and loads from |
| Natural Frequencies | name, number of modes (10), a case to copy restraints from |
| Load Combination | name, the cases with their factors, 0 until one is given |
| Clamp, Surface Slider | faces |
| Displacement, Elastic Support | faces, directions with values, or stiffness |
| Pressure | faces, MPa, positive into the part |
| Distributed Force | faces, total X, Y, Z in N along the part's axes |
| Force and Moment, Bearing Load, Liquid Pressure | faces and values |
| Acceleration, Rotation, Temperature Change | values, on the whole part |
| Compute | all cases or one |
| Results | case, picture or mode, amplification |
| Sensor | case, value |
| Report | all cases or one, with or without pictures |
| Definition | opens the dialog of what is selected in the tree |

With more than one case the dialogs of restraints and loads have a Case list. It
starts at the **current case**: the one made or clicked last (`Sources::current`,
not in the document), underlined in the tree. When that cannot take what is made,
no case is chosen: the dialog names it, and OK waits until another one is clicked.
Copying the conditions of a case says which ones the new case cannot take, and a study
that holds one it cannot take (from a file) keeps its stored solution but is not
computed again: Compute names it and has a button that takes it out, one undo step.

An empty selection box waits; it is no error. A second click on a face takes it
out. A face of another body is refused.

## The tree

`analysis_tree.rs` builds the rows; front ends only draw them. Finite Element
Model with the meshes, their local sizes and the property; then each case with
`Restraints.n`, `Loads.n` (static), its solution and `Sensors.n`. A click
selects an item, a double-click opens its dialog, Delete removes a restraint,
load, local size, sensor or case; the last case stays.

## Compute

Compute lists what is missing and what is doubtful (no load, a load of zero,
linear elements, a frequency case that nothing holds). OK makes each mesh once
and computes the cases on it, as one long operation with progress and Cancel
and one undo step. Cancel changes nothing. It is asked between the stages,
inside the mesher and inside the solution, factorisation included;
[simulation-core.md](simulation-core.md) lists the short steps that run to
their end.

With All cases, a case that is not complete is left out, one that is up to date
is not computed again, and one that fails does not stop the others: it is named
and its reason stands in the tree. The mesh stays in memory, so another case on
it only needs its solution.

Before solving a static case, the free rigid motions left by the restraints are
counted; a part that can still move is refused with their number instead of a
singular matrix. Up to 20 000 corner nodes (6 000 in the browser) the
equations are factorised, above that solved by iteration, up to 100 000
(20 000); beyond that Compute asks for a larger size. An iteration that does
not converge is an error.

## Frequency case

The lowest natural frequencies with their shapes. The case has its own
restraints; without any the part is free in space, its six rigid motions are
left out and Compute says so. Loads do not count. Results lists the modes with
the part of the mass that moves along X, Y and Z; the picture is the shape, with
its largest displacement 1, since a mode has no size of its own.

## Results

Static: largest displacement and von Mises stress with their places, strain
energy, reaction, elements and nodes. The deformed skin replaces the body,
amplified by a factor that can be changed. Pictures: von Mises, largest and
smallest principal stress (`analysis_stress.rs`), displacement and its three
components, the deformed mesh. The range of the colours is the smallest and
largest value on the surface.

The picture is a preview mesh and an `Overlay`, so the viewport has no code for
analyses. The scale is `Overlay::legend`: title, bands and labels without a
place. The window draws it at the right edge below the compass and keeps that
strip free when it fits the part into the view, so the scale does not cover the
part.

## Results file

Save writes the fields of the solutions in the document to
`<name>.kresults` beside it; opening an analysis reads it. The bytes are encoded and
decoded by `kangal-model/src/analysis_results.rs`; the core queues the file work
(`Workspace::take_results_file`, `results_read`); the front end does it, on the
desktop with a temporary file and a rename.

The fields carry the stamp they were computed from and are used only for an up
to date solution with that stamp. So after an edit of the part they are out of
date, and after Undo they are valid again. A file that is missing, damaged,
of another version or of another document is passed over and logged: the numbers of
the document stay, Results has no picture and says that Compute makes it. A study in
the file has steps, such as the modes of a frequency case or the moments of a study
over time.

**Browser.** A page cannot write a second file beside the one the user saves,
nor read one. The results file is neither written nor asked for: after a reopen
the values are there and the pictures need another Compute. A desktop file
opened in the browser behaves the same.

## Symbols

`Session::analysis_symbols` gives the restraints and loads of the current case
as line segments in model space, spread over the whole of each face
(`analysis_symbols.rs`): a plate with strokes for a clamp, two plates for a
slider, arrows for loads, ending on the face when they push and starting there
when they pull. The window draws them over the part, bright with a dark edge, so
they are readable on a grey, an orange or a dark face. A click selects the item,
a double-click opens its dialog. They leave the view while Results is open.

## Sensors

Values watched in the tree: largest displacement, largest von Mises stress and
energy of a static case, the frequencies of a frequency case, the mass of
either; for every kind with stresses of solids also the largest stress and the
safety factor away from false peaks. A new case starts with the usual ones. A value of a solution is shown
only while it is up to date; the mass comes from the part and is always current.

## Report

One HTML file without any reference to the outside: part, material, mesh,
restraints, loads, warnings, results, and pictures as PNG data
(`analysis_report.rs`). The pictures are drawn in the core with a small depth
buffer renderer (`analysis_snapshot.rs`), so the window, an agent and the
browser give the same file. A case that is out of date is listed with that state
and without values.

## Checks

`crates/kangal-analysis/tests/static_cases.rs`: a slender L frame against beam
theory (3 %), two L brackets between the stiffest and the softest beam reading,
a tilted bar on three sliders (exact), a quarter tube under pressure (Lamé,
1 %), reactions against loads, and refusals. `frequency_cases.rs` beside it: the
cantilever's six reference frequencies (1 %), a bracket free and held.
`crates/kangal-commands/tests/analysis/session_static_case_tests.rs` builds a bracket and its
analysis from the commands, then edits the part, loses a face, undoes, saves
and opens.
`session_studies_tests.rs` works with two static cases and a frequency case on
one mesh, saves, opens with a good, a damaged and no results file, and changes
the part. `analysis/tests.rs` holds ids, removal, broken files and the graph of
inputs; `analysis_format_tests.rs` the file format.
