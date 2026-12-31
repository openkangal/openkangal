# Recovery after a crash and backup on save

- **Code:** `crates/kangal-core/src/recovery.rs` (record format, the writing logic,
  `Keeper`, `Workspace::restore_document`; tests `recovery_tests.rs`),
  `recovery_question.rs` (the question at start and its answers),
  `crates/kangal-mcp/src/disk.rs` (the record files), `disk/save.rs` (atomic
  save, `.bak`),
  `crates/kangal-app/src/recovery_ui.rs` (the dialog; web store),
  `crates/kangal-mcp/src/tools/mod.rs` (`list_recovery`, `recover_document`,
  `discard_recovery`).

## Why

A crash (a bug, a power cut, a killed process) loses the work since the last
save. The command journal ([journal.md](journal.md)) already records every
action at the Session boundary and can replay it, so the unsaved work can be
rebuilt: **the document as last stored plus the journal steps since**. Nothing
new has to be invented about *what* happened, only where to keep it. The core
owns the format and the logic; a front end stores blobs.

## What is stored

One **recovery record** per document with unsaved changes, outside the
document's own file. JSON lines (the same as the journal's):

```
{"openkangal_recovery":1,"kind":"part","document":"<uuid>","name":"bracket","location":"C:\\parts\\bracket.kpart","snapshot":"<.kpart text>"}
{"t":1700000000,"s":{"step":"run","command":"sketch"}}
{"t":1700000004,"s":{"step":"click","feature":1}}
```

| Field | Meaning |
|---|---|
| `kind` | `part`, `product` or `drawing` (`recovery::DocKind`) |
| `document` | the permanent id of the document (`FileMeta::id`) |
| `name`, `location` | what the window shows; `location` is where Save writes (null: never saved) |
| `file` | a mark of what the file at `location` held when it was last read or saved here (absent: never); a save after the recovery asks when it has changed since ([workspace.md](workspace.md), "The file is what counts") |
| `snapshot` | a part: the `.kpart` text of the document as last stored / opened (or as it was when its record was written whole again past `STEP_LIMIT` steps), or `null` for a **new part** never saved; a product or a drawing: its whole text as it is now (`.kproduct`, `.kdraw`) |
| line `s` | one journal step ([journal.md](journal.md)), `t` the time it was written (seconds, UTC; absent without a clock) |

The record is named by the document's permanent id (`<id>.krecovery` on the
desktop). When a record with that name exists that this run did not write (one
still waiting for the user's decision, for example the same file opened by hand
meanwhile) the new record gets `-2`, `-3` ... so a waiting record is never
overwritten.

### Products and drawings: the whole document

A product or a drawing is recorded **whole**: the record is its text as it is
now, with no steps, written again whenever its state changed. Two reasons
against snapshot plus steps for them:

- Much of their editing happens in the workspace, not at the Session's
  journal boundary: Insert Existing Component reads files, a view on a
  sheet is placed or dragged, the views are brought up to date from the
  parts. None of it is a journal step, so a replay could not rebuild it.
- They are small next to a part's journal: a product holds links and
  placements, a drawing its sheets, views and the cached projections. A
  whole write is cheap, and the record needs no replay at all.

A changing state (a drag on the sheet) is written at most once a second:
the last state is written at the first look a second later (a window looks
at least every `HEARTBEAT` seconds, idle or not). A new name or location is
written at once. `DocKind::whole` says which kinds are recorded this way.

A record without steps has the time of the last change in its header
(`changed`, optional); without it the time the record's file was written is
taken (`RecoveryStore::written_at`).

A record without a snapshot makes a new document of its `kind`
(`DocKind::new_document`).

## When it is written and removed

`Recovery::sync(workspace, store, enabled)` runs after each frame of the window
(after each message of the headless server) and is cheap when nothing changed
(a counter of the session's journal and snapshot, no comparison).

- **Written whole** (temp file, flush, rename): the first time a document has
  unsaved changes, and whenever its snapshot changed: after **Save / Save As**,
  Open, New, or a different name or location. The snapshot is the document as
  stored; the steps are those recorded *since*, so the record stays small.
- **Appended**: one line per journal step recorded since the last write. A step
  a later one folds into (a run of `drag` calls) is not written until
  something else follows, so a drag does not rewrite the record per mouse move;
  a crash in the middle of a drag loses that drag.
- **Written whole again, as it is now**: a part record past
  `recovery::STEP_LIMIT` (1000) steps, the next time the part is at rest (no
  command running or waiting, no sketch open, no part edited in context, no
  step being folded): its snapshot becomes the part as it is, with no steps,
  and the steps after are appended to that. A long session neither grows the
  record nor the replay of a crash without end. (The session's own journal,
  which a macro is saved from, keeps every step.)
- **Removed**: when the document is saved with no further changes (or changed
  back to what is stored), when it is closed, and when the program ends normally
  (Exit with the work saved or discarded; the headless server when its input
  closes). With the option **Write recovery data** off nothing is written and
  the records this run wrote are removed.

- **Written at once and given up** (`Keeper::leave_for_next`): when no window can
  go on after a lost graphics device ([renderer.md](renderer.md)). The option and
  the interval do not count then, and the run mark goes, so the program started
  in its place offers the records without waiting for the mark to grow old.

## Recovering

At start the window asks the store for records written by an earlier run. If
there are any, the dialog **The last session ended unexpectedly** lists them
as a table (tick and name, kind, last change, unsaved steps or "Whole
document"; below each its file location and what was done;
`kangal-app/src/recovery_table.rs`) with **Recover**, **Later** and, apart from
them with what it deletes, **Discard**. Recover works on the checked
ones, Discard removes the checked ones, Later keeps everything and asks again
at the next start. No row wraps: a long name loses its middle and is
whole on hover. Records left unchecked stay for the next start. A row says
how long ago the last step was and which commands were used most, so new parts
that are all called Part1 can be told apart; a long list scrolls.

The question is kept in the core with the records (`Keeper::ask`, `check`,
`answer`), so the dialog and an agent answer the same one: `answer_recovery`
closes the dialog too, and a record recovered or discarded by itself leaves it.

`Workspace::restore_document(record)` opens the document as another document
of the workspace: the snapshot is loaded (without one, a new document of the
record's kind is made), the steps
are replayed with `Session::replay`, the undo history is cleared (it starts at
the recovered state) and the document is marked **modified** with its original
location. Save writes over the original, Save As works; nothing is written to
the user's file before. The recovered document takes over the record's name in
the store, so the next sync rewrites it in place and a crash during recovery
loses nothing.

A replay that fails part way keeps what was rebuilt up to the failing step and
the status bar says which step failed and why. A record whose last line was cut
by the crash is read up to the cut (`damaged`); a record with an unreadable
header, or written by a newer
program, is left in the store and not listed.

### Two runs on one folder

Two windows (or a window and the headless server) of the same user share the
recovery folder. A run that starts must not offer the records of a run that is
still working, or Recover would open a second copy and Discard would delete
the live run's safety net. So each run of a store that tracks runs
(`RecoveryStore::tracks_runs`: the file store; the web's local storage does
not) writes a **run mark** `run-<uuid>` beside the records:

```json
{"openkangal_run":1,"beat":1700000000,"records":["<record key>", "..."]}
```

`beat` is the time of its last heartbeat (seconds, UTC; absent without a
clock) and `records` the records it keeps. `Keeper::sync` rewrites the mark
when its records change and at least every `recovery::HEARTBEAT` (30 s); the
window asks for a frame that often even when idle. A normal exit removes the
mark with the records.

A run is alive when:

- the store can tell (`RecoveryStore::run_held`): on Windows each run holds
  `run-<uuid>.lock` open without sharing; a lock that opens belongs to a run
  that has ended (it is removed at once), a sharing violation to a live one;
- otherwise when its beat is at most `recovery::RUN_TIMEOUT` (120 s) old; a
  mark without a beat counts as alive only when there is no clock.

`Keeper::pending` lists only records that no live run keeps; Recover and
Discard refuse the others. The marks of dead runs are removed when found, and
their records are offered. A starting run also removes the temporary
files and locks older than `RUN_TIMEOUT` that a run stopped in the middle of a
write left (`RecoveryStore::remove_leftovers`).

## Backup on save

Option **Keep a backup copy when saving** (on by default; desktop only: the
row is not shown on the web, where saving is a download). Before a save
overwrites an existing file, the previous content is kept beside it as
`<name>.kpart.bak`; with more versions kept (option `backups`,
[options.md](options.md)) the older ones are `.bak2`, `.bak3`, ...

Nothing that is there moves before the new content is safe
(`disk::save_file`, `crates/kangal-mcp/src/disk/save.rs`):

1. A link is followed: the file it leads to is saved and has its copies beside
   it, the link stays. A read-only file, a link that leads nowhere and a backup
   copy that is a link or a folder are refused, and so is a file that another
   version of the program made ([workspace.md](workspace.md)).
2. The new content is written to a temporary file beside the target and flushed
   to disk, and so is the copy of the present content.
3. The copies move one back each, up to the first free place; the oldest is set
   aside. The new copy becomes `.bak`, then the new content is renamed over the
   file.
4. When a step fails, all that moved goes back; the copy set aside is deleted
   only at the end.

So a full disk, a file held by another program or a missing permission leaves
the file and every earlier version as they were, however often Save is pressed.
The notice says why (`disk::why`, `Workspace::file_not_written`). A file with
several names in the file system (hard links) keeps its content under the
others only: a rename cannot write into it. Exports are written the same way,
without copies (`disk::write_file`); the program's own files with
`disk::write_atomic`, which replaces a link rather than follow it.

## Where it lives

| Target | Recovery records | Backup |
|---|---|---|
| Desktop window | `recovery/<id>.krecovery` in the per-user folder the preferences use (`%APPDATA%\OpenKangal`, `~/Library/Application Support/OpenKangal`, `$XDG_CONFIG_HOME/openkangal` or `~/.config/openkangal`) | `<file>.kpart.bak` beside the file |
| Headless MCP server (`openkangal --mcp`) | the same folder | the same, for `save_file` |
| Web | local storage, keys `openkangal.recovery.<id>`, next to the preferences | none |

`OPENKANGAL_RECOVERY_DIR` (an absolute path) puts the records in another folder;
the tests of the binaries use it. Tests never read or write the user's folder:
the core and the window use `MemoryRecoveryStore`, the file store is tested in
a temp folder.

**Limits.** On the web a record is limited to 1 MB (`recovery::WEB_LIMIT`) and
to what the browser's quota allows: a document whose record does not fit keeps
none and the status line says so once. Records grow with the work since the last
save, up to `STEP_LIMIT` steps; then they are written whole.

**Privacy.** Recovery data is a copy of the user's documents and actions. It
stays on the user's machine (a folder under their own profile, or their
browser's storage) and is never sent anywhere. It is removed by a normal exit.

## MCP

| Tool | What it does |
|---|---|
| `list_recovery` | `{records: [{key, document, name, kind, location, steps, unsaved, last_change, new_part, damaged, contents}], question, enabled}`: the records of an earlier run (not those of the open documents) |
| `answer_recovery` (`answer`: `later`, `recover`, `discard`; `keys`) | answers the question at start; `discard` deletes for good and needs `keys`. `get_state` says `recovery_question` while it is open |
| `recover_document` (`key`) | opens the record as another document (the change summary says which); the notes tell how many steps were replayed and where a replay stopped |
| `discard_recovery` (`key`) | removes the record |

The headless server writes records the same way after every message, behind the
same option (`Options > Files`, `set_field` `o_recovery`). It does not read the
user's preferences, so the option is on unless an agent turns it off.

## The view (`recovery_view.rs`)

Where a document is looked at from is kept beside its record as a text of its
own (`view-<key>`, written at most every five seconds while it changes): the view
changes far more often than the document and means nothing to a replay. It goes
with the record; one whose record is gone (a run stopped between the two) is
removed when the next run starts, and is never taken for a damaged document.
A record without it opens fitted to the model.

## Limits

- **Undo.** A snapshot has no undo history. After an Undo or Redo the record is
  written whole again as soon as the part is at rest, so an Undo past the last
  save is recovered too. A recovered document's own history starts at the
  recovered state.
- **A drag in flight** when the crash happened is lost (see above): it is not a
  change yet.
- **Two open documents with the same permanent id** (the same file opened through
  two paths) have records of their own, each recovered as a document of its own.
- **Records that cannot be opened** (a damaged beginning, a newer program) are
  a closed section of the question at start, with the name of the document
  where the head still tells it, date, size and reason, a Delete each and
  Delete all; `list_recovery` has them as `unreadable`. Nothing deletes them
  unasked. Any answer to the question notes them as seen (the key and size of
  each, under `seen-unreadable` in the store): they alone do not open the
  question at the next start, for nothing could be done there that was not
  possible before. One that was written again, or that a newer program can open,
  is asked about.
- The state the journal gives comes back (an open sketch or dialog); the camera
  and the layout of the tree do not.
- A replay has the settings the steps were made with ([journal.md](journal.md)).
