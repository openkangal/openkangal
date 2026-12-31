# Save As with an exchange type, material and colour on export

- **Code:** `kangal-core` `workspace_save_as.rs` (the types per document kind,
  `Workspace::{save_types, is_save_type, save_as_type}`), `workspace_import.rs` (a
  named material known to the library becomes the part's) and the options (STEP
  application protocol); `kangal-cmd-general/src/commands/export.rs` (`part_file`: the
  Export command run without its dialog; `appearance`: a body's colour and
  material); `kangal-exchange` `export/mod.rs` (`Appearance` on mesh bodies),
  `export/step/mod.rs` (material designations), `export/iges.rs` (`write_coloured`:
  colour definitions, type 314), `export/threemf.rs` (base materials),
  `import/step/mod.rs` (material names read), `import/iges/{parse,brep,mod}.rs`
  (colours read); `kangal-app/src/files.rs` (type filters in the save dialog,
  `FileEvent::SaveAsType`, `FileIo::store`); MCP `save_file`.
- **Tests:** `session_save_as_type_tests.rs` (a shelled, drafted
  housing in Steel saved as STEP, IGES and STL; a product as one STEP
  file; a drawing has no type), `export/tests.rs` (3MF base materials).
- **Behaviour source:** the usual File > Save As: the "Save as type" list
  offers the document's own format and the exchange formats (a part:
  stp, igs, stl and more; a product: stp). The document keeps its own
  file; the exchange file is a copy. Tools > Options > General >
  Compatibility > STEP sets the application protocol (AP214 by default).

## What the user sees

| Action | Result |
|---|---|
| File > Save As, type STEP (*.stp) | a copy of the part (or of the product, as one assembly file) in STEP, with colours and material names; the status bar says where; the document keeps its own file and its unsaved state |
| File > Save As, type IGES (*.igs) | a copy of the part as IGES 5.3 manifold solids, each with its colour (a colour definition named after the material) |
| File > Save As, type STL (*.stl) | a copy of the part as binary STL |
| a name typed with .stp / .step / .igs / .iges / .stl | the same as choosing that type |
| Tools > Options > Files > STEP application protocol | AP214 (default) or AP242 for Save As |
| File > Open of a STEP file whose product names a material the library knows | the part gets that material; its colour is not painted again |
| File > Open of an IGES file with colours | every solid keeps its colour |

A drawing offers no exchange type. In the browser the save dialog has no
type list: a name with an exchange extension still writes the copy.

## Material and colour per format

| Format | Colour | Material |
|---|---|---|
| STEP | styled items (body, faces) | `MATERIAL_DESIGNATION` on the product definition, with a "material name" property |
| IGES | colour definition (314) pointed to by the solid's colour field | the colour definition's name |
| 3MF | base material display colour | base material name |
| STL | (none) | (none) |

The body colour is its graphic colour, else its material's colour (the
same precedence as on screen, `FaceLook::with_material`).

## Design

- `save_as_type` stops the save chain the dialog belonged to (a product
  queue, a close after save) and writes the copy; the document's location,
  name and modified state stay. A failure sets the notice and writes
  nothing.
- A part runs the Export command without its dialog (`part_file`), so
  Save As and File > Export write the same bytes for the same settings;
  the command's pending file request and note are restored after it.
- The protocol option has a default, AP214.
