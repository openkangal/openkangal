# Kept geometry: a saved part opens at once

A part file holds the features, not the solids. Without more, opening it runs
every feature again: 20 to 60 seconds for a part with fillets on lofted walls or
patterned blades. The program therefore keeps the computed results: they come from
the update cache ([features.md](features.md) §14) and go back to it. A file opens
with the shape it was saved with, whichever version of the program made it.

Code: `crates/kangal-model/src/kept_geometry/`, `crates/kangal-geom/src/stored/`, the
files in `crates/kangal-mcp/src/geometry_store.rs`. Bytes:
[format/kgeom.md](../format/kgeom.md).

## Where

Twice. Saving a part writes them **beside it**, `Blade.kgeom` beside
`Blade.kpart`, and a **cache folder of the user** has one file per document and
state (`%LOCALAPPDATA%\OpenKangal\geometry`, `~/Library/Caches/OpenKangal/geometry`,
`$XDG_CACHE_HOME/openkangal/geometry`; `OPENKANGAL_GEOMETRY_DIR` names another).

| | in the document | beside it | cache folder |
|---|---|---|---|
| Size of the part file | a hundred times larger (90 kB and 10 MB) | as now | as now |
| Revisions, comparison, checksum of a part | change with the kernel, not with the part | not touched; the second file may be left out of version management | not touched |
| A part opened but not saved, or read only | cannot keep what it computed | nothing is written by opening | keeps it |
| Another computer, a moved or renamed folder | opens at once | opens at once when both files go | computed once there |
| An earlier revision of the part | opens at once | by the keys that fit | three states of a document stay |

So the part stays a short text that can be read and compared, and the shape goes
where the folder goes. The file beside it is never needed: without it, or with one
of another state, the part is opened from the cache folder or computed. A file is
written beside a part only where that part is stored, never by opening.

**In a vault** the results lie with each iteration of a part: `geometry/<2hex>/<rest>.kgeom`,
named by the content hash as the part's object is, written once. Save to Vault and Check
In put them there (when some are still being computed, as soon as they are whole), also
for an iteration that has none yet. Whatever hands a part out (Open from Vault, Check Out,
Undo Check Out, Revise, a baseline, the parts of a product) lays them beside the working
copy, so a released part is shown as it was released, by a later version of the program
too. They are a file, not text: a vault in a browser has none (`VaultStore::file_to_write`).
The setting for the file beside a part is the one for the vault too.

A browser has neither: there every opening computes, as before.

## What

Every result of the update cache the last update used, in update order: the body
after each feature, its tool, planes, reference elements, failures and notes, and
the display mesh of the bodies shown. Not only the last state of each body: with
the states between, the first edit runs the edited feature and what depends on
it, and nothing before it.

That stays small because states share what they have in common. A curve or
surface is written once for all states, an edge or face takes some twenty bytes
in each.

Whatever feature made it: also the body, texture or points an Artisan graph gives,
together with the numbers it publishes, so that formulas read them without the graph
having run (`graph.rs`). The time of a graph is that of its blocks, wherever they ran.

A graph whose results are of the very file opened publishes them before anything runs
(`publish_kept`). When the file is another state (another colour, a name changed by
another program) only the keys tell whether they still are the graph's, and the update
makes the keys: the graphs then wait for it, and run after it only where it had no
result for them (`graphs_follow_update`). A save of a state that computes nothing new
still marks the results in the cache folder with it.

A sketch whose projected elements moved in that very update is kept as it stands after
that, which is how the document stores it.

**Textures.** Of a Generative Texture the mesh and what is said of it are kept, not the
expression (`texture.rs`): that has the solids and grids it reads as leaves and is made
quickly, the mesh is not. A texture from a file is therefore marked `unbound`. When a
feature that has to run reads it, or a dialog that says so (`Command::reads_textures`),
or the graph being edited, the update makes the expressions where the textures stand in
the part and takes the meshes as they are (`build/bound.rs`). Of a texture a graph gives,
that runs the graph.

**Limits.** A file is written only when what it adds took more than 50 ms to
compute. The folder stays within the room the options give (4000 MB); what was
used longest ago goes first. One document takes a quarter of the room at most;
beyond that the results that take the most room for the least time are left out
(`choice.rs`). Three states of a document stay, so changing between two
revisions is quick.

## When

- **Read**: before the first update of a document that was opened or recovered:
  the file beside it, and unless that is of the very state opened and has a result for
  every feature, the cache folder.
  The results go into the update cache and the ordinary update runs; it finds
  every key and computes nothing. There is no second path that could show
  another shape.
- **Written**: at every save (both), and after an opening that computed (the cache
  folder). On a thread of
  its own from handles on the results, so the save does not wait; a reading
  document and the end of the program do. A temporary file is renamed, so a file
  is whole or not there.

## When it is not used

A result is found by its **content key**: a digest of the feature's definition,
of everything it reads and of the body before it. A part that was changed by
hand, by another program or by a colleague has other keys where it differs, and
those features run.

## An earlier version of the program

Another version of the program is no reason to compute. What a person saved is
what they see again; the features are computed anew by wish, with Edit > Compute
Again (of a product: of all its parts), or one by one as they are edited: an edit
runs its feature and what follows it on the kept bodies before it.

A newer version may make other *keys* of the same file, because it knows more about
a feature than the one that saved it. Results therefore also carry a digest of the
part they were saved with (`state.rs`): of what the file holds, not of its layout,
name or time. When the file opened has that digest, each result stands for its
feature whatever the keys are. When it has not, only keys count. The names of faces
and edges are in the results as the file's references know them.

Each result says whether an earlier kernel made it, also after it was saved again.
While one is shown the status line says so, of a part and of the product, analysis or
drawing it is in, and `get_state` counts them (`update.made_by_earlier_version`; of a
document without features the names of the parts, `update.parts_by_earlier_version`). The
answer that opens a file says it too. What a graph published says so itself
(`artisan::Results::earlier`): formulas read it without its step.

A result from elsewhere is trusted as the part itself is, as long as it holds together
("Checks on reading"): someone who sends both files could send a sound shape that the
features do not make. Compute Again tells.

## Opening shows what there is

Where something has to be computed, a window does not wait for it. A document opens
with the results that were kept (`UpdateCache::hold`: an update that runs no feature),
and is at once there to be turned, read and edited. What lacks is left as a piece of
work (`session_filling.rs`: the document and a fork of the cache), and threads beside
the window compute it, each part on its own (`workspace_filling.rs`). The parts come
into the view, and into the products that have them, as they are done; the status bar
says which feature is computed and how many documents are done, with Cancel, after
which the rest waits for Update. The view takes in what comes until somebody turns it.

- What computes within 0.15 s is waited for, on the worker of the opening.
- A click that changes such a part computes nothing in the window's thread either; its
  change is computed beside too. A long operation (the OK of a dialog, Update) first
  waits for the active part, with its progress and Cancel.
- What reads the geometry of other documents to change or measure something (drawings,
  analyses, mirrored and pasted parts) follows once all parts are whole.
- An agent's `open_file` is answered at once, with a line `computing`; its next call
  that reads or changes a document waits for the rest.
- A save meanwhile writes the part; its results follow beside it once they are whole.
- A document recovered after a crash is computed as before, on the worker with progress
  and Cancel: its steps are played again on the geometry.

All ways to open a file go through this: File > Open, a file named on the command
line (as a double click on it does), the recent files, the parts of a product, and the models of an analysis or a drawing. Without
a window (the headless server, a browser) opening computes everything at once.

## Checks on reading

The file is ignored as a whole, and the part computed, when it is missing, cut
short, changed (checksum) or of another layout version. A change of any record is a new
version (`VERSION` in `file.rs`), and a file of another version is not read. Roles of faces are numbers of a table that
only grows.

Every length and index is held against what is there. Every curve, surface,
plane and axis system is asked whether it is one (`validate`, `is_valid`: unit
and orthogonal axes, radii above the tolerance, places along an intersection
curve that rise), and an edge has to run forwards. So not even bytes with a right
checksum lead to a crash. The same is asked when they are written: a result with
a value that would be refused is left out alone, instead of spoiling the file at
the next opening.

A file with more bytes than one document may take is not read into memory. The
keys of messages in a file live as long as the program does, so there is a limit
to how many are taken from files (`names.rs`).

**Which kernel.** `build.rs` of `kangal-model` makes a fingerprint of the sources
that compute geometry (`fingerprint.rs`). They are not listed but found:

- `kangal-model` and every crate of the program its manifest names, then those they
  name, and so on; of each the manifest and everything in `src`, at any depth,
  and files a source takes in from elsewhere (the font of texts in sketches);
- the name and version in `Cargo.lock` of every crate of others these need.

Comments and tests do not count. Listed is only what is left out: three crates
(studies, sheets of drawings, the name of the program) and the modules of `kangal-model` that show, store or
place parts. A new crate or module counts by itself: forgetting something costs
a needless note in the status line. A dependency that is found nowhere
stops the build. `fingerprint_tests.rs` holds that the lists name what there is
and that nothing that makes geometry uses a crate that is left out. Cargo runs
the script again when anything in these folders changes, whatever its depth.
A release that knows it makes the same geometry as an earlier one names that
fingerprint in `kept_geometry::COMPATIBLE`; its results are then not marked.

**What holds together** (`stored/sound.rs`). The checksum finds an accident, not a
file somebody made. So each body is asked in one pass, without sampling anything, what
the operations rely on: closed boundaries, each edge used once each way by a solid (once
or both ways by a sheet), each face in one shell and each shell in one lump, edges that
stay within their curve, and for lines, circles and ellipses end at their vertices. The
tolerances are wider than the checker's: a body the program made passes. What rests on a
body that does not is left out and computed, the other results stay; the status line says
that kept geometry was not used, `get_state` why (`update.kept_geometry_refused`). A
display mesh has to have triangles of every face and lines of every edge, a sample of
them at the body; else the body is drawn anew. The counts said of a texture are held
against its mesh, with a sum over its edges that is 0 when it is closed, and counted
again when they cannot be true.

**The whole checker** does not run on what is read. Checking the shown bodies
again takes as long as the whole opening or longer (0.6 to 3 s against 1 to 2 s
in the build measured below).

## Measured

Opening with the results read back and with everything computed; a development
build (`opt-level = 1`) on a loaded computer, so both columns
are several times those of a release. No feature runs in the last column.

| Part | Features | Kept | Computed | Kept geometry |
|---|---|---|---|---|
| Bottle with helical slots | 23 | 9.2 MB | 98.6 s | 1.4 s |
| Vacuum flask | 40 | 9.9 MB | 97.8 s | 2.0 s |
| Compressor wheel | 90 | 9.9 MB | 227.7 s | 1.1 s |

The bytes of the bottle were made and written 0.2 s after the opening ended,
beside the program's work.

## Products

A product opens its parts as documents of their own ([large-documents.md](large-documents.md)), each
with its own kept geometry, side by side. Instances of one part share its one
shape as before.

## What the user has

- Tools > Options > Files > Opening parts: **Keep the computed geometry** (on),
  **Also beside the saved part** (on) and, under More, the room in the cache folder.
  Switching the first off empties that folder; files beside parts stay.
- **Edit > Compute Again**: computes every feature again and replaces what is
  kept of this part, also beside it while the part is as saved. No undo step; the
  part is not changed.
- A note in the status line while something shown is an earlier version's.
