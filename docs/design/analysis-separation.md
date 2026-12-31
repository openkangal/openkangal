# Analysis apart from the rest of the program

The rule aimed at: analysis reads a part, design never knows about analysis. This note
says how far the code follows it and how the rest would be separated.

## 1. Where the code stands

| What | Where |
|---|---|
| Commands, computing, results, report, their texts and help | `kangal-cmd-analysis` |
| The analysis document and its file | `kangal-model` (`DocState::analysis`, `.kanalysis`) |
| States, stamps, tree, symbols, what the session holds beside the document | `kangal-core`, `analysis*.rs` and `workspace_analysis*.rs` |

- The registry takes commands, ribbon groups, menus, texts and help from the crates above
  the core (`kangal-commands`, `registry::install_built_in`).
- A front end built without the `analysis` feature has no analysis commands
  (`kangal-commands/analysis`).
- `kangal-core` still depends on `kangal-analysis`: it keeps the meshes of the last computation
  (`analysis_source.rs`), reads and writes them with the results file
  (`workspace_analysis_results.rs`) and hands a case over (`analysis_brought.rs`).
- The kind of document is a closed set. `is_analysis`, `DocumentKind::Analysis` and
  `WorkbenchId::Analysis` are asked in the document, the files, recovery, the vault, the
  session and the Start menu.

## 2. What a full separation needs

The commands are the easy part. The document type is the hard part: it needs one
extension point, not twenty questions about analysis.

1. **Content of a document**: a trait (clone, compare, links, has item) that `DocState`
   holds without knowing the type. Undo clones the whole state, so the content must be
   cheap to clone. `is_part` then means no product, no drawing and no content, so that a
   further document type cannot be taken for a part.
2. **Type of document**, registered: key, extension, name of the file type, workbench,
   command that makes it, read and write. A file of a type that a build does not have is
   refused with a message of its own, not as a damaged file.
3. **Session hooks**: what runs, what a picked thing is called, what the view shows, the
   tree, keeping up with the parts. Called only for a document with content.
4. **Workbench and Start menu** open to registered entries.
5. Then the files move, and `kangal-core` drops `kangal-analysis`.

The order matters: whatever takes the analysis depends on `kangal-core`, so `kangal-core` must
never depend on it, not even for a while. So the extension points come first, with the
analysis as their first user, and the move after them.

## Not built

The content trait, the registered document type, the session hooks, the open workbench
and Start menu, and with them a core without `kangal-analysis`.
