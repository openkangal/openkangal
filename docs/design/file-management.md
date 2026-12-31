# File management

Properties, copies of documents, links between documents and read-only documents.
Revisions, check out and release are the job of the vault: [vault.md](vault.md).

- **Code:** `crates/kangal-core/src/file_management.rs` (read-only rule, the bridge
  between workspace and dialogs, `join`), `session_file_management.rs` (Save As
  New Document, read-only state), `workspace_file_management.rs` (New From, the
  link graph, Send To, Replace); in `kangal-cmd-general`,
  `commands/file_management.rs` (the dialogs) and `commands/properties.rs`; in
  `kangal-model`, `identity.rs` (`Properties`, `as_copy`); in `kangal-vault`,
  `content_hash.rs` and `revision.rs`.
- **Tests:** `session_file_management_tests.rs`, `content_hash.rs`,
  `revision.rs`, `product_format_tests.rs`, `drawing_format_tests.rs`, and the
  GUI harness test in `app_file_management_tests.rs`.

## Commands (File and Edit menus)

| Command | Behaviour |
|---|---|
| **Properties** | The Product tab rows (Part Number, Revision, Description, Nomenclature, Definition, Source, user properties) for parts, products and drawings. A product keeps Definition and Source in the product document, parts and drawings in `properties` (`properties.definition`, `properties.source`; with none there is no definition and the source is Unknown). One undo step; refused with the read-only reason in a read-only document. |
| **New From...** | Reads a file as a new document: new id, `origin` = old id, no revision, name `PartN` / `ProductN` / `DrawingN`, no file, counts as unsaved. Properties are copied. A product made this way points to the same components. |
| **Save As...** | Unchanged: keeps the id. |
| **Save As New Document...** | Save As whose file is a new document (new id, `origin` set). The identity changes when the command runs, because the front end asks for the text when it stores; a cancelled or failed save puts the old identity back. This could be a box in the Save As dialog; the native file dialog cannot hold one, so it is a command. |
| **Save Management...** | One row per open document: name, state (New / Modified / Unmodified), path, action (Save / Save As / Don't save). Save As rows take a file name and the directory field; **Propagate directory** copies the folder of the chosen document to the directory field. OK queues the saves like Save All (a product's links are rewritten to where its documents went; a new document never replaces an existing file). |
| **Send To Directory...** | Copies the active document and every open document it links to (all levels) into a folder under names the user may change. The copies keep their ids; the links of the copies point to each other by the new names; the open documents are not touched. Links to documents that are not open are counted; **Take the ones that are not open along** looks for them the way a product does, at every level, and lists the ones found. The front end writes the files (`FileRequest::WriteFiles`). |
| **Desk...** | The link graph of the active document, indented per level, missing documents marked MISSING. **Find** looks for the document again with the normal search (stored path, name beside the product, every file of the folder with that id); **Open** makes a found document active; **Replace** points the link to another open document. |
| **Links...** (Edit) | The same list, first level only. |

**Replace** keeps the rule that a link points to one document: a document
with another id is refused (`err_desk_replace_id`) unless the box "Allow a
document with another identity" is ticked. A product's link and its
components are retargeted in one undo step; so are the views of a drawing
(they keep their lines until they are updated) and the document of an analysis.
**Isolate** is for the links of a drawing: its views keep what they show and
forget the document, so they are not updated any more. A component or a study is
nothing without its document, so there the button is off.

## Read-only documents

`Cx::read_only` holds the reason (an i18n key). While set, `Session::enabled`
is false for every command that `file_management::read_only_allows` does not
list (views, filters, measuring, export, properties, file and window
commands, undo / redo), `disabled_reason` returns the reason, and a refused
`run` sets `Session::error` to it, which the status bar shows. It is an
allow list on purpose: a new command is refused until someone decides it is
safe. The front end opens a document read-only when its file is
(`FileIo::is_read_only`, `Workspace::open_read_only`); Save As under another
name makes it editable. The vault sets the same state, with its own reasons,
for example for released revisions and for documents checked out by someone else.

Edits that are no commands are refused in the same way, with the reason in the
status bar (`Session::refuses_edit`): a double click that opens a definition, a
drag of sketch geometry, of a component, the compass or a drawing view, a change
of a parameter or of an Artisan graph.

## Content hash, link revision, vault envelope

- `content_hash::content_hash(&Value)`: `sha256:` + SHA-256 of the canonical
  JSON of the value; `file_content_hash` takes the `document` member of a
  file. SHA-256 is written out in the crate, because core functions take no
  dependency. Specified with test vectors in
  [docs/format/kpart.md](../format/kpart.md), "Content hash".
- `Link.revision` (`LinkRevision { label, content_hash }`): optional in
  product and drawing links, kept by the modeller, written by a vault.
- **Envelope fields a vault writes:** `revision` (`label`, `author`, `date`,
  `comment`, `content_hash`) and nothing else; it also sets `properties.revision`
  to the label on Revise. The modeller keeps `revision` member by member
  (unknown members too) through Open, Save and Save As; New From and Save As
  New Document drop it (`FileMeta::as_copy`). A vault never edits `id`,
  `origin`, `created`.
- Revision letters (`revision.rs`): `A`..`Y` without I, O, Q, S, X, Z; then
  `AA`. Label `B.3`.

## Save As as a new document

The file dialog is the system's own and takes no box of ours. The choice stands
where ours are: File > Save As New Document, and the action **Save as new
document** of a row in Save Management, which gives the document a new permanent
id (with the old one as `origin`) and takes it back when its save is cancelled.
