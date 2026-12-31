# Artisan graph

Artisan lets you build shapes from blocks connected by wires. Use it when a shape follows a rule: a hundred holes
whose size depends on their position, a cage built from cross-sections, or a pattern that follows a surface.

A graph is a feature of the part, shown as `Artisan.1` in the tree. It can read the part's parameters and faces, and
later features can use what it creates.

## Example: a hexagonal block controlled by a parameter

1. Open **Formula...** and create a parameter of type Length with the name `Radius` and the value `30`.
2. Choose **Artisan Graph** in the Tools menu. The canvas opens next to the view.
3. Double-click an empty area of the canvas, type `parameter` and press Enter. This adds the **Part parameter** block.
   Choose `Radius` in its settings.
4. Add **Polygon**, **Extrude** and **Output to part** in the same way.
5. Drag a wire from the output of Part parameter to the radius input of Polygon. Then connect Polygon to Extrude, and
   Extrude to Output to part.
6. In the settings next to the canvas, set Polygon to `6` sides and Extrude to a height of `15`.

The body appears in the view. Change `Radius` to 40, and its volume grows from 35 074 to 62 354 mm³.

## Working on the canvas

| Action | Result |
|---|---|
| Double-click, or press Tab | Search for a block. Type a number to get a slider, or `0<6<12` for a slider with limits |
| Drag from an output on the right of a block to an input on the left of another | Add a wire. Hold Shift to add another one, Ctrl to remove one |
| Turn the wheel, or drag with the middle button | Zoom or pan |
| Press Home | Show the whole graph |

If something looks wrong, connect a **Value viewer**. It shows what travels along a wire.

## Connecting the graph to the part

- **From Selection** creates blocks for the faces and edges selected in the view.
- **Parameters to Blocks** adds a block for every parameter of the part. If you connect a wire to such a block, the
  graph controls the parameter.
- You can publish a number or a point, which then becomes a parameter or a point of the part. **User Pattern** can
  place holes on published points.
- **Blocks from File...** loads blocks saved from another graph.

## Catalogue items

The **Catalogue** block holds a table of items you can buy. Paste it from a spreadsheet, including the header
row, with units in brackets (`Bore (mm)`, `Price (EUR)`). Each column becomes an output.

1. Choose an item in the settings, or describe what you need: `load >= 1850 and bore = shaft`. There is no column
   called `shaft`, so it becomes an input.
2. In `best`, enter the column that decides between matching items, such as the mass.
3. In `count`, enter how many you need.
4. **Part List** shows all chosen items with their order number, quantity, mass and price. An empty cell is shown as "not
   known" and is never counted as 0.

The **Standard Part** block does the same for screws, nuts, bearings and tubes, and also provides their solids.

## Creating your own blocks

- To combine several blocks into one, select them and choose **Make Cluster** in their menu. Double-click the cluster to
  edit what is inside.
- **Ports and Settings** lets you name the cluster's ports and choose which inner settings appear on the closed
  block.
- **Save to Library** stores a cluster in a folder that several people can share. **Library** in the header lists what
  is there. Blocks are inserted as copies; if you turn **Link** on, the block tells you when the library has a different
  version.
- The **Macro** block replaces a large group of blocks with a few lines of script. It cannot change the part.

## Troubleshooting

| Problem | What to do |
|---|---|
| A block is red | Click it. The settings give the reason |
| A wire is refused | The two ends carry different types of data. The reason appears next to the cursor |
| There are too many results | Every item of one list was combined with every item of another. Change how the lists are paired in the inspector |
| "More than a whole turn", or something rotates too far | A port with **rad** after its name expects radians. For degrees, enter `90 deg` or `90°` |
| "Would depend on itself" | The graph reads something that it creates. Take the geometry from an earlier feature |

## Limits

Blocks can do what the workbenches do, but for a single hole the Hole tool is quicker. Large graphs with long lists of
bodies take time to update after every change, so work with a few items until the rule is right.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › GRAPH**

| Command | What it does |
|---|---|
| [Artisan Graph](../TOOLS.md#artisan-graph-artisan_create) `artisan_create` | Adds a node graph, Artisan.N, to the part: numbers it publishes become parameters of the part, points it publishes become points other features use, and the curves, surfaces and bodies it gives to the part become its body. |
| [Parameters to Blocks](../TOOLS.md#parameters-to-blocks-artisan_parameters) `artisan_parameters` | Puts every parameter of the part into the graph as a block: a column for each feature, in a group with its name. |
| [Leave Graph](../TOOLS.md#leave-graph-artisan_leave) `artisan_leave` | Closes the canvas and goes back to the workbench used before Artisan. |
| [Blocks from File](../TOOLS.md#blocks-from-file-artisan_insert_file) `artisan_insert_file` | Puts blocks saved in a file into the graph, a cluster above all. |

**Part Design › INPUTS**

| Command | What it does |
|---|---|
| [Slider Block](../TOOLS.md#slider-block-ab_slider) `ab_slider` | Gives a number held between a lowest and a highest value. |
| [Dimension Block](../TOOLS.md#dimension-block-ab_dimension) `ab_dimension` | A parameter of the part. |
| [Part geometry Block](../TOOLS.md#part-geometry-block-ab_geometry) `ab_geometry` | Reads geometry of the part by reference: a body, a texture, a mesh, a face, an edge, a sketch, a sketch element, a plane, a point or an axis system's part. |
| [Number Block](../TOOLS.md#number-block-ab_number) `ab_number` | Gives the numbers typed into it. |
| [Integer Block](../TOOLS.md#integer-block-ab_integer) `ab_integer` | Gives the whole numbers typed into it. |
| [Toggle Block](../TOOLS.md#toggle-block-ab_toggle) `ab_toggle` | Gives the true or false values typed into it. |
| [Text Block](../TOOLS.md#text-block-ab_text) `ab_text` | Gives the texts typed into it. |
| [Drop-down Block](../TOOLS.md#drop-down-block-ab_dropdown) `ab_dropdown` | Gives the value of the entry chosen in a list of named values. |
| [Text panel Block](../TOOLS.md#text-panel-block-ab_text_panel) `ab_text_panel` | Holds text typed on the canvas and gives its lines; a line that reads as a number is one. |

**Part Design › ITEMS**

| Command | What it does |
|---|---|
| [Catalogue Block](../TOOLS.md#catalogue-block-ab_catalogue) `ab_catalogue` | Items one can buy, of one kind, with what is known of them: gives the values of the one the design uses. |
| [Standard Part Block](../TOOLS.md#standard-part-block-ab_standard_item) `ab_standard_item` | A screw, a nut, a bearing, a tube or another part of the standard library: its dimensions, holes, mass and solid, for the size chosen or the one that fits a need. |

**Part Design › MATH**

| Command | What it does |
|---|---|
| [Expression Block](../TOOLS.md#expression-block-ab_expression) `ab_expression` | Evaluates a formula of a, b, c and d in the part's formula language (sqrt, sin, min, units...). |
| [Macro Block](../TOOLS.md#macro-block-ab_macro) `ab_macro` | Computes values with a short macro, in the language of Tools > Macros: loops, conditions and functions where blocks would be many. |
| [Add Block](../TOOLS.md#add-block-ab_add) `ab_add` | Adds two numbers, or two points or vectors (a point and a vector give a point). |
| [Subtract Block](../TOOLS.md#subtract-block-ab_subtract) `ab_subtract` | Takes b from a; point minus point is the vector between them. |
| [Multiply Block](../TOOLS.md#multiply-block-ab_multiply) `ab_multiply` | Multiplies two numbers, or a point or vector by a number. |
| [Divide Block](../TOOLS.md#divide-block-ab_divide) `ab_divide` | Divides a (a number, point or vector) by the number b; division by zero leaves the item out. |
| [Compare Block](../TOOLS.md#compare-block-ab_compare) `ab_compare` | Compares a with b by the operator: <, <=, =, !=, > or >=. |
| [Graph mapper Block](../TOOLS.md#graph-mapper-block-ab_curve_mapper) `ab_curve_mapper` | Shapes numbers by a curve: the value's place in the source domain (0 to 1) goes through the curve, and the result is placed in the target domain. |
| [Power Block](../TOOLS.md#power-block-ab_power) `ab_power` | Raises a to the power b. |
| [Round Block](../TOOLS.md#round-block-ab_round) `ab_round` | Rounds a number to a count of decimal places (half away from zero). |
| [Smaller Block](../TOOLS.md#smaller-block-ab_min) `ab_min` | Gives the smaller of two numbers. |
| [Larger Block](../TOOLS.md#larger-block-ab_max) `ab_max` | Gives the larger of two numbers. |
| [Sine Block](../TOOLS.md#sine-block-ab_sin) `ab_sin` | The sine of an angle in radians. |
| [Cosine Block](../TOOLS.md#cosine-block-ab_cos) `ab_cos` | The cosine of an angle in radians. |
| [If Block](../TOOLS.md#if-block-ab_if) `ab_if` | Gives one of two values, as a condition says. |
| [Total Block](../TOOLS.md#total-block-ab_total) `ab_total` | Adds up a list of numbers. |
| [Remainder Block](../TOOLS.md#remainder-block-ab_remainder) `ab_remainder` | Divides with a remainder, which is never below zero. |
| [Square root Block](../TOOLS.md#square-root-block-ab_square_root) `ab_square_root` | The square root of a number. |
| [Exponential Block](../TOOLS.md#exponential-block-ab_exponential) `ab_exponential` | e to the power of a number. |
| [Logarithm Block](../TOOLS.md#logarithm-block-ab_logarithm) `ab_logarithm` | The natural logarithm of a number. |
| [Arc sine Block](../TOOLS.md#arc-sine-block-ab_arc_sine) `ab_arc_sine` | The angle, in radians, that has a sine. |
| [Arc cosine Block](../TOOLS.md#arc-cosine-block-ab_arc_cosine) `ab_arc_cosine` | The angle, in radians, that has a cosine. |
| [To radians Block](../TOOLS.md#to-radians-block-ab_to_radians) `ab_to_radians` | Turns degrees into radians. |
| [To degrees Block](../TOOLS.md#to-degrees-block-ab_to_degrees) `ab_to_degrees` | Turns radians into degrees. |
| [Join text Block](../TOOLS.md#join-text-block-ab_text_join) `ab_text_join` | Writes the values of a list one after the other. |
| [Split text Block](../TOOLS.md#split-text-block-ab_text_split) `ab_text_split` | Cuts a text wherever another one stands. |
| [Fill in text Block](../TOOLS.md#fill-in-text-block-ab_text_fill) `ab_text_fill` | Puts values into a text at the places {0}, {1} and so on; {0:2} writes two decimals. |
| [Replace text Block](../TOOLS.md#replace-text-block-ab_text_replace) `ab_text_replace` | Puts one text in place of another wherever it stands. |
| [Text length Block](../TOOLS.md#text-length-block-ab_text_length) `ab_text_length` | Counts the characters of a text. |
| [Absolute Block](../TOOLS.md#absolute-block-ab_absolute) `ab_absolute` | Drops the sign of a number, or of each coordinate. |
| [Negate Block](../TOOLS.md#negate-block-ab_negate) `ab_negate` | Changes the sign of a number, point or vector. |
| [Tangent Block](../TOOLS.md#tangent-block-ab_tangent) `ab_tangent` | The tangent of an angle in radians. |
| [Angle of y over x Block](../TOOLS.md#angle-of-y-over-x-block-ab_arc_tangent) `ab_arc_tangent` | The angle in radians, from -pi to pi, of the direction (x, y). |
| [And Block](../TOOLS.md#and-block-ab_and) `ab_and` | True when both are true. |
| [Or Block](../TOOLS.md#or-block-ab_or) `ab_or` | True when either is true. |
| [Not Block](../TOOLS.md#not-block-ab_not) `ab_not` | True when the value is false. |

**Part Design › LISTS**

| Command | What it does |
|---|---|
| [Series Block](../TOOLS.md#series-block-ab_series) `ab_series` | Makes count numbers from start, each step more than the one before. |
| [Range Block](../TOOLS.md#range-block-ab_range) `ab_range` | Divides a domain into equal steps: steps + 1 numbers, both ends included. |
| [List item Block](../TOOLS.md#list-item-block-ab_list_item) `ab_list_item` | Gives the item at an index of a list (0 is the first). |
| [List length Block](../TOOLS.md#list-length-block-ab_list_length) `ab_list_length` | Counts the items of a list. |
| [Cull pattern Block](../TOOLS.md#cull-pattern-block-ab_cull) `ab_cull` | Keeps the items whose pattern value is true. |
| [Dispatch Block](../TOOLS.md#dispatch-block-ab_dispatch) `ab_dispatch` | Sends each item to a when its pattern value is true, else to b. |
| [Graft tree Block](../TOOLS.md#graft-tree-block-ab_graft) `ab_graft` | Puts each item in a branch of its own: item i of {p} goes to {p;i}. |
| [Flatten tree Block](../TOOLS.md#flatten-tree-block-ab_flatten) `ab_flatten` | Puts every item in one branch {0}, in path order. |
| [Remap Block](../TOOLS.md#remap-block-ab_remap) `ab_remap` | Moves a number from a source domain to the same place in a target domain. |
| [Shift list Block](../TOOLS.md#shift-list-block-ab_list_shift) `ab_list_shift` | Moves the items of a list towards the start by an offset. |
| [Reverse list Block](../TOOLS.md#reverse-list-block-ab_list_reverse) `ab_list_reverse` | Gives the list in the other order. |
| [Sort list Block](../TOOLS.md#sort-list-block-ab_list_sort) `ab_list_sort` | Sorts numbers from smallest to largest, equal ones keeping their order. |
| [Simplify tree Block](../TOOLS.md#simplify-tree-block-ab_simplify) `ab_simplify` | Takes off the leading path indices that every branch shares. |
| [Tree branch Block](../TOOLS.md#tree-branch-block-ab_branch) `ab_branch` | Gives the branch of a tree at a path such as {0;1}. |
| [Sub list Block](../TOOLS.md#sub-list-block-ab_sub_list) `ab_sub_list` | Gives a run of items of a list. |
| [Split list Block](../TOOLS.md#split-list-block-ab_split_list) `ab_split_list` | Cuts a list in two at an index. |
| [Partition list Block](../TOOLS.md#partition-list-block-ab_partition) `ab_partition` | Cuts a list into chunks, each a branch of its own. |
| [Insert items Block](../TOOLS.md#insert-items-block-ab_insert_items) `ab_insert_items` | Puts items into a list before an index. |
| [Replace items Block](../TOOLS.md#replace-items-block-ab_replace_items) `ab_replace_items` | Puts other items at some indices of a list. |
| [Remove by index Block](../TOOLS.md#remove-by-index-block-ab_remove_index) `ab_remove_index` | Takes the items at some indices out of a list. |
| [Remove every n-th Block](../TOOLS.md#remove-every-n-th-block-ab_remove_nth) `ab_remove_nth` | Takes every n-th item out of a list. |
| [Repeat list Block](../TOOLS.md#repeat-list-block-ab_repeat_list) `ab_repeat_list` | Repeats a list until it has a length. |
| [Duplicate items Block](../TOOLS.md#duplicate-items-block-ab_duplicate_items) `ab_duplicate_items` | Gives every item of a list several times. |
| [Weave lists Block](../TOOLS.md#weave-lists-block-ab_weave) `ab_weave` | Takes items from several lists in turns, as a pattern of list numbers says. |
| [Distinct values Block](../TOOLS.md#distinct-values-block-ab_distinct) `ab_distinct` | Gives every value of a list once, in the order they first come. |
| [Compare lists Block](../TOOLS.md#compare-lists-block-ab_compare_lists) `ab_compare_lists` | Compares two lists as sets: all their values, those in both, and those in one only. |
| [Find in list Block](../TOOLS.md#find-in-list-block-ab_find_in_list) `ab_find_in_list` | Finds where a value stands in a list. |
| [Choose stream Block](../TOOLS.md#choose-stream-block-ab_choose_stream) `ab_choose_stream` | Passes on one of several streams whole, with its branches. |
| [Merge Block](../TOOLS.md#merge-block-ab_merge) `ab_merge` | Puts several streams into one: branches with the same path are joined, in the order of the inputs. |
| [Entwine Block](../TOOLS.md#entwine-block-ab_entwine) `ab_entwine` | Puts each stream into branches of its own: the first under {0}, the second under {1}, and so on. |
| [Swap rows and columns Block](../TOOLS.md#swap-rows-and-columns-block-ab_swap_rows) `ab_swap_rows` | Item i of every branch goes into branch {i}: the rows of a table become its columns. |
| [Trim tree Block](../TOOLS.md#trim-tree-block-ab_trim_tree) `ab_trim_tree` | Takes the last indices off every path and joins the branches that then have the same one. |
| [Prune tree Block](../TOOLS.md#prune-tree-block-ab_prune_tree) `ab_prune_tree` | Takes out the branches with few items. |
| [Unflatten tree Block](../TOOLS.md#unflatten-tree-block-ab_unflatten) `ab_unflatten` | Lays the items of a list out in the branches of another tree. |
| [Tree statistics Block](../TOOLS.md#tree-statistics-block-ab_tree_statistics) `ab_tree_statistics` | Lists the paths of a tree and how many items each branch has. |
| [Path mapper Block](../TOOLS.md#path-mapper-block-ab_path_mapper) `ab_path_mapper` | Moves every item to a path worked out from its old one by a rule: {a;b}(i) to {b;a}(i) swaps two levels. |
| [Random Block](../TOOLS.md#random-block-ab_random) `ab_random` | Gives numbers spread at random over a domain; the same seed gives the same numbers. |
| [Split domain Block](../TOOLS.md#split-domain-block-ab_split_domain) `ab_split_domain` | Cuts a domain into equal parts. |
| [Inside domain Block](../TOOLS.md#inside-domain-block-ab_inside_domain) `ab_inside_domain` | Says whether a number lies in a domain, and holds it there. |
| [Domain Block](../TOOLS.md#domain-block-ab_domain) `ab_domain` | Makes a domain from its two ends. |
| [Bounds Block](../TOOLS.md#bounds-block-ab_bounds) `ab_bounds` | Gives the domain from the smallest to the largest number of a list. |
| [Explode tree Block](../TOOLS.md#explode-tree-block-ab_explode_tree) `ab_explode_tree` | Gives the first four branches of a tree, each on an output of its own. |

**Part Design › POINTS**

| Command | What it does |
|---|---|
| [Construct point Block](../TOOLS.md#construct-point-block-ab_point) `ab_point` | Makes a point from its x, y and z. |
| [Plane from point and normal Block](../TOOLS.md#plane-from-point-and-normal-block-ab_plane) `ab_plane` | Makes the plane through a point, square to a normal. |
| [Point grid Block](../TOOLS.md#point-grid-block-ab_grid) `ab_grid` | Makes a rectangular grid of points in a plane: one branch per column (along the plane's x axis), the points of a column going along its y axis. |
| [Deconstruct point Block](../TOOLS.md#deconstruct-point-block-ab_deconstruct) `ab_deconstruct` | Gives the x, y and z of a point or vector. |
| [Vector two points Block](../TOOLS.md#vector-two-points-block-ab_two_points) `ab_two_points` | Gives the vector from a to b and its length. |
| [Distance Block](../TOOLS.md#distance-block-ab_distance) `ab_distance` | Gives the distance between two points. |
| [Unit vector Block](../TOOLS.md#unit-vector-block-ab_unit_vector) `ab_unit_vector` | Gives the vector of length 1 in the same direction. |
| [Plane through three points Block](../TOOLS.md#plane-through-three-points-block-ab_three_points) `ab_three_points` | Makes the plane through three points. |
| [Plane from axes Block](../TOOLS.md#plane-from-axes-block-ab_plane_axes) `ab_plane_axes` | Makes the plane at a point along two directions. |
| [Move plane Block](../TOOLS.md#move-plane-block-ab_plane_offset) `ab_plane_offset` | Moves a plane along its normal and turns it about it. |
| [Plane parts Block](../TOOLS.md#plane-parts-block-ab_plane_parts) `ab_plane_parts` | Takes a plane apart. |
| [Angle between Block](../TOOLS.md#angle-between-block-ab_vector_angle) `ab_vector_angle` | Measures the angle between two vectors. |
| [Turn vector Block](../TOOLS.md#turn-vector-block-ab_vector_turn) `ab_vector_turn` | Turns a vector about an axis. |
| [Polar point Block](../TOOLS.md#polar-point-block-ab_polar_point) `ab_polar_point` | Makes a point by its angle and its distance from the origin of a plane. |
| [Polar grid Block](../TOOLS.md#polar-grid-block-ab_polar_grid) `ab_polar_grid` | Makes points on rings round the origin of a plane. |
| [Triangular grid Block](../TOOLS.md#triangular-grid-block-ab_hex_grid) `ab_hex_grid` | Makes rows of points in which every point is as far from all its neighbours. |
| [Distinct points Block](../TOOLS.md#distinct-points-block-ab_distinct_points) `ab_distinct_points` | Gives points that lie together only once. |
| [Closest points Block](../TOOLS.md#closest-points-block-ab_closest_of) `ab_closest_of` | Finds the points of a set that are nearest to a point, the nearest first. |
| [Extreme point Block](../TOOLS.md#extreme-point-block-ab_extreme_point) `ab_extreme_point` | Finds the point of geometry that is farthest along a direction. |
| [Plane between Block](../TOOLS.md#plane-between-block-ab_plane_between) `ab_plane_between` | Makes the plane between two planes. |
| [Planes meet Block](../TOOLS.md#planes-meet-block-ab_planes_meet) `ab_planes_meet` | Gives the line in which two planes meet, as a point on it and its direction. |
| [Scatter points Block](../TOOLS.md#scatter-points-block-ab_scatter) `ab_scatter` | Scatters points on a surface or inside a body, evenly by area or volume; one seed always gives the same points. |
| [Points inside a body Block](../TOOLS.md#points-inside-a-body-block-ab_points_inside) `ab_points_inside` | Says for every point whether it lies inside a body. |
| [Dot product Block](../TOOLS.md#dot-product-block-ab_dot_product) `ab_dot_product` | Gives the dot product of a and b. |
| [Cross product Block](../TOOLS.md#cross-product-block-ab_cross_product) `ab_cross_product` | Gives the vector square to both a and b (right-handed). |
| [Amplitude Block](../TOOLS.md#amplitude-block-ab_amplitude) `ab_amplitude` | Gives the vector in the same direction with the given length. |
| [Point on plane Block](../TOOLS.md#point-on-plane-block-ab_point_on_plane) `ab_point_on_plane` | Gives the point at (u, v) in a plane's own axes. |
| [Vertices of body Block](../TOOLS.md#vertices-of-body-block-ab_vertices) `ab_vertices` | Gives the vertices of a curve, surface or body as points, in order. |

**Part Design › CURVES**

| Command | What it does |
|---|---|
| [Circle Block](../TOOLS.md#circle-block-ab_circle) `ab_circle` | Makes a circle in a plane, centred on the plane's origin. |
| [Divide curve Block](../TOOLS.md#divide-curve-block-ab_curve_divide) `ab_curve_divide` | Gives points spaced equally along a curve, by count or by distance, with the tangent and a frame square to the curve at each (a closed curve does not repeat its first point). |
| [Line Block](../TOOLS.md#line-block-ab_line) `ab_line` | Makes the straight line from a start point to an end point. |
| [Rectangle Block](../TOOLS.md#rectangle-block-ab_rectangle) `ab_rectangle` | Makes a rectangle in a plane, centred on its origin, its sides along the plane's axes. |
| [Polyline Block](../TOOLS.md#polyline-block-ab_polyline) `ab_polyline` | Joins points by straight lines, in order; closed, it comes back to the first point. |
| [Spline Block](../TOOLS.md#spline-block-ab_spline) `ab_spline` | Makes a smooth curve through points, in order. |
| [Offset curve Block](../TOOLS.md#offset-curve-block-ab_curve_offset) `ab_curve_offset` | Moves a planar curve sideways in its plane by a distance: a closed curve outward for a positive distance and inward for a negative one, an open curve to the left of its direction. |
| [Fillet curve corners Block](../TOOLS.md#fillet-curve-corners-block-ab_curve_fillet) `ab_curve_fillet` | Rounds every sharp corner of a curve with an arc of a radius, tangent to both sides: lines in space as a polyline's corners, lines and arcs in a plane as the sketch's Corner tool. |
| [Arc Block](../TOOLS.md#arc-block-ab_arc) `ab_arc` | Makes an arc of a circle in a plane, centred on its origin, from a start angle to an end angle (radians, about the plane's normal from its x axis). |
| [Join curves Block](../TOOLS.md#join-curves-block-ab_curve_join) `ab_curve_join` | Joins curves whose ends meet into one curve, in any order and direction, as the Join tool does; curves that do not all meet in one chain are refused with the widest gap. |
| [Project curve Block](../TOOLS.md#project-curve-block-ab_curve_project) `ab_curve_project` | Projects a curve onto a surface or the faces of a body, square to them or along a direction; the parts that fall beside the faces are left out. |
| [Point on curve Block](../TOOLS.md#point-on-curve-block-ab_curve_evaluate) `ab_curve_evaluate` | Gives the point, tangent and square frame at a share of a curve's length (0 its start, 1 its end). |
| [Helix Block](../TOOLS.md#helix-block-ab_helix) `ab_helix` | Winds a curve round the normal of a plane. |
| [Spiral Block](../TOOLS.md#spiral-block-ab_spiral) `ab_spiral` | Winds a flat curve from one radius to another. |
| [Spine Block](../TOOLS.md#spine-block-ab_spine) `ab_spine` | Makes the smooth curve that passes square through planes. |
| [Polygon Block](../TOOLS.md#polygon-block-ab_polygon) `ab_polygon` | Makes a regular polygon. |
| [Ellipse Block](../TOOLS.md#ellipse-block-ab_ellipse) `ab_ellipse` | Makes an ellipse along the axes of a plane. |
| [Curve of a face Block](../TOOLS.md#curve-of-a-face-block-ab_isocurve) `ab_isocurve` | Makes the curve of a face through a point along which one parameter of the face stays the same. |
| [Boundary Block](../TOOLS.md#boundary-block-ab_boundary) `ab_boundary` | Gives the free edges of a surface. |
| [Split curve Block](../TOOLS.md#split-curve-block-ab_split_curve) `ab_split_curve` | Cuts a curve at points that lie on it. |
| [Plane section Block](../TOOLS.md#plane-section-block-ab_section) `ab_section` | Gives the curve in which a plane cuts a surface or body. |
| [Parallel on surface Block](../TOOLS.md#parallel-on-surface-block-ab_parallel) `ab_parallel` | Makes the curve that runs beside another on a face. |
| [Extrapolate Block](../TOOLS.md#extrapolate-block-ab_extrapolate) `ab_extrapolate` | Makes a curve or surface longer at the end or edge nearest to a point. |
| [Connect curve Block](../TOOLS.md#connect-curve-block-ab_connect) `ab_connect` | Joins two curves by a smooth one, from the ends nearest each other or from points on them. |
| [Trim Block](../TOOLS.md#trim-block-ab_trim) `ab_trim` | Cuts two curves or two surfaces by each other and joins what is kept. |
| [Pieces Block](../TOOLS.md#pieces-block-ab_pieces) `ab_pieces` | Takes a curve or surface apart into the pieces that hang together, as Disassemble does. |
| [Near Block](../TOOLS.md#near-block-ab_near) `ab_near` | Keeps the piece of a curve or surface that is nearest to something else. |
| [Invert Block](../TOOLS.md#invert-block-ab_invert) `ab_invert` | Lets a curve run the other way, or a surface show its other side. |
| [Text outlines Block](../TOOLS.md#text-outlines-block-ab_text_outlines) `ab_text_outlines` | Writes a line of text as outlines in a plane, to extrude, cut or lay onto a surface. |
| [Curve from a table Block](../TOOLS.md#curve-from-a-table-block-ab_table_curve) `ab_table_curve` | Reads the points of a table of numbers and draws the curve through them. |
| [Closest on curve Block](../TOOLS.md#closest-on-curve-block-ab_curve_closest) `ab_curve_closest` | Finds the place of a curve nearest to a point: where it is, how far along the curve, and how the curve runs and bends there. |
| [Control points Block](../TOOLS.md#control-points-block-ab_curve_points) `ab_curve_points` | Gives the control points and weights of a curve, piece after piece. |
| [Corners of a curve Block](../TOOLS.md#corners-of-a-curve-block-ab_curve_corners) `ab_curve_corners` | Finds where a curve turns at once. |
| [Curve info Block](../TOOLS.md#curve-info-block-ab_curve_values) `ab_curve_values` | Gives a curve's length, its two ends, whether it is closed, and its plane when it is planar. |
| [Offset curve in space Block](../TOOLS.md#offset-curve-in-space-block-ab_offset_space) `ab_offset_space` | Moves every point of a curve, planar or not, sideways by a distance: square to the curve and to a direction (the side a road's edge takes from its centre line, with the direction up). |
| [Project curve on plane Block](../TOOLS.md#project-curve-on-plane-block-ab_project_plane) `ab_project_plane` | Projects a curve onto a plane, square to it or along a direction; lines, arcs and splines keep their exact form. |
| [Curve | curve Block](../TOOLS.md#curve--curve-block-ab_curves_meet) `ab_curves_meet` | Gives the points where two curves meet or cross. |
| [Curve | surface Block](../TOOLS.md#curve--surface-block-ab_curve_meets_surface) `ab_curve_meets_surface` | Gives the points where a curve passes through a surface or the faces of a body, and the stretches where it lies on them, as the Intersection tool does. |

**Part Design › SURFACES**

| Command | What it does |
|---|---|
| [Extrude surface Block](../TOOLS.md#extrude-surface-block-ab_surface_extrude) `ab_surface_extrude` | Pushes planar curves, open or closed, along a direction into a surface, as the Extrude surface tool does: a line gives a flat strip, a closed curve a tube open at both ends. |
| [Sweep Block](../TOOLS.md#sweep-block-ab_surface_sweep) `ab_surface_sweep` | Sweeps a profile curve along a path curve, as an explicit Sweep does: the profile as it is placed (usually at the path's start) is carried along the path, turning with it. |
| [Pipe Block](../TOOLS.md#pipe-block-ab_pipe) `ab_pipe` | Sweeps a circle of a radius about a centre curve, as a circle Sweep does; the centre curve must be smooth (round its corners first). |
| [Variable pipe Block](../TOOLS.md#variable-pipe-block-ab_pipe_variable) `ab_pipe_variable` | Sweeps a circle about a smooth centre curve with a radius that changes along it: each radius at its place (a fraction of the curve's length, 0 at the start, 1 at the end; spread evenly when no places are given), a smooth step between them. |
| [Divide surface Block](../TOOLS.md#divide-surface-block-ab_surface_divide) `ab_surface_divide` | Divides one face of a surface or body into a grid of U x V cells over its parameters (or by equal lengths), and gives the points, normals and frames at the cell corners (or centres), one branch per U column, with the cells inside the face as surfaces. |
| [Faces of body Block](../TOOLS.md#faces-of-body-block-ab_faces) `ab_faces` | Gives the faces of a surface or body, in order, each as a surface of its own, with its centre, outward normal there and area. |
| [Edges of body Block](../TOOLS.md#edges-of-body-block-ab_edges) `ab_edges` | Gives the edges of a curve, surface or body as curves with their indices (for Fillet and Chamfer), midpoints and lengths; a type and a direction choose among them, as a selection filter does. |
| [Faces by direction Block](../TOOLS.md#faces-by-direction-block-ab_faces_toward) `ab_faces_toward` | Gives the indices of the faces of a body that look in a direction, the outermost first. |
| [Revolved surface Block](../TOOLS.md#revolved-surface-block-ab_surface_revolve) `ab_surface_revolve` | Turns a curve about an axis into a surface. |
| [Fill Block](../TOOLS.md#fill-block-ab_fill) `ab_fill` | Closes a boundary of curves with a surface. |
| [Surface through sections Block](../TOOLS.md#surface-through-sections-block-ab_surface_sections) `ab_surface_sections` | Lays a surface through curves, one after the other. |
| [Surface between curves Block](../TOOLS.md#surface-between-curves-block-ab_surface_between) `ab_surface_between` | Joins two curves by straight lines. |
| [Curve network Block](../TOOLS.md#curve-network-block-ab_network) `ab_network` | Lays a surface over a net of curves in two directions. |
| [Offset surface Block](../TOOLS.md#offset-surface-block-ab_surface_offset) `ab_surface_offset` | Makes the surface at a distance from another. |
| [Thicken Block](../TOOLS.md#thicken-block-ab_thicken) `ab_thicken` | Gives a surface a thickness and makes it a body. |
| [Join Block](../TOOLS.md#join-block-ab_join) `ab_join` | Makes one of surfaces, or curves, that meet. |
| [Blend Block](../TOOLS.md#blend-block-ab_blend) `ab_blend` | Lays a surface between two curves, smooth with the surfaces they lie on. |
| [Cylinder Block](../TOOLS.md#cylinder-block-ab_cylinder) `ab_cylinder` | Lays a round tube surface about a line, open at both ends. |
| [Copy faces Block](../TOOLS.md#copy-faces-block-ab_copy_faces) `ab_copy_faces` | Copies faces of a body or surface into one surface, as Extract does. |
| [Untrim Block](../TOOLS.md#untrim-block-ab_untrim) `ab_untrim` | Gives faces back without their borders, or without their holes only. |
| [Healing Block](../TOOLS.md#healing-block-ab_healing) `ab_healing` | Joins surfaces and closes the gaps between them, or smooths the edges they meet at. |
| [Evaluate surface Block](../TOOLS.md#evaluate-surface-block-ab_surface_evaluate) `ab_surface_evaluate` | Reads a face at a place given by two numbers from 0 to 1: the point, the normal, a frame that touches it there, and how it bends. |
| [Closest on surface Block](../TOOLS.md#closest-on-surface-block-ab_surface_closest) `ab_surface_closest` | Finds the place of a surface or body nearest to a point: where it is, on which face, and its two numbers there. |
| [Part of a face Block](../TOOLS.md#part-of-a-face-block-ab_surface_part) `ab_surface_part` | Takes the part of a face between two numbers each way, from 0 to 1. |
| [Control point surface Block](../TOOLS.md#control-point-surface-block-ab_surface_of_points) `ab_surface_of_points` | Makes a smooth surface that is pulled towards the points of a net; it begins and ends at the corners of the net. |
| [Surface | surface Block](../TOOLS.md#surface--surface-block-ab_surfaces_meet) `ab_surfaces_meet` | Gives the curve where two surfaces or bodies' faces meet, trimmed to the faces, as the Intersection tool does. |

**Part Design › BODIES**

| Command | What it does |
|---|---|
| [Extrude Block](../TOOLS.md#extrude-block-ab_extrude) `ab_extrude` | Makes a body from closed planar curves pushed along their plane's normal, as a Pad does: curves inside others make holes, separate profiles make separate lumps of one body. |
| [Boolean Block](../TOOLS.md#boolean-block-ab_boolean) `ab_boolean` | Combines a body with tools, one after the other: union, difference (the tools are cut away) or intersection. |
| [Revolve Block](../TOOLS.md#revolve-block-ab_revolve) `ab_revolve` | Makes a body by turning closed planar curves about an axis in their plane, as a Shaft does. |
| [Loft Block](../TOOLS.md#loft-block-ab_loft) `ab_loft` | Makes a closed body through closed planar sections, in order, capped at both ends, as a Multi-sections Solid does. |
| [Box Block](../TOOLS.md#box-block-ab_box) `ab_box` | Makes a box along a plane's axes, from its origin or centred on it. |
| [Cap Block](../TOOLS.md#cap-block-ab_cap) `ab_cap` | Closes a surface into a body: its open boundaries are filled, flat where they are planar. |
| [Fillet edges Block](../TOOLS.md#fillet-edges-block-ab_solid_fillet) `ab_solid_fillet` | Rounds edges of a body by index with a constant radius, as an Edge Fillet does; edges tangent to them follow. |
| [Chamfer edges Block](../TOOLS.md#chamfer-edges-block-ab_solid_chamfer) `ab_solid_chamfer` | Bevels edges of a body by index with one length on both faces or one for each, as a Chamfer does; edges tangent to them follow. |
| [Pad Block](../TOOLS.md#pad-block-ab_pad) `ab_pad` | Adds a profile, given a length along its normal, to a body. |
| [Pocket Block](../TOOLS.md#pocket-block-ab_pocket) `ab_pocket` | Cuts a profile out of a body, against the normal of its plane. |
| [Hole Block](../TOOLS.md#hole-block-ab_hole) `ab_hole` | Drills a hole of a given depth into a body at every place, against the normal of the place's plane; a point drills downwards. |
| [Rib Block](../TOOLS.md#rib-block-ab_rib) `ab_rib` | Sweeps a closed profile along a smooth curve into a body. |
| [Slot Block](../TOOLS.md#slot-block-ab_slot) `ab_slot` | Cuts out of a body what a closed profile sweeps along a smooth curve. |
| [Stiffener Block](../TOOLS.md#stiffener-block-ab_stiffener) `ab_stiffener` | Fills the corner between a profile of lines and arcs and the body, as thick as said. |
| [Shell Block](../TOOLS.md#shell-block-ab_shell) `ab_shell` | Hollows a body out to a wall thickness, open at some faces. |
| [Sphere Block](../TOOLS.md#sphere-block-ab_sphere) `ab_sphere` | Makes a ball. |
| [Thickness Block](../TOOLS.md#thickness-block-ab_thickness) `ab_thickness` | Moves faces of a body outwards, or inwards below zero. |
| [Draft Block](../TOOLS.md#draft-block-ab_draft) `ab_draft` | Tilts faces of a body so that it leaves a mould along the normal of a plane. |
| [Split Block](../TOOLS.md#split-block-ab_split) `ab_split` | Cuts a body, surface or curve in two by a plane or a surface. |
| [Sew surface Block](../TOOLS.md#sew-surface-block-ab_sew) `ab_sew` | Makes a surface a part of the skin of a body: material is added or taken away up to it. |
| [Remove faces Block](../TOOLS.md#remove-faces-block-ab_remove_faces) `ab_remove_faces` | Takes faces away and closes the body by its other faces. |
| [Variable fillet Block](../TOOLS.md#variable-fillet-block-ab_fillet_variable) `ab_fillet_variable` | Rounds edges of a body with a radius that changes along them. |
| [Fillet between faces Block](../TOOLS.md#fillet-between-faces-block-ab_fillet_faces) `ab_fillet_faces` | Rolls a ball between two faces of a body, also where they share no edge. |
| [Fillet over a face Block](../TOOLS.md#fillet-over-a-face-block-ab_fillet_over) `ab_fillet_over` | Puts a round in the place of a face, tangent to it and to the faces on both sides. |
| [Cut into pieces Block](../TOOLS.md#cut-into-pieces-block-ab_cut_pieces) `ab_cut_pieces` | Cuts a body with many planes and surfaces and keeps all the pieces. |

**Part Design › TRANSFORM**

| Command | What it does |
|---|---|
| [Move Block](../TOOLS.md#move-block-ab_move) `ab_move` | Moves geometry by a vector. |
| [Rotate Block](../TOOLS.md#rotate-block-ab_rotate) `ab_rotate` | Turns geometry about an axis by an angle in radians (right-hand rule). |
| [Mirror Block](../TOOLS.md#mirror-block-ab_mirror) `ab_mirror` | Mirrors geometry in a plane. |
| [Scale Block](../TOOLS.md#scale-block-ab_scale) `ab_scale` | Scales geometry about a point by a factor, the same in every direction. |
| [Rectangular pattern Block](../TOOLS.md#rectangular-pattern-block-ab_pattern_rectangular) `ab_pattern_rectangular` | Copies geometry in rows and columns. |
| [Circular pattern Block](../TOOLS.md#circular-pattern-block-ab_pattern_circular) `ab_pattern_circular` | Copies geometry round an axis. |
| [Pattern at points Block](../TOOLS.md#pattern-at-points-block-ab_pattern_points) `ab_pattern_points` | Copies geometry from one point to each of several. |
| [Plane to plane Block](../TOOLS.md#plane-to-plane-block-ab_orient) `ab_orient` | Moves geometry as one plane is laid on another. |
| [Scale by axis Block](../TOOLS.md#scale-by-axis-block-ab_stretch) `ab_stretch` | Scales geometry by a ratio of its own along each axis of a plane. |
| [Bend Block](../TOOLS.md#bend-block-ab_bend) `ab_bend` | Bends geometry so that a straight axis becomes an arc of the same length. |
| [Twist Block](../TOOLS.md#twist-block-ab_twist) `ab_twist` | Turns geometry about an axis, more and more from its start to its end. |
| [Taper Block](../TOOLS.md#taper-block-ab_taper) `ab_taper` | Makes geometry narrower or wider from the start of an axis to its end. |
| [Shear Block](../TOOLS.md#shear-block-ab_shear) `ab_shear` | Leans geometry over: its end moves sideways and its start stays. |
| [Pull Block](../TOOLS.md#pull-block-ab_pull) `ab_pull` | Pulls geometry out at a point, less and less away from it. |

**Part Design › TEXTURES**

| Command | What it does |
|---|---|
| [TPMS fill Block](../TOOLS.md#tpms-fill-block-ab_tpms_fill) `ab_tpms_fill` | Fills a body with a wavy wall that repeats in all directions, as TPMS Fill does. |
| [Lattice fill Block](../TOOLS.md#lattice-fill-block-ab_lattice_fill) `ab_lattice_fill` | Fills a body with struts that repeat in all directions, as Lattice Fill does. |
| [Shell field Block](../TOOLS.md#shell-field-block-ab_field_shell) `ab_field_shell` | Keeps a wall inside the surface of a body or field. |
| [Field boolean Block](../TOOLS.md#field-boolean-block-ab_field_boolean) `ab_field_boolean` | Joins fields and bodies, cuts them from each other or keeps what they share, with a blend if wanted. |
| [Mesh Block](../TOOLS.md#mesh-block-ab_mesh) `ab_mesh` | Lays triangles over the surface of a body or field, as Convert to Mesh does. |
| [Infill Block](../TOOLS.md#infill-block-ab_infill) `ab_infill` | Fills a body as a 3D printer does, with walls or branches along a build direction and a skin, as Infill does. |
| [Voronoi fill Block](../TOOLS.md#voronoi-fill-block-ab_voronoi_fill) `ab_voronoi_fill` | Fills a body with walls between scattered points, as Voronoi Fill does. |
| [Offset field Block](../TOOLS.md#offset-field-block-ab_field_offset) `ab_field_offset` | Grows a body or field on all sides, or shrinks it below zero. |
| [Voxel grid Block](../TOOLS.md#voxel-grid-block-ab_voxel_grid) `ab_voxel_grid` | Samples a body or field into voxels, so that what follows is quick and its walls are even, as Voxel Grid does. |
| [Sizes by distance Block](../TOOLS.md#sizes-by-distance-block-ab_sizes_near) `ab_sizes_near` | Gives a size that changes with the distance from the surface of a body or field, for walls and struts. |
| [Sizes along a line Block](../TOOLS.md#sizes-along-a-line-block-ab_sizes_along) `ab_sizes_along` | Gives a size that changes from one point to another and is the same across, for walls and struts. |
| [Field values Block](../TOOLS.md#field-values-block-ab_field_values) `ab_field_values` | Reads a field at points: below zero inside a body, and how it changes there. |
| [Solid of a mesh Block](../TOOLS.md#solid-of-a-mesh-block-ab_mesh_to_solid) `ab_mesh_to_solid` | Makes a body of a mesh or field, as Convert to Solid does. |
| [Mesh sizes Block](../TOOLS.md#mesh-sizes-block-ab_mesh_sizes) `ab_mesh_sizes` | Gives the area, the volume and the number of triangles of a mesh. |
| [Points of a mesh Block](../TOOLS.md#points-of-a-mesh-block-ab_mesh_parts) `ab_mesh_parts` | Takes a mesh apart into its points and the three point numbers of every triangle. |
| [Mesh of points Block](../TOOLS.md#mesh-of-points-block-ab_mesh_of_points) `ab_mesh_of_points` | Makes a mesh of points and three point numbers for every triangle, counter-clockwise seen from outside. |
| [Mesh boolean Block](../TOOLS.md#mesh-boolean-block-ab_mesh_boolean) `ab_mesh_boolean` | Joins closed meshes, cuts them from each other or keeps what they share. |

**Part Design › OUTPUT**

| Command | What it does |
|---|---|
| [Output to part Block](../TOOLS.md#output-to-part-block-ab_output) `ab_output` | Makes geometry the Artisan feature's result in the part: bodies are united into one solid, else surfaces are shown as one surface body, else curves as one wire body. |
| [Texture to part Block](../TOOLS.md#texture-to-part-block-ab_texture_output) `ab_texture_output` | Makes fields, or meshes, the Artisan feature's result in the part, joined into one. |
| [Value viewer Block](../TOOLS.md#value-viewer-block-ab_panel) `ab_panel` | Shows the data on a wire, branch by branch: numbers, points, text and a summary of each curve, surface or body. |
| [Measure Block](../TOOLS.md#measure-block-ab_measure) `ab_measure` | Measures geometry: a curve's length, a surface's area, a body's volume and area, the centroid and the bounding box. 'exact' tells whether every number is exact (else accurate to about 1e-9). |
| [Closest point Block](../TOOLS.md#closest-point-block-ab_closest_point) `ab_closest_point` | Gives the point of a curve, surface or body nearest to a point, and the distance. |
| [Mass Block](../TOOLS.md#mass-block-ab_mass) `ab_mass` | Weighs a body made of a material. |
| [Distance between Block](../TOOLS.md#distance-between-block-ab_distance_between) `ab_distance_between` | Measures the shortest distance between two pieces of geometry. |
| [Clash Block](../TOOLS.md#clash-block-ab_clash) `ab_clash` | Says whether two bodies run into each other, touch or are clear, by how much, and gives the volume they share. |
| [Publish number Block](../TOOLS.md#publish-number-block-ab_publish_number) `ab_publish_number` | Marks numbers to publish: each becomes a parameter of the part. |
| [Publish point Block](../TOOLS.md#publish-point-block-ab_publish_point) `ab_publish_point` | Marks points to publish: each becomes a point of the part. |

<!-- commands: end -->
