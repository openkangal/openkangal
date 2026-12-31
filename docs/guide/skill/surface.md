<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Surfaces

Free-form skins and curves in space: sweep, blend, fill, trim, control points.

**Begin.** In a part: draw the curves (sketches or gsd_spline), make the surface, join it, then thicken it (pd_thick_surface) or close it (pd_close_surface).

**Limits.**

- A surface has no volume: it becomes a body by thickening or closing.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › REFERENCE**

- `gsd_planes_between`: Creates a number of planes spread evenly between two planes: each a Plane of type Between whose ratio places it

**Part Design › BODIES**

- `insert_geometrical_set`: Adds a geometrical set to the part or inside another set, a container for reference elements, sketches, surfaces and curves, optionally moves features into it, and makes it the In Work Object

**Part Design › WIREFRAME**

- `gsd_circle`: Makes a circle or an arc in space: by its centre and radius, by its centre and a point it passes through, through three points, or touching two or three elements
- `gsd_polyline`: Makes a polyline through points in order, with an optional radius rounding every corner, open or closed
- `gsd_corner`: Rounds a corner with an arc that touches two curves of a plane, of a surface or in space, or rounds every corner of one curve
- `gsd_connect`: Joins two curves with a curve continuous with both
- `gsd_intersection`: Makes the intersection of two elements: two surfaces, a surface and a plane, a mesh and a plane, or a curve and a surface, giving curves or points trimmed to the faces
- `gsd_projection`: Projects points or curves onto a surface or a plane, normal to it or along a direction

**Part Design › WIREFRAME › Curves**

- `gsd_spline`: Makes a smooth 3D curve from points in order: through them, held by them as control points, by the shortest way on a surface, or as a conic
- `gsd_table_curve`: Draws a curve through the points of a table: read from a file, pasted or typed
- `gsd_helix`: Makes a helix: a coil about an axis from a starting point, by its pitch and height, either way round, optionally tapered
- `gsd_spiral`: Makes a planar spiral about a centre whose radius changes steadily with the angle
- `gsd_spine`: Makes a curve that passes through a list of planar sections (or planes) square to each

**Part Design › WIREFRAME › Curve Offsets**

- `gsd_parallel`: Offsets a curve on its support by a constant distance, on a plane or over the faces of a surface, or through a point
- `gsd_curve_offset_3d`: Moves a curve sideways by a distance square to a pulling direction, keeping its height along it

**Part Design › WIREFRAME › Combine and Reflect**

- `gsd_combine`: Makes the 3D curve whose view along one direction is the first curve and along another the second
- `gsd_reflect_line`: Makes the curves of a surface where its normal (or its tangent plane) makes a given angle with a direction

**Part Design › WIREFRAME › Derived Curves**

- `gsd_isoparametric`: Makes the curve of a face along which one surface parameter stays constant, through a point
- `gsd_develop`: Wraps a flat curve onto a surface that bends one way only, such as a tube, a cone, an extruded or a ruled one, or unrolls a curve of such a surface into a plane; lengths and angles stay
- `gsd_curve_smooth`: Takes the corners and the jumps of curvature out of a curve, evens out its bend all along, or makes one light curve of its pieces, within a deviation you give

**Part Design › WIREFRAME › Extremum Points**

- `gsd_extremum`: Makes the point of a curve, a surface or a body furthest (or least far) along a direction, with up to two more directions to choose among ties
- `gsd_extremum_polar`: Makes the point of a planar contour with the largest or smallest radius or angle about a centre

**Part Design › WIREFRAME › Repetition and Law**

- `gsd_repetition`: Makes many points at once: evenly along a curve, or from X, Y and Z formulas of an index t

**Part Design › SURFACES**

- `gsd_extrude`: Extrudes a profile, a sketch open or closed or any curves and edges, into a surface: a line becomes a flat strip, an arc a cylindrical one, a closed profile an open tube without caps
- `gsd_revolve`: Revolves a profile, a sketch open or closed or any curves and edges, about an axis into a surface: lines give planes, cones and cylinders, arcs spheres and tori
- `gsd_sphere`: Makes a spherical surface: a whole sphere, or the patch between two parallels and two meridians, about a centre point
- `gsd_cylinder`: Makes a cylindrical surface: a tube of a radius about an axis through a point, with a length on each side
- `gsd_sweep`: Sweeps a profile along guide curves into a surface: an explicit profile along a guide, or a line, a circle or a conic made anew in every plane from guides, surfaces and laws
- `gsd_fill`: Fills a closed boundary of curves with a surface: a planar face when the curves lie in one plane, else a patch through them
- `gsd_form_finding`: Finds the surface that forces give between curves: a film under even tension, a membrane pulled differently along and across, a hanging net, or a shell that stands in pure pressure
- `gsd_multi_sections`: Makes the surface through two or more section curves in order, open or closed, coupled by ratio, tangency or vertices
- `gsd_network`: Makes one smooth surface through two families of curves that cross each other
- `gsd_cage`: Shapes a smooth surface by pulling the faces, edges and points of a coarse cage round it, like clay
- `gsd_blend`: Makes the surface between two curves, each optionally on a support surface it leaves with point, tangency or curvature continuity
- `ff_rebuild`: Refits a curve or a surface with a set number of control points and degree
- `ff_match_surface`: Changes a surface at one boundary or up to four so it meets those of other surfaces in point, tangent, curvature or the rate at which the curvature changes
- `ff_match_curve`: Changes one end of a curve so it meets another curve in point, tangent, curvature or G3

**Part Design › SURFACES › Offsets**

- `gsd_offset`: Makes a surface at a constant distance from another along its normals, on one side or both, optionally with faces left out
- `gsd_variable_offset`: Offsets a surface by distances that change from face to face: faces with their own offset, the faces between them following smoothly
- `gsd_rough_offset`: Offsets a surface approximately, within a deviation: faces are refitted and sewn again, so sharp edges and small details do not stop it

**Part Design › OPERATIONS**

- `gsd_pattern`: Repeats a surface or a curve in rows, round an axis, at points or along a curve, as one feature
- `gsd_deform`: Bends, twists, tapers, stretches, shears or softly pulls a surface, a curve or the skin of a body, or sets it onto a curve
- `gsd_invert`: Turns a surface over, or runs a curve the other way: a new surface facing the other side, or a new curve that starts where the old one ended
- `gsd_shape_fillet`: Rounds the corner between two surfaces with a rolling ball, trims both and joins everything to one surface
- `gsd_edge_fillet`: Rounds edges of a surface as Edge Fillet rounds those of a body, without closing the surface first
- `gsd_extrapolate`: Grows a surface past its boundary edges, or a curve past its end, by a length or up to a plane or a surface, tangent or curvature continuous

**Part Design › OPERATIONS › Join-Healing**

- `gsd_join`: Sews surfaces along the edges they share into one surface, or joins curves end to end into one curve
- `gsd_healing`: Closes small gaps between surfaces by moving them onto each other and sews them into one surface
- `gsd_disassemble`: Takes a surface or curve apart: into its connected pieces (Domains only) or into every face or edge (All cells), one feature each

**Part Design › OPERATIONS › Extracts**

- `gsd_boundary`: Makes the free boundary of a surface as a wire: all of it, or from one edge on through connected or tangent edges
- `gsd_extract`: Copies faces, edges or vertices of a result into a surface, wire or points of their own, with tangent or point propagation
- `gsd_near`: Keeps the piece of a result nearest an element

**Part Design › OPERATIONS › Transformations**

- `gsd_translate`: Moves a surface or curve along a direction by a distance, or by a vector, into a new feature
- `gsd_rotate`: Turns a surface or curve about an axis by an angle into a new feature
- `gsd_symmetry`: Mirrors a surface or curve in a plane, a point or a line into a new feature
- `gsd_scaling`: Scales a surface or curve from a point, or along a plane's normal, into a new feature

**Part Design › OPERATIONS › Trim-Split**

- `gsd_split`: Cuts a surface or a curve with a cutting element and keeps one side
- `gsd_trim`: Cuts two or more surfaces (or curves) by each other, keeps one side of each and joins them into one surface (or one curve)
- `gsd_untrim`: Gives faces without their holes, or the whole surfaces they were cut from

**Part Design › ANALYSIS › Analyses**

- `gsd_draft_analysis`: Colours surfaces and solids by their draft angle to a pulling direction: enough draft one way, enough the other way, too little between
- `gsd_curvature_analysis`: Colours surfaces by their curvature and draws the curvature comb (porcupine) of curves
- `gsd_connect_checker`: Checks how surfaces meet along their free edges: the largest distance, angle and jump of curvature between edges that come within a maximum gap
- `gsd_distance_analysis`: Colours how far surfaces lie from others, with the side, and closes in on the largest distance
- `gsd_light_lines`: Draws lines of light on surfaces: places of the same angle to the light, or straight lamps seen in the surface
- `gsd_section_combs`: Cuts surfaces by a row of planes and draws the curvature of every cut as a comb
- `gsd_skin_checklist`: Holds surfaces against a list of rules and shows every place that breaks one
- `gsd_height_lines`: Draws lines of equal height over surfaces, bodies and meshes, with their numbers

**Part Design › CONTROL**

- `ff_control_points`: Moves control points of a curve or an untrimmed surface, one, a row, a box or any set of them, with the borders held where they join other skins

**Menus**

- `view_zebra`: Paints stripes of reflected light on the faces, so that a bend in the surface or a kink between two faces shows as a bend or a break in the stripes
- `view_curvature_comb`: Draws a comb on the selected curves, sketch elements and edges: a tooth at each sample, as long as the curvature there, with a line joining the tips

## Recipe: A surface made thick

```jsonl
new_document {}
run_command {"command":"sketch"}
click_feature {"feature":"yz plane"}
run_command {"command":"spline"}
sketch_point {"x":0,"y":0}
sketch_point {"x":30,"y":15}
sketch_point {"x":60,"y":0}
sketch_point {"x":90,"y":10}
sketch_double_click {}
run_command {"command":"exit_sketch"}
run_command {"command":"gsd_extrude"}
set_field {"key":"f_gsd_limit1","value":80}
ok {}
run_command {"command":"pd_thick_surface"}
set_field {"key":"f_pd_thick_surface_first","value":2}
ok {}
save_file {"path":"shell.kpart"}
```

A double-click ends the spline. The surface itself has an area but no volume; thickening it creates a solid body.

## Then

[Draw a part](part.md), [Composites](composite.md), [Manufacturing check](manufacture.md). More: [the chapter of the guide](../surfaces.md).
