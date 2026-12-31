# The study frame

Code: `crates/kangal-simulation`. It holds the logic of an analysis document
with many studies: items, links, states, the order of a computation. It knows
no part, no mesher and no solver.

The program does not use this crate: the analysis document of the program is in
`kangal-model` and is described in [analysis-document.md](analysis-document.md).

## Items

`Analysis` (`items.rs`) lists geometries, material sets, meshes and studies.
A study has conditions (restraints, loads, masses), feeds, options, a solution
and views (images, probes, paths, sensors). Every one of them has an id from
one counter, never given again. The solution item is there from the start, so
what refers to it survives each Compute.

What only the host understands stays plain JSON: the link to the part, the
reference to a face, mesh settings, a material record. Two rules follow:

- `Mesh::settings` and `Geometry::settings` are in the stamp as a whole, so
  they hold no names or labels.
- Values of conditions are evaluated numbers. A value not known is absent or
  null and is reported as missing, never taken as zero.

The stored form holds `geometries`, `materials`, `meshes`, `studies`, `layout`,
`next_id` and `counters`. `items_tests.rs` holds an example.

## Links

*Uses*: a study names one geometry, material set and mesh; the set and the
mesh are of the same geometry. *Feeds*: a study takes the solution of another
one: `from`, `what`, `step`, `scale`.

`graph.rs` answers who uses an item, the order of the studies, and a circle.

## Feeds

`feeds::RULES` is the one table. A pair works once both kinds are registered.

| From | To | What | Step | Factor | Several sources |
|---|---|---|---|---|---|
| static | frequency, buckling | stress state | the one | yes | add up |
| static | fatigue | stress tensor | the one | yes | add up |
| frequency | harmonic, transient, random | modes | a range | no | no |
| thermal steady | static | temperature | the one | no | no |
| thermal transient | static | temperature | a time, or the worst | no | no |
| thermal steady | thermal transient | start temperature | the one | no | no |

A factor is allowed only where the quantity is proportional to its loads: a
temperature or a mode shape has none.

## Checks

`check` looks at the whole document: ids unique and below `next_id`, every
link leads to an item of the right kind, known kinds, accepted conditions, no
circle, and for each feed a rule, the same mesh, a step the rule offers and a
usable factor. It is asked when a file opens and by `Analysis::edit`, through
which every change goes; a change that fails is taken back as a whole. So a
link a file may not have cannot be made either.

Studies joined by feeds need one mesh. To give them another one, change all of
them in one edit: `joined_by_feeds` and `set_uses`.

## Kinds

`StudyKind` is what a kind declares: accepted conditions and feeds, what it
misses, what its stamp reads, the fields it gives, its number of steps. A new
kind is one file in `kinds/` and a line in `BUILTIN`; `Kinds::with` adds one
from outside. The tests add two thermal kinds this way.

**Static.** Needs a restraint. Reads Young's modulus and Poisson's ratio;
density only with an acceleration or rotation; thermal expansion and the option
`reference_temperature` only when a temperature acts, and then the option must
be given. A mass counts only under acceleration or rotation.

**Frequency.** Needs no restraint: a free part vibrates too. Reads the elastic
values, density and the option `modes` (10 when absent). It accepts no loads;
their stress comes by a feed.

A rule lists a condition because the physics has it. Whether a solver can compute it is another question: the code that runs a step must fail
by name on a condition or feed it cannot honour, never leave it out.

## Stamps

A stamp is a 128-bit FNV-1a hash of text (`stamp.rs`). A mesh stamp holds the
fingerprint of the shape, the geometry and mesh settings and the active local
sizes. A study stamp holds the mesh stamp, the material values its kind reads
for each body, its options with defaults filled in, its active conditions, and
for each feed the stamp of the source, what travels, step and factor.

Not in it: names, labels, ids of items, views, layout, the order of
conditions, whether a number is written `2` or `2.0`.

## States

Worked out by `States::work_out` from the document, `Known` (what the host
knows now) and the failures of the session. The first that fits:

| State | When |
|---|---|
| Incomplete | something is missing; all of it is listed |
| Out of date, part changed | the part differs from the shape taken over |
| Up to date | the stored stamp is the stamp of now |
| Failed | exactly this input failed |
| Waiting | complete in itself, but a study that feeds it is not up to date, or its mesh is incomplete or failed |
| Out of date | changed, or never computed |

A study whose mesh is only out of date is out of date, not waiting: its
Compute makes the mesh. A result whose stamp fits stays valid when the solution
it was made from is cleared, because the stamp covers the whole chain.

The analysis works on the shape it took over. When the part changes the host
sets `GeometryNow::changed` and keeps the old fingerprint. Compute is then
refused until the user takes the change over, which gives a new fingerprint.

## Compute

`plan` collects what the targets need and is not up to date, back through
mesh and sources, and puts it in order. A mesh stands once, right before its
first study, so a Cancel leaves as many finished studies as possible. A result
that is up to date but whose data cannot be read any more is made again only
when another step reads it. What cannot run is listed with the reason.

`Run` hands out one step at a time and is told how it went, so the work can be
done on a thread or in a process of its own. After a failure the steps that
read the failed item are skipped and the others go on. `Report::store` writes
the results into the document. If it was edited meanwhile, the stamp no longer
fits and the item shows as out of date.

## What a change costs

`recompute_tests.rs` checks each row and counts meshes and solutions.

| Change | Computed again |
|---|---|
| a load value | that study and what it feeds |
| density | frequency studies, and statics with acceleration |
| elastic values | every solution that uses them; no mesh |
| a mesh size | the mesh, its studies, what they feed |
| the shape | everything on that geometry, after it is taken over |
| a view, a name, a label, a place in the graph | nothing |

## Changes

Duplicating a study copies its setup and inputs with new ids and names, not its
solution or views; the mesh is shared or copied. Delete answers who takes the
item unless it is confirmed. What took a deleted item keeps an empty place and
is incomplete: a prestressed study whose static is gone must not turn silently
into one without prestress.

## Not built

- Fields between two meshes: studies joined by a feed need one mesh. The rule is
  in `check.rs`, in one place.
- Load combinations: a study that adds solutions has no mesh step of its own; it
  fits as a kind, with a feed from static to it.
