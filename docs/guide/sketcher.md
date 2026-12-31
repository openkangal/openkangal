# Sketcher

A sketch is the flat outline that a feature is built from. Draw it roughly first, then use
constraints and dimensions to say what must be true. The program works out the rest.

## Example: a plate with rounded corners and a hole

1. Click **Sketch**, then **xy plane**.
2. Click **Centered Rectangle**. Click the origin, then a point about 40 mm to the right and 20 mm
   up. The rectangle is now centred on the origin, with its sides parallel to the axes.
3. Click **Constraint**, click the bottom side, then click below it to place the dimension. Do the
   same with the right side. Double-click the numbers and enter `80` and `50`. All lines turn green:
   the sketch is fully defined.
4. Click **Corner**, click a corner of the rectangle, then click inside it. The further in you click,
   the larger the radius. Double-click the radius to enter an exact value. Repeat for the other
   corners.
5. Click **Circle**, then the origin and a point next to it. Add a diameter.
6. Click **Sketch Analysis**. It should report "No problems found" and list two closed profiles, one
   inside the other. The inner one will become the hole.
7. Click **Finish Sketch**.

## What the colours mean

| Colour | Meaning |
|---|---|
| White | Not fully defined: you can still drag it |
| Green | Fully defined |
| Red | The constraints contradict each other |

To see what is still free, drag a white line. Work outwards from the origin and add one constraint at
a time.

## Tips

- Draw the outline at roughly its final size, so that it does not flip when you add dimensions.
- Turn lines that only help you draw into construction elements with
  **Construction/Standard Element**. They are not part of the outline.
- To reuse an edge of the solid, use **Project 3D Elements** instead of tracing it. The sketch then
  updates with the part.
- You can enter a formula as a dimension, such as `=Width / 2`.
- Where you can, round edges on the solid with fillets rather than in the sketch.

## Troubleshooting

| Problem | What to do |
|---|---|
| The feature says the profile is open | Open **Sketch Analysis**, click the row and then **Close** |
| Everything turns red after you add a constraint | Press Ctrl+Z. The last constraint repeats or contradicts an existing one |
| The outline jumps | It was not fully defined. Undo, then fix it to the origin first |
| Lines snap to places you do not want | Turn off **Snap to Point** in the sketch palette |

## Limits

A sketch lies in a single plane. For curves in space, use the wireframe tools described in
[Surfaces](surfaces.md).

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › SKETCH**

| Command | What it does |
|---|---|
| [Sketch](../TOOLS.md#sketch-sketch) `sketch` | Creates a sketch on a plane or a planar face and opens it in the Sketcher. |
| [Positioned Sketch](../TOOLS.md#positioned-sketch-positioned_sketch) `positioned_sketch` | Creates a sketch whose origin and H / V axes you choose and opens it in the Sketcher. |

**Part Design › INSPECT**

| Command | What it does |
|---|---|
| [Sketch Analysis](../TOOLS.md#sketch-analysis-analyse_sketch) `analyse_sketch` | Opens a sketch of the part and lists its profiles and problems, as Sketch Analysis in the Sketcher. |

**Sketcher › CREATE**

| Command | What it does |
|---|---|
| [Profile](../TOOLS.md#profile-profile) `profile` | Draws a chain of lines and arcs in one go, each segment starting where the last one ended. |
| [Line](../TOOLS.md#line-line) `line` | Draws a line between two points. |
| [Bi-Tangent Line](../TOOLS.md#bi-tangent-line-line_bitangent) `line_bitangent` | Draws a line tangent to two circles, arcs or ellipses, from one tangency point to the other. |
| [Line Normal To Curve](../TOOLS.md#line-normal-to-curve-line_normal) `line_normal` | Draws a line from a point to a curve, normal to the curve where it lands. |
| [Infinite Line](../TOOLS.md#infinite-line-line_infinite) `line_infinite` | Draws an infinite line: horizontal, vertical, or through two points. |
| [Bisecting Line](../TOOLS.md#bisecting-line-line_bisecting) `line_bisecting` | Draws the infinite line that halves the angle between two lines. |
| [Centered Parallelogram](../TOOLS.md#centered-parallelogram-parallelogram_centered) `parallelogram_centered` | Draws a parallelogram centred on the crossing of two lines, with its sides parallel to them. |
| [Circle Using Coordinates](../TOOLS.md#circle-using-coordinates-circle_coordinates) `circle_coordinates` | Draws a circle from the typed coordinates of its centre and its radius. |
| [Tri-Tangent Circle](../TOOLS.md#tri-tangent-circle-circle_tritangent) `circle_tritangent` | Draws a circle tangent to three elements: lines, circles, arcs or ellipses. |
| [Spline](../TOOLS.md#spline-spline) `spline` | Draws a smooth curve through the points you click (an interpolating cubic spline). |
| [Connect](../TOOLS.md#connect-sketch_connect) `sketch_connect` | Joins the ends of two curves with an arc or a spline. |
| [Equidistant Points](../TOOLS.md#equidistant-points-points_on_curve) `points_on_curve` | Places points at equal steps along a curve of the sketch, where it crosses another or where it is nearest to a point. |
| [Axis](../TOOLS.md#axis-axis) `axis` | Draws the axis of the sketch (a dash-dot line, for revolutions and symmetry). |
| [Text](../TOOLS.md#text-sketch_text) `sketch_text` | Turns a line of text into closed outlines to pad, pocket or engrave. |
| [Insert DXF or SVG](../TOOLS.md#insert-dxf-or-svg-sketch_insert_file) `sketch_insert_file` | Reads the outlines of a DXF or SVG file into the sketch as lines, arcs, circles, ellipses and splines. |
| [Curve from Table](../TOOLS.md#curve-from-table-sketch_table_curve) `sketch_table_curve` | Draws a curve through the points of a table in the sketch and keeps it tied to the table. |
| [Curve from Formulas](../TOOLS.md#curve-from-formulas-sketch_formula_curve) `sketch_formula_curve` | Draws a curve from two formulas of t, one for H and one for V, as a spline within an allowed error. |
| [Cam from a Lift](../TOOLS.md#cam-from-a-lift-sketch_cam) `sketch_cam` | Draws the outline of a cam from a table of how far its follower is lifted over a turn. |

**Sketcher › CREATE › Rectangles**

| Command | What it does |
|---|---|
| [Rectangle](../TOOLS.md#rectangle-rectangle) `rectangle` | Draws an axis-aligned rectangle from two opposite corners. |
| [Centered Rectangle](../TOOLS.md#centered-rectangle-rectangle_centered) `rectangle_centered` | Draws a rectangle from its centre and a corner. |
| [Oriented Rectangle](../TOOLS.md#oriented-rectangle-rectangle_oriented) `rectangle_oriented` | Draws a rectangle at any angle: first side, then its height. |
| [Parallelogram](../TOOLS.md#parallelogram-parallelogram) `parallelogram` | Draws a parallelogram from two corners of its first side and a third corner. |

**Sketcher › CREATE › Circles**

| Command | What it does |
|---|---|
| [Circle](../TOOLS.md#circle-circle) `circle` | Draws a circle from its centre and a point on it. |
| [Three Point Circle](../TOOLS.md#three-point-circle-circle_3pt) `circle_3pt` | Draws the circle through three points. |

**Sketcher › CREATE › Arcs**

| Command | What it does |
|---|---|
| [Arc](../TOOLS.md#arc-arc) `arc` | Draws an arc from its centre, start point and end direction. |
| [Three Point Arc](../TOOLS.md#three-point-arc-arc_3pt) `arc_3pt` | Draws an arc through three points: start, a point on the arc, end. |
| [Three Point Arc Starting With Limits](../TOOLS.md#three-point-arc-starting-with-limits-arc_3pt_limits) `arc_3pt_limits` | Draws an arc from its two ends, then a point it passes through. |

**Sketcher › CREATE › Shapes**

| Command | What it does |
|---|---|
| [Elongated Hole](../TOOLS.md#elongated-hole-elongated_hole) `elongated_hole` | Draws a slot: two straight sides joined by half circles. |
| [Cylindrical Elongated Hole](../TOOLS.md#cylindrical-elongated-hole-cylindrical_elongated_hole) `cylindrical_elongated_hole` | Draws a curved slot: a slot that follows an arc, with round ends. |
| [Keyhole Profile](../TOOLS.md#keyhole-profile-keyhole_profile) `keyhole_profile` | Draws a keyhole: a large arc and a small arc joined by two parallel lines, tangent at every joint. |
| [Polygon](../TOOLS.md#polygon-polygon) `polygon` | Draws a regular polygon (a hexagon by default) from its centre and a corner or the middle of a side. |

**Sketcher › CREATE › Conics**

| Command | What it does |
|---|---|
| [Conic](../TOOLS.md#conic-conic) `conic` | Draws a piece of a conic from its two ends, the point their tangents meet in and one more point or a parameter. |
| [Conic by Five Points](../TOOLS.md#conic-by-five-points-conic_5pt) `conic_5pt` | Draws the piece of a conic through five points. |
| [Conic by Four Points and a Tangent](../TOOLS.md#conic-by-four-points-and-a-tangent-conic_4pt) `conic_4pt` | Draws the piece of a conic through four points with a given direction at its start. |
| [Parabola by Focus](../TOOLS.md#parabola-by-focus-parabola) `parabola` | Draws a piece of a parabola from its focus, its apex and its two ends. |
| [Hyperbola by Focus](../TOOLS.md#hyperbola-by-focus-hyperbola) `hyperbola` | Draws a piece of one branch of a hyperbola from its focus, centre, apex and two ends. |

**Sketcher › CREATE › Ellipse**

| Command | What it does |
|---|---|
| [Ellipse](../TOOLS.md#ellipse-ellipse) `ellipse` | Draws an ellipse from its centre, the end of its major semi-axis and a point it passes through. |
| [Ellipse in a Box](../TOOLS.md#ellipse-in-a-box-ellipse_box) `ellipse_box` | Draws the ellipse that fills a rectangle. |
| [Ellipse by Foci](../TOOLS.md#ellipse-by-foci-ellipse_foci) `ellipse_foci` | Draws an ellipse from its two foci and a point it passes through. |

**Sketcher › CREATE › Points**

| Command | What it does |
|---|---|
| [Point by Clicking](../TOOLS.md#point-by-clicking-point) `point` | Places a sketch point. |
| [Point by Using Coordinates](../TOOLS.md#point-by-using-coordinates-point_coordinates) `point_coordinates` | Places a sketch point from typed coordinates: Cartesian (H, V) or Polar (Radius, Angle). |

**Sketcher › MODIFY**

| Command | What it does |
|---|---|
| [Output Feature](../TOOLS.md#output-feature-sketch_output) `sketch_output` | Gives single elements of the sketch out as curves of their own. |
| [Profile Feature](../TOOLS.md#profile-feature-sketch_profile) `sketch_profile` | Gives an outline of the sketch out as one curve that Pad and other tools take. |

**Sketcher › MODIFY › Corners**

| Command | What it does |
|---|---|
| [Corner](../TOOLS.md#corner-corner) `corner` | Rounds the corner where two elements meet (or would meet) with a tangent arc. |
| [Chamfer](../TOOLS.md#chamfer-chamfer) `chamfer` | Bevels the corner where two lines or arcs meet (or would meet) with a straight line. |

**Sketcher › MODIFY › Trimming**

| Command | What it does |
|---|---|
| [Trim](../TOOLS.md#trim-trim) `trim` | Shortens (or extends) two elements so they end where they meet. |
| [Quick Trim](../TOOLS.md#quick-trim-quick_trim) `quick_trim` | Deletes the clicked piece of an element, up to the nearest crossings with other elements. |
| [Break](../TOOLS.md#break-break) `break` | Splits an element in two at a point or where another element crosses it. |
| [Close](../TOOLS.md#close-close_arc) `close_arc` | Makes an arc its whole circle, an elliptic arc its whole ellipse. |
| [Complement](../TOOLS.md#complement-complement) `complement` | Replaces an arc by the rest of its circle (an elliptic arc by the rest of its ellipse). |

**Sketcher › MODIFY › Transform**

| Command | What it does |
|---|---|
| [Mirror](../TOOLS.md#mirror-mirror) `mirror` | Copies elements to the other side of a line or axis, the copy tied to the original by symmetry. |
| [Symmetry](../TOOLS.md#symmetry-symmetry) `symmetry` | Moves elements to their mirror image about a line or axis (no copy). |
| [Translate](../TOOLS.md#translate-translate) `translate` | Moves elements by a distance in a direction, or copies them. |
| [Rotate](../TOOLS.md#rotate-rotate) `rotate` | Turns elements about a centre, or copies them turned. |
| [Scale](../TOOLS.md#scale-scale) `scale` | Resizes elements about a centre, or copies them resized. |
| [Offset](../TOOLS.md#offset-offset) `offset` | Copies elements at a distance: a parallel line, a concentric circle or arc, or a whole connected chain; also edges of the solid, projected into the sketch. |
| [Pattern](../TOOLS.md#pattern-sketch_pattern) `sketch_pattern` | Copies elements in rows and columns, around a point or along a curve, and keeps the copies tied to their originals. |

**Sketcher › MODIFY › 3D Geometry**

| Command | What it does |
|---|---|
| [Project 3D Elements](../TOOLS.md#project-3d-elements-project_3d) `project_3d` | Projects edges, vertices and faces of the solid, and reference points and lines, onto the sketch plane as sketch geometry that follows them. |
| [Intersect 3D Elements](../TOOLS.md#intersect-3d-elements-intersect_3d) `intersect_3d` | Makes the intersection of faces, edges, reference lines and planes with the sketch plane, as sketch geometry that follows them. |
| [Project 3D Silhouette Edges](../TOOLS.md#project-3d-silhouette-edges-silhouette_3d) `silhouette_3d` | Projects the outlines of curved faces onto the sketch plane: what a cylinder, a cone, a ball or a free-form face shows of itself when seen square to the sketch. |

**Sketcher › CONSTRAINTS**

| Command | What it does |
|---|---|
| [Constraints Defined in Dialog Box](../TOOLS.md#constraints-defined-in-dialog-box-constraint_dialog) `constraint_dialog` | Opens a dialog with the constraints that fit the selected elements; tick the ones to apply. |
| [Constraint](../TOOLS.md#constraint-constraint) `constraint` | Quick dimension: one element gives its length, a circle its diameter, an arc its radius; two give their distance or angle. |
| [Contact Constraint](../TOOLS.md#contact-constraint-contact) `contact` | Brings two elements into contact: coincidence (two lines: collinear), tangency or concentricity. |
| [Auto Constraint](../TOOLS.md#auto-constraint-auto_constraint) `auto_constraint` | Adds the geometric constraints a set of elements already has: joints, centres, axis-parallel lines, smooth joints. |
| [Fix Together](../TOOLS.md#fix-together-fix_together) `fix_together` | Makes elements one rigid set: they keep their shape and move and turn together. |
| [Edit Multi-Constraint](../TOOLS.md#edit-multi-constraint-edit_multi_constraint) `edit_multi_constraint` | Lists the dimensions of the sketch and changes several of them at once. |
| [Animate Constraint](../TOOLS.md#animate-constraint-animate_constraint) `animate_constraint` | Runs a dimension from one value to another and shows how the sketch moves with it. |
| [Tidy Dimensions](../TOOLS.md#tidy-dimensions-tidy_dimensions) `tidy_dimensions` | Puts the values of all dimensions of the sketch in rows around it, so that none covers another. |
| [Other Solutions](../TOOLS.md#other-solutions-sketch_other_solutions) `sketch_other_solutions` | Pages through the other places an element can take with the same constraints. |

**Sketcher › SKETCH PALETTE**

| Command | What it does |
|---|---|
| [Construction/Standard Element](../TOOLS.md#constructionstandard-element-element_toggle) `element_toggle` | Switches between Standard elements (the geometry that makes profiles, the default) and Construction elements (dashed helper geometry that constraints can use but that is never part of a profile). |
| [Snap to Point](../TOOLS.md#snap-to-point-snap_to_point) `snap_to_point` | Snaps indicated points to the grid as well as to existing points. |
| [Grid](../TOOLS.md#grid-grid_display) `grid_display` | Shows or hides the Sketcher grid. |
| [Geometrical Constraints](../TOOLS.md#geometrical-constraints-geometrical_constraints) `geometrical_constraints` | Lets the creation tools add geometrical constraints (coincidence, horizontal, tangency) as they draw. |
| [Dimensional Constraints](../TOOLS.md#dimensional-constraints-dimensional_constraints) `dimensional_constraints` | Lets the creation tools turn typed values (a length, a radius) into dimensions. |
| [Cut Part by Sketch Plane](../TOOLS.md#cut-part-by-sketch-plane-cut_part_by_sketch) `cut_part_by_sketch` | While a sketch is edited, cuts away from the picture what lies in front of its plane; the cut is filled and hatched. |
| [Show Geometrical Constraints](../TOOLS.md#show-geometrical-constraints-show_geometrical) `show_geometrical` | Shows or hides the symbols of the geometrical constraints of the sketch being edited. |
| [Show Dimensions](../TOOLS.md#show-dimensions-show_dimensional) `show_dimensional` | Shows or hides the dimensions of the sketch being edited. |
| [Grid Options](../TOOLS.md#grid-options-grid_options) `grid_options` | Sets the grid's primary spacing and graduations (the snap step is their ratio). |
| [Pale Part while Sketching](../TOOLS.md#pale-part-while-sketching-pale_part_in_sketch) `pale_part_in_sketch` | While a sketch is edited, draws the bodies see-through, so that the lines of the sketch stand out. |
| [Hide Part while Sketching](../TOOLS.md#hide-part-while-sketching-hide_part_in_sketch) `hide_part_in_sketch` | While a sketch is edited, does not draw the bodies at all. |
| [Snap to 3D](../TOOLS.md#snap-to-3d-snap_3d) `snap_3d` | Lets the drawing tools snap to the corners, edge middles, centres and edges of the solid lying in the sketch plane; a snap only places the point there. |
| [Isolate](../TOOLS.md#isolate-sketch_isolate) `sketch_isolate` | Breaks the link of the selected projected or intersected elements: they become ordinary sketch geometry where they stand. |

**Sketcher › INSPECT**

| Command | What it does |
|---|---|
| [Sketch Solving Status](../TOOLS.md#sketch-solving-status-sketch_status) `sketch_status` | Tells how well the sketch is defined, which constraints clash and what is still free, with a way out for each. |
| [Sketch Analysis](../TOOLS.md#sketch-analysis-sketch_analysis) `sketch_analysis` | Lists the profiles of the sketch and everything that keeps them from being usable, shows each problem in the view and repairs it. |

**Menus**

| Command | What it does |
|---|---|
| [Change Sketch Support](../TOOLS.md#change-sketch-support-change_sketch_support) `change_sketch_support` | Moves an existing sketch onto another plane or planar face; its geometry and constraints stay as they are in sketch coordinates and every feature built on it follows. |
| [Finish Sketch](../TOOLS.md#finish-sketch-exit_sketch) `exit_sketch` | Leaves the Sketcher and goes back to the workbench it was entered from (Part Design when none). |
| [Profile: Line](../TOOLS.md#profile-line-profile_line) `profile_line` | Profile option: the next segment is a line (the default). |
| [Profile: Tangent Arc](../TOOLS.md#profile-tangent-arc-profile_tangent_arc) `profile_tangent_arc` | Profile option: the next segment is an arc tangent to the end of the chain. |
| [Profile: Three Point Arc](../TOOLS.md#profile-three-point-arc-profile_arc_3pt) `profile_arc_3pt` | Profile option: the next segment is an arc through a point you click, then its end. |

<!-- commands: end -->
