# Comparing shapes

Two revisions of a part or a product, or two open documents, over each other:
what only the older one has, what only the newer one has, what is the same, and
what was moved, added or taken away.

| Where | Holds |
|---|---|
| `kangal-model/src/shape_compare/` | the comparing and the picture; knows neither vault nor workspace |
| `kangal-core/src/workspace_compare.rs` | the two sides: open documents, or texts read into a workspace of their own |
| `kangal-core/src/workspace_vault_compare.rs` | the iterations of a vault item and of all it pinned |
| `kangal-core/src/compare_bridge.rs` | what dialog and workspace tell each other |
| `kangal-cmd-general/src/commands/compare_view.rs` | the rows both dialogs share |
| `Command::scene` | shapes drawn instead of the document's while a dialog is open |

## The two sides

A side is a list of bodies at their places, each with the components down to it,
the id of its part and its body in the part. A part and a product are not
compared with each other, and a sheet metal part shown flat is refused until it is
folded. What a side does not show as it should be is a note: a feature that
failed, a document that is not up to date or was not found.

## Pairs

The surest rule first: the same component and the same body of its part; the
same body of the same part under the same name (taken out and put in again); the
same name. Two parts of one body each are a pair in any case. A body without a
partner was added or is missing. Bodies hidden on both sides are left out and
counted.

## A pair

A moved body is compared at its new place; how far the middle of its box went is
shown. When the faces are the same the pair is the same. Else the material is
parted with exact booleans: older less newer, newer less older, and both. Below
10^-6 mm3 there is no difference: the faces are only divided in another way.

The material is not parted when the two are not both solids, when an operation
does not succeed, or when it takes longer than a minute while several pairs are
compared (a pair alone takes as long as it needs; Cancel stops it). Then the
changed faces are coloured and the row says why.

## Faces that changed

Names say which feature made a face, not where it is, so the geometry decides.
Two faces are the same when points of each lie on the surface of the other, their
borders run along each other and the material is on the same side, all within
10^-4 mm. Seams do not count as borders.

## The picture

Older: vermilion. Newer: blue. The same: grey. Moved: purple, with its old place
pale. Colour-blind eyes tell the four apart.

* **Both over each other**, with a slider from the older to the newer: in the
  middle both are whole; towards an end the other one's own material fades. What is
  the same can be seen through.
* **The older one**, **The newer one**: that side alone, the faces the other does not
  have in its colour.
* **Differences only**: without what is the same.

A row of Bodies shows one body, the others pale. Nothing in the picture can be
picked. The view fits itself to it once.

## The dialogs

Compare of the vault ([vault.md](vault.md)) and Data > Compare Open Documents. The
button is a long operation: it runs on the worker with progress and Cancel, and a
cancelled comparison leaves what was shown. Two drawings are compared by their sheets
([hand-over.md](hand-over.md), "Two states of a drawing"). With a drawing in front there is no 3D
view; the rows are there and say so.

Not compared: sketches, reference elements, colours and materials (the list of
the vault names changed features).
