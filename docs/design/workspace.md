# Several documents: the workspace

- **Code:** `crates/kangal-core/src/workspace.rs` (tests `crates/kangal-commands/src/core_tests/workspace_tests.rs`),
  `crates/kangal-app/src/workspace_ui.rs` (Window menu, per-document view
  state; tests `app_workspace_tests.rs`), `crates/kangal-mcp/src/tools/mod.rs`
  (document tools, the `document` argument).

## Why

Assemblies and drawings need several documents open at once. So nothing in the
GUI, MCP, the journal or the clipboard assumes that there is only one document.

## Model

`Workspace` owns a list of `Session`s, one per document, and one of them is
**active**. A `Session` is one document with its
commands, undo history, view state, Update Diagnosis and journal. Code that
takes a `Session` keeps working: it is given the active one.

- The workspace **dereferences** to the active session (`Deref` /
  `DerefMut`). With no document open it dereferences to a **stand-in**
  session (`Session::has_document()` false) that draws nothing, shows an
  empty tree, prompts "No document is open ...", greys every command except
  New, Open, Exit, Options and Keyboard Shortcuts (reason
  `reason_no_document`) and gives the ribbon only the START toolbar with
  those (`workbench::NO_DOCUMENT`; the other docks are empty).
- The commands about documents are the workspace's own (`Workspace::run`,
  `run_sticky`, `answer`, `opened`, `saved`, `file_cancelled`,
  `file_failed`, which shadow the session's): `new`, `open`, `close`, `exit`,
  `window_next`, `window_previous`. A `Session` on its own (tests, tools that
  use one directly) keeps its old one-document New / Open.
- The front ends hold a `Workspace`: `App::session` (its type is `Workspace`), the MCP `Server::workspace`, `Remote::serve_one`.

### Ids and names

A document id is a `u32`: 1, 2, 3 ... in the order documents were opened,
stable while the workspace lives and **never given out again** (closing 2
and making a new one gives 4). New parts are named Part1, Part2, ... by a
counter of the workspace (names are not reused either). MCP names a document
by id or by name; the window lists them by name.

### Per document and shared

| Per document (in its `Session`) | Shared (per user) |
|---|---|
| the document, undo / redo, the build and Update Diagnosis | options (Tools > Options) |
| workbench, sketch being edited, selection, filters, display mode | keyboard shortcuts and the editor's draft |
| the running command and its dialog, sticky mode, preview | ribbon pins, hidden groups, the toolbar layout (`RibbonPins`) |
| journal, macro message | the language |
| location, save question, notices | the clipboard (`Cx::clipboard`) |
| Parents/Children window | what tools remember (`Cx::memory`), the display failure note |
| camera, collapsed tree branches (the window's `DocumentViews`) | the recent-files list |

The shared values **travel with the active session**: on every change of the
active document `workspace::hand_over` moves them from the session that held
them to the one that becomes active. Every piece of code that reads them from
a `Session` therefore keeps working, and a value changed in one document is
there in the next. An option changed while another document was active is
applied to a document when it becomes active again (as Options applies it to
the running session), and a new document starts with the user's options.
The handover also raises the session's `generation` above the previous one so
the window never reuses a cached drawing of another document.

## Behaviour

- **New** adds a part and makes it active; nothing is asked.
- **Open** adds the file's part and makes it active. A file already open
  (same location; on Windows also equal but for case and slashes) is made
  active instead of opened twice. A file that is not a valid part leaves the
  open documents as they were; the active one shows the notice.
- **The file is what counts** (`workspace_disk.rs`). A file may be saved over
  while its document is open. Open and Existing / Replace Component compare the
  text with the document open from that place: the same content activates it;
  the same document in another state is read again, and refused with the reason
  when the open one has unsaved changes; another document is opened, and the
  older one stays open without a file, to be saved elsewhere. Save As over the
  file of an open document does the same to that one. The status line says it.
  A linked document that is already open is used as it is: its file is not read.
- **Saving over somebody else's change** (`workspace_changed_file.rs`). Before a
  document is written over its own file, the front end hands over what the file
  holds (`Workspace::may_save`). It is compared with what was last read from it
  or saved to it here, by its bytes and, when they differ, by its content. When
  somebody else has changed it, nothing is written and the document asks:
  *Save All the Same* writes over that state (which goes to the backup copy; a
  file changed once more asks again), *Save Under Another Name* leaves the file
  alone, *Open the Changed File* opens it and keeps the own document open
  beside it, without a file and with an identity of its own, *Cancel* writes
  nothing and stops the Close or Exit behind it. An agent answers with `yes`,
  `other_name`, `open_theirs` and `cancel`. A file that is gone is written
  again. What the program itself writes there, the vault for example, does not
  count. A browser saves by a download and has nothing to compare.
- **A file of another version** (`file_version.rs`). A file of ours in another
  version of its format is not read, and never written over: this program could
  neither show what is in it nor keep it. The notice names the program that made
  it (`written_by`). One check says so for every way of writing
  (`file_version::other_version`), asked where the bytes go to the disk
  (`disk/save.rs`, `writable`): Save, Save As, exports, copies, results. It looks
  at the content, not at the name; a file that does not begin as a text of ours
  is not read further. Documents, material libraries, shops, blocks and results
  are known by it. When another version changed the file of an open document, its
  save offers *Save Under Another Name* and *Cancel* only
  (`file_changed_version`). A project's material library is kept in the settings
  instead (`note_library_version`). A setting of a later version stays under a
  key of its own (`options.version2`) before this one writes its own.
- **Close** (File menu, Ctrl+W): closes the active document; with
  unsaved changes the existing save question first, naming the document
  (`confirm_close`): Yes saves (asking where if it was never saved) and then
  closes, No closes without saving, Cancel keeps it. The document before it in
  the list becomes active; after the last one the workspace is empty.
- **Exit** asks the same question for each modified document in turn (each is
  made active while it is asked about); Cancel stops and keeps everything
  open; when all are dealt with the program ends.
- **Window menu** (menu bar, after Tools): the open documents by name with
  the active one checked (a `*` marks unsaved changes, the hover text is the
  file), then Next Document (Ctrl+Tab) and Previous Document
  (Ctrl+Shift+Tab). Plain Tab is reserved.
- The window title and the tree's part node follow the active document; the
  title is "OpenKangal" with no document.
- **One document is shown at a time.** Each keeps its camera, workbench (a
  document left in the Sketcher comes back in the Sketcher), selection,
  running command with its dialog, undo history and Update Diagnosis state.
  Switching while a dialog is open leaves the command open in its document.
- Starting the program opens one new part.

### Files per document

A file request (Save, Export, Macro) belongs to the document that made it:
`Workspace::take_file_request` remembers it, and `saved`, `file_cancelled`,
`file_failed` and `file_session()` act on that document even if another one
became active meanwhile (the browser's file dialogs are asynchronous). Open
is the workspace's: the read text becomes a new document.

## Clipboard across documents

The clipboard is shared, and New, Open and Close keep it. A `Clipboard`
carries the `Session::serial` of the document it was copied from (a number
unique in the process, new with every load). Paste into the same document follows features.md §15. Paste into **another** document
(`Document::paste_with(.., keep_outside: false)`): references inside the
copied set go to the copies; a reference outside it named a feature of the
other document and cannot be kept, so it becomes a broken reference and the
pasted feature fails in the ordinary way (`err_ref_missing`, Update
Diagnosis). The one exception is a reference to a **plane the target has
under the same id with the same geometry** (the three origin planes of every
part): it is the same reference element, so it is resolved in the target and
a pad copied with its sketch on the xy plane builds in another part.

## MCP

Every tool works on the active document. The document tools are:

| Tool | What it does |
|---|---|
| `list_documents` | `{documents: [{id, name, location, kind, modified, active}], active}` |
| `new_document` | File > New; the summary's `document` is the new id |
| `activate_document` (`document`) | makes it active (Window menu) |
| `close_document` (`document`, `discard`) | closes it (default the active one); a modified one is refused with a reason unless `discard: true` |

Every tool that addresses a document takes an optional **`document`** (id or
name): the call runs against that document and the active one is given back
afterwards (`Workspace::with_document`). The tools about the workspace or the
user's preferences take none (`list_documents`, `new_document`, `open_file`,
`load_document_text`, `get_format_spec`, `get_tool_help`, `set_language`,
the shortcut tools, the ribbon and toolbar tools); passing one is an error.
A summary whose call changed the active document (New, Open, Close) starts
with `active document: Part1 (1) -> Part2 (2)`, lists the new document's
contents against an empty part and carries `document`. `get_state` adds
`documents` and `document.document_id`. With no document open, only the
workspace tools, `get_state`, `list_commands`, `run_command` and the dialog
tools (Options) work; the others say that a document is needed.

## Journal

Each document keeps its own journal, as each `Session` does. Save Journal
saves the active document's; Run Macro replays into the document that asked
for the file. Workspace actions (New, Open, Close, activate, cycle) are not
recorded in any document's journal.

## Recovery

Every document with unsaved changes has a recovery record outside its file, and
a document can be rebuilt from one as another document of the workspace
(`Workspace::restore_document`); see [recovery.md](recovery.md). The permanent id
of the document (`FileMeta::id`) names the record; the workspace's `DocumentId`
is only for this run.

## Document kinds

`DocumentKind` is `Part`, `Product`, `Drawing`, `Analysis` or `Graph`. The
workspace keeps ids, the active document and the shared values for all of them,
and the Window menu and `list_documents` list every kind. A product refers to
parts by document id while they are open and by file location when stored.

## Not built

- Tiling and New Window.
- A macro spanning documents: it would need workspace steps (`new`, `activate`
  by document name) in a workspace journal above the document journals, and
  document-qualified steps.
- Paste Special between documents (As Result, With Link).
- The same file under two different paths (links, relative paths) opens twice;
  only equal locations are recognised.
- In a browser Ctrl+W and Ctrl+Tab belong to the browser; the File and Window
  menus do the same there.
