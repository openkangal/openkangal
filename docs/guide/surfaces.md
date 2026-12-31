# Surfaces and free form

Use surfaces for shapes that you cannot describe with an outline and a height, such as bottles,
ducts, blades and covers. You draw curves, stretch surfaces between them and finally turn the result
into a solid.

The tools in this chapter are in the **Surface Design** workbench. Switch to it at the upper
left.

## Example: a funnel with a 1 mm wall

1. Click **Sketch**, then the xy plane. Draw a circle of radius 60 centred on the origin and click
   **Finish Sketch**.
2. Click **Plane**, choose **Offset from plane** and the xy plane, enter `80` and click OK.
3. Click **Sketch**, then the new plane. Draw a circle of radius 20 centred on the origin and click
   **Finish Sketch**.
4. Click an empty spot so that nothing is selected. Click **Multi-sections Surface**, then the first
   circle and the second. The preview shows the surface. Click OK.
5. Switch to **Part Design** and click **Thick Surface**. The surface is already selected. Set First
   Offset to `1` and click OK.

The funnel is now a solid of about 22 700 mm³. If you change a radius in one of the sketches, it
updates.

## From surface to solid

| Tool | When to use it |
|---|---|
| Thick Surface | You want a wall of constant thickness |
| Close Surface | The surface encloses a volume with flat or simple ends |
| Split | You want to cut an existing solid with a surface |
| Sew Surface | You want to replace faces of a solid with a surface |

## Tips for good surfaces

- The fewer points a curve has, the smoother the surface. **Rebuild** turns a heavy surface into a
  lighter one.
- Use **Join** to combine surfaces that belong together before you thicken or close them.
- Inspect surfaces with **Zebra** and **Curvature Comb** in the View menu. A kink in the stripes means a
  kink in the surface. **Connect Checker** measures gaps and angles.
- **Control Points** lets you shape a surface by hand, with a live preview.

## Troubleshooting

| Problem | What to do |
|---|---|
| "Needs two sections at least" | A sketch was still selected, and your click deselected it. Click it once more |
| The surface is twisted | The closed sections start at different points. Set the closing point, or use **Reverse direction** on that section |
| Join reports a gap | The edges do not meet. Extrapolate one of them, or increase the merging distance slightly |
| Thick Surface is refused | The wall is thicker than the smallest inner radius. Make it thinner, or offset to the other side |

## Limits

Trimmed free-form faces cannot be thickened; the dialog tells you if this applies. Control Points only
works on untrimmed surfaces, so rebuild a trimmed one first.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › REFERENCE**

| Command | What it does |
|---|---|
| [Planes Between](../TOOLS.md#planes-between-gsd_planes_between) `gsd_planes_between` | Creates a number of planes spread evenly between two planes: each a Plane of type Between whose ratio places it. |

**Part Design › BODIES**

| Command | What it does |
|---|---|
| [Geometrical Set](../TOOLS.md#geometrical-set-insert_geometrical_set) `insert_geometrical_set` | Adds a geometrical set to the part or inside another set, a container for reference elements, sketches, surfaces and curves, optionally moves features into it, and makes it the In Work Object. |

**Part Design › WIREFRAME**

| Command | What it does |
|---|---|
| [Circle](../TOOLS.md#circle-gsd_circle) `gsd_circle` | Makes a circle or an arc in space: by its centre and radius, by its centre and a point it passes through, through three points, or touching two or three elements. |
| [Polyline](../TOOLS.md#polyline-gsd_polyline) `gsd_polyline` | Makes a polyline through points in order, with an optional radius rounding every corner, open or closed. |
| [Corner](../TOOLS.md#corner-gsd_corner) `gsd_corner` | Rounds a corner with an arc that touches two curves of a plane, of a surface or in space, or rounds every corner of one curve. |
| [Connect Curve](../TOOLS.md#connect-curve-gsd_connect) `gsd_connect` | Joins two curves with a curve continuous with both. |
| [Intersection](../TOOLS.md#intersection-gsd_intersection) `gsd_intersection` | Makes the intersection of two elements: two surfaces, a surface and a plane, a mesh and a plane, or a curve and a surface, giving curves or points trimmed to the faces. |
| [Projection](../TOOLS.md#projection-gsd_projection) `gsd_projection` | Projects points or curves onto a surface or a plane, normal to it or along a direction. |

**Part Design › WIREFRAME › Curves**

| Command | What it does |
|---|---|
| [Spline](../TOOLS.md#spline-gsd_spline) `gsd_spline` | Makes a smooth 3D curve from points in order: through them, held by them as control points, by the shortest way on a surface, or as a conic. |
| [Curve from Table](../TOOLS.md#curve-from-table-gsd_table_curve) `gsd_table_curve` | Draws a curve through the points of a table: read from a file, pasted or typed. |
| [Helix](../TOOLS.md#helix-gsd_helix) `gsd_helix` | Makes a helix: a coil about an axis from a starting point, by its pitch and height, either way round, optionally tapered. |
| [Spiral](../TOOLS.md#spiral-gsd_spiral) `gsd_spiral` | Makes a planar spiral about a centre whose radius changes steadily with the angle. |
| [Spine](../TOOLS.md#spine-gsd_spine) `gsd_spine` | Makes a curve that passes through a list of planar sections (or planes) square to each. |

**Part Design › WIREFRAME › Curve Offsets**

| Command | What it does |
|---|---|
| [Parallel Curve](../TOOLS.md#parallel-curve-gsd_parallel) `gsd_parallel` | Offsets a curve on its support by a constant distance, on a plane or over the faces of a surface, or through a point. |
| [3D Curve Offset](../TOOLS.md#3d-curve-offset-gsd_curve_offset_3d) `gsd_curve_offset_3d` | Moves a curve sideways by a distance square to a pulling direction, keeping its height along it. |

**Part Design › WIREFRAME › Combine and Reflect**

| Command | What it does |
|---|---|
| [Combine](../TOOLS.md#combine-gsd_combine) `gsd_combine` | Makes the 3D curve whose view along one direction is the first curve and along another the second. |
| [Reflect Line](../TOOLS.md#reflect-line-gsd_reflect_line) `gsd_reflect_line` | Makes the curves of a surface where its normal (or its tangent plane) makes a given angle with a direction. |

**Part Design › WIREFRAME › Derived Curves**

| Command | What it does |
|---|---|
| [Isoparametric Curve](../TOOLS.md#isoparametric-curve-gsd_isoparametric) `gsd_isoparametric` | Makes the curve of a face along which one surface parameter stays constant, through a point. |
| [Develop](../TOOLS.md#develop-gsd_develop) `gsd_develop` | Wraps a flat curve onto a surface that bends one way only, such as a tube, a cone, an extruded or a ruled one, or unrolls a curve of such a surface into a plane; lengths and angles stay. |
| [Curve Smooth](../TOOLS.md#curve-smooth-gsd_curve_smooth) `gsd_curve_smooth` | Takes the corners and the jumps of curvature out of a curve, evens out its bend all along, or makes one light curve of its pieces, within a deviation you give. |

**Part Design › WIREFRAME › Extremum Points**

| Command | What it does |
|---|---|
| [Extremum](../TOOLS.md#extremum-gsd_extremum) `gsd_extremum` | Makes the point of a curve, a surface or a body furthest (or least far) along a direction, with up to two more directions to choose among ties. |
| [Extremum Polar](../TOOLS.md#extremum-polar-gsd_extremum_polar) `gsd_extremum_polar` | Makes the point of a planar contour with the largest or smallest radius or angle about a centre. |

**Part Design › WIREFRAME › Repetition and Law**

| Command | What it does |
|---|---|
| [Points Repetition](../TOOLS.md#points-repetition-gsd_repetition) `gsd_repetition` | Makes many points at once: evenly along a curve, or from X, Y and Z formulas of an index t. |

**Part Design › SURFACES**

| Command | What it does |
|---|---|
| [Extrude](../TOOLS.md#extrude-gsd_extrude) `gsd_extrude` | Extrudes a profile, a sketch open or closed or any curves and edges, into a surface: a line becomes a flat strip, an arc a cylindrical one, a closed profile an open tube without caps. |
| [Revolve](../TOOLS.md#revolve-gsd_revolve) `gsd_revolve` | Revolves a profile, a sketch open or closed or any curves and edges, about an axis into a surface: lines give planes, cones and cylinders, arcs spheres and tori. |
| [Sphere](../TOOLS.md#sphere-gsd_sphere) `gsd_sphere` | Makes a spherical surface: a whole sphere, or the patch between two parallels and two meridians, about a centre point. |
| [Cylinder](../TOOLS.md#cylinder-gsd_cylinder) `gsd_cylinder` | Makes a cylindrical surface: a tube of a radius about an axis through a point, with a length on each side. |
| [Sweep](../TOOLS.md#sweep-gsd_sweep) `gsd_sweep` | Sweeps a profile along guide curves into a surface: an explicit profile along a guide, or a line, a circle or a conic made anew in every plane from guides, surfaces and laws. |
| [Fill](../TOOLS.md#fill-gsd_fill) `gsd_fill` | Fills a closed boundary of curves with a surface: a planar face when the curves lie in one plane, else a patch through them. |
| [Form Finding](../TOOLS.md#form-finding-gsd_form_finding) `gsd_form_finding` | Finds the surface that forces give between curves: a film under even tension, a membrane pulled differently along and across, a hanging net, or a shell that stands in pure pressure. |
| [Multi-sections Surface](../TOOLS.md#multi-sections-surface-gsd_multi_sections) `gsd_multi_sections` | Makes the surface through two or more section curves in order, open or closed, coupled by ratio, tangency or vertices. |
| [Network Surface](../TOOLS.md#network-surface-gsd_network) `gsd_network` | Makes one smooth surface through two families of curves that cross each other. |
| [Cage Skin](../TOOLS.md#cage-skin-gsd_cage) `gsd_cage` | Shapes a smooth surface by pulling the faces, edges and points of a coarse cage round it, like clay. |
| [Blend](../TOOLS.md#blend-gsd_blend) `gsd_blend` | Makes the surface between two curves, each optionally on a support surface it leaves with point, tangency or curvature continuity. |
| [Rebuild](../TOOLS.md#rebuild-ff_rebuild) `ff_rebuild` | Refits a curve or a surface with a set number of control points and degree. |
| [Match Surface](../TOOLS.md#match-surface-ff_match_surface) `ff_match_surface` | Changes a surface at one boundary or up to four so it meets those of other surfaces in point, tangent, curvature or the rate at which the curvature changes. |
| [Match Curve](../TOOLS.md#match-curve-ff_match_curve) `ff_match_curve` | Changes one end of a curve so it meets another curve in point, tangent, curvature or G3. |

**Part Design › SURFACES › Offsets**

| Command | What it does |
|---|---|
| [Offset](../TOOLS.md#offset-gsd_offset) `gsd_offset` | Makes a surface at a constant distance from another along its normals, on one side or both, optionally with faces left out. |
| [Variable Offset](../TOOLS.md#variable-offset-gsd_variable_offset) `gsd_variable_offset` | Offsets a surface by distances that change from face to face: faces with their own offset, the faces between them following smoothly. |
| [Rough Offset](../TOOLS.md#rough-offset-gsd_rough_offset) `gsd_rough_offset` | Offsets a surface approximately, within a deviation: faces are refitted and sewn again, so sharp edges and small details do not stop it. |

**Part Design › OPERATIONS**

| Command | What it does |
|---|---|
| [Surface Pattern](../TOOLS.md#surface-pattern-gsd_pattern) `gsd_pattern` | Repeats a surface or a curve in rows, round an axis, at points or along a curve, as one feature. |
| [Deform](../TOOLS.md#deform-gsd_deform) `gsd_deform` | Bends, twists, tapers, stretches, shears or softly pulls a surface, a curve or the skin of a body, or sets it onto a curve. |
| [Invert Orientation](../TOOLS.md#invert-orientation-gsd_invert) `gsd_invert` | Turns a surface over, or runs a curve the other way: a new surface facing the other side, or a new curve that starts where the old one ended. |
| [Shape Fillet](../TOOLS.md#shape-fillet-gsd_shape_fillet) `gsd_shape_fillet` | Rounds the corner between two surfaces with a rolling ball, trims both and joins everything to one surface. |
| [Surface Edge Fillet](../TOOLS.md#surface-edge-fillet-gsd_edge_fillet) `gsd_edge_fillet` | Rounds edges of a surface as Edge Fillet rounds those of a body, without closing the surface first. |
| [Extrapolate](../TOOLS.md#extrapolate-gsd_extrapolate) `gsd_extrapolate` | Grows a surface past its boundary edges, or a curve past its end, by a length or up to a plane or a surface, tangent or curvature continuous. |

**Part Design › OPERATIONS › Join-Healing**

| Command | What it does |
|---|---|
| [Join](../TOOLS.md#join-gsd_join) `gsd_join` | Sews surfaces along the edges they share into one surface, or joins curves end to end into one curve. |
| [Healing](../TOOLS.md#healing-gsd_healing) `gsd_healing` | Closes small gaps between surfaces by moving them onto each other and sews them into one surface. |
| [Disassemble](../TOOLS.md#disassemble-gsd_disassemble) `gsd_disassemble` | Takes a surface or curve apart: into its connected pieces (Domains only) or into every face or edge (All cells), one feature each. |

**Part Design › OPERATIONS › Extracts**

| Command | What it does |
|---|---|
| [Boundary](../TOOLS.md#boundary-gsd_boundary) `gsd_boundary` | Makes the free boundary of a surface as a wire: all of it, or from one edge on through connected or tangent edges. |
| [Extract](../TOOLS.md#extract-gsd_extract) `gsd_extract` | Copies faces, edges or vertices of a result into a surface, wire or points of their own, with tangent or point propagation. |
| [Near](../TOOLS.md#near-gsd_near) `gsd_near` | Keeps the piece of a result nearest an element. |

**Part Design › OPERATIONS › Transformations**

| Command | What it does |
|---|---|
| [Translate](../TOOLS.md#translate-gsd_translate) `gsd_translate` | Moves a surface or curve along a direction by a distance, or by a vector, into a new feature. |
| [Rotate](../TOOLS.md#rotate-gsd_rotate) `gsd_rotate` | Turns a surface or curve about an axis by an angle into a new feature. |
| [Symmetry](../TOOLS.md#symmetry-gsd_symmetry) `gsd_symmetry` | Mirrors a surface or curve in a plane, a point or a line into a new feature. |
| [Scaling](../TOOLS.md#scaling-gsd_scaling) `gsd_scaling` | Scales a surface or curve from a point, or along a plane's normal, into a new feature. |

**Part Design › OPERATIONS › Trim-Split**

| Command | What it does |
|---|---|
| [Split](../TOOLS.md#split-gsd_split) `gsd_split` | Cuts a surface or a curve with a cutting element and keeps one side. |
| [Trim](../TOOLS.md#trim-gsd_trim) `gsd_trim` | Cuts two or more surfaces (or curves) by each other, keeps one side of each and joins them into one surface (or one curve). |
| [Untrim](../TOOLS.md#untrim-gsd_untrim) `gsd_untrim` | Gives faces without their holes, or the whole surfaces they were cut from. |

**Part Design › ANALYSIS › Analyses**

| Command | What it does |
|---|---|
| [Draft Analysis](../TOOLS.md#draft-analysis-gsd_draft_analysis) `gsd_draft_analysis` | Colours surfaces and solids by their draft angle to a pulling direction: enough draft one way, enough the other way, too little between. |
| [Curvature Analysis](../TOOLS.md#curvature-analysis-gsd_curvature_analysis) `gsd_curvature_analysis` | Colours surfaces by their curvature and draws the curvature comb (porcupine) of curves. |
| [Connect Checker](../TOOLS.md#connect-checker-gsd_connect_checker) `gsd_connect_checker` | Checks how surfaces meet along their free edges: the largest distance, angle and jump of curvature between edges that come within a maximum gap. |
| [Distance Analysis](../TOOLS.md#distance-analysis-gsd_distance_analysis) `gsd_distance_analysis` | Colours how far surfaces lie from others, with the side, and closes in on the largest distance. |
| [Light Lines](../TOOLS.md#light-lines-gsd_light_lines) `gsd_light_lines` | Draws lines of light on surfaces: places of the same angle to the light, or straight lamps seen in the surface. |
| [Section Combs](../TOOLS.md#section-combs-gsd_section_combs) `gsd_section_combs` | Cuts surfaces by a row of planes and draws the curvature of every cut as a comb. |
| [Skin Checklist](../TOOLS.md#skin-checklist-gsd_skin_checklist) `gsd_skin_checklist` | Holds surfaces against a list of rules and shows every place that breaks one. |
| [Height Lines](../TOOLS.md#height-lines-gsd_height_lines) `gsd_height_lines` | Draws lines of equal height over surfaces, bodies and meshes, with their numbers. |

**Part Design › CONTROL**

| Command | What it does |
|---|---|
| [Control Points](../TOOLS.md#control-points-ff_control_points) `ff_control_points` | Moves control points of a curve or an untrimmed surface, one, a row, a box or any set of them, with the borders held where they join other skins. |

**Menus**

| Command | What it does |
|---|---|
| [Zebra](../TOOLS.md#zebra-view_zebra) `view_zebra` | Paints stripes of reflected light on the faces, so that a bend in the surface or a kink between two faces shows as a bend or a break in the stripes. |
| [Curvature Comb](../TOOLS.md#curvature-comb-view_curvature_comb) `view_curvature_comb` | Draws a comb on the selected curves, sketch elements and edges: a tooth at each sample, as long as the curvature there, with a line joining the tips. |

<!-- commands: end -->
