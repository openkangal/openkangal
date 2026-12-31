# Options of the general tools, sheet metal and Generative Texture

What each command takes and offers, and what it does not have yet. The general table covers what every workbench has: measuring, inertia,
export and import, properties, parameters, update, tree operations and file
management. Settings and units, view and display, the interface, and selection
belong to [application-breadth.md](application-breadth.md); their commands are
listed here with a pointer only.

## Rules for the options

- The simple case needs no more clicks than before. New rows stand under
  **More**, a section that is closed when a dialog opens
  (`command::{MORE, more_heading, split_more}`); a command puts the heading
  `f_more` into its rows and what follows is shown there. Tests and agents see
  every row. The rule for all commands is in [options.md](options.md), "More".
- A default leaves existing documents and habits as they were.
- An empty box is no error; a combination that cannot be built says why.
- What is easier here than elsewhere stays the default.

## Measuring

- **Center** and **Middle of the edge** beside Any geometry and Any geometry,
  infinite. The centre of a round face is on its axis beside the middle of the
  face, of another face its centre of area, of a body its centre of gravity. An
  edge's middle is by its length, not by its parameter.
- **Maximum distance.** On planes, cylinders, cones and extrusions the farthest
  point is on the boundary: along a straight ruling a convex function is
  greatest at an end. Other faces add the corners of a fine tessellation, and
  the value is marked as numeric. The search starts from the farthest pair of
  many points and moves each end in turn; it can in principle stop at a local
  greatest on wavy curves.
- **Size along the axes** comes from the faces and edges themselves
  ([kernel.md](kernel.md), "Extents"), so a ball is as wide as its diameter.
- **Whole bodies** in Measure Between: the distance of the nearest faces, with a
  note when one lies inside the other. A body that was selected before the
  command is not taken (a pad just made would fill the first box).
- **Values in axis system**: coordinates, directions, components and sizes in
  the axes of an axis system.
- **Size along X, Y, Z** in Measure Item.
- A **kept measure** stores the modes, the kind of distance and the axis system,
  and shows them when opened again.

## Inertia

Several bodies or components together (off by default: a pick takes the
place of the one before), another density for everything measured, and the values
about a point (matrix), an axis (moment, radius of gyration, distance of the
centre of gravity) or an axis system (centre and matrix in its axes).

## Export

Named qualities that set both tolerances, several bodies, unit and scale
of the numbers, standing on the ground at the origin, Y axis up, hidden bodies,
and the settings of the last file as the start of the next. The first pick in
the dialog takes the place of a body selected before; the next ones add to it.
Agents always start from the defaults. A 3MF names its unit, so it stays in
millimetres.

## Files

Send To Directory can write **one packed file** (ZIP) with the document and
all it links to, the links pointing to each other inside. It works where the
program cannot write into a folder, as in a browser. The order of clicks is the
same as for a folder.

## Parameters

Smallest and greatest value and a list of allowed values for
a user parameter, a comment, the order in the tree, a formula at rest. Setting
limits moves the present value to the nearest one allowed instead of refusing
them. A typed value outside is refused in words; a formula, table or rule that
gives one is an error of what drives it.

## Sheet metal

- **Limits** of Wall On Edge and of the flanges, hems and tear drops: a distance
  from each end of the edge, so that a tab stands on a part of it. The bend
  strip is cut off the support only there; the relief at a limited end is the
  part's, none, square or half round. Without a relief the sheet is slit along
  the end of the bend; a point on the slit lies on both of its sides when flat.
- **Bend Relief** of the part: the ends of new limited bends get none, a square
  or a half round relief of the lengths L1 and L2 of the parameters.
- **Own K factor** of a wall, flange or bend beside its own radius. Below it stands which
  factor the bends get and who decided it ([sheetmetal-core.md](sheetmetal-core.md), 2).
- **Bend line** of Bend From Flat: the sketched line is the middle of the bend
  or the line where it begins on the fixed or on the moving side.

### Flat pattern as DXF

A command of its own, `sm_flat_dxf`: two clicks for a part with one sheet metal
body (the command, OK), without unfolding first. The outline is written as
lines, arcs and circles, not as a polygon; bend lines are the middles of the
bends, on one layer for bends up and one for bends down; notes give direction,
angle and radius. Features after the last sheet metal feature are not in the
flat pattern: the dialog names them, so that no hole goes missing unseen.

## Generative Texture

Three more cell kinds of a TPMS fill (I-WP, Neovius, F-RD),
and for every fill the **placement of the cells**: turned about the three axes
and shifted. Grading stays in the part: a graded value is read at the place in
the part, whatever way the cells are turned.

## Clicks

Counted from the ribbon to the result, for the usual case.

| Command | Usual case | Clicks |
|---|---|---|
| measure_between | distance of two faces | 3 |
| measure_item | size of a hole | 2 |
| measure_inertia | whole part | 1 |
| export | whole part as STL, with the last settings | 2 |
| formula | new value of a parameter | 4 |
| sm_wall_on_edge, sm_flange | one edge, part's values | 3 |
| sm_bend_from_flat | one sketch | 3 |
| gt_tpms_fill | one body, gyroid | 3 |
| send_to_directory | folder of the document | 2 |
| sm_flat_dxf | flat blank to the cutter | 2 |

## Table: general commands

"Again": what a double-click or a second start gives. A dash: nothing to add.

### Measuring, exchange, properties, parameters, update

| Command | Takes | Options now | Defaults, memory | Again | Beyond the usual | Not built |
|---|---|---|---|---|---|---|
| measure_between | vertices, edges, faces, planes, sketch elements, axis systems, whole bodies; before or after | 4 modes per box, minimum / maximum, axis system, keep | Any, minimum; modes remembered | kept one opens with all options | boxes open at once, live readings, M switches item and between, labels stay in the view | chain of measures end to end; geometry from a result, as a point or line; reading as a formula input; picked place on a face |
| measure_item | any of these | axis system, keep | part's axes | as above | as above | thickness at a picked place; choice of readings shown in the view; arc by three points |
| measure_inertia | nothing (all shown), bodies, components | several, density, about point / axis / axis system | materials' densities | opens fresh | whole part without a pick, axes drawn | keep in the tree; area moments of a face or section; write to a text file; about an axis in a product |
| export | whole part or bodies | format, quality, tolerances, unit, scale, ground, Y up, hidden | last file's settings | opens fresh | triangle count before writing, no save needed, works in a browser | one file per body; faces or a surface only; STEP names and header fields |
| drawing_export_pdf | active drawing | none | all sheets | - | text stays text | chosen sheets, black and white |
| drawing_export_dxf | active sheet | none | 1:1 | - | layers by line type | version, chosen views, text as lines |
| export_drawings | the drawings of a product | which, PDF, DXF | all, PDF | - | a table of what is missing | choice of folder |
| drawing_export_svg | active sheet | none | 1:1 | - | text stays text | chosen views |
| import | STEP, IGES, STL file | file dialog; unit for a mesh in the next dialog | - | - | several formats by one entry; a report of what was not read | chosen bodies of a STEP; surfaces that are no solid; DXF into a sketch |
| mesh_import | STL file | unit | mm | opens with the unit | closed or open, triangles and size shown at once | scale, turn Y up to Z up; decimate, repair |
| replace_solid | imported solid | new file with one solid | - | - | name and place in the tree stay | list of lost names before OK |
| properties | document | part number, description, definition, own keys, material | - | same dialog | own keys, material button in place | value lists for own keys |
| apply_material | part or body | family, material | whole part | shows the present | colour and density in one | copy to several bodies at once |
| material_new | - | name, family, density, elastic values, strength, colour | - | changes or removes own ones | - | start from a material of the library |
| formula | every parameter | name and kind filter, value, formula, limits, list, comment, order, active | filters empty; opens on the one double-clicked | same dialog | a formula in any value cell, no need for this dialog | import / export as text; groups; lengths of kinds area, volume, mass; text and yes / no parameters |
| know_design_table | parameters, CSV or tab separated file | text or file, associate, create parameters, row filter, synchronise, export | - | same dialog | table lives in the part, no other program needed | sort by column; preview of a row before choosing |
| know_rule | parameters | text, insert parameter, on / off | empty body | same dialog | checked while typed | messages from a rule; switching features on and off |
| know_check | parameters | condition, kind, message, on / off | warning | same dialog | state in the tree | list of all failed checks |
| update_diagnosis | failed features | per feature: redefine, deactivate, isolate, delete | first failure | - | reason in words; never opens over a running tool | - |
| update | - | none | whole part | - | automatic by default, stoppable | update of one body only |

### Tree operations

| Command | Takes | Options now | Defaults | Again | Beyond the usual | Not built |
|---|---|---|---|---|---|---|
| reorder | feature, place after | - | selected feature | - | refused places say why | several at once |
| deactivate, activate | features | children, parents, all | with children | - | several at once | - |
| parents_children | feature | - | - | - | - | whole graph instead of one step |
| delete | anything | children too | - | - | undo | - |
| cut, copy, paste | features, bodies, sketches | - | same place | - | between documents | - |
| paste_special | copied body | as is, with link, as result; target | as result | - | - | - |
| rename | a feature | name | - | - | keyboard goes straight into the name | rename many by a pattern |
| object_properties | features, bodies | name, colour, transparency, lines | present values | same | several at once | in the view and display block |
| hide_show, swap_visible_space | anything | - | - | - | one key | see application-breadth.md |

### Files

| Command | Takes | Options now | Defaults | Again | Beyond the usual | Not built |
|---|---|---|---|---|---|---|
| new | - | part, product, drawing, analysis | part | - | one click | start from a template |
| open | file | every format read | - | - | foreign files open directly | open read only |
| save, save_as | document | type in Save As | present name | - | saves in a browser too | - |
| save_as_new | document | new identity | - | - | - | - |
| new_from | file | - | - | - | - | - |
| save_all | open documents | - | changed ones | - | says what was written | - |
| save_management | open documents | action, name, folder, propagate | what Save All would do | - | states before writing | - |
| send_to_directory | document with links | folder or one packed file, new names, missing ones counted | all links, a folder | - | the open documents stay as they are | - |
| desk | links of open documents | find, replace, open | - | - | broken links marked | - |
| links | links of the document | replace, open, synchronise | - | - | - | - |
| close, window_next, window_previous, exit | - | ask to save | - | - | recovery copies | - |
| undo, redo | - | steps listed | - | - | everywhere, also in dialogs | - |
| vault_new, vault_open | folder | rule | - | - | plain files, no server | - |
| vault_save | documents | with links, folder, comment | with links | - | - | - |
| vault_open_item | item | revision, iteration | latest by the rule | - | - | search by property |
| vault_check_out, vault_check_in, vault_undo_check_out | item | comment, keep out | - | - | - | - |
| vault_promote, vault_demote, vault_revise | item | comment | next state | - | release by a person only | - |
| vault_where_used, vault_impact | item | - | all levels | - | - | export of the list |
| vault_history, vault_compare | item | two iterations | last two | - | differences by feature; the paper of a released drawing | - |

### Commands described in application-breadth.md

fit_all, normal_view, view_iso, view_front, view_back, view_left, view_right,
view_top, view_bottom, zoom_area, reframe_on, center_graph, view_shading,
view_shading_edges, view_hidden_edges, view_wireframe, view_shading_material,
view_perspective, view_parallel, view_specifications, view_origin_axes,
view_zebra, view_curvature_comb, trap_rectangle, trap_intersecting,
filter_point, filter_curve, filter_surface, filter_volume, filter_feature,
filter_geometry, options, shortcuts.

about, report_problem, save_bug_report, journal_save, journal_run take nothing or one file and have nothing to choose.

## Table: sheet metal

| Command | Takes | Options now | Defaults | Again | Beyond the usual | Not built |
|---|---|---|---|---|---|---|
| sm_parameters | - | thickness, radius, smallest radius, K by rule or value, bend relief, L1 and L2, corner relief | - | same dialog | bends follow a change at once | standards from a file; hole standards |
| sm_wall | closed sketch | on one face or in the middle, invert | on one face | same | holes in the sketch | further walls on their own sketch |
| sm_wall_on_edge | edges | height and its kind, angle, clearance, invert, radius, limits, relief, K | part's | same | several edges at once | sketched profile; up to a plane; own corner relief |
| sm_flange, sm_hem, sm_tear_drop | edges | length and its kind, angle, reverse, radius, limits, relief, K | part's | same | several edges at once | all free edges of a wall by one pick; limits exchanged |
| sm_cutout | sketch | none: through, normal to the wall | - | same | several areas at once, over bends, drawn in the flat | depth, one direction only, chosen walls |
| sm_corners | - or edges | all by rule or picked, round or cut, second length, inner ones, openings, skip short edges, take what fits | all outer ones, by the thickness | same | a rule that new corners join | corners beside an arc |
| sm_stamp | sketch | seven forms, punch of the shop, sizes, turn, side, both radii, corner radius, gap | plain sizes by the thickness | same | several places at once, along a line, over an outline; copied by patterns | a punch given by a body; a dent across a bend |
| sm_mark | sketch | lines or areas, depth, width, text with height and turn, other face | only drawn | same | lines and text at once | letters in the solid from typed text |
| sm_rolled | sketch | tube or cone, whose diameter, other diameter, length both ways, slit, seam, ends of a cone, straight ends | closed tube, outer diameter | same | tubes take openings and walls like any sheet | slanted cones; branches and elbows |
| sm_transition | two sketches | folded or rolled, pieces in a quarter, radius, seam | folded, 4 in a quarter | same | fold angles in the flat pattern | two halves; collars at the ends |
| sm_from_solid | - or face and edges | base face, edges to open, radius, gap | largest face, longest edges bent | same | says how many edges are bent and opened, names every face that does not fit | slits across a wall; holes as features |
| sm_outline | sketch | - | - | same | - | - |
| sm_bend_from_flat | sketch lines | angle, reverse, side, radius, bend line, K | part's | same | several lines at once | - |
| sm_flat_dxf | body | bend lines, notes, seen from the other side | the only sheet metal body, lines and notes on | - | flat size before writing, names what is not flat | several bodies at once; own layer names |
| sm_fold_unfold | - | - | - | switches | one click, tools work in both | both views side by side |

Tools a sheet metal user would miss: hole and pattern on a
wall (they work through Part Design), stand-alone Bend between two walls,
stamps: flanged hole, louver, bead, bridge, stiffening rib, extrusion
and rolled wall, hopper, recognising a solid as sheet metal, corner
and chamfer of outline corners, check of overlap in the flat.

## Table: Generative Texture and the block editor

| Command | Takes | Options now | Defaults | Again | Beyond the usual | Not built |
|---|---|---|---|---|---|---|
| gt_tpms_fill | body | 6 kinds, cell, wall, skin, grading, faces, direction, sleeve, placement, expression | gyroid 10 / 1 / 2 | same | live preview, grading by picks | network instead of sheet; cells of unequal sides |
| gt_lattice_fill | body | kinds, cell, radius, balls, skin, grading, placement | cubic | same | as above | own unit cell |
| gt_voronoi_fill | body or result | cell, wall, seed, skin, keep solid, placement | - | same | same seed, same cells | cells by points of a sketch |
| gt_shell_field | body or result | shell or offset, thickness, preview cell, expression | shell | same | works where Shell refuses | openings by faces |
| gt_field_boolean | two bodies | operation, blend radius | union | same | rounded joint in one step | - |
| gt_surface_texture | faces, or the whole body | seven patterns, mapping, depth, cell, size ratio, border falloff | all faces | same | a whole number of cells round a cylinder | up to the next wall |
| gt_image_texture | faces, PNG | mapping, depth, image width, falloff | - | same | - | black and white exchanged, place and turn of the picture |
| gt_graph | body | expression | - | same | any field, by text or blocks | - |
| gt_convert_mesh | result | tolerance, method | from the thinnest wall | same | checked closed, deviation shown | - |
| gt_convert_solid | result | tolerance, face budget, exact faces | - | same | the faces of the part stay exact | - |
| gt_bake | result | none | - | - | - | - |
| artisan_create | - | blocks | - | opens the editor | the block editor itself | more nodes, options of the editor |

## Not built

- A kept measure's reading as an input of formulas: measures are taken after the
  update, so this needs a place for them in the order of the update.
- Features after the sheet (holes) in the flat pattern.
- Switching features on and off by a rule.
- Surfaces that are no solid on import.
- Thickness at a picked place.
