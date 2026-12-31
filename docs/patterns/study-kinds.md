# Pattern: a new kind of study

A kind of study is **described**, not wired in. Two files of its own and one
line in each of two lists make it: command, dialog, card on the study map,
tree, stamps, file format, pictures, tables, charts, sensors, report, help,
icon. No enum gets a new variant and no `match` a new arm.

Example to copy: Wheel Vibration study.

| What | Where |
|---|---|
| What it asks for and gives | `crates/kangal-model/src/analysis/forms/<kind>.rs`, a `StudyForm`; a line in `STUDIES` (`forms/mod.rs`) |
| How it is computed, words, help, icons | `crates/kangal-cmd-analysis/src/forms/<kind>/`, a `Window`; a line in `WINDOWS` (`forms/mod.rs`), in the same order |
| The physics | a crate or module of its own, without the window |
| Tests | closed forms beside the engine; one session test in `crates/kangal-commands/tests/analysis/` |
| Design note | `docs/design/<kind>.md`: method, sources, limits |

The tests of both `forms/mod.rs` go through the lists: ids twice, a text or an
icon that is missing, a field no form has are found there.

Nothing is to be done for the process of its own a study is computed in
([simulation-jobs.md](../design/simulation-jobs.md)), nor for the run list: every
kind goes there. Run the session test once with `OPENKANGAL_TEST_APART=1`; it
then compares both ways.

## The description (`StudyForm`)

* `id`: its name in files. It never changes.
* `kind`: a `Kind { base, question, command, prompt, gives, shows: Shows::Form(ID), ..PLAIN }`.
  `PLAIN` is a kind on the volume mesh, not held, without loads and feeds.
  Also here: `family`, `basis`, `held` and `restraints`, `loads` (those of other
  kinds it takes), `needs_load` (what it cannot do without, and the text that
  says so), `has_values` and `needing` (what of the material; with
  `has_values: |_| true` the bodies need none at all).
  `needing` names everything the engine reads of the material's data, also what only a note
  goes by: it is what puts a stored result out of date, and `forms/reads_tests.rs` looks
  for what is missing. Also `feeds`,
  `sensors` (`SensorKind::Form(Watched::new(ID, "number"))` for its own numbers).
* `settings`: rows of the dialog. `Takes::Number` (quantity, limits),
  `Count`, `Switch`, `Choice`, `Table` (pairs, typed, pasted or read from a file; at most one,
  held in `Study::curve`, with its own chart in the dialog); `when` says with which other settings a row is
  asked for. A row that is not asked for does not put the solution out of date.
  At most 28; a value comes by name: `s.get("speed")`, `s.count("sectors")`,
  `s.is_on(..)`, `s.chosen(..)`.
* `loads`: `LoadForm`s only this kind has, each with faces, settings and a
  symbol. Everything that stands on faces or bodies is one: a voltage, a coil, a
  crack, a spring. Two boxes of faces are two loads (Current In, Current Out).
* `list`: a `ListForm`, settings asked for once for each of several things of
  the product, such as the joints of a mechanism. Which lines there are now says
  `Window::entries`, each with a lasting `id`, a name and the settings it `asks`
  for. The study keeps them in `Study::entries`, only what is not as usual; read
  a line with `list.settings_of(&study.entries, id)`. Its row keys must differ
  from those of `settings`. Example: Mechanism study.
* `joints`: does it depend on the mechanisms of the product? They then go into
  the stamp, and connections of the analysis are not held against it.
* Tables the user types for a load (a value over time, the curve of a pump, a
  map): a `RowsForm` in the list of its kind, reached by `forms/rows.rs`: load,
  text key with the columns and their units, `when` it is asked for, what a row
  may hold, its picture. The load keeps them in `Item::rows`; dialog, stamp and
  report come by themselves. Example: Flow Network.
* `fields`: `FieldForm`s, values by place no other kind has. `is_directed`
  offers arrows. What a picture offers, the usual one first, is
  `kind.gives.fields` (`Shown::Form(FieldId(&FIELD))` for its own). Ids are
  unlike those of all other fields and of the arrays in
  `docs/format/kresults.md`.
* `tables`, `charts`: names, columns and axes with their quantities. A table with
  `of_steps` has a row for each step of the pictures; a click shows it. A matrix
  is a table whose first column is a text. In a chart several lines may have
  other ranges; a single point is a line of one.
* `moves`: how displacements are played: `Loaded` (there and back), `Swinging`
  (to both sides), `TrueSize` (from step to step, never amplified).
* `sized`: do mesh size and order count? `false` takes the mesh out of card, tree
  and stamp.

A number that comes several times is `Given { several: true, ..told(..) }`.

A quantity that is missing (volt, decibel, MPa·√m) is added to
`kangal-model/src/units`; the name of the axis or row carries the unit until then,
with `Quantity::Real`.

## Presets

A kind whose settings come in sets, such as the bearings of the parts library, names
a list in `LISTS` of `forms/presets.rs`: a text key for the row and a function that
gives names with settings. The dialog shows the list above the settings, and a choice
fills them in.

## The basis

| `basis` | Engine | For |
|---|---|---|
| `Basis::Mesh` | `Engine::Mesh(&dyn OnMesh)`: one solid, or several with their joints | on the mesh of the study |
| `Basis::Own` | `Engine::Own(&dyn OnBodies)`: the solids with their materials | a mesh of its own, no mesh, or numbers alone |
| `Basis::Numbers` | `Engine::Own`, without bodies | typed numbers alone: no solid, no material |
| `Basis::Solutions` | `Engine::Solutions(fn)` | from solutions of other studies |

An engine gets a `Job` and gives `Computed`: `Values::Form(FormValues::of(&FORM)
.number(..).table(..).chart(..).say(..))`, the `Fields` (skin and steps) and
notes. `FormValues` is refused when it has something the form does not name. A
number that is not finite is left out: there is none. Fields without steps are
allowed; Results then shows numbers, tables and charts. `say` takes the verdict
and warnings with their weight; the report marks them.

A body that was worked out goes into `.with_body(StoredGrid::distance(..)?)`; Shape
into Part (`commands/shape_to_part.rs`) puts it into the part. The workspace adds any
feature given as `cx.analysis.given_feature`.

`Step::forms` takes `FieldValues::plain` or `::directed`. A table row that was
"not determined" gets a text (`-`), a chart a gap by splitting the line.

Ask `watch.stopped` often and call `watch.stage` as often as `stages` says.

## Icons

Strokes in the unit square (x right, y down), `registry::icon::Stroke`: `Line`,
`Closed`, `Circle`, `Dot`, `Arrow`, each in `Plain` or `Accent`. They stand in
the `Window`; the program window draws them like all others.

## Tables over time

A choice that stands at `table` can ask for one: a line in `COURSES`
(`forms/courses.rs`) names the setting, its text keys and the smallest value. The
dialog, the report, the file (`Study::courses`) and the stamp follow; the engine
reads it with `study.course("setting")`.

## Running schedules

What a machine does from cold to hot is typed as one kind of table, whatever it goes
into: a `RowsForm` that is `rising`, with `least: 1`, whose first column is the time in s.

* Straight between two rows. Two rows at one time are a jump. Before the first row its
  values hold, after the last row those of the last.
* Units: s, 1/min, K, MPa, kg/s, kg/(m²·s), W/(m²·K), mm. The text of the row names each
  column with its unit.
* The row stands behind a switch or a choice; a study that knows no time uses the last row.
* `kangal_analysis::course` reads it: `at` one time, or `sampled` with steps between the rows
  for a value that does not follow them evenly.

Loads keep it in `Item::rows`. Examples: `forms/network/rows.rs`,
`forms/heat_walls/rows.rs`.

## What a description cannot say

* Lists of rows a user adds: numbers alone are a `RowsForm`; when each row needs
  settings, make it a load of its own. A list of what the product has is
  a `ListForm`.
* A dialog of its own. When a kind needs one, `Window::create` may give any
  command.
* New results that feed other kinds: `kind.feeds` names what comes in; a new
  sort of feed is made in `analysis/graph.rs`. One that goes to a single restraint
  or load, not to the whole study, is *placed* (`Feed::is_placed`,
  `analysis/bearing_feeds.rs`). One whose `from` looks at a setting has that setting made in
  `StudyKind::giving_all` (`analysis/kinds/giving.rs`), so the block of the kind has its port.
