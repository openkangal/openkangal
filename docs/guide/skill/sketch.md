<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Sketch

Profiles from lines, arcs, splines and text, held by dimensions and constraints.

**Begin.** In a part: run_command sketch, then click a plane or a flat face. Finish with exit_sketch.

**Tools.** `tool_sets {"on": "sketch"}` lists those that are not in the first set.

**Limits.**

- A sketch lies on a plane or a flat face; a curved face needs a plane that touches it.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › SKETCH**

- `sketch`: Creates a sketch on a plane or a planar face and opens it in the Sketcher
- `positioned_sketch`: Creates a sketch whose origin and H / V axes you choose and opens it in the Sketcher

**Part Design › INSPECT**

- `analyse_sketch`: Opens a sketch of the part and lists its profiles and problems, as Sketch Analysis in the Sketcher

**Sketcher › CREATE**

- `profile`: Draws a chain of lines and arcs in one go, each segment starting where the last one ended
- `line`: Draws a line between two points
- `line_bitangent`: Draws a line tangent to two circles, arcs or ellipses, from one tangency point to the other
- `line_normal`: Draws a line from a point to a curve, normal to the curve where it lands
- `line_infinite`: Draws an infinite line: horizontal, vertical, or through two points
- `line_bisecting`: Draws the infinite line that halves the angle between two lines
- `parallelogram_centered`: Draws a parallelogram centred on the crossing of two lines, with its sides parallel to them
- `circle_coordinates`: Draws a circle from the typed coordinates of its centre and its radius
- `circle_tritangent`: Draws a circle tangent to three elements: lines, circles, arcs or ellipses
- `spline`: Draws a smooth curve through the points you click (an interpolating cubic spline)
- `sketch_connect`: Joins the ends of two curves with an arc or a spline
- `points_on_curve`: Places points at equal steps along a curve of the sketch, where it crosses another or where it is nearest to a point
- `axis`: Draws the axis of the sketch (a dash-dot line, for revolutions and symmetry)
- `sketch_text`: Turns a line of text into closed outlines to pad, pocket or engrave
- `sketch_insert_file`: Reads the outlines of a DXF or SVG file into the sketch as lines, arcs, circles, ellipses and splines
- `sketch_table_curve`: Draws a curve through the points of a table in the sketch and keeps it tied to the table
- `sketch_formula_curve`: Draws a curve from two formulas of t, one for H and one for V, as a spline within an allowed error
- `sketch_cam`: Draws the outline of a cam from a table of how far its follower is lifted over a turn

**Sketcher › CREATE › Rectangles**

- `rectangle`: Draws an axis-aligned rectangle from two opposite corners
- `rectangle_centered`: Draws a rectangle from its centre and a corner
- `rectangle_oriented`: Draws a rectangle at any angle: first side, then its height
- `parallelogram`: Draws a parallelogram from two corners of its first side and a third corner

**Sketcher › CREATE › Circles**

- `circle`: Draws a circle from its centre and a point on it
- `circle_3pt`: Draws the circle through three points

**Sketcher › CREATE › Arcs**

- `arc`: Draws an arc from its centre, start point and end direction
- `arc_3pt`: Draws an arc through three points: start, a point on the arc, end
- `arc_3pt_limits`: Draws an arc from its two ends, then a point it passes through

**Sketcher › CREATE › Shapes**

- `elongated_hole`: Draws a slot: two straight sides joined by half circles
- `cylindrical_elongated_hole`: Draws a curved slot: a slot that follows an arc, with round ends
- `keyhole_profile`: Draws a keyhole: a large arc and a small arc joined by two parallel lines, tangent at every joint
- `polygon`: Draws a regular polygon (a hexagon by default) from its centre and a corner or the middle of a side

**Sketcher › CREATE › Conics**

- `conic`: Draws a piece of a conic from its two ends, the point their tangents meet in and one more point or a parameter
- `conic_5pt`: Draws the piece of a conic through five points
- `conic_4pt`: Draws the piece of a conic through four points with a given direction at its start
- `parabola`: Draws a piece of a parabola from its focus, its apex and its two ends
- `hyperbola`: Draws a piece of one branch of a hyperbola from its focus, centre, apex and two ends

**Sketcher › CREATE › Ellipse**

- `ellipse`: Draws an ellipse from its centre, the end of its major semi-axis and a point it passes through
- `ellipse_box`: Draws the ellipse that fills a rectangle
- `ellipse_foci`: Draws an ellipse from its two foci and a point it passes through

**Sketcher › CREATE › Points**

- `point`: Places a sketch point
- `point_coordinates`: Places a sketch point from typed coordinates: Cartesian (H, V) or Polar (Radius, Angle)

**Sketcher › MODIFY**

- `sketch_output`: Gives single elements of the sketch out as curves of their own
- `sketch_profile`: Gives an outline of the sketch out as one curve that Pad and other tools take

**Sketcher › MODIFY › Corners**

- `corner`: Rounds the corner where two elements meet (or would meet) with a tangent arc
- `chamfer`: Bevels the corner where two lines or arcs meet (or would meet) with a straight line

**Sketcher › MODIFY › Trimming**

- `trim`: Shortens (or extends) two elements so they end where they meet
- `quick_trim`: Deletes the clicked piece of an element, up to the nearest crossings with other elements
- `break`: Splits an element in two at a point or where another element crosses it
- `close_arc`: Makes an arc its whole circle, an elliptic arc its whole ellipse
- `complement`: Replaces an arc by the rest of its circle (an elliptic arc by the rest of its ellipse)

**Sketcher › MODIFY › Transform**

- `mirror`: Copies elements to the other side of a line or axis, the copy tied to the original by symmetry
- `symmetry`: Moves elements to their mirror image about a line or axis (no copy)
- `translate`: Moves elements by a distance in a direction, or copies them
- `rotate`: Turns elements about a centre, or copies them turned
- `scale`: Resizes elements about a centre, or copies them resized
- `offset`: Copies elements at a distance: a parallel line, a concentric circle or arc, or a whole connected chain; also edges of the solid, projected into the sketch
- `sketch_pattern`: Copies elements in rows and columns, around a point or along a curve, and keeps the copies tied to their originals

**Sketcher › MODIFY › 3D Geometry**

- `project_3d`: Projects edges, vertices and faces of the solid, and reference points and lines, onto the sketch plane as sketch geometry that follows them
- `intersect_3d`: Makes the intersection of faces, edges, reference lines and planes with the sketch plane, as sketch geometry that follows them
- `silhouette_3d`: Projects the outlines of curved faces onto the sketch plane: what a cylinder, a cone, a ball or a free-form face shows of itself when seen square to the sketch

**Sketcher › CONSTRAINTS**

- `constraint_dialog`: Opens a dialog with the constraints that fit the selected elements; tick the ones to apply
- `constraint`: Quick dimension: one element gives its length, a circle its diameter, an arc its radius; two give their distance or angle
- `contact`: Brings two elements into contact: coincidence (two lines: collinear), tangency or concentricity
- `auto_constraint`: Adds the geometric constraints a set of elements already has: joints, centres, axis-parallel lines, smooth joints
- `fix_together`: Makes elements one rigid set: they keep their shape and move and turn together
- `edit_multi_constraint`: Lists the dimensions of the sketch and changes several of them at once
- `animate_constraint`: Runs a dimension from one value to another and shows how the sketch moves with it
- `tidy_dimensions`: Puts the values of all dimensions of the sketch in rows around it, so that none covers another
- `sketch_other_solutions`: Pages through the other places an element can take with the same constraints

**Sketcher › SKETCH PALETTE**

- `element_toggle`: Switches between Standard elements (the geometry that makes profiles, the default) and Construction elements (dashed helper geometry that constraints can use but that is never part of a profile)
- `snap_to_point`: Snaps indicated points to the grid as well as to existing points
- `grid_display`: Shows or hides the Sketcher grid
- `geometrical_constraints`: Lets the creation tools add geometrical constraints (coincidence, horizontal, tangency) as they draw
- `dimensional_constraints`: Lets the creation tools turn typed values (a length, a radius) into dimensions
- `cut_part_by_sketch`: While a sketch is edited, cuts away from the picture what lies in front of its plane; the cut is filled and hatched
- `show_geometrical`: Shows or hides the symbols of the geometrical constraints of the sketch being edited
- `show_dimensional`: Shows or hides the dimensions of the sketch being edited
- `grid_options`: Sets the grid's primary spacing and graduations (the snap step is their ratio)
- `pale_part_in_sketch`: While a sketch is edited, draws the bodies see-through, so that the lines of the sketch stand out
- `hide_part_in_sketch`: While a sketch is edited, does not draw the bodies at all
- `snap_3d`: Lets the drawing tools snap to the corners, edge middles, centres and edges of the solid lying in the sketch plane; a snap only places the point there
- `sketch_isolate`: Breaks the link of the selected projected or intersected elements: they become ordinary sketch geometry where they stand

**Sketcher › INSPECT**

- `sketch_status`: Tells how well the sketch is defined, which constraints clash and what is still free, with a way out for each
- `sketch_analysis`: Lists the profiles of the sketch and everything that keeps them from being usable, shows each problem in the view and repairs it

**Menus**

- `change_sketch_support`: Moves an existing sketch onto another plane or planar face; its geometry and constraints stay as they are in sketch coordinates and every feature built on it follows
- `exit_sketch`: Leaves the Sketcher and goes back to the workbench it was entered from (Part Design when none)
- `profile_line`: Profile option: the next segment is a line (the default)
- `profile_tangent_arc`: Profile option: the next segment is an arc tangent to the end of the chain
- `profile_arc_3pt`: Profile option: the next segment is an arc through a point you click, then its end

## Recipe: Sketch and pad

A round plate with a boss. `click_element` and `edit_constraint` use the ids that `get_state` lists under `sketch`.

```jsonl
new_document {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"circle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":48,"y":0}
run_command {"command":"constraint"}
click_element {"element":1}
sketch_point {"x":60,"y":30}
edit_constraint {"constraint":2}
set_field {"key":"f_value","value":100}
ok {}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":12}
ok {}
run_command {"command":"sketch"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Pad.1:EndCap.1)"}
run_command {"command":"circle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":25,"y":0}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":30}
ok {}
save_file {"path":"flange.kpart"}
```

The volume is 153 153 mm³. A sketch is fully defined when `sketch.solve` says `iso`.

## Then

[Draw a part](part.md), [Sheet metal](sheet_metal.md), [Surfaces](surface.md), [Parameters](sizes.md). More: [the chapter of the guide](../sketcher.md).
