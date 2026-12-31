# Files in and out

**Belongs here:** reading and writing the open formats of others: STEP, IGES, STL, 3MF, OBJ, DXF, SVG, PDF and the like.
Our own formats stand with the [documents](documents.md).

**Where:** `kangal-exchange` (knows bodies, meshes and sheets, no documents), `import*`, `export` in `kangal-model`,
windows in `kangal-cmd-general`; tests `step_import.rs`, `step_export.rs` in `kangal-commands/tests`.
Notes: [import](../design/import.md), [STEP export](../design/step-export.md), [save as](../design/save-as-types.md).

## The standard

| Of | What holds |
|---|---|
| Foreign file | Data, never trusted: broken, cut short, huge or hostile, it ends in a sentence. Bounds on lines, depth, memory |
| What was not read | Named with its kind and number, not dropped in silence |
| Units | Read from the file; when it has none, the person is asked |
| Out | The file is read back by us and holds the same volume, faces, names and places |
| Free way | From the open standard or our own files. A closed format is not read |
| Network | A file is read when the person asks; a document never fetches one by itself |

## With every change

- [A new file format](fitting-together.md#a-file-format).
- A file that came with a report: only one its owner made and may give; it is not put into the repository unless they agree.
- Letters beyond English, a mark at the head of the file, a decimal comma, other line ends.

## Tests

Round trips in `kangal-exchange`; `every_reader_takes_a_text_with_a_byte_order_mark`; random damage (by hand).

## Who else is touched

Assemblies (names, places), materials and colours on export, agents (paths inside their folder only), printing.

## Judged here

- A solid that comes in with a gap: say where; a repair is an offer, not a habit.
- One more format: is it open, and does a trade need it that has no other way? Else a plugin that writes it.
