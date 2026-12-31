<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Files and exchange

Open, save, STEP, IGES, STL, OBJ, 3MF, DXF; templates; recovery.

**Begin.** open_file, save_file and export_file take a path; the ending chooses the format. A solid that was read has no features: found_features makes some of it again.

**Tools.** `tool_sets {"on": "files"}` lists those that are not in the first set.

**Limits.**

- STL and 3MF are triangles; STEP keeps the exact shape.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Quick access**

- `new`: Starts a new, empty part as another document
- `open`: Opens a part file (.kpart)
- `save`: Saves the part where it came from

**Menus**

- `save_as`: Saves the document under a new name or in a new place, or saves a copy of it as STEP, IGES or STL
- `save_all`: Saves every open document that has unsaved changes
- `exit`: Closes OpenKangal
- `import`: Reads a mesh or the points of a scanner, or the solids, surfaces and curves of a STEP or IGES file, into the part: the mesh becomes Mesh.n, each solid a dead solid Solid.n, each skin Surface.n and each set of curves Curve.n
- `mesh_import`: The Import Mesh dialog: the unit of the numbers in a file of triangles or points, and what the mesh is
- `replace_solid`: Reads a newer version of a STEP or IGES file into an imported Solid.n, Surface.n, Curve.n or Point.n: its geometry is replaced, its name and place in the tree stay
- `open_parts`: Lists the products of a STEP file before it is read, and opens only those ticked
- `export`: Writes the part, or one body, as an STL, OBJ or 3MF mesh file (solids, surfaces and meshes), or its exact bodies as an IGES or STEP file; a part or a whole product also as a light copy to look at (glTF) or as a page that turns in a browser
- `view_picture`: Stores what the 3D view shows as a picture (PNG), without the bars and the tree
- `picture_size`: Draws the model as the view shows it in a picture of any size, larger than the screen too, with a clear ground if wanted
- `report_problem`: Opens a window in which you tell the project what went wrong
- `save_bug_report`: Saves one zip file a developer can reproduce your problem from: the part as it is now, the journal of your steps on it, the end of the program's log, the program version and commit, your operating system and graphics adapter, how long the last update took feature by feature, and the failed features with their messages
- `outline_dxf`: Writes a flat face or a sketch true size as a DXF file
- `close`: Closes the active document
- `save_management`: Lists every open document with its state and lets you choose, per document, to save it, save it under another name, or leave it
- `send_to_directory`: Copies the active document and every document it links to into a folder, with new file names if you like and the links rewritten
- `desk`: Shows the links of the active document, and of the documents below it, as an indented list; missing documents are marked
- `links`: Lists the links of the active document (one level) and lets you find, open or replace each
- `save_as_new`: Saves the document as a new document: a copy with its own permanent id that remembers where it came from
- `new_from`: Makes a new document from a file: a copy with a new id and a fresh name, ready to change
- `template_save`: Keeps the selected features as a template, to be made again on other elements, with other values, in this or another part
- `template_insert`: Makes the features of a template again on the elements you pick
- `template_renew`: Brings the changes of a newer template to the places it was inserted at, and keeps what was changed there
- `template_block`: Shows a group as one row of the tree, with a window of only the values and elements of its template

## Recipe: Export

```jsonl
open_file {"path":"flange.kpart"}
export_file {"path":"flange.step"}
export_file {"path":"flange.stl","linear_tolerance":0.05}
export_file {"path":"flange.3mf"}
render_shaded {"view":"iso","size":600}
```

STEP keeps the exact shape. STL and 3MF consist of triangles; the tolerance is the largest distance, in mm, between them
and the part.

## Then

[Versions and release](vault.md), [Draw a part](part.md), [Drawing](drawing.md). More: [the chapter of the guide](../files.md).
