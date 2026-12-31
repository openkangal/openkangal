# Conditions and named selections of an analysis

Code: `crates/kangal-simulation/src/conditions/` and `selection/`. Data and rules only: no geometry, no solver, no document. The
document around them is the **host**; it answers through the traits `SelectionHost` and `Host`.

Of the crate only the rules are used by the program: the face groups of the Analysis workbench ask them
([analysis-bodies.md](analysis-bodies.md), "Groups"). It keeps its own restraints and loads (`kangal-model/src/analysis`).

## Conditions

A `Condition` is a restraint, load, mass or starting state of any physics: permanent id, unique name, kind (text id of the
table), on/off, supports, values, choices, direction, axis system. A `ConditionSet` holds those of one study.

### The table of kinds

`conditions/kinds/`, one file per physics, one `KindSpec` per kind. It says what the kind accepts and means:

| Field | Meaning |
|---|---|
| `supports`, `support_need`, `shapes` | body / face / edge / vertex; whether nothing picked means the whole model; cylinder only |
| `values` | key, label, quantity, default, what zero and a negative sign mean, what a table may run over, help |
| `choices` | options such as held / free or the profile of a bearing load; the first counts when none is stored |
| `direction`, `point`, `axis_system` | what it needs besides |
| `holds` | which motions, or which field, it prescribes. The checks for contradictions read only this |
| `adds`, `alone` | whether two on one support add up; whether other restraints may stand beside it |
| `symbol`, `help` | what the view draws, one or two sentences |

A new kind is one entry. Dialogs, checks, tree lines, report rows and files read the table. A file with an unknown kind opens,
says so and keeps the data.

### Values

A value is a constant with the unit the user typed, a formula text the host evaluates (result in the base unit), or a table over
time, X, Y, Z, temperature or frequency. Tables interpolate linearly, in steps, or smoothly (monotone cubic: never outside two
neighbouring rows); outside the rows they hold, give zero, repeat or refuse. Coordinates are those of the condition's axis
system: `Frame::local` turns a place of the model into it.

Base units: mm, N, MPa, s, K, kg, rad, Hz. **Power is mW** (= N·mm/s), so flux is mW/mm², film coefficient mW/(mm²·K), and a
conductivity in W/(m·K) keeps its number. Mass is in kg and density in kg/mm³: mass times mm/s² needs the factor 0.001 to give N
(`Quantity::KG_MM_S2_IN_N`).

### Sign conventions

- Pressure is positive into the material. Heat is positive into the body.
- Moment and rotation are right-handed around the direction.
- A distributed force is a total over all supports together, as are heat flow and distributed mass. Bolt preload is per shank.
- Gravity pulls along its direction; the inertia of an acceleration acts against its direction.
- The direction of a hydrostatic pressure is that of gravity. The level is measured against it from the origin of the axes.
- Spring stiffness is a total; the elastic support is per area.
- The axis of a rotation runs through the given point, else through the element that gives its direction, else the origin.

### Reading a condition

A solver layer calls `resolve_supports`, `value_at(key, point)`, `unit_direction` and `point`. All answers are in base units and
model axes, or a named reason.

### Checks

`check_condition` for a dialog, `check_set` for Compute: only conditions that are on, and pairs on the same entity. Every reason
has a fixed code, a sentence and a severity; an error stops Compute, a warning does not.

- By itself: missing or lost support, wrong kind or shape of support, missing or unknown value, unit, not a number, broken
  table, formula without a result, variable the value cannot change with, zero, negative, below absolute zero, missing or lost
  direction or axis system, restraint that holds nothing.
- In pairs: contradiction (a moved face that is clamped, two temperatures), possible contradiction (other axes, so not
  comparable), only one of a kind, repeated restraint, load on a completely held support, isostatic beside another restraint.

Zero is a warning only when all the driving values of a condition are zero. Conditions of different physics are not compared.

Not covered here: whether an edge bounds a held face, whether the whole model can still move, and whether a study gives time or
frequency (`value_at` then says `variable_not_given`).

## Named selections

A `NamedSelection` has one kind of entity. Members = (picked, and found by its rules) without the excluded ones. References
(`EntityRef`) are opaque texts of the host with the label they had when picked.

- **Rules** are data: tests (`Test`: radius, tangent chain, shape, facing, on a plane, in a box, bounding, size ...) combined by
  all of, any of, except. The host answers one test at a time; combinations are worked out here, the same for every host.
- **Loss**: `follow` gives nothing (lost), one entity, or the pieces of a split one. With `Ask` a lost member stops everything
  that uses the selection until the user confirms (`forget`) or picks again. With `KeepRest` it is a warning. Nothing left, and a
  lost starting face of a rule, always stop.
- **Expected count**: the number the user confirmed; another number after an edit is a warning, so a fifth hole does not slip in
  unseen.
- **Use**: conditions point at a selection by id. `users_of` lists them and `remove_unused` refuses while there are any.

## File

Both sets are an `ItemSet`: `{ version, next_id, items }`. A newer version, a repeated id or a repeated name is refused with its
reason. Ids are not used again after a delete; `insert` takes an id of the document's own counter.
