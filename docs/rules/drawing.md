# Drawing

**Belongs here:** sheets, views, sections, dimensions, tolerances, notes, tables, paper files.

**Where:** `kangal-cmd-drafting`, `kangal-drafting`, `kangal-notes` (what part and drawing share), `drawing_*` in
`kangal-model` and `kangal-core`, writers in `kangal-exchange`; tests in `kangal-commands/tests/drafting`.
Notes: [drafting](../design/drafting.md), [views](../design/drawing-views.md), [format](../format/kdraw.md).

## The standard

| Of | What holds |
|---|---|
| Truth | A line stands for an exact edge. A dimension reads the model; a typed text in its place can be seen as such |
| Out of date | The drawing says when its part changed, and updates when asked |
| Lost edges | A dimension whose edge is gone is shown as lost, not moved to a neighbour |
| Standard | Signs, arrows and texts follow the standard chosen for the sheet |
| Paper | What is on the screen comes out of the file: same lines, widths and letters |
| Order | Placing by itself leaves nothing one upon another where there is room |

## With every change

- [A new command](fitting-together.md#a-new-command).
- Screen, PDF and DXF are held against each other.
- After a change of the part: dimensions follow, handmade places stay.
- A changed snapshot of a sheet is read like a reader of the drawing would.

## Tests

`tests/drafting/*`; `every_primitive_is_stored_and_read_back`; format tests of `.kdraw`; snapshots.

## Who else is touched

Notes and tolerances of the part, bend tables, ply books, weld lists, bills.

## Judged here

- A wrong number on paper is weight 1. A missing line of a hidden edge is weight 3.
- A sheet frame or note of one firm is a template or a table of theirs.
