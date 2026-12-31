<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Shapes by blocks

A graph of blocks that makes curves, points, bodies and textures by rule.

**Begin.** artisan_create in a part, then artisan_edit adds blocks and wires; artisan_read lists all blocks. ready_graphs opens a finished one.

**Tools.** `tool_sets {"on": "graphs,parameters"}` lists those that are not in the first set.

**Limits.**

- The graph remakes its shape whenever a number changes.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › GRAPH**

- `artisan_create`: Adds a node graph, Artisan.N, to the part: numbers it publishes become parameters of the part, points it publishes become points other features use, and the curves, surfaces and bodies it gives to the part become its body
- `artisan_parameters`: Puts every parameter of the part into the graph as a block: a column for each feature, in a group with its name
- `artisan_leave`: Closes the canvas and goes back to the workbench used before Artisan
- `artisan_insert_file`: Puts blocks saved in a file into the graph, a cluster above all

**Part Design › INPUTS**

- `ab_slider`: Gives a number held between a lowest and a highest value
- `ab_dimension`: A parameter of the part
- `ab_geometry`: Reads geometry of the part by reference: a body, a texture, a mesh, a face, an edge, a sketch, a sketch element, a plane, a point or an axis system's part
- `ab_number`: Gives the numbers typed into it
- `ab_integer`: Gives the whole numbers typed into it
- `ab_toggle`: Gives the true or false values typed into it
- `ab_text`: Gives the texts typed into it
- `ab_dropdown`: Gives the value of the entry chosen in a list of named values
- `ab_text_panel`: Holds text typed on the canvas and gives its lines; a line that reads as a number is one

**Part Design › ITEMS**

- `ab_catalogue`: Items one can buy, of one kind, with what is known of them: gives the values of the one the design uses
- `ab_standard_item`: A screw, a nut, a bearing, a tube or another part of the standard library: its dimensions, holes, mass and solid, for the size chosen or the one that fits a need

**Part Design › MATH**

- `ab_expression`: Evaluates a formula of a, b, c and d in the part's formula language (sqrt, sin, min, units...)
- `ab_macro`: Computes values with a short macro, in the language of Tools > Macros: loops, conditions and functions where blocks would be many
- `ab_add`: Adds two numbers, or two points or vectors (a point and a vector give a point)
- `ab_subtract`: Takes b from a; point minus point is the vector between them
- `ab_multiply`: Multiplies two numbers, or a point or vector by a number
- `ab_divide`: Divides a (a number, point or vector) by the number b; division by zero leaves the item out
- `ab_compare`: Compares a with b by the operator: <, <=, =, !=, > or >=
- `ab_curve_mapper`: Shapes numbers by a curve: the value's place in the source domain (0 to 1) goes through the curve, and the result is placed in the target domain
- `ab_power`: Raises a to the power b
- `ab_round`: Rounds a number to a count of decimal places (half away from zero)
- `ab_min`: Gives the smaller of two numbers
- `ab_max`: Gives the larger of two numbers
- `ab_sin`: The sine of an angle in radians
- `ab_cos`: The cosine of an angle in radians
- `ab_if`: Gives one of two values, as a condition says
- `ab_total`: Adds up a list of numbers
- `ab_remainder`: Divides with a remainder, which is never below zero
- `ab_square_root`: The square root of a number
- `ab_exponential`: e to the power of a number
- `ab_logarithm`: The natural logarithm of a number
- `ab_arc_sine`: The angle, in radians, that has a sine
- `ab_arc_cosine`: The angle, in radians, that has a cosine
- `ab_to_radians`: Turns degrees into radians
- `ab_to_degrees`: Turns radians into degrees
- `ab_text_join`: Writes the values of a list one after the other
- `ab_text_split`: Cuts a text wherever another one stands
- `ab_text_fill`: Puts values into a text at the places {0}, {1} and so on; {0:2} writes two decimals
- `ab_text_replace`: Puts one text in place of another wherever it stands
- `ab_text_length`: Counts the characters of a text
- `ab_absolute`: Drops the sign of a number, or of each coordinate
- `ab_negate`: Changes the sign of a number, point or vector
- `ab_tangent`: The tangent of an angle in radians
- `ab_arc_tangent`: The angle in radians, from -pi to pi, of the direction (x, y)
- `ab_and`: True when both are true
- `ab_or`: True when either is true
- `ab_not`: True when the value is false

**Part Design › LISTS**

- `ab_series`: Makes count numbers from start, each step more than the one before
- `ab_range`: Divides a domain into equal steps: steps + 1 numbers, both ends included
- `ab_list_item`: Gives the item at an index of a list (0 is the first)
- `ab_list_length`: Counts the items of a list
- `ab_cull`: Keeps the items whose pattern value is true
- `ab_dispatch`: Sends each item to a when its pattern value is true, else to b
- `ab_graft`: Puts each item in a branch of its own: item i of {p} goes to {p;i}
- `ab_flatten`: Puts every item in one branch {0}, in path order
- `ab_remap`: Moves a number from a source domain to the same place in a target domain
- `ab_list_shift`: Moves the items of a list towards the start by an offset
- `ab_list_reverse`: Gives the list in the other order
- `ab_list_sort`: Sorts numbers from smallest to largest, equal ones keeping their order
- `ab_simplify`: Takes off the leading path indices that every branch shares
- `ab_branch`: Gives the branch of a tree at a path such as {0;1}
- `ab_sub_list`: Gives a run of items of a list
- `ab_split_list`: Cuts a list in two at an index
- `ab_partition`: Cuts a list into chunks, each a branch of its own
- `ab_insert_items`: Puts items into a list before an index
- `ab_replace_items`: Puts other items at some indices of a list
- `ab_remove_index`: Takes the items at some indices out of a list
- `ab_remove_nth`: Takes every n-th item out of a list
- `ab_repeat_list`: Repeats a list until it has a length
- `ab_duplicate_items`: Gives every item of a list several times
- `ab_weave`: Takes items from several lists in turns, as a pattern of list numbers says
- `ab_distinct`: Gives every value of a list once, in the order they first come
- `ab_compare_lists`: Compares two lists as sets: all their values, those in both, and those in one only
- `ab_find_in_list`: Finds where a value stands in a list
- `ab_choose_stream`: Passes on one of several streams whole, with its branches
- `ab_merge`: Puts several streams into one: branches with the same path are joined, in the order of the inputs
- `ab_entwine`: Puts each stream into branches of its own: the first under {0}, the second under {1}, and so on
- `ab_swap_rows`: Item i of every branch goes into branch {i}: the rows of a table become its columns
- `ab_trim_tree`: Takes the last indices off every path and joins the branches that then have the same one
- `ab_prune_tree`: Takes out the branches with few items
- `ab_unflatten`: Lays the items of a list out in the branches of another tree
- `ab_tree_statistics`: Lists the paths of a tree and how many items each branch has
- `ab_path_mapper`: Moves every item to a path worked out from its old one by a rule: {a;b}(i) to {b;a}(i) swaps two levels
- `ab_random`: Gives numbers spread at random over a domain; the same seed gives the same numbers
- `ab_split_domain`: Cuts a domain into equal parts
- `ab_inside_domain`: Says whether a number lies in a domain, and holds it there
- `ab_domain`: Makes a domain from its two ends
- `ab_bounds`: Gives the domain from the smallest to the largest number of a list
- `ab_explode_tree`: Gives the first four branches of a tree, each on an output of its own

**Part Design › POINTS**

- `ab_point`: Makes a point from its x, y and z
- `ab_plane`: Makes the plane through a point, square to a normal
- `ab_grid`: Makes a rectangular grid of points in a plane: one branch per column (along the plane's x axis), the points of a column going along its y axis
- `ab_deconstruct`: Gives the x, y and z of a point or vector
- `ab_two_points`: Gives the vector from a to b and its length
- `ab_distance`: Gives the distance between two points
- `ab_unit_vector`: Gives the vector of length 1 in the same direction
- `ab_three_points`: Makes the plane through three points
- `ab_plane_axes`: Makes the plane at a point along two directions
- `ab_plane_offset`: Moves a plane along its normal and turns it about it
- `ab_plane_parts`: Takes a plane apart
- `ab_vector_angle`: Measures the angle between two vectors
- `ab_vector_turn`: Turns a vector about an axis
- `ab_polar_point`: Makes a point by its angle and its distance from the origin of a plane
- `ab_polar_grid`: Makes points on rings round the origin of a plane
- `ab_hex_grid`: Makes rows of points in which every point is as far from all its neighbours
- `ab_distinct_points`: Gives points that lie together only once
- `ab_closest_of`: Finds the points of a set that are nearest to a point, the nearest first
- `ab_extreme_point`: Finds the point of geometry that is farthest along a direction
- `ab_plane_between`: Makes the plane between two planes
- `ab_planes_meet`: Gives the line in which two planes meet, as a point on it and its direction
- `ab_scatter`: Scatters points on a surface or inside a body, evenly by area or volume; one seed always gives the same points
- `ab_points_inside`: Says for every point whether it lies inside a body
- `ab_dot_product`: Gives the dot product of a and b
- `ab_cross_product`: Gives the vector square to both a and b (right-handed)
- `ab_amplitude`: Gives the vector in the same direction with the given length
- `ab_point_on_plane`: Gives the point at (u, v) in a plane's own axes
- `ab_vertices`: Gives the vertices of a curve, surface or body as points, in order

**Part Design › CURVES**

- `ab_circle`: Makes a circle in a plane, centred on the plane's origin
- `ab_curve_divide`: Gives points spaced equally along a curve, by count or by distance, with the tangent and a frame square to the curve at each (a closed curve does not repeat its first point)
- `ab_line`: Makes the straight line from a start point to an end point
- `ab_rectangle`: Makes a rectangle in a plane, centred on its origin, its sides along the plane's axes
- `ab_polyline`: Joins points by straight lines, in order; closed, it comes back to the first point
- `ab_spline`: Makes a smooth curve through points, in order
- `ab_curve_offset`: Moves a planar curve sideways in its plane by a distance: a closed curve outward for a positive distance and inward for a negative one, an open curve to the left of its direction
- `ab_curve_fillet`: Rounds every sharp corner of a curve with an arc of a radius, tangent to both sides: lines in space as a polyline's corners, lines and arcs in a plane as the sketch's Corner tool
- `ab_arc`: Makes an arc of a circle in a plane, centred on its origin, from a start angle to an end angle (radians, about the plane's normal from its x axis)
- `ab_curve_join`: Joins curves whose ends meet into one curve, in any order and direction, as the Join tool does; curves that do not all meet in one chain are refused with the widest gap
- `ab_curve_project`: Projects a curve onto a surface or the faces of a body, square to them or along a direction; the parts that fall beside the faces are left out
- `ab_curve_evaluate`: Gives the point, tangent and square frame at a share of a curve's length (0 its start, 1 its end)
- `ab_helix`: Winds a curve round the normal of a plane
- `ab_spiral`: Winds a flat curve from one radius to another
- `ab_spine`: Makes the smooth curve that passes square through planes
- `ab_polygon`: Makes a regular polygon
- `ab_ellipse`: Makes an ellipse along the axes of a plane
- `ab_isocurve`: Makes the curve of a face through a point along which one parameter of the face stays the same
- `ab_boundary`: Gives the free edges of a surface
- `ab_split_curve`: Cuts a curve at points that lie on it
- `ab_section`: Gives the curve in which a plane cuts a surface or body
- `ab_parallel`: Makes the curve that runs beside another on a face
- `ab_extrapolate`: Makes a curve or surface longer at the end or edge nearest to a point
- `ab_connect`: Joins two curves by a smooth one, from the ends nearest each other or from points on them
- `ab_trim`: Cuts two curves or two surfaces by each other and joins what is kept
- `ab_pieces`: Takes a curve or surface apart into the pieces that hang together, as Disassemble does
- `ab_near`: Keeps the piece of a curve or surface that is nearest to something else
- `ab_invert`: Lets a curve run the other way, or a surface show its other side
- `ab_text_outlines`: Writes a line of text as outlines in a plane, to extrude, cut or lay onto a surface
- `ab_table_curve`: Reads the points of a table of numbers and draws the curve through them
- `ab_curve_closest`: Finds the place of a curve nearest to a point: where it is, how far along the curve, and how the curve runs and bends there
- `ab_curve_points`: Gives the control points and weights of a curve, piece after piece
- `ab_curve_corners`: Finds where a curve turns at once
- `ab_curve_values`: Gives a curve's length, its two ends, whether it is closed, and its plane when it is planar
- `ab_offset_space`: Moves every point of a curve, planar or not, sideways by a distance: square to the curve and to a direction (the side a road's edge takes from its centre line, with the direction up)
- `ab_project_plane`: Projects a curve onto a plane, square to it or along a direction; lines, arcs and splines keep their exact form
- `ab_curves_meet`: Gives the points where two curves meet or cross
- `ab_curve_meets_surface`: Gives the points where a curve passes through a surface or the faces of a body, and the stretches where it lies on them, as the Intersection tool does

**Part Design › SURFACES**

- `ab_surface_extrude`: Pushes planar curves, open or closed, along a direction into a surface, as the Extrude surface tool does: a line gives a flat strip, a closed curve a tube open at both ends
- `ab_surface_sweep`: Sweeps a profile curve along a path curve, as an explicit Sweep does: the profile as it is placed (usually at the path's start) is carried along the path, turning with it
- `ab_pipe`: Sweeps a circle of a radius about a centre curve, as a circle Sweep does; the centre curve must be smooth (round its corners first)
- `ab_pipe_variable`: Sweeps a circle about a smooth centre curve with a radius that changes along it: each radius at its place (a fraction of the curve's length, 0 at the start, 1 at the end; spread evenly when no places are given), a smooth step between them
- `ab_surface_divide`: Divides one face of a surface or body into a grid of U x V cells over its parameters (or by equal lengths), and gives the points, normals and frames at the cell corners (or centres), one branch per U column, with the cells inside the face as surfaces
- `ab_faces`: Gives the faces of a surface or body, in order, each as a surface of its own, with its centre, outward normal there and area
- `ab_edges`: Gives the edges of a curve, surface or body as curves with their indices (for Fillet and Chamfer), midpoints and lengths; a type and a direction choose among them, as a selection filter does
- `ab_faces_toward`: Gives the indices of the faces of a body that look in a direction, the outermost first
- `ab_surface_revolve`: Turns a curve about an axis into a surface
- `ab_fill`: Closes a boundary of curves with a surface
- `ab_surface_sections`: Lays a surface through curves, one after the other
- `ab_surface_between`: Joins two curves by straight lines
- `ab_network`: Lays a surface over a net of curves in two directions
- `ab_surface_offset`: Makes the surface at a distance from another
- `ab_thicken`: Gives a surface a thickness and makes it a body
- `ab_join`: Makes one of surfaces, or curves, that meet
- `ab_blend`: Lays a surface between two curves, smooth with the surfaces they lie on
- `ab_cylinder`: Lays a round tube surface about a line, open at both ends
- `ab_copy_faces`: Copies faces of a body or surface into one surface, as Extract does
- `ab_untrim`: Gives faces back without their borders, or without their holes only
- `ab_healing`: Joins surfaces and closes the gaps between them, or smooths the edges they meet at
- `ab_surface_evaluate`: Reads a face at a place given by two numbers from 0 to 1: the point, the normal, a frame that touches it there, and how it bends
- `ab_surface_closest`: Finds the place of a surface or body nearest to a point: where it is, on which face, and its two numbers there
- `ab_surface_part`: Takes the part of a face between two numbers each way, from 0 to 1
- `ab_surface_of_points`: Makes a smooth surface that is pulled towards the points of a net; it begins and ends at the corners of the net
- `ab_surfaces_meet`: Gives the curve where two surfaces or bodies' faces meet, trimmed to the faces, as the Intersection tool does

**Part Design › BODIES**

- `ab_extrude`: Makes a body from closed planar curves pushed along their plane's normal, as a Pad does: curves inside others make holes, separate profiles make separate lumps of one body
- `ab_boolean`: Combines a body with tools, one after the other: union, difference (the tools are cut away) or intersection
- `ab_revolve`: Makes a body by turning closed planar curves about an axis in their plane, as a Shaft does
- `ab_loft`: Makes a closed body through closed planar sections, in order, capped at both ends, as a Multi-sections Solid does
- `ab_box`: Makes a box along a plane's axes, from its origin or centred on it
- `ab_cap`: Closes a surface into a body: its open boundaries are filled, flat where they are planar
- `ab_solid_fillet`: Rounds edges of a body by index with a constant radius, as an Edge Fillet does; edges tangent to them follow
- `ab_solid_chamfer`: Bevels edges of a body by index with one length on both faces or one for each, as a Chamfer does; edges tangent to them follow
- `ab_pad`: Adds a profile, given a length along its normal, to a body
- `ab_pocket`: Cuts a profile out of a body, against the normal of its plane
- `ab_hole`: Drills a hole of a given depth into a body at every place, against the normal of the place's plane; a point drills downwards
- `ab_rib`: Sweeps a closed profile along a smooth curve into a body
- `ab_slot`: Cuts out of a body what a closed profile sweeps along a smooth curve
- `ab_stiffener`: Fills the corner between a profile of lines and arcs and the body, as thick as said
- `ab_shell`: Hollows a body out to a wall thickness, open at some faces
- `ab_sphere`: Makes a ball
- `ab_thickness`: Moves faces of a body outwards, or inwards below zero
- `ab_draft`: Tilts faces of a body so that it leaves a mould along the normal of a plane
- `ab_split`: Cuts a body, surface or curve in two by a plane or a surface
- `ab_sew`: Makes a surface a part of the skin of a body: material is added or taken away up to it
- `ab_remove_faces`: Takes faces away and closes the body by its other faces
- `ab_fillet_variable`: Rounds edges of a body with a radius that changes along them
- `ab_fillet_faces`: Rolls a ball between two faces of a body, also where they share no edge
- `ab_fillet_over`: Puts a round in the place of a face, tangent to it and to the faces on both sides
- `ab_cut_pieces`: Cuts a body with many planes and surfaces and keeps all the pieces

**Part Design › TRANSFORM**

- `ab_move`: Moves geometry by a vector
- `ab_rotate`: Turns geometry about an axis by an angle in radians (right-hand rule)
- `ab_mirror`: Mirrors geometry in a plane
- `ab_scale`: Scales geometry about a point by a factor, the same in every direction
- `ab_pattern_rectangular`: Copies geometry in rows and columns
- `ab_pattern_circular`: Copies geometry round an axis
- `ab_pattern_points`: Copies geometry from one point to each of several
- `ab_orient`: Moves geometry as one plane is laid on another
- `ab_stretch`: Scales geometry by a ratio of its own along each axis of a plane
- `ab_bend`: Bends geometry so that a straight axis becomes an arc of the same length
- `ab_twist`: Turns geometry about an axis, more and more from its start to its end
- `ab_taper`: Makes geometry narrower or wider from the start of an axis to its end
- `ab_shear`: Leans geometry over: its end moves sideways and its start stays
- `ab_pull`: Pulls geometry out at a point, less and less away from it

**Part Design › TEXTURES**

- `ab_tpms_fill`: Fills a body with a wavy wall that repeats in all directions, as TPMS Fill does
- `ab_lattice_fill`: Fills a body with struts that repeat in all directions, as Lattice Fill does
- `ab_field_shell`: Keeps a wall inside the surface of a body or field
- `ab_field_boolean`: Joins fields and bodies, cuts them from each other or keeps what they share, with a blend if wanted
- `ab_mesh`: Lays triangles over the surface of a body or field, as Convert to Mesh does
- `ab_infill`: Fills a body as a 3D printer does, with walls or branches along a build direction and a skin, as Infill does
- `ab_voronoi_fill`: Fills a body with walls between scattered points, as Voronoi Fill does
- `ab_field_offset`: Grows a body or field on all sides, or shrinks it below zero
- `ab_voxel_grid`: Samples a body or field into voxels, so that what follows is quick and its walls are even, as Voxel Grid does
- `ab_sizes_near`: Gives a size that changes with the distance from the surface of a body or field, for walls and struts
- `ab_sizes_along`: Gives a size that changes from one point to another and is the same across, for walls and struts
- `ab_field_values`: Reads a field at points: below zero inside a body, and how it changes there
- `ab_mesh_to_solid`: Makes a body of a mesh or field, as Convert to Solid does
- `ab_mesh_sizes`: Gives the area, the volume and the number of triangles of a mesh
- `ab_mesh_parts`: Takes a mesh apart into its points and the three point numbers of every triangle
- `ab_mesh_of_points`: Makes a mesh of points and three point numbers for every triangle, counter-clockwise seen from outside
- `ab_mesh_boolean`: Joins closed meshes, cuts them from each other or keeps what they share

**Part Design › OUTPUT**

- `ab_output`: Makes geometry the Artisan feature's result in the part: bodies are united into one solid, else surfaces are shown as one surface body, else curves as one wire body
- `ab_texture_output`: Makes fields, or meshes, the Artisan feature's result in the part, joined into one
- `ab_panel`: Shows the data on a wire, branch by branch: numbers, points, text and a summary of each curve, surface or body
- `ab_measure`: Measures geometry: a curve's length, a surface's area, a body's volume and area, the centroid and the bounding box. 'exact' tells whether every number is exact (else accurate to about 1e-9)
- `ab_closest_point`: Gives the point of a curve, surface or body nearest to a point, and the distance
- `ab_mass`: Weighs a body made of a material
- `ab_distance_between`: Measures the shortest distance between two pieces of geometry
- `ab_clash`: Says whether two bodies run into each other, touch or are clear, by how much, and gives the volume they share
- `ab_publish_number`: Marks numbers to publish: each becomes a parameter of the part
- `ab_publish_point`: Marks points to publish: each becomes a point of the part

## Recipe: Artisan graph

A body built from blocks and controlled by a parameter of the part. `artisan_read` without arguments lists every block with
its inputs, outputs and options.

```jsonl
new_document {}
add_parameter {"kind":"Length","name":"Radius","value":30}
artisan_create {}
artisan_edit {"feature":"Artisan.1","edits":[{"edit":"add_node","type":"part.parameter@1","at":[0,0]},{"edit":"add_node","type":"curve.polygon@1","at":[200,0]},{"edit":"add_node","type":"solid.extrude@1","at":[400,0]},{"edit":"add_node","type":"part.output@1","at":[600,0]}]}
artisan_edit {"feature":"Artisan.1","edits":[{"edit":"set_option","node":1,"name":"parameter","value":{"Text":"Radius"}},{"edit":"set_constant","node":2,"port":"sides","values":[{"Integer":6}]},{"edit":"set_constant","node":3,"port":"height","values":[{"Number":15}]},{"edit":"connect","from":{"node":1,"port":"value"},"to":{"node":2,"port":"radius"}},{"edit":"connect","from":{"node":2,"port":"curve"},"to":{"node":3,"port":"profile"}},{"edit":"connect","from":{"node":3,"port":"body"},"to":{"node":4,"port":"geometry"}}]}
set_parameter {"parameter":"Radius","value":40}
artisan_read {"feature":"Artisan.1"}
save_file {"path":"hexagon.kpart"}
```

The reply to `add_node` contains the number of the new block. `states` in the last answer shows whether each block is `ok`. The
volume grew from 35 074 to 62 354 mm³.

`ready_graphs` lists ready-made graphs and opens one. `catalogue_file` fills a block of items from a table:
`{"action":"fill","feature":"Artisan.1","node":1,"path":"screws.csv"}`.

## Then

[Lattices and textures](lattice.md), [Parameters](sizes.md), [Find the best size](best_size.md). More: [the chapter of the guide](../artisan.md).
