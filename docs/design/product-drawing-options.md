# Options of the product and drawing commands

What each command of Assembly Design, Kinematics and Drafting takes, which
options it has, and what is not built. Behaviour is weighed against the usual way; the words, rows
and pictures are our own.

## Rules

- Options cost the simple case no clicks: basic rows first, the rest under
  **More**.
- Rows that say *how* are kept from run to run in the session
  (`kangal-cmd-base/src/commands/kept_rows.rs`); rows that say *which* are not.
- A filter that is out of sight does not act (Clash: closing More lists all).
- An empty box is no error; OK says what is missing.

## How the larger ones work

**Constraints between limits** (`asm_limits.rs`). `Constraint.limits` frees the
value of an Offset or Angle. Update solves with the limited constraints free
(what does not depend on the value, that planes stay parallel, holds), looks
which values are past a limit, holds those at that limit and solves again until
none is new. So a limit never causes a conflict it is not part of.

**Round faces that touch** (`asm_relations.rs`). A Contact with `tangent` sets
the distance between the axes, or an axis and a centre, to the sum or the
difference of the radii: `Relation::LineDistance` in the solver.

**Copies** (`asm_requests::MultiSettings::motions`). One function gives the
motions for the preview, the command and Fast Multi Instantiation. A whole turn
over all is shared by the component and its copies.

**Explosion** (`explode::Way`). In space, in a plane, along a direction, or
stacked: centres that are level go together, the levels open in even steps about
the first fixed component.

**Insert at a Position** (`workspace_bill.rs`). The dialog leaves an
`Insertion`; the workspace places the components when the files come and records
one journal step with the placements, so a replay does not measure again.
Cancelling the file window drops it.

**Bill of material** (`bill.rs`). The workspace gives the open dialog the
structure through the open documents; the rows are a pure function of it.

**Sections** (`hlr/section.rs`). Cut in parallel steps, limited in depth, with
solids left whole and optionally without what lies behind.

**Looks** (`drawing_view_look.rs`, `drawing_dim_look.rs`). The refinements of a
view or a dimension are in one member that is left out while plain.

**Line Up** (`drawing_dim_arrange.rs`). Moves the point a dimension line passes
through, across the line only; the text keeps its place along it. In rows round the
view (`drawing_dim_arrange::tidy`) puts all lengths of a view, or those clicked, where
generated dimensions would go (`drawing_generate::Layout`): short ones inside, none over
a text, the frame or another view. One that finds no room stays, and the note counts it.

## Assembly Design

| Command | Takes | Options | Ours, better: keep |
|---|---|---|---|
| new_product, asm_new_component, asm_new_product, asm_new_part | the product, selected before or picked after | none | nothing selected waits for the product |
| asm_existing_component | several files | none, at the origin | no dialog |
| asm_insert_at | a vertex, edge, face, axis, or typed | how many, beside each other, gap, fix the first | whole command |
| asm_rename | component | instance name, part number | part number checked as typed |
| asm_manipulation | component, then a line, face or axis | direction, with constraints, clash off / show / stop, step and angle step, snap to faces and axes near by | clash stops the move |
| compass_edit | component | place, axis, step, angle; Apply repeats | typed place, an undo per step |
| compass_reset | – | – |  |
| asm_explode | product or sub-product | depth, 3D / plane / direction, element, stacked, spread, paths | live preview, Cancel puts back; stacked |
| asm_fix | component | in space or relative |  |
| asm_coincidence | axes, planes, points, lines | orientation, swap, update at once | boxes in any order; refusal says why |
| asm_contact | planes, round faces | round faces: one axis / outside / inside, swap, update at once |  |
| asm_offset | two planes, or point and plane | value or formula, limits, orientation, swap, update at once | limits in the constraint itself |
| asm_angle | planes, lines | mode, sector, value or formula, limits, axis, swap |  |
| asm_constraint_edit | constraint | every row above, reconnect |  |
| asm_constraint_toggle, asm_update | constraints / none | – | what fails is named with its residual |
| asm_fix_together | components | list |  |
| asm_quick_constraint | two elements | orientation, update at once | kind shown before OK |
| asm_change_constraint | constraint | new kind |  |
| asm_reuse_pattern | pattern's face, component | constraints too |  |
| asm_multi_instantiation | component; edge, round face or plane | row, grid, around an axis; spacing or overall; turned or upright; reverse; default | grid, round, preview |
| asm_fast_multi_instantiation | component | the defaults |  |
| asm_replace_component | component | all instances | broken constraints are named |
| asm_snap, asm_smart_move | two elements | reverse, gap to a plane; Smart Move: create the constraint | problem shown before OK |
| asm_flexible | instance | – |  |
| asm_clash | all / one / one against all / two | clearance, meant interference, list filter, status, comment, by component, list saved (CSV, XML), kept with the product | progress, cancel, undecided pairs named |
| asm_distance | selections | minimum, band | pairs listed nearest first |
| asm_sectioning | product axis or element | position, several planes, area, DXF | area per component |
| asm_bill | product or sub-product | first level / all levels / totals, order, saved as CSV | follows the product while open |
| asm_analyze_constraints, asm_dof_analysis, asm_dependencies | component | lists, motions drawn |  |
| asm_generate_numbering | product | numbers or letters, keep or replace, first number, prefix |  |
| asm_tree_reorder | product | up, down, sort by name |  |
| asm_part_number_conflict | – | rename, use the one there |  |

## Kinematics

| Command | Takes | Options | Ours, better: keep |
|---|---|---|---|
| kin_mechanism | name | – |  |
| kin_revolute, kin_prismatic, kin_cylindrical, kin_rigid | elements of two parts | command, limits, direction | makes its own constraints |
| kin_gear | two revolute joints | teeth or pitch circles picked, direction |  |
| kin_spherical, kin_planar, kin_universal, kin_screw, kin_rack, kin_cable | see [kinematics.md](kinematics.md) | command, limits | |
| kin_from_constraints | mechanism | the pairs found |  |
| kin_joint_edit | joint | command, limits, direction |  |
| kin_fixed | part | – |  |
| kin_analysis | mechanism | freedoms, joints, what is missing | says what is missing |
| kin_simulation | mechanism | slider, steps, play once, again and again or back and forth, reset, keep position, laws, speed, stop at a clash |  |

## Drafting

| Command | Takes | Options | Ours, better: keep |
|---|---|---|---|
| new_drawing, drw_new_drawing | – | standard, format, orientation | opens at once |
| drw_sheet_setup | sheet | ISO, ANSI and custom paper, projection, scale, frame, title block and its texts | fields bound to the document |
| drw_new_sheet, drw_rename_sheet, drw_delete_sheet, drw_activate_sheet | sheet | – |  |
| drw_sheet_template | DXF file | fields filled, this sheet or all, back to the built-in | the drawing keeps it |
| drw_front_view | plane or face | dress rows, turned by, scale that fits the sheet | starts from any face |
| drw_projection_view, drw_isometric_view, drw_auxiliary_view | view, line | dress rows; auxiliary: square to a line, which it follows |  |
| drw_section_view | line in a view | flip, steps, bends turned into the plane, cut only, depth, parts left whole, hatching, per part | the line follows hole centres |
| drw_detail_view | centre and size | circle, rectangle or drawn outline, scale | the hole keeps it centred |
| drw_view_properties | view | name, scale, hidden lines, tangent edges, axes, marks, threads, label, free or in line, turned, section rows | one dialog for all |
| drw_break_view | view, two clicks per break | several breaks, across or down, gap, line, views in line | a click puts a piece back |
| drw_limit_view | view | half, circle, drawn outline, its edge | dimensions turn into half ones |
| drw_breakout_view | view, outline | outline, circle or half; through the axis or at a depth; several | finds the axis |
| drw_insert_dxf | file | place, scale |  |
| drw_dimension | edges, vertices | orientation, tolerance; More: text before, after and below, half, arrows, decimals, inches, exact or reference | finds the kind from the picks |
| drw_dim_chained, drw_dim_cumulated, drw_dim_stacked | points | as above, distance of the lines |  |
| drw_dim_angle, drw_dim_radius, drw_dim_diameter | edges | as above |  |
| drw_dim_chamfer | edge | four forms |  |
| drw_dim_slope, drw_dim_taper, drw_dim_curve | line; side of a cone; curve | ratio, percent or angle | finds the cone's other side |
| drw_dim_thread | thread | – |  |
| drw_dim_properties | one or many dimensions | every row, a circle by its diameter or radius; only what is changed goes on all | many at once |
| drw_line_up | lengths | on one line or in steps; all in rows round the view | whole command |
| drw_copy_format | dimensions | tolerance too |  |
| drw_gdt | edge or dimension | characteristic, zone, modifiers, datums, all around, second line |  |
| drw_datum_feature, drw_datum_target | edge, vertex | letter, area | next free letter |
| drw_text, drw_text_leader, drw_flag_note | point, edge | height, frame, links to values | values linked by name |
| drw_note_properties | annotation | what it says, height, hatch, second tolerance line |  |
| drw_balloon, drw_generate_balloons, drw_renumber_balloons | edge, view | number |  |
| drw_roughness, drw_weld | edge | all symbol rows, kept |  |
| drw_axis_line, drw_center_line | edges, circle | – |  |
| drw_area_fill | inside an area, or corners | hatch angle and spacing, solid | finds the area |
| drw_line, drw_circle, drw_arc, drw_arrow | points | line type, width, colour |  |
| drw_table | place | rows, columns, header |  |
| drw_table_file | CSV or tab separated file | header | tells the separator |
| drw_table_properties | table | cells, header, lines; recapitulation, own columns |  |
| drw_bom | product view | – | follows the product |
| drw_hole_table | view | – | tags the holes |
| drw_coord_dim | vertex | – |  |
| drw_generate_dimensions, drw_generate_dimensions_step | view | which are made; one at a time |  |

## Settings

Tools > Options ([options.md](options.md)) holds: constraints update at once; paper,
orientation, projection, frame and title block of a new drawing; hidden lines, axes,
centre marks and threads of a new view; the distance of dimensions.

## Not built

- Assembly: cuts and holes through several parts, publications, parts pushed while
  dragging, constraints on reference frames, Contact on cones and tori, filled cuts in
  Sectioning, elements matched by hand in Replace Component.
- Kinematics: constant velocity joints, point or curve on a curve, point on a surface,
  recorded simulations.
- Drafting: detail sheets, print area, breaks along a slanted line, bold and italic
  text, a second leader, table split.
- Settings for: the way a component is created, clash type and clearance, explosion
  type, arrangement of copies; steps and speed of a simulation; drawing standard, scale
  and author; tangent edges, labels and hatching of views; decimals, arrows and text
  height. Most of these windows keep their last values while the program runs.
