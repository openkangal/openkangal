# Documents and features: the root

**Belongs here:** what is stored, how it is built again after a change, names of faces and edges, parameters, undo,
versions of files in the vault. **Not here:** dialogs and words.

**Where:** `kangal-model` (documents, features, `build/`, `format/`), `kangal-vault`. Pattern: [core](../patterns/core.md).
Notes: [features](../design/features.md), [naming](../design/naming.md), [kept geometry](../design/kept-geometry.md),
formats in [docs/format](../format).

## The standard

| Of | What holds |
|---|---|
| Files | A file opens as it was saved, with the shape stored in it; nothing is computed anew because the program is newer |
| File of another format version | Refused in words that name the version that made it, never written over; from 1.0.0 on older ones are read ([updates](updates.md)) |
| Damaged or foreign file | A sentence that says what is wrong. Never a crash, never half a document without a word |
| Saving | Written beside, then moved over. A new document never replaces a file that is there without a question |
| Picks | Kept by name, not by number. A pick that is lost is told and can be mended; it never jumps to another face |
| Numbers | Millimetres and radians inside. Every stored number of a feature is a parameter |
| Failure of a feature | The feature says why; the rest of the tree goes on |
| Result out of date | Everything a computation reads counts in its stamp |
| Undo | One command, one step |

## With every change

- A new stored member: description in `format/types/`, a sample file, the round trip. Whether the version number rises
  is said in [fitting together](fitting-together.md#a-file-format).
- A new kind of feature: the hooks listed in [core](../patterns/core.md#feature-kind).
- A link to another feature goes through `visit_links`, so that delete, copy, reorder and paste know it.
- Two places that keep the same thing need a reason, written there.

## Tests

| Guard | What it finds |
|---|---|
| `every_sample_opens_and_is_saved_as_it_was` | a file of the corpus that reads or writes otherwise |
| `format/tests` | a stored member without description, a schema out of date |
| `every_feature_kind_of_the_format_has_hooks` | a kind that nobody can edit |
| `every_stored_number_of_a_feature_is_a_parameter` | a number formulas cannot reach |
| `every_kind_is_remapped_by_paste` | a link lost when copied |
| `damaged_files_tests` (by hand) | a file that brings the program down |

## Who else is touched

Agents (`get_state`), macros and journal (they repeat steps by field keys), the vault, drawings and analyses that
point into a part.

## Judged here

- "My file does not open" is weight 1 until shown otherwise.
- A stored value that is wrong is repaired for every file that holds it; no branch for old faults stays in the code.
