# Long operations: a window that keeps painting

## The problem

Every change in OpenKangal runs the model update (`build::build_cached`).
Most updates take milliseconds, because only the features whose inputs
changed run again (features.md §14). A few take much longer:

| Operation | What runs | How long it can take |
|---|---|---|
| File > Open of a part | every feature, nothing is cached yet | tens of seconds in a debug build |
| File > Open of a product | the product, then each part it finds, one after another | minutes for a few parts |
| Update (Ctrl+U), Update of a product | the marked features, or all after an interrupted update | |
| OK / Preview of a feature dialog | the feature, then what follows it | minutes for one rib on a large part |
| Finish Sketch | every feature after the sketch that reads it | |
| A pattern of many instances | one feature, long by itself | |

If the window's thread computes, Windows gets no answer to its messages: after
five seconds it greys the window out as "Not responding", and a second
click on the program's icon can start another instance. The usual way shows a progress window during a long update ("Updating", the feature
being updated, a bar, Cancel) and keeps its window painted; Cancel stops
the update at a feature, leaving the features after it to update later.

## Choices

### Where the computation runs

Three designs were weighed.

1. **The update split feature by feature across frames.** `build_in` is
   one loop with a dozen local tables (bodies, states, keys, the patched
   document, timings); making it resumable means turning those into a
   struct that lives between frames, and every caller of `refresh` would
   have to cope with a document whose build is half done. It would keep
   the web build responsive too, but one long feature (a rib of minutes)
   would still freeze the window, and the change touches every update path.
2. **The session moves to a worker thread.** `Workspace` and `Session`
   become `Send` with three small changes: the session's journal is shared
   with its recording guards through an `Arc<RwLock>` instead of
   `Rc<RefCell>` (never contended), the recovery snapshot is an
   `Arc<String>`, and `Command` has `Send` as a supertrait. A compile-time assertion in `progress.rs` keeps it so;
   shapes were `Arc` already. The window gives the whole
   workspace to a worker for the length of the operation and takes it back
   when it is done. Nothing in the core changes shape: the worker calls the
   same `opened`, `ok`, `run("update")` that the window called before.
3. **Only the update moves to a worker**, the session staying on the
   window. The callers of `rebuild` read its result at once (`opened`
   compares the moved sketches, `ok` decides from the update's errors
   whether the dialog closes), so every one of them would need a "finish
   later" half. Too many seams.

Design 2 is the simplest that keeps the window painting, also during one
long feature, so it is the one built. The workspace moves in and out of the
worker in microseconds (a move, not a copy), and a short operation still ends
in the frame that started it (below).

In a debug build (opt-level 1) a part of 20 to 50 features opens in a few
seconds at most, but some take 12 to 34 s, most of it in single features (one
alone 33 s). Splitting by feature (design 1) would still freeze the window for
those; design 2 keeps it painting through them, and Cancel stops them inside
("Stopping inside a feature"). Making such features faster is kernel work,
outside this note.

### Native and web

The web build has no threads. There the operations run on the
window's thread (`Mode::Inline`); everything here builds for
`wasm32-unknown-unknown` and does nothing extra there. The behaviour tests
use the inline mode too, so they see synchronous behaviour; the tests of this note switch a harness window to the worker
mode.

### More than one thing at once

Two operations work on several threads of their own (`kangal_kernel::parallel`):
the pairs of a clash check and the documents of a product. They report through
`progress_beside::Beside`, with their own line of text (`Status::line`): how many
**are done** ("103 of 104 done"; the bar is full when the last one is), and the
name of the one that has run longest, which is what is waited for. Counting those
begun showed "104 of 104" and a full bar while eight were still worked on.
`Progress::step` is for works one after the other, where the number is that of the
one running and the bar what is before it. Each document is updated under a `Progress` of
its own that is a part of the operation's (`Progress::part_of`): Cancel stops
them all, and their features do not mix in the dialog. The buttons of a
dialog that start such work are named by `progress::is_long_button` (Apply of
Check Clash).

### Which operations

The window routes these through `App::long` (crates/kangal-app/src/long_ops.rs):

- File > Open (`FileEvent::Opened`, and foreign files: STEP, STL),
- the files of Existing Component (`FileEvent::Components`),
- each document a product opens with it (`FileRequest::Find`: the file is
  found and read on the window's thread, only the open runs on the worker;
  `Workspace::look_up_found` and `Workspace::found` split `find_with` for
  that),
- the OK and Preview of a command dialog (Enter too),
- the commands `progress::is_long_command` names: Update, the product's
  Update and Finish Sketch, from the ribbon, the menus and their shortcuts,
- the update after an edit in the Artisan graph canvas: the canvas changes
  the graph with `Session::artisan_edit_deferred` (no update in the
  frame), asks once per frame (`ArtisanCanvas::take_update`), and the
  window runs `Session::artisan_update` as a long operation. A graph of a
  few dozen geometry nodes can take minutes after one wire; the dialog shows
  the graph being updated and Cancel stops it.

- what was computed of an opened document beside the window, when it is shown
  (`Kind::Fill`, never with a dialog; kept-geometry.md, "Opening shows what there
  is"),
- the documents recovered after a crash,
- the calls of an agent (`Kind::Call`, `Remote::take_away`): `open_file` of a
  large product can take minutes. Every tool goes but the picture of the window; those that
  only fill a dialog (`FILLS`) leave its preview due. The handler of the calls goes along
  (`Away`) and answers from the worker. The call starts before the frame is
  laid out, so the frame shows its result, and what is shown while it runs is
  the picture of the frame before, kept while an agent works. For 0.3 s the
  window only stays as it is and what is typed waits, as with a preview; then
  the panel comes, with Stop. A minimized window, which has no
  frames, takes the workspace back in `App::logic`.

- what a person asks for in the ribbon, the menus, by a shortcut, in the trees (a click on a row too) and in a
  dialog (`App::event`, `Kind::Command` and `Kind::Value`): any command may take long on some
  part, and a list of those that do was never complete.

On the window's thread stay: dragging, hovering, playing a simulation, clicks into the
view, whose result the same frame shows, and a formula typed into a dialog, whose refusal keeps
the Enter of that frame from being OK. A frame that held the thread for more than half a
second is told in the log with the command that ran (`standstill.rs`). While an
operation runs, an agent's calls wait in their queue (the workspace is away).

What one frame asks for is done in the order it was asked for. A key and a mouse button never
share a frame (`held_input.rs`): the click would come before what the key asked for. What is
pressed before a panel stands waits and comes in its order, for commands too: fluent hands type
the value right after the shortcut. After a command one frame shows what it opened before the
rest comes, so a digit finds its field. What is pressed under the panel is dropped, also in the
frame in which the workspace comes back (`Jobs::drops_input`). Stop and Esc forget what waits.
A second Enter, or a click where the dialog stood, while its OK is under way goes nowhere until
something else is pressed (`HeldInput::answer_once`).

### While one waits

For 0.3 s the window only stays as it is. Then the last picture is dimmed and a panel
(`waiting_panel.rs`) shows the spiked collar of our dog turning, what is done, the time gone by,
a bar where the share is known, and Stop once the work has asked whether it is to stop: work
that never asks cannot be stopped, and no button says otherwise. The words are those of
`progress_words.rs`; before the work tells a step they are the name of the command.
`running_work` tells an agent the same (`doing`, `seconds`).

The panel moves because the window's thread is free. That says nothing of the work, so
`Progress` counts the steps told and notes that the work asked for a stop. After 20 s
the panel adds "Still working, nothing is lost"; after a minute without a step it says so
instead, and whether the work still gives a sign. A panic is told in a notice when
the workspace is back.

What a worker uses beside the workspace is shared through a lock
(`kangal_core::held::Shared`: the recovery records, the handler of the calls).

### How a frame goes

1. A handler asks for a long operation: it is queued (the frame goes on
   drawing the workspace as it is).
2. At the end of the frame (`App::start_jobs`) the workspace goes to a
   worker thread with a fresh `progress::Progress`, and an empty
   placeholder takes its place in the window. The frame waits up to 40 ms
   for it: a short operation comes back in the same frame and nothing
   else shows.
3. While it runs, every frame (`App::busy_frame`, at least every 50 ms) is
   the panel below over the window's last picture (`still_picture.rs`:
   the shapes the last frame painted). Nothing else is drawn and nothing
   else reaches the session, so input is blocked as by a modal dialog.
4. When the worker gives the workspace back, the next frame draws it, and
   what it asked for (a dialog, the view fitting the part) happens as it
   would have.

A panic in the operation is caught on the worker: the workspace comes back
as it is, a notice and the log say so; the window stays open.

### Previews

A dialog's preview follows every event: a value typed, an edge picked, an
arrow dragged. Computed inside the event it would hold the window for as long as
it takes (4 to 8 s for the round of a free-form rim).

In worker mode a frame starts with `Workspace::set_previews_later(true)`.
`Session::refresh` then ends without `Command::sync` and the preview and
only notes that they are due (`Session::preview_due`). At the frame's end
the window asks for `Session::finish_preview` as an operation of its own
kind (`Kind::Preview`). A second event in the same frame that needs the
command's result (OK, a button, another value) finishes it first. Outside
the frame the switch is off for the worker and for agents' calls that read
what the command holds. The calls that only fill a dialog or select
(`FILLS` in remote.rs) are answered at once and leave their preview due: it
starts when no more calls come, and the next such call stops it.

What is quick comes back in the same frame. Otherwise there is no progress
dialog: the window stays as it was, after 0.3 s a note at the bottom says
that the preview is being computed. Keys typed meanwhile wait
(`HeldInput::keep`) and reach the field that has the keyboard, which keeps
it; open windows do not fade in again.

What the user types or clicks meanwhile stops the preview: its values may
be old ones by then. `Jobs::hands_at_work` cancels it, the long loops of the
kernel read that (`kangal_kernel::interrupt`, installed by
`Session::finish_preview_unless_cancelled`), and the workspace is back after
a moment, with the keys, the clicks and the wheel waiting for it in their
order (a press and a release get a frame each, so that what is typed next
finds the field clicked). OK and Cancel are such clicks. The preview shown
so far stays and the new one is still due; it starts once the hands have
rested for 0.35 s.

A stopped computation leaves nothing: a command that keeps its last result
with the data it came from (`Computed`) asks `interrupt::stopped` before it
computes and before it stores. A command written anew that keeps one must do
so too. An event that finds a preview due lets the command follow the last
event without the kernel's long work (`Session::catch_up`). Its rows are
then those of now, but a result cut short this way says nothing: if the
kernel was asked for anything, `Session::verdict_waits` is true until the
preview is there, the notes of the dialog read "Being computed", and agents
are told so instead of a reason (mcp.md, "Short replies").

### Progress

`kangal_core::progress` holds the shared state: the document, the feature
being updated with its place in the update order (`i of n`), the Cancel
flag. The front end installs it on the worker's thread
(`progress::install`); `build_in` reports each feature it reaches and
reads the flag there. A feature that takes several like steps says which one
runs (`progress::part`: the instances of a pattern), and the dialog shows
"Updating CircPattern.1 (28 of 29), step 3 of 14". Work that is no update says so with a line
of its own (`progress::begin_work`). Before the first feature
is reached the OK of a dialog computes what it makes: the dialog then names
the feature or the command (`progress::computing`), not the document as if it
were read. With nothing installed (MCP, tests, the web build) the calls do
nothing.

### What is known and what is not

A total that grows with the step, or a bar at 96 % for ever, says nothing true. The rule stands
in `Progress` itself (`progress_bar.rs`), so that no command can break it:

- A total is one only when it is known when the work begins and stays. One that grows, or an item
  beyond it, is none from then on: "7 so far" in place of "7 of 9", and no bar.
- The bar runs over the whole operation and never falls. When another work begins after one that
  moved it, the whole was not known: the bar goes. Steps inside one of several items that begin
  again only stop counting; what is before that item still does.
- "1 of 1" is never shown.
- A search whose end nobody knows tells its round, what is off and what may be
  (`progress::round`): the rounds of a flow, the search of a value. Work that follows a time or
  a load tells percent of it (`progress::percent`).
- Stages known in advance have names: "Meshing, 2 of 5: filling the inside". Each counts the
  same, for how long each takes differs from part to part.

The computing of studies counts its stages for the bar and does not show their number. A study
that refines its mesh has no bar: it ends when it is good enough.
A worker passes the steps on with the words (`apart/told.rs`).
For agents, `notifications/progress` has a total (100) only while there is a bar.

### Stopping inside a feature

`progress::stoppable(f)` runs the work of one feature (`UpdateCache::step`),
or of one event of a dialog (its preview, its OK), so that Cancel ends it in
the middle. It hands the flag to the kernel's `interrupt::run`: the loops of
intersections, booleans, checks and tessellations ask it as they go
(large-documents.md, "Stopping inside an operation"), and the first one that
learns of the stop unwinds the stack to `stoppable`, which gives
`Err(Stopped)`.

Unwinding, not an error handed up: between a kernel loop and the dialog lie
fallbacks ("the batch failed, one instance at a time"), messages ("the
faces do not meet") and caches ("these values make nothing"). Each would
take a stop for a refusal, answer it with more work, or keep it as the
result. As it is, none of them sees it: a dialog's result stays the one of
the values before, and the next event or OK computes it. An Artisan graph
stops the same way, and between nodes (`progress::cancelled`), and keeps what
it published before.

### The same result is computed once

The preview of a dialog, the check its OK makes, and the update after it all
run the same kernel operations on the same solids; only the names they give
the faces differ (a feature not added yet has no id). `kangal_kernel::recent`
keeps the last results by a digest of the solids and the operation's values:
every boolean, and in the core the fillets, chamfers, shell, thickness,
draft, Remove and Replace Face, the sweep of a rib or slot and the loft. The
names are put on afterwards by whoever asked. The store holds a bounded number
of results and drops those used longest ago; a stopped operation is never
kept. The triangles of a face and the intersections of surfaces have caches of
their own of the same kind. The update's own cache (features.md §14) stays
what it was: it finds whole features again, by their definition.

### What a face was found to be

A part is made by dozens of operations, and each checks, charts and
triangulates every face of its inputs and of its result. A hole changes three
or four faces of a wheel with a hundred. So what was found out about a single
face is kept (`kangal_geom::kept`), under a 128-bit digest of all it was found
from, and only what is new is worked out:

| Kept | By | In |
|---|---|---|
| a solid that passed `check_solid` | everything it holds | `check.rs` |
| an edge that passed its checks | its curve, range and ends, the surfaces of its faces | `check.rs` |
| a face whose loops passed theirs | its surface, side and the samples of its loops | `check.rs` |
| the chart of a face | its surface, side and loops in space | `boolean/chart.rs` |
| two faces that do not cross | both faces, how their shells belong together | `boolean/deep.rs` |
| the triangles of a face | as its loops | `tess.rs` |
| the offset of a free-form surface | the surface and the distance | `bspline/offset.rs` |
| the points of a marched edge | the curve, range and fineness | `intersect/marched_samples.rs` |
| the digest of a marched curve | where it lies in memory, for as long as it lives | `intersect/marched_digest.rs` |
| a face whose edges lie apart | their curves and samples | `close_edges.rs` |

No check is left out: a face is passed over only when the same face, to the
last bit, passed the same check before. A defect is never kept, it is found
and told again with the numbers of the solid at hand. Each store holds a
bounded amount in two generations: when the young one is full it becomes the
old one, and what was not asked for since the time before is dropped. After a
stop nothing is kept.

#### Times

Measured by `base_tests/fluency.rs` and `rib/tests_grooves.rs` in the test
build, the best of three runs (ms).

| Part | Step | Time |
|---|---|---|
| a device case, 191 faces | shell | 598 |
| | the same, another thickness | 574 |
| a wheel of 14 twisted blades | all blades at once | 1193 |
| | one after the other | 2851 |
| | six holes, one by one | 767 |
| a free-form sheet 240 × 90 | thicken | 486 |
| | split by a free-form sheet | 328 |
| | split by a plane | 27 |
| | thicken after both | 1209 |
| a fuselage | a hatch cut into it | 347 |
| a flask's grip | 14 helical grooves at once | 27000 |

The grooves of the grip are what is slow: about two seconds for each.

### Cancel: an interrupted update

Cancel, Esc, or closing the window asks the update to stop. The feature being
computed is left within about a second (above). It, and every feature that
would have to run after it, is left out like those after a failure:
`not_updated`, marked in the tree with "the update was interrupted". What
needs no computing still updates: a feature whose result is in the cache
(it does not depend on what was stopped, or was made before Cancel) is taken
from there, so Cancel marks only the stopped feature, what depends on it, and
what was never computed.

What was left out keeps the result it had in the update before
(`Build::keep_results_of`): the bodies stay in the view as they were, and
planes, references and threads stay where they were. Only a document that
was never updated (Cancel while it opens) shows each body up to its last
updated feature. The document itself does not change, so it stays
consistent, and saving writes it whole.

`Build::interrupted` remembers it: `needs_update` is true, Update is
enabled and runs the update again even though the document did not change
(`refresh` treats Update after an interrupted update as forced). Any
change that updates the part finishes it too.

### Cancel of a dialog's OK

Cancel during OK brings the dialog back with its values, and the document is
as it was before OK, whether the stop came while the dialog checked its
result or in the update after it (`Session::ok`, `session/ok.rs`). The other
choice, a new feature in the tree marked to update, was left aside: the user
pressed Cancel because the operation takes too long, and what helps then is
another value (fewer instances) or giving the feature up. Both are one click
away in the dialog; from the tree they would be a redefinition or a Delete,
each of which starts an update again. The message bar says that nothing was
changed. Two cases go on to the interrupted update above instead: a
dialog that stays open for the next object, and commands without a dialog
(Update, Finish Sketch).

A Cancel while a product opens stops the part being updated and opens the
parts still to come without updating them (their features wait for
Update), so one Cancel ends the wait. Closing the window during an
operation cancels it and then runs Exit, which asks about unsaved work.

## Limits

- A kernel loop that never asks (`interrupt::stopped`, `stop_here`) runs to
  its end; a new long loop must ask. The tessellation for the view at the
  end of an update is not stopped.
- Cancel of an OK drops what could be redone, as the OK did.
- The window behind the progress dialog is a still picture: the view does
  not turn until the workspace is back.
- An agent's calls that only fill a dialog or select (`FILLS`) and the picture
  of the window run on the window's thread.
- A preview that is no longer wanted stops where the kernel asks: in
  intersections, booleans, checks, distances, tessellation and between the
  steps of a feature. The longest single step (a fillet's blend of one edge)
  runs to its end first; what was typed and clicked follows then.
- Opening a product updates its parts one after another; parts are not
  updated in parallel.

## Tests

- `kangal-commands/tests/general/session_stop_tests.rs`: Cancel in the middle of a
  pattern of helical slots: an Update answers soon and the part stays in the
  view with its other features updated; an OK comes back to its dialog and
  the document is as before; the next OK finishes. The update after an OK does
  not compute the preview's booleans again.
- `kangal-geom/src/interrupt.rs`, `kangal-geom/src/recent.rs`: unwinding out of
  threads, other panics, results kept and dropped.
- `kangal-base/src/progress.rs`: reporting and Cancel on an installed
  progress, nothing without one.
- `kangal-commands/tests/general/session_update_tests.rs`: an interrupted update leaves the
  features after the stop not updated, Update finishes it, the result
  equals a full update.
- `kangal-app/src/app_long_ops_tests.rs`: a harness window in worker mode
  opens a multi-part product and a long part: frames keep coming, the
  progress dialog shows the feature and its place; Cancel leaves the part
  interrupted and Update finishes it; a dialog's OK runs as a long
  operation.
