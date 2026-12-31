# Paste Special, and the clipboard between windows

- **Code:** `crates/kangal-cmd-general/src/commands/paste_special.rs` (the dialog),
  `tree_ops.rs` (`Clipboard::{document, results, to_text, from_text}`,
  `CopiedResult`), `session_tree.rs` (Copy keeps the results of the copied
  bodies; `offer_system_clipboard`), `import/stored.rs` (`DatumSolid::link`,
  `ResultLink`), `workspace_paste.rs` (`sync_result_links`), `format.rs`
  (the `link` member and `ResultLink` in the format description),
  `modules/tree_ops.rs`, `help/tree_ops.rs`; `crates/kangal-app/src/app/mod.rs`
  (a paste event's text offered to the session), `icons/tree_ops.rs`.
- **Tests:** `session_paste_special_tests.rs`, `commands/paste_special.rs`,
  `crates/kangal-app/src/app_dialog_and_clipboard_tests.rs` (Ctrl+C writes the clipboard
  text).
- **Behaviour source:** the usual Edit > Paste Special: the dialog lists As
  specified in Part document, As Result With Link and As Result; a body
  pasted as result is a solid with no history (a datum); with link it
  follows the source body on update while the source is loaded, and keeps
  its last shape when it is not.

## What the user sees

| Action | Result |
|---|---|
| Copy (Ctrl+C) of a body or a feature of it | the clipboard keeps the features and the solid of each body they are in, as built now |
| Edit > Paste Special..., Paste as: As specified in Part document | the same as Paste |
| Paste as: As Result | one dead solid `Solid.n` per copied body in the target body, with the body's colour; no history; one undo step |
| Paste as: As Result With Link (proposed for a copy from another part) | the same, linked: while the source part is open, a change of the source body is written into the solid (no undo step; the part needs saving) |
| the source part closed | the linked solid keeps its last shape; opened again, it follows again |
| As Result With Link in the part it was copied from | refused: `err_paste_link_same_part` |
| Ctrl+V in another OpenKangal window | the copy comes through the system clipboard and is pasted |

The target box is filled from the selection (a body or geometrical set, or
a feature in one) and else with the object in work. As Result needs a body.

## The clipboard as text

Copy writes the names of what was copied (one per line: what other programs
show), then a line `OpenKangal clipboard <part format version>`, then the
clipboard as JSON (features, planes, graphic properties, formulas, the
copied results). A paste first offers the system clipboard's text to the
session: text of the same part format version that is not what this window
copied replaces the clipboard. Text of another version is ignored, so a
paste between two versions pastes what this window copied, if anything.

## Format

`DatumSolid` gains an optional `link` (`ResultLink`: the source part's
permanent id and the body's feature id). It is optional
([kpart.md](../format/kpart.md) §6); a reader that does not know it reads the
solid without the link.

## Not built

- The link is followed between parts open in one workspace; a link to a
  part that is not open is not looked for on disk.
- No Isolate command for a linked solid (it can be pasted again As Result).
- Paste Special of surfaces and curves (As Result of a geometrical set's
  feature) and of a body into a product (a new part).
