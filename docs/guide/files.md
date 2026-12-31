# Files, versions, import and export

## File types

| Extension | Contents |
|---|---|
| `.kpart` | A part with all its features. It is a text file, so you can compare versions and use version control |
| `.kproduct` | An assembly: links to its parts and their positions |
| `.kdraw` | A drawing |
| `.kanalysis` | An analysis. Its results are stored next to it in a `.kresults` file |
| `.kgraph` | A design graph |
| `.kgeom` | The computed shape of a part. It only speeds up opening, so you can leave it out |

Drawings, products and analyses contain links to part files. Keep them all in one folder.

## Saving safely

- **Save** keeps the previous version of the file with the extension `.bak`. If the file cannot be written, nothing
  is lost: the file and its earlier versions stay as they were, and the message says why.
- If somebody else changed the file since you opened or saved it, Save asks first. You can save all the same, save
  under another name, or open the changed file with your own document kept open beside it.
- If the program crashes, it offers to recover your unsaved work the next time it starts. **Later** asks you again
  next time; Discard deletes that work.
- **Save Management...** lists all open documents and where each one will be saved.
- **Send To Directory...** copies a document together with everything it needs, ready to pass on.
- A file of another version that the program cannot read is refused with the name of the version that made it, and
  stays undamaged. Until version 1.0.0 a new version may not open files of an earlier one: keep the old program for
  them, or save them as STEP with it first. From 1.0.0 on your files stay readable.

## Example: send a part to someone

1. Open the part and choose **Export...** in the File menu.
2. Choose a format:

   | To use it in | Choose |
   |---|---|
   | Another CAD program | STEP AP242 or AP214, which keep the exact faces |
   | An older program | IGES |
   | A 3D printer | 3MF or STL |
   | A laser or waterjet cutter | Right-click the flat face, **Outline as DXF...**; a bent sheet: [Sheet metal](sheet-metal.md) |
   | Somebody who only wants to look, in a browser or a presentation | glTF (.glb) |
   | A laser or waterjet cutter | DXF, from [Sheet metal](sheet-metal.md) or from a drawing |
   | A document or web page | **Save Picture of the View...** |
   | Print | **Export PDF...**, from a drawing |

3. For a mesh, check the number of triangles and set the tolerance. A smaller tolerance gives a smoother shape and a
   larger file. Click OK and choose where to save it.

## Example: use a part from someone else

**Open...** turns a STEP, IGES or STL file into a new document; a STEP assembly becomes a product.
**Import...** adds the solids to the part you have open.

Imported solids have no features. You can still add to them, cut them and modify their faces with the face tools.
STL files do not say which unit they use, so the program asks you.

## Example: cut a plate from a DXF or SVG

1. Open a sketch and click **Insert DXF or SVG...** in the Create group.
2. Read the size in the window. If the file does not say its unit, choose the right one.
3. Click where the lower left corner goes, or press OK to put it at the origin.
4. Leave the sketch and make a pad. If the outline is not closed, **Sketch Analysis** shows where.

The lines, arcs, circles and splines are ordinary elements of the sketch. Texts and filled areas are left out.

## Versions: the vault

A vault is a folder that keeps every revision of your documents and records who is working on what.

1. Choose **New Vault...** in the Data menu and select an empty folder.
2. **Save to Vault...** stores the first revision, A.1. Your working copies are kept in the work folder, which is
   created if it does not exist.
3. **Check Out...** reserves a document for you. Nobody else can change it in the meantime.
4. Make your changes, save, then use **Check In...** and add a comment.
5. **Promote...** moves the document to the next state: In Work, Frozen, Released.
6. A Released document can no longer be changed. **Revise...** starts the next revision.

**Compare...** shows the differences between two states, feature by feature. **Baselines...** record a product with
the exact version of each part on that day.

## Troubleshooting

| Problem | What to do |
|---|---|
| A product is missing a part | Open **Desk...**. Find searches next to the product, Replace lets you choose another file |
| Only some bodies arrive from a STEP file | The message says how many surfaces did not form a solid |
| An imported part is a thousand times too large | The STL unit was wrong. Import the file again with the right one |
| "The file names no unit of length" | Set **Unit of STEP files without one** in Options, Files, and import the file again |
| "Records that cannot be read were left out" or "ends in the middle" | The STEP file is damaged. What is sound was imported; ask for the file again |
| 1,234 was read as 1234, or as 1.234 | The decimal sign in Options, Units decides. The status line says how it was read |
| "Nothing was done: the folder for the working files cannot be used" | The message gives the reason. Choose another work folder and repeat the step |
| Check Out is refused | Someone else has the document, or it is released. The message says which |

## Limits

Exported files contain shapes, not features, so another program cannot edit your pad. The vault is a shared folder,
not a server, and has no passwords.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Every workbench › DATA**

| Command | What it does |
|---|---|
| [Search Vault](../TOOLS.md#search-vault-vault_search) `vault_search` | Finds items of the vault by words, state, author and date. |
| [Check Out](../TOOLS.md#check-out-vault_check_out) `vault_check_out` | Takes an item to work on: locks it and writes a working copy. |
| [Check In](../TOOLS.md#check-in-vault_check_in) `vault_check_in` | Puts your changes into the vault as a new iteration and releases the lock. |
| [Promote](../TOOLS.md#promote-vault_promote) `vault_promote` | Moves the newest revision of an item up the lifecycle: In Work, Frozen, Released, Obsolete. |
| [Where Used](../TOOLS.md#where-used-vault_where_used) `vault_where_used` | Lists the revisions of other items whose links name this item. |
| [History](../TOOLS.md#history-vault_history) `vault_history` | Lists the iterations of an item with author, date, comment and state; opens or promotes an old one. |

**Quick access**

| Command | What it does |
|---|---|
| [New](../TOOLS.md#new-new) `new` | Starts a new, empty part as another document. |
| [Open](../TOOLS.md#open-open) `open` | Opens a part file (.kpart). |
| [Save](../TOOLS.md#save-save) `save` | Saves the part where it came from. |

**Menus**

| Command | What it does |
|---|---|
| [Save As](../TOOLS.md#save-as-save_as) `save_as` | Saves the document under a new name or in a new place, or saves a copy of it as STEP, IGES or STL. |
| [Save All](../TOOLS.md#save-all-save_all) `save_all` | Saves every open document that has unsaved changes. |
| [Exit](../TOOLS.md#exit-exit) `exit` | Closes OpenKangal. |
| [Import](../TOOLS.md#import-import) `import` | Reads a mesh or the points of a scanner, or the solids, surfaces and curves of a STEP or IGES file, into the part: the mesh becomes Mesh.n, each solid a dead solid Solid.n, each skin Surface.n and each set of curves Curve.n. |
| [Import Mesh](../TOOLS.md#import-mesh-mesh_import) `mesh_import` | The Import Mesh dialog: the unit of the numbers in a file of triangles or points, and what the mesh is. |
| [Replace from File](../TOOLS.md#replace-from-file-replace_solid) `replace_solid` | Reads a newer version of a STEP or IGES file into an imported Solid.n, Surface.n, Curve.n or Point.n: its geometry is replaced, its name and place in the tree stay. |
| [Open Parts of a File](../TOOLS.md#open-parts-of-a-file-open_parts) `open_parts` | Lists the products of a STEP file before it is read, and opens only those ticked. |
| [Export](../TOOLS.md#export-export) `export` | Writes the part, or one body, as an STL, OBJ or 3MF mesh file (solids, surfaces and meshes), or its exact bodies as an IGES or STEP file; a part or a whole product also as a light copy to look at (glTF) or as a page that turns in a browser. |
| [Save Picture of the View](../TOOLS.md#save-picture-of-the-view-view_picture) `view_picture` | Stores what the 3D view shows as a picture (PNG), without the bars and the tree. |
| [Picture in a Size](../TOOLS.md#picture-in-a-size-picture_size) `picture_size` | Draws the model as the view shows it in a picture of any size, larger than the screen too, with a clear ground if wanted. |
| [Report a Problem](../TOOLS.md#report-a-problem-report_problem) `report_problem` | Opens a window in which you tell the project what went wrong. |
| [Save Bug Report](../TOOLS.md#save-bug-report-save_bug_report) `save_bug_report` | Saves one zip file a developer can reproduce your problem from: the part as it is now, the journal of your steps on it, the end of the program's log, the program version and commit, your operating system and graphics adapter, how long the last update took feature by feature, and the failed features with their messages. |
| [Outline as DXF](../TOOLS.md#outline-as-dxf-outline_dxf) `outline_dxf` | Writes a flat face or a sketch true size as a DXF file. |
| [Close](../TOOLS.md#close-close) `close` | Closes the active document. |
| [Save Management](../TOOLS.md#save-management-save_management) `save_management` | Lists every open document with its state and lets you choose, per document, to save it, save it under another name, or leave it. |
| [Send To Directory](../TOOLS.md#send-to-directory-send_to_directory) `send_to_directory` | Copies the active document and every document it links to into a folder, with new file names if you like and the links rewritten. |
| [Desk](../TOOLS.md#desk-desk) `desk` | Shows the links of the active document, and of the documents below it, as an indented list; missing documents are marked. |
| [Links](../TOOLS.md#links-links) `links` | Lists the links of the active document (one level) and lets you find, open or replace each. |
| [Save As New Document](../TOOLS.md#save-as-new-document-save_as_new) `save_as_new` | Saves the document as a new document: a copy with its own permanent id that remembers where it came from. |
| [New From](../TOOLS.md#new-from-new_from) `new_from` | Makes a new document from a file: a copy with a new id and a fresh name, ready to change. |
| [New Vault](../TOOLS.md#new-vault-vault_new) `vault_new` | Makes a vault in a folder: the place that keeps every revision of your documents. |
| [Open Vault](../TOOLS.md#open-vault-vault_open) `vault_open` | Opens the vault in a folder. |
| [Save to Vault](../TOOLS.md#save-to-vault-vault_save) `vault_save` | Puts the open documents into the vault as new items at revision A.1, In Work, checked in. |
| [Open from Vault](../TOOLS.md#open-from-vault-vault_open_item) `vault_open_item` | Opens an item from the vault by a revision rule, read-only. |
| [Undo Check Out](../TOOLS.md#undo-check-out-vault_undo_check_out) `vault_undo_check_out` | Gives up a check out: the lock goes and the working copy is replaced by what the vault holds. |
| [Demote](../TOOLS.md#demote-vault_demote) `vault_demote` | Takes a Frozen revision back to In Work. |
| [Revise](../TOOLS.md#revise-vault_revise) `vault_revise` | Makes the next revision of a Released item (B.1) and checks it out. |
| [Impact](../TOOLS.md#impact-vault_impact) `vault_impact` | Lists where an item is used all the way to the top, with the states. |
| [Compare](../TOOLS.md#compare-vault_compare) `vault_compare` | Shows what changed between two iterations, or between an iteration and the open document: a list of the changes, and both shapes over each other. |
| [Baselines](../TOOLS.md#baselines-vault_baselines) `vault_baselines` | Records a product with every part at the iteration it uses, under a name, and opens such a record again. |
| [Change Requests](../TOOLS.md#change-requests-vault_changes) `vault_changes` | Follows a change from the request to the release: what is wrong, which items, who decided, what was released. |
| [Verify Vault](../TOOLS.md#verify-vault-vault_verify) `vault_verify` | Reads every document in the vault and compares it with its record. |
| [Save as Template](../TOOLS.md#save-as-template-template_save) `template_save` | Keeps the selected features as a template, to be made again on other elements, with other values, in this or another part. |
| [Insert Template](../TOOLS.md#insert-template-template_insert) `template_insert` | Makes the features of a template again on the elements you pick. |
| [Take Over Newer Template](../TOOLS.md#take-over-newer-template-template_renew) `template_renew` | Brings the changes of a newer template to the places it was inserted at, and keeps what was changed there. |
| [Block](../TOOLS.md#block-template_block) `template_block` | Shows a group as one row of the tree, with a window of only the values and elements of its template. |

<!-- commands: end -->
