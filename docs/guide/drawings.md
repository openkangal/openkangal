# Drawings

A drawing shows a part or product in dimensioned views. The views stay linked to the model.

## Example: a drawing of the flange

Open the flange from [Your first part](start.md).

1. Choose **New Drawing** in the File menu. Select A3 landscape, enter a title and click OK.
2. Click **Front View**. Set the plane of the document to **ZX plane** and Other views to **From the left and
   above, isometric**. Tick **Axis lines** and **Centre marks**, then click OK. Four views appear on the sheet.
3. Click **Generate Dimensions**, then OK. The dimensions of your sketches and features appear in the views
   that show them best.
4. The bolt circle has no dimension of its own, so add one. Click **Dimensions**, then the centres of two
   opposite holes, then the place where the dimension should go.
5. Drag any dimension that is badly placed. To add a tolerance, use **Dimension Properties**. A fit can be
   chosen by what it is for, and the play it gives is shown. **Line Up** puts all lengths of a view in rows.
6. Choose **Export PDF...** in the File menu. For only some sheets, in black and white, or a file for each sheet, use
   **PDF of Sheets** in the ribbon.

## Which view to use

| You want to show | Use |
|---|---|
| The outside from another side | Projection View |
| The inside | Section View. Click the two ends of the cutting line in a view |
| A small detail, enlarged | Detail View |
| A face at an angle | Auxiliary View |
| A long part, shortened | Broken View |
| The inside of one area only | Broken-out Section |

## Drawings of products

**Bill of Material** places a parts list on the sheet. **Generate Balloons** numbers the parts to match it.
Both show the numbers from **Generate Numbering** in the product, or the place in the list if there are none.

In **Table Properties** you choose the columns, for example `Number, Part Number = Name : 40, Material, Mass`, the order,
all levels or only the first, and how many rows fit before the list continues beside itself. Any property of the parts can
be a column. Click **Update** after the product has changed.

## Troubleshooting

| Problem | What to do |
|---|---|
| The drawing shows an old version of the part | Click **Update** |
| A generated dimension is missing | Its edges are hidden in every view. Add a view, or turn on hidden lines |
| An isometric view refuses a length | Lengths and angles are not true on it. Dimension in a front, projection or auxiliary view |
| A dimension has lost its edge | The edge no longer exists in the model. **Re-route Dimension** attaches it to another one |
| Views overlap | Drag them apart. A view stays aligned with its parent; you can release it in View Properties |

## Limits

Generated dimensions are a starting point, not a finished drawing. Check them and add whatever the workshop
needs. The text in the title block is what you enter; the mass comes from the part.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Drafting › VIEWS**

| Command | What it does |
|---|---|
| [Front View](../TOOLS.md#front-view-drw_front_view) `drw_front_view` | Makes the first view of a part or product, on a plane or planar face of it. |
| [Projection View](../TOOLS.md#projection-view-drw_projection_view) `drw_projection_view` | Projects a view from another, lined up with it. |
| [Section View](../TOOLS.md#section-view-drw_section_view) `drw_section_view` | Cuts the part along a line in a view and shows the cut, hatched. |
| [Detail View](../TOOLS.md#detail-view-drw_detail_view) `drw_detail_view` | Shows the part of a view inside a circle, enlarged. |
| [Isometric View](../TOOLS.md#isometric-view-drw_isometric_view) `drw_isometric_view` | Makes a picture of the part from one of its eight corners, whole or with a quarter cut away. |
| [Unfolded View](../TOOLS.md#unfolded-view-drw_unfolded_view) `drw_unfolded_view` | Puts the flat pattern of a sheet metal part on the sheet, with its bend lines. |
| [Auxiliary View](../TOOLS.md#auxiliary-view-drw_auxiliary_view) `drw_auxiliary_view` | Looks at a view perpendicular to a line in it. |
| [Broken View](../TOOLS.md#broken-view-drw_break_view) `drw_break_view` | Takes stretches out of a view of a long part, so it fits the sheet at a readable scale. |
| [Limit View](../TOOLS.md#limit-view-drw_limit_view) `drw_limit_view` | Shows only a part of a view: a half, what is inside a circle or inside a drawn outline. |
| [Broken-out Section](../TOOLS.md#broken-out-section-drw_breakout_view) `drw_breakout_view` | Cuts a part open inside an outline of a view, down to an axis or a depth. |
| [Line of an Edge](../TOOLS.md#line-of-an-edge-drw_edge_line) `drw_edge_line` | Leaves single edges of a view out, or draws them thin, dashed or with two dots. |
| [View Properties](../TOOLS.md#view-properties-drw_view_properties) `drw_view_properties` | Changes a view's name, scale, letter, cut line and what it shows: hidden lines, axis lines, centre marks, threads, the parts of a product. |
| [View to Sheet](../TOOLS.md#view-to-sheet-drw_view_to_sheet) `drw_view_to_sheet` | Puts a view, or a copy of it, on another sheet with its dimensions, notes and tables. |

**Drafting › SHEETS**

| Command | What it does |
|---|---|
| [New Sheet](../TOOLS.md#new-sheet-drw_new_sheet) `drw_new_sheet` | Adds a sheet like the active one and makes it active. |
| [Copy Sheet](../TOOLS.md#copy-sheet-drw_copy_sheet) `drw_copy_sheet` | Copies a sheet with its views, dimensions, notes and tables. |
| [Sheet Setup](../TOOLS.md#sheet-setup-drw_sheet_setup) `drw_sheet_setup` | Changes the paper format, orientation, projection method and scale of the active sheet. |
| [Drawing Style](../TOOLS.md#drawing-style-drw_style) `drw_style` | Sets how wide lines and how high letters are on all sheets of the drawing. |
| [Notes of the Block](../TOOLS.md#notes-of-the-block-drw_sheet_notes) `drw_sheet_notes` | Writes what holds for the whole drawing on the title block: general tolerance, edges, surface, units, copyright. |
| [List of Changes](../TOOLS.md#list-of-changes-drw_changes) `drw_changes` | Keeps the list of changes above the title block, with zones and flags. |
| [Rename Sheet](../TOOLS.md#rename-sheet-drw_rename_sheet) `drw_rename_sheet` | Renames a sheet. |
| [Delete Sheet](../TOOLS.md#delete-sheet-drw_delete_sheet) `drw_delete_sheet` | Deletes a sheet and its views. |
| [Activate Sheet](../TOOLS.md#activate-sheet-drw_activate_sheet) `drw_activate_sheet` | Makes a sheet the active one: the one shown and the one new views go on. |
| [Move Sheet](../TOOLS.md#move-sheet-drw_move_sheet) `drw_move_sheet` | Gives a sheet another place among the sheets. |
| [Insert DXF](../TOOLS.md#insert-dxf-drw_insert_dxf) `drw_insert_dxf` | Inserts a DXF drawing into the active sheet as a 2D block. |
| [Title Block from File](../TOOLS.md#title-block-from-file-drw_sheet_template) `drw_sheet_template` | Takes the title block, or the whole frame, from a DXF file and fills its fields. |
| [PDF of Sheets](../TOOLS.md#pdf-of-sheets-drw_export_pdf) `drw_export_pdf` | Writes chosen sheets of the drawing as PDF, in colour or in black, in one file or one for each sheet. |

**Drafting › DIMENSIONS**

| Command | What it does |
|---|---|
| [Dimensions](../TOOLS.md#dimensions-drw_dimension) `drw_dimension` | Dimensions what you click: a line's length, a circle's diameter, an arc's radius, the distance or the angle between two edges. |
| [Chained Dimensions](../TOOLS.md#chained-dimensions-drw_dim_chained) `drw_dim_chained` | Chains dimensions between neighbouring points on one line. |
| [Cumulated Dimensions](../TOOLS.md#cumulated-dimensions-drw_dim_cumulated) `drw_dim_cumulated` | Dimensions every point from the first on one line, with running values. |
| [Stacked Dimensions](../TOOLS.md#stacked-dimensions-drw_dim_stacked) `drw_dim_stacked` | Dimensions every point from the first, each on its own line. |
| [Angle Dimension](../TOOLS.md#angle-dimension-drw_dim_angle) `drw_dim_angle` | Dimensions the angle between two lines. |
| [Radius Dimension](../TOOLS.md#radius-dimension-drw_dim_radius) `drw_dim_radius` | Dimensions the radius of a circle or arc. |
| [Diameter Dimension](../TOOLS.md#diameter-dimension-drw_dim_diameter) `drw_dim_diameter` | Dimensions the diameter of a circle or arc, or of a cylinder seen side-on. |
| [Check Dimensions](../TOOLS.md#check-dimensions-drw_check_dimensions) `drw_check_dimensions` | Lists what has no size, what has two, typed values that hide the true ones, and what changed since somebody last looked. |

**Drafting › DIMENSIONS › More Dimensions**

| Command | What it does |
|---|---|
| [Chamfer Dimension](../TOOLS.md#chamfer-dimension-drw_dim_chamfer) `drw_dim_chamfer` | Dimensions a chamfer as length x angle. |
| [Thread Dimension](../TOOLS.md#thread-dimension-drw_dim_thread) `drw_dim_thread` | Dimensions a cosmetic thread with its designation: M8, or M8x1 for a fine pitch. |
| [Coordinate Dimension](../TOOLS.md#coordinate-dimension-drw_coord_dim) `drw_coord_dim` | Writes the coordinates of a vertex in its view. |
| [Slope Dimension](../TOOLS.md#slope-dimension-drw_dim_slope) `drw_dim_slope` | Dimensions how much a line rises, as a ratio, in percent or as an angle, with the slope symbol. |
| [Taper Dimension](../TOOLS.md#taper-dimension-drw_dim_taper) `drw_dim_taper` | Dimensions the taper of a cone: the change of its diameter over its length. |
| [Curve Length](../TOOLS.md#curve-length-drw_dim_curve) `drw_dim_curve` | Dimensions the length of an arc or a curve along it. |

**Drafting › DIMENSIONS › Dimension Generation**

| Command | What it does |
|---|---|
| [Generate Dimensions](../TOOLS.md#generate-dimensions-drw_generate_dimensions) `drw_generate_dimensions` | Puts the 3D dimensions of a part or product on its views: the dimensional constraints of sketches, the values of features, the offsets and angles of a product. |
| [Generate Dimensions Step by Step](../TOOLS.md#generate-dimensions-step-by-step-drw_generate_dimensions_step) `drw_generate_dimensions_step` | Generates the part's dimensions one at a time, to keep or skip each. |

**Drafting › TOLERANCING**

| Command | What it does |
|---|---|
| [Geometrical Tolerance](../TOOLS.md#geometrical-tolerance-drw_gdt) `drw_gdt` | Adds a geometrical tolerance frame (ISO 1101) pointing at an edge or a dimension. |
| [Datum Feature](../TOOLS.md#datum-feature-drw_datum_feature) `drw_datum_feature` | Adds a datum feature indicator: a triangle on an edge or a dimension, and its letter in a square. |
| [Datum Target](../TOOLS.md#datum-target-drw_datum_target) `drw_datum_target` | Puts a datum target (ISO 5459) on an edge or a vertex: a point or a circular area. |
| [Dimension Properties](../TOOLS.md#dimension-properties-drw_dim_properties) `drw_dim_properties` | Changes a dimension's text, tolerance and arrows. |
| [Line Up](../TOOLS.md#line-up-drw_line_up) `drw_line_up` | Puts lengths on one line, or one after another at an even distance. |
| [Copy Format](../TOOLS.md#copy-format-drw_copy_format) `drw_copy_format` | Gives dimensions the format of another one: decimals, inches, frame, arrows. |
| [Interrupt Extension Line](../TOOLS.md#interrupt-extension-line-drw_dim_interrupt) `drw_dim_interrupt` | Takes a stretch out of an extension line of a dimension. |
| [Re-route Dimension](../TOOLS.md#re-route-dimension-drw_dim_reroute) `drw_dim_reroute` | Lets a placed dimension measure other edges or points. |
| [Annotation Properties](../TOOLS.md#annotation-properties-drw_note_properties) `drw_note_properties` | Changes what a placed annotation says: a text, a balloon's number, a roughness symbol, a tolerance frame or datum, the hatching of an area fill. |

**Drafting › ANNOTATIONS**

| Command | What it does |
|---|---|
| [Hole Note](../TOOLS.md#hole-note-drw_hole_note) `drw_hole_note` | Writes all a shop needs of a hole at one spot: how many, thread, diameter, fit, depth, counterbore or countersink. |
| [Notes of the Part](../TOOLS.md#notes-of-the-part-drw_part_notes) `drw_part_notes` | Takes the notes on the faces of the part into the views that show them: sizes, tolerance frames, datums, surface textures and texts. |
| [Balloon](../TOOLS.md#balloon-drw_balloon) `drw_balloon` | Adds a balloon (ISO 6433) pointing at an edge. |
| [Roughness Symbol](../TOOLS.md#roughness-symbol-drw_roughness) `drw_roughness` | Adds a surface texture symbol (ISO 1302) standing on an edge. |
| [Axis Line](../TOOLS.md#axis-line-drw_axis_line) `drw_axis_line` | Draws the axis line between the two sides of a cylinder seen side-on. |
| [Center Line](../TOOLS.md#center-line-drw_center_line) `drw_center_line` | Draws the centre lines of a circle or arc. |
| [Area Fill](../TOOLS.md#area-fill-drw_area_fill) `drw_area_fill` | Hatches or fills a closed area of a view or the sheet, found from a click inside it, or a polygon of corners. |
| [Welding Symbol](../TOOLS.md#welding-symbol-drw_weld) `drw_weld` | Puts a welding symbol (ISO 2553) on the edge of a joint. |
| [Arrow](../TOOLS.md#arrow-drw_arrow) `drw_arrow` | Draws a free arrow. |
| [Replicate Note](../TOOLS.md#replicate-note-drw_note_replicate) `drw_note_replicate` | Puts a placed text, balloon or symbol on further edges. |
| [General Roughness](../TOOLS.md#general-roughness-drw_general_roughness) `drw_general_roughness` | Puts the surface sign for the whole sheet on it, with the other values in use after it. |

**Drafting › ANNOTATIONS › Text**

| Command | What it does |
|---|---|
| [Text](../TOOLS.md#text-drw_text) `drw_text` | Writes a text on the sheet or in a view, with a leader when an edge is clicked first. |
| [Text with Leader](../TOOLS.md#text-with-leader-drw_text_leader) `drw_text_leader` | Writes a text on a leader that points at an edge. |
| [Flag Note with Leader](../TOOLS.md#flag-note-with-leader-drw_flag_note) `drw_flag_note` | Writes a short note in a flag on a leader. |

**Drafting › GEOMETRY**

| Command | What it does |
|---|---|
| [Line](../TOOLS.md#line-drw_line) `drw_line` | Draws a line on the sheet or in a view. |
| [Circle](../TOOLS.md#circle-drw_circle) `drw_circle` | Draws a circle on the sheet or in a view. |
| [Arc](../TOOLS.md#arc-drw_arc) `drw_arc` | Draws an arc on the sheet or in a view. |
| [Ring of Holes](../TOOLS.md#ring-of-holes-drw_hole_ring) `drw_hole_ring` | Draws the circle a ring of holes stands on, with a stroke across it at each hole. |

**Drafting › TABLES**

| Command | What it does |
|---|---|
| [Bill of Material](../TOOLS.md#bill-of-material-drw_bom) `drw_bom` | Puts the bill of material of a product view on the sheet. |
| [Generate Balloons](../TOOLS.md#generate-balloons-drw_generate_balloons) `drw_generate_balloons` | Puts a balloon on every component of a product view, numbered as the bill of material. |
| [Renumber Balloons](../TOOLS.md#renumber-balloons-drw_renumber_balloons) `drw_renumber_balloons` | Numbers the balloons of the sheet, or of the picked views, again from 1. |
| [Arrange Balloons](../TOOLS.md#arrange-balloons-drw_arrange_balloons) `drw_arrange_balloons` | Puts the balloons of a view in even rows round it so that no two leaders cross. |
| [Table](../TOOLS.md#table-drw_table) `drw_table` | Puts a table of texts on the sheet. |
| [Table from File](../TOOLS.md#table-from-file-drw_table_file) `drw_table_file` | Puts a table read from a CSV or tab separated file on the sheet. |
| [Hole Table](../TOOLS.md#hole-table-drw_hole_table) `drw_hole_table` | Lists the holes a view shows end on in a table, and tags them in the view. |
| [Point Table](../TOOLS.md#point-table-drw_point_table) `drw_point_table` | Lists the coordinates of points of a view in a table. |
| [Table of Bends](../TOOLS.md#table-of-bends-drw_bend_table) `drw_bend_table` | Lists the bends of an unfolded view beside it and numbers them at their lines. |
| [Table Properties](../TOOLS.md#table-properties-drw_table_properties) `drw_table_properties` | Changes a table: the cells of a typed one; the recapitulation and columns of your own of a bill of material. |

**Menus**

| Command | What it does |
|---|---|
| [Print](../TOOLS.md#print-drawing_print) `drawing_print` | Shows the active drawing, one page per sheet, or the 3D view on one page, in the program the system shows PDF files with, ready to print. |
| [Export PDF](../TOOLS.md#export-pdf-drawing_export_pdf) `drawing_export_pdf` | Writes the active drawing as a PDF file, one page per sheet at its true paper size. |
| [Export DXF](../TOOLS.md#export-dxf-drawing_export_dxf) `drawing_export_dxf` | Writes the active sheet of the drawing as a DXF file (AutoCAD release 2000, millimetres). |
| [Export SVG](../TOOLS.md#export-svg-drawing_export_svg) `drawing_export_svg` | Writes the active sheet of the drawing as an SVG file, 1 mm to 1 mm. |
| [All Drawings](../TOOLS.md#all-drawings-export_drawings) `export_drawings` | Writes every drawing of a product and of all its parts in one run, as PDF, DXF or both, with a table of what is missing. |
| [New Drawing](../TOOLS.md#new-drawing-new_drawing) `new_drawing` | Makes a new drawing with one sheet and opens it in Drafting. |
| [New Drawing](../TOOLS.md#new-drawing-drw_new_drawing) `drw_new_drawing` | The New Drawing dialog: the standard, paper format and orientation of the new drawing. |

<!-- commands: end -->
