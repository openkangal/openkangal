# Command journal and macros

Every action that changes the session is recorded in a journal. The journal can
be saved as a text file and replayed as a macro; it is also the basis for bug
reports ("here is what I did"). The rules live in `kangal-core`
(`journal.rs`: steps and text form; `session_journal.rs`: recording and
replay); the window and MCP only report events and show results.

## What is recorded

The journal records at the **Session boundary**, not raw input: a step is one
semantic action, in the vocabulary of the session's entry points (the same one
the MCP tools use). `Session::rec` is called once at the top of each entry
point; only the outermost call records, so a click that makes a command finish
is one step.

| Step (`"step"`) | Session entry point |
|---|---|
| `run` (`command`, `sticky`) | `run`, `run_sticky`: starting a command, undo, redo, delete, hide / show, enter or leave a sketch (`sketch` + plane click, `exit_sketch`), in-work object, filters, element type ... |
| `click`, `click_sub`, `click_element`, `click_point`, `click_constraint`, `click_handle`, `drag_handle`, `edit_constraint`, `select_trapped`, `click_empty`, `activate` | picking: features by id, faces / edges / vertices by **topological name**, sketch elements and points by id, a running command's view handles by index (`drag_handle` also carries the move `by` in mm) |
| `point`, `command_drag_start`, `command_drag_end`, `double_click` | points in sketch coordinates (mm) and the snapping distance |
| `set` (`key`, `value`), `live`, `press`, `ok`, `cancel`, `switch_mode`, `cycle_mode` | dialog rows, value fields, buttons, OK / Cancel, tool modes |
| `drag_start`, `drag`, `drag_end`, `drag_label` | dragging sketch geometry and dimension values |
| `sheet_point` (`x`, `y`), `sheet_move` (`feature`, `by`) | a click on the sheet of a drawing for the running tool, and a view, dimension, note or table dragged there, sheet mm ([drafting.md](drafting.md) section 17). One drag is one step; `by` has more than one leg only where a dimension turned to measure another way during the drag. Several things dragged at once are several steps in one group |
| `isolate` (`feature`) | Isolate from Update Diagnosis: the sketch or linked feature forgets the geometry it followed (the window's Deactivate and Delete are a `click` and a `run`) |
| `group_start`, `group_end` | `group_start`, `group_end`: what lies between is one undo step, the run of a macro ([macros.md](macros.md)) |
| `remember_result`, `change_result` | `remember_result`, `change_result`: what a plugin made is kept with its values, or was made again with others; the second holds the features themselves, so that no plugin is needed ([plugin-results.md](plugin-results.md)) |
| `keep_computation`, `forget_computation` | `keep_computation`, `forget_computation`: what a plugin computed without a feature is kept in the part, or taken out; the first holds all of it ([plugin-computations.md](plugin-computations.md)) |
| `add_shape` | `add_shape`: a solid, a mesh or a field a generator gave, with all it is made of ([generators.md](generators.md)) |
| `settings` | the user changed a setting that decides what steps do (below) |
| `note` | not a step: the start of a journal, or something that cannot be replayed |

Values: lengths in mm, angles in radians (as the session holds them), rows as
`{"type": "length", "v": 10.0}`, `choice`, `list`, `slot` (a selection box with
what it holds), `bool`, `number`, `integer`, `button`.

A command that is refused, an OK or a button the command rejects (it shows an
error and keeps its dialog) and a mode switch that did nothing are **not**
recorded: the journal holds what happened. A run of `drag` calls is folded into
the last one before `drag_end` (and the same for one dimension's `drag_label`).

## What is not recorded

Camera moves and the view commands (`view_*`, Fit All, Normal View, Center
Graph, Reframe On), hovering, tree expand / collapse, window layout, the
preferences, **Options** (and its dialog), **shortcut** edits, the ribbon
layout, the language, New / Open / Save / Save As / Exit, Save Bug Report
and the two journal commands. A macro never opens a file by path.

## Lifetime

The journal is always recording, in memory, from the start of the session.
Each open document has its own (workspace.md); a new or opened document
starts its own. In a `Session` on its own it **restarts** with New and Open
(and `Session::load`); an opened document leaves
a `note` ("opened the document ...") as the first line, which a replay skips.
It is **not** stored in the part file. It is, however, the basis of **crash recovery**: the steps since the
document was last stored are kept in a recovery record outside the part file and
replayed after a crash ([recovery.md](recovery.md)). For that the journal counts
its changes and a drag never folds into a step from before the last save.

## File form

JSON lines, extension `.kjournal`: a header line with the version, then one
step per line. Numbers are the shortest text that reads back as the same `f64`
(serde_json with `float_roundtrip`), so a replay is exact.

```
{"openkangal_journal":1,"start":{"next":4,"objects":{"1":"xy plane"},"settings":{...}}}
{"step":"note","text":"new document"}
{"step":"run","command":"sketch"}
{"step":"click","feature":1}
{"step":"run","command":"rectangle"}
{"step":"point","x":0.0,"y":0.0,"tol":0.0}
{"step":"live","key":"lf_width","value":{"type":"length","v":40.0}}
{"step":"live","key":"lf_height","value":{"type":"length","v":20.0}}
{"step":"run","command":"exit_sketch"}
{"step":"run","command":"pad"}
{"step":"set","key":"f_length","value":{"type":"length","v":10.0}}
{"step":"ok"}
```

Reading: blank lines are ignored. A text without the header is "not a
journal"; so is a header of version 0; a header
with a newer version than this program writes is refused with the version
in the message; an unknown kind of step or a step with a
missing or wrong field is an error naming the line. None of these panics, and
nothing is applied.

## Replay

`Session::replay(&Journal) -> ReplayResult` (and `run_macro(text)`, which
parses first and keeps a one-line message for the status bar):

- Each step goes through the same entry points as the window and MCP, with
  recording still on: a replayed macro is part of the journal of the session
  that ran it. Each step keeps its own undo entry, as it had when recorded.
- It stops at the first step the session refuses and reports its **1-based
  number**, the step text and the reason in the session language; the earlier
  steps stay applied. A step is refused when its target does not exist (an
  object or element id, a face name that does not resolve, a dialog row that
  is not open), when the command refuses to start, when an OK or button is
  rejected, or when a number is not finite or beyond 1e9.
- A panic inside a step is caught and reported as a refusal (not on wasm,
  where panics abort).

Interface: **Tools > Save Journal...** (stores the journal through the file
dialog, as an export with the extension `kjournal`) and **Tools > Run
Macro...** (picks a file, replays it, the status bar says "Macro done: N
steps" or "Macro stopped at step N: step (reason)"). Neither has a ribbon
button; both are in the tool search and the tool library. MCP:
`get_journal` returns the text, `run_journal` (`text`) replays it and, on a
refusal, answers with an error naming the step.

### What a replay does not reach

Whose a journal is decides what of it is carried out (`journal_trust.rs`):

- **Somebody else's** (`Workspace::run_journal_of_others`): `run_journal`, for an agent may have the
  text from anywhere, and each step of a macro or a plugin. It is held to the commands open to
  macros ([macros.md](macros.md)); a command that is not, a mode or a double click that leads to one, and
  a step that keeps a macro in the part stop it. An object that is there may be opened to
  edit it. A dialog of the user that is closed to macros is ended before the first step.
- **The user's own** (`run_macro`): a slot of the user's macros in this form, and a file the user said is
  their own. All that a recording holds is repeated, such as an import whose file the next step names.
- **A file the user chose** (Run Macro..., `Workspace::run_journal_file`) runs at once as somebody
  else's when nothing in it is closed to them, as most. Else the window names what is and
  asks whether the journal is the user's own; Yes runs it as that, any other answer does nothing. An
  agent cannot give this answer.
- **Recovery** repeats what the user did a moment ago, with the links as they were.

But for recovery no replay reaches a file:

- A command a recording never holds stops it: files, the options, the program's
  own windows. The camera may be turned.
- What other steps ask of files (Import, a vault, a table as CSV, a plugin's
  script) is dropped after the step and counted; the status bar says how many. No
  question is shown for it, and nothing is written.
- The link of an inserted component leads only into the folder of the product and
  those below it; a path that leads elsewhere is left out. A document that is open
  is found by its id as before.
- The user's material library is not changed.

In a recovery requests are dropped too, for they were answered before the crash.

## On another document

The header says what the journal was recorded on (`start`, `journal_start.rs`):
the names of the objects that were there with their ids, the id the first new
object got, and the settings below. A replay reads every id of a step through
that (`refs::reading_ids`, so that ids inside names of faces are reached too):

- an object that was there is the one with the same name in this document; a
  step that needs one this document has not stops the macro and says the name;
- an object the macro makes itself is the one at the same place among the new
  ones.

The start is taken with the first step of a journal, and when a macro recording
begins. A product's journal names its components by their own ids and has no
names. A journal without `start` replays by ids.

## Settings that decide what a step does

Snapping to the grid, its spacing, the constraints a tool makes and the options
that change what a command makes or asks (a new part's geometrical set, keep the
link, ask before deleting, delete the children, automatic update) are in `start`;
a change of them is a `settings` step before the next command. A replay runs with
them and the user has their own back at its end, unless the macro itself switched
one. The stored options are never written by a macro.

## Limits

- **Size.** A save drops the steps before it when there are more than 20 000 (a
  note says how many); what is not saved yet is never dropped, recovery needs it.
- **Exports** are not steps, and files another step would read or write are left
  out by a replay (see above).
- **After an internal error** in a step the document is as it was before that
  step, updated, with no command running; the steps before it stay.
- **Hover is not recorded**, and a drag is its last position: the shape a tool
  takes from the way the cursor went (the tangent arc of Profile) is given by its
  end.
- **Direct edits of the document** that do not go through the session (tests that
  call `doc.sketch_mut`) are not in the journal.
- A step with a **number that is not finite** is a note; a replay refuses numbers
  beyond 1e9.
