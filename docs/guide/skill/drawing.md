<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Drawing

Sheets with views, sections, dimensions, tolerances, tables; PDF and DXF.

**Begin.** With the part in front: new_drawing, then drw_front_view and the other views, then dimensions. render shows the sheet.

**Limits.**

- Dimensions come from sketches and features; what no feature has is added with drw_dimension.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Drafting › VIEWS**

- `drw_front_view`: Makes the first view of a part or product, on a plane or planar face of it
- `drw_projection_view`: Projects a view from another, lined up with it
- `drw_section_view`: Cuts the part along a line in a view and shows the cut, hatched
- `drw_detail_view`: Shows the part of a view inside a circle, enlarged
- `drw_isometric_view`: Makes a picture of the part from one of its eight corners, whole or with a quarter cut away
- `drw_unfolded_view`: Puts the flat pattern of a sheet metal part on the sheet, with its bend lines
- `drw_auxiliary_view`: Looks at a view perpendicular to a line in it
- `drw_break_view`: Takes stretches out of a view of a long part, so it fits the sheet at a readable scale
- `drw_limit_view`: Shows only a part of a view: a half, what is inside a circle or inside a drawn outline
- `drw_breakout_view`: Cuts a part open inside an outline of a view, down to an axis or a depth
- `drw_edge_line`: Leaves single edges of a view out, or draws them thin, dashed or with two dots
- `drw_view_properties`: Changes a view's name, scale, letter, cut line and what it shows: hidden lines, axis lines, centre marks, threads, the parts of a product
- `drw_view_to_sheet`: Puts a view, or a copy of it, on another sheet with its dimensions, notes and tables

**Drafting › SHEETS**

- `drw_new_sheet`: Adds a sheet like the active one and makes it active
- `drw_copy_sheet`: Copies a sheet with its views, dimensions, notes and tables
- `drw_sheet_setup`: Changes the paper format, orientation, projection method and scale of the active sheet
- `drw_style`: Sets how wide lines and how high letters are on all sheets of the drawing
- `drw_sheet_notes`: Writes what holds for the whole drawing on the title block: general tolerance, edges, surface, units, copyright
- `drw_changes`: Keeps the list of changes above the title block, with zones and flags
- `drw_rename_sheet`: Renames a sheet
- `drw_delete_sheet`: Deletes a sheet and its views
- `drw_activate_sheet`: Makes a sheet the active one: the one shown and the one new views go on
- `drw_move_sheet`: Gives a sheet another place among the sheets
- `drw_insert_dxf`: Inserts a DXF drawing into the active sheet as a 2D block
- `drw_sheet_template`: Takes the title block, or the whole frame, from a DXF file and fills its fields
- `drw_export_pdf`: Writes chosen sheets of the drawing as PDF, in colour or in black, in one file or one for each sheet

**Drafting › DIMENSIONS**

- `drw_dimension`: Dimensions what you click: a line's length, a circle's diameter, an arc's radius, the distance or the angle between two edges
- `drw_dim_chained`: Chains dimensions between neighbouring points on one line
- `drw_dim_cumulated`: Dimensions every point from the first on one line, with running values
- `drw_dim_stacked`: Dimensions every point from the first, each on its own line
- `drw_dim_angle`: Dimensions the angle between two lines
- `drw_dim_radius`: Dimensions the radius of a circle or arc
- `drw_dim_diameter`: Dimensions the diameter of a circle or arc, or of a cylinder seen side-on
- `drw_check_dimensions`: Lists what has no size, what has two, typed values that hide the true ones, and what changed since somebody last looked

**Drafting › DIMENSIONS › More Dimensions**

- `drw_dim_chamfer`: Dimensions a chamfer as length x angle
- `drw_dim_thread`: Dimensions a cosmetic thread with its designation: M8, or M8x1 for a fine pitch
- `drw_coord_dim`: Writes the coordinates of a vertex in its view
- `drw_dim_slope`: Dimensions how much a line rises, as a ratio, in percent or as an angle, with the slope symbol
- `drw_dim_taper`: Dimensions the taper of a cone: the change of its diameter over its length
- `drw_dim_curve`: Dimensions the length of an arc or a curve along it

**Drafting › DIMENSIONS › Dimension Generation**

- `drw_generate_dimensions`: Puts the 3D dimensions of a part or product on its views: the dimensional constraints of sketches, the values of features, the offsets and angles of a product
- `drw_generate_dimensions_step`: Generates the part's dimensions one at a time, to keep or skip each

**Drafting › TOLERANCING**

- `drw_gdt`: Adds a geometrical tolerance frame (ISO 1101) pointing at an edge or a dimension
- `drw_datum_feature`: Adds a datum feature indicator: a triangle on an edge or a dimension, and its letter in a square
- `drw_datum_target`: Puts a datum target (ISO 5459) on an edge or a vertex: a point or a circular area
- `drw_dim_properties`: Changes a dimension's text, tolerance and arrows
- `drw_line_up`: Puts lengths on one line, or one after another at an even distance
- `drw_copy_format`: Gives dimensions the format of another one: decimals, inches, frame, arrows
- `drw_dim_interrupt`: Takes a stretch out of an extension line of a dimension
- `drw_dim_reroute`: Lets a placed dimension measure other edges or points
- `drw_note_properties`: Changes what a placed annotation says: a text, a balloon's number, a roughness symbol, a tolerance frame or datum, the hatching of an area fill

**Drafting › ANNOTATIONS**

- `drw_hole_note`: Writes all a shop needs of a hole at one spot: how many, thread, diameter, fit, depth, counterbore or countersink
- `drw_part_notes`: Takes the notes on the faces of the part into the views that show them: sizes, tolerance frames, datums, surface textures and texts
- `drw_balloon`: Adds a balloon (ISO 6433) pointing at an edge
- `drw_roughness`: Adds a surface texture symbol (ISO 1302) standing on an edge
- `drw_axis_line`: Draws the axis line between the two sides of a cylinder seen side-on
- `drw_center_line`: Draws the centre lines of a circle or arc
- `drw_area_fill`: Hatches or fills a closed area of a view or the sheet, found from a click inside it, or a polygon of corners
- `drw_weld`: Puts a welding symbol (ISO 2553) on the edge of a joint
- `drw_arrow`: Draws a free arrow
- `drw_note_replicate`: Puts a placed text, balloon or symbol on further edges
- `drw_general_roughness`: Puts the surface sign for the whole sheet on it, with the other values in use after it

**Drafting › ANNOTATIONS › Text**

- `drw_text`: Writes a text on the sheet or in a view, with a leader when an edge is clicked first
- `drw_text_leader`: Writes a text on a leader that points at an edge
- `drw_flag_note`: Writes a short note in a flag on a leader

**Drafting › GEOMETRY**

- `drw_line`: Draws a line on the sheet or in a view
- `drw_circle`: Draws a circle on the sheet or in a view
- `drw_arc`: Draws an arc on the sheet or in a view
- `drw_hole_ring`: Draws the circle a ring of holes stands on, with a stroke across it at each hole

**Drafting › TABLES**

- `drw_bom`: Puts the bill of material of a product view on the sheet
- `drw_generate_balloons`: Puts a balloon on every component of a product view, numbered as the bill of material
- `drw_renumber_balloons`: Numbers the balloons of the sheet, or of the picked views, again from 1
- `drw_arrange_balloons`: Puts the balloons of a view in even rows round it so that no two leaders cross
- `drw_table`: Puts a table of texts on the sheet
- `drw_table_file`: Puts a table read from a CSV or tab separated file on the sheet
- `drw_hole_table`: Lists the holes a view shows end on in a table, and tags them in the view
- `drw_point_table`: Lists the coordinates of points of a view in a table
- `drw_bend_table`: Lists the bends of an unfolded view beside it and numbers them at their lines
- `drw_table_properties`: Changes a table: the cells of a typed one; the recapitulation and columns of your own of a bill of material

**Menus**

- `drawing_print`: Shows the active drawing, one page per sheet, or the 3D view on one page, in the program the system shows PDF files with, ready to print
- `drawing_export_pdf`: Writes the active drawing as a PDF file, one page per sheet at its true paper size
- `drawing_export_dxf`: Writes the active sheet of the drawing as a DXF file (AutoCAD release 2000, millimetres)
- `drawing_export_svg`: Writes the active sheet of the drawing as an SVG file, 1 mm to 1 mm
- `export_drawings`: Writes every drawing of a product and of all its parts in one run, as PDF, DXF or both, with a table of what is missing
- `new_drawing`: Makes a new drawing with one sheet and opens it in Drafting
- `drw_new_drawing`: The New Drawing dialog: the standard, paper format and orientation of the new drawing

## Recipe: Drawing with dimensions

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"new_drawing"}
set_field {"key":"f_drw_paper","value":"A3 ISO"}
set_field {"key":"f_drw_title","value":"Flange"}
ok {}
run_command {"command":"drw_front_view"}
set_field {"key":"f_drw_plane","value":"ZX plane"}
set_field {"key":"f_drw_with","value":"From the left and above, isometric"}
set_field {"key":"f_drw_axes","value":true}
set_field {"key":"f_drw_center_marks","value":true}
ok {}
run_command {"command":"drw_generate_dimensions"}
ok {}
save_file {"path":"flange.kdraw"}
export_file {"path":"flange.pdf"}
```

Look at the sheet with `render`. The dimensions come from the sketches and features. Anything that no feature defines,
such as the bolt circle here, you add with `drw_dimension`.

**Picking elements yourself.** Under `drawing`, `get_state` lists the sheets with their views, dimensions, notes and tables:
id, name, scale and the `box` on the sheet, in mm from its lower left corner. You can use the names and ids in
`click_feature`, a selection box, `activate` and `drag`. The lines of a view are called `Edge.1`, `Edge.2` and so on;
`find_subs` with the view finds them and `click_sub` clicks one. A position on the sheet is a `sketch_point`.

```text
run_command {"command":"drw_section_view"}
click_feature {"feature":"Front view"}
sketch_point {"at":[150,180]}
sketch_point {"at":[290,180]}
find_subs {"feature":"Front view","type":"circle","radius":12.5}
run_command {"command":"drw_dimension"}
click_sub {"feature":"Front view","name":"Edge.7"}
sketch_point {"at":[300,240]}
run_command {"command":"drw_text"}
set_field {"key":"f_drw_text","value":"Break sharp edges"}
sketch_point {"at":[40,60]}
drag {"targets":[{"feature":"Front view","by":[0,15]}]}
```

`Edge.7.start`, `.end`, `.middle` and `.center` are points of a line or circle; two points give a distance. Always take
the names from the last answer, because a view renames its lines when it is projected again. If two dimensions show the same
text, use their ids. When you move a view, the views aligned with it move too.
A view with `slanted` (an isometric one) refuses lengths, angles and coordinates, because they are not true on it. Older
dimensions there carry `not_true`: make them again in another view.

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

[Files and exchange](files.md), [Measure](measure.md). More: [the chapter of the guide](../drawings.md).
