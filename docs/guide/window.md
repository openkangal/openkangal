# Window, view, tree and selection

This chapter explains how to move around a model, find things in it and select exactly what you want.

## The window

| Where | What you find there |
|---|---|
| Upper left | The name of the current workbench. Click it to switch to another one, such as Sheet Metal or Drafting |
| Top | The ribbon, with tools arranged in groups. Click the name of a group to see all its tools |
| Left, over the view | The tree, which lists every feature in the order it was created |
| Upper right | The compass |
| Bottom, over the view | Selection tools, filters, standard views and display modes |
| Bottom edge | The status line, which says what the current command needs next |

Press **Ctrl+K** to find a tool by what it does, or **F2** over a tool for an explanation.

## Moving the view

| Action | Result |
|---|---|
| Drag with the middle button | Pan |
| Click with the middle button | Centre the view on that point. The view then rotates around it |
| Hold the middle button, then the left or right one, and drag | Rotate |
| Turn the wheel, or hold Ctrl and drag with the middle button | Zoom at the cursor |
| Hold Alt and drag with the left or right button | Rotate or pan, if you have no middle button |

**Fit All In** shows the whole model. **Normal View** turns to face the selected face.

## Smooth curves

Circles, bores and curved faces are drawn with as much detail as the current zoom needs. When you zoom in,
edges become smooth again after a moment. You do not have to set anything. Sketch curves work the same
way.

If you want to control this yourself, use **Smoothness**. It has four levels and is in the bottom bar, next to the
shading modes, and in the View menu under Scene:

| Level | When to use it |
|---|---|
| Fast | On a slow computer or with a very large product. Curves show corners when you zoom in |
| Automatic | Normally |
| Fine | On a large screen that you view from close up |
| Finest | Before you save a picture that will be enlarged |

**Display Accuracy...** in the same menu offers the same levels, plus exact values for **Facets per circle** and
**Largest distance**. These settings only affect what you see. Selecting, measuring and exporting are exact at
every level.

## Example: find and check the holes of a flange

Open the flange from [Your first part](start.md).

1. Click the wall of one of the bolt holes, then choose **Same Radius** in the Edit menu. This selects all six
   walls.
2. Press **Ctrl+F**, type `Hole` and press Enter. The search lists both hole features and highlights them.
3. Choose **Section...** in the View menu. The part is cut through the middle; drag the ring to move the cut.
   Click OK to keep the section. **Section On** turns it on and off.
4. Click **Measure Item**, then the bore. Its diameter and length appear.
5. Right-click Pad.2 in the tree and choose **Parents/Children...** to see what it depends on and what depends
   on it.

## Selecting exactly what you want

- Click to select. Hold Ctrl and click to add to the selection.
- The **filters** in the bottom bar limit selection to points, curves, faces or bodies.
- Hold Alt and click to list everything under the cursor from front to back (**Other Selection...**). This lets
  you select a hidden face.
- Drag across an empty area to select everything inside a rectangle. The program calls this a selection trap. The
  menu next to it has other traps: a rectangle that selects whatever it touches, a polygon and a freehand line.
- **Selection Sets...** saves a selection under a name, together with the document.

## Millimetres or inches

**Options > Units** is your own choice and holds for every document that does not say otherwise. A document may also
keep its units, so that everyone who opens it sees the same: choose them with **Document Units...** in the Tools
menu, or for all new documents in **Options > Units**. The status bar shows them, and its menu changes them or takes them away.

The size of the part does not change. A part in inches fits a product in millimetres. In a formula, a number
without a unit is always in millimetres or degrees; write `2in` for inches.

## Arranging the tools

Drag a ribbon group by its name. Drop it over the view to make it float, or at the left, right or bottom edge
to dock it there. To put it back, drag it onto the ribbon. Each workbench remembers its own layout.
Under **View > Toolbars** you can show and hide groups or choose **Reset layout**. **Customize...** lets you create
your own toolbars.

## Troubleshooting

| Problem | What to do |
|---|---|
| You cannot select anything | A filter is on. Click **Reset Selection Filters** |
| Part of the model is missing | It is hidden, or a section is on. Try **Show All** and **Section On** |
| You cannot find a tool on the ribbon | The group has more tools than it can show. Click the name of the group, or press Ctrl+K |
| Curved edges look angular | **Smoothness** is set to Fast. Choose Automatic. Imported meshes always keep their own triangles |
| Tools are in the wrong place | **Standard Layout** puts everything back |

## Limits

Settings are stored on your computer, not in the document. To use them on another computer, save them to a file
from **Options...**.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › GRAPH**

| Command | What it does |
|---|---|
| [Fit Graph](../TOOLS.md#fit-graph-fit_graph) `fit_graph` | Shows every block of the open graph in the canvas. |

**Every workbench › SELECT**

| Command | What it does |
|---|---|
| [Rectangle Selection Trap](../TOOLS.md#rectangle-selection-trap-trap_rectangle) `trap_rectangle` | Selection trap: a rectangle dragged in the view selects what lies entirely inside it. |
| [Intersecting Trap](../TOOLS.md#intersecting-trap-trap_intersecting) `trap_intersecting` | Selection trap: a rectangle dragged in the view selects what lies inside it or crosses it. |

**Every workbench › FILTER**

| Command | What it does |
|---|---|
| [Point Filter](../TOOLS.md#point-filter-filter_point) `filter_point` | User Selection Filter: allows picking vertices and sketch points in the view. |
| [Curve Filter](../TOOLS.md#curve-filter-filter_curve) `filter_curve` | User Selection Filter: allows picking edges and sketches in the view. |
| [Surface Filter](../TOOLS.md#surface-filter-filter_surface) `filter_surface` | User Selection Filter: allows picking faces and planes in the view. |
| [Volume Filter](../TOOLS.md#volume-filter-filter_volume) `filter_volume` | User Selection Filter: allows picking whole solids in the view. |
| [Feature Element Filter](../TOOLS.md#feature-element-filter-filter_feature) `filter_feature` | User Selection Filter: allows picking whole features in the view (a solid, a sketch, a plane, an extracted sheet, wire or points). |
| [Geometrical Element Filter](../TOOLS.md#geometrical-element-filter-filter_geometry) `filter_geometry` | User Selection Filter: allows picking faces, edges and vertices of solids, sheets, wires and points in the view. |

**Bottom bar › VIEW**

| Command | What it does |
|---|---|
| [Fit All In](../TOOLS.md#fit-all-in-fit_all) `fit_all` | Zooms so that the whole part fits the view. |
| [Normal View](../TOOLS.md#normal-view-normal_view) `normal_view` | Looks straight at a plane: the sketch being edited, or a selected plane, planar face or sketch. |
| [Isometric View](../TOOLS.md#isometric-view-view_iso) `view_iso` | Isometric view of the part. |
| [Front View](../TOOLS.md#front-view-view_front) `view_front` | Looks at the part from the front. |
| [Back View](../TOOLS.md#back-view-view_back) `view_back` | Looks at the part from the back. |
| [Left View](../TOOLS.md#left-view-view_left) `view_left` | Looks at the part from the left. |
| [Right View](../TOOLS.md#right-view-view_right) `view_right` | Looks at the part from the right. |
| [Top View](../TOOLS.md#top-view-view_top) `view_top` | Looks at the part from the top. |
| [Bottom View](../TOOLS.md#bottom-view-view_bottom) `view_bottom` | Looks at the part from below. |
| [Hide/Show](../TOOLS.md#hideshow-hide_show) `hide_show` | Hides the selected features, or shows them again. |
| [Swap Visible Space](../TOOLS.md#swap-visible-space-swap_visible_space) `swap_visible_space` | Shows the hidden elements instead of the shown ones, so that they can be selected and shown again. |

**Bottom bar › DISPLAY**

| Command | What it does |
|---|---|
| [Shading](../TOOLS.md#shading-view_shading) `view_shading` | Shaded faces without edges. |
| [Shading with Edges](../TOOLS.md#shading-with-edges-view_shading_edges) `view_shading_edges` | Shaded faces with their edges (the default). |
| [Shading with Edges and Hidden Edges](../TOOLS.md#shading-with-edges-and-hidden-edges-view_hidden_edges) `view_hidden_edges` | Shaded faces with edges; edges behind faces are drawn faintly. |
| [Wireframe](../TOOLS.md#wireframe-view_wireframe) `view_wireframe` | Edges only, all visible; faces cannot be picked. |
| [Shading with Material](../TOOLS.md#shading-with-material-view_shading_material) `view_shading_material` | Shaded faces without edges, in the colours of their materials: a face with no colour of its own (Properties) takes its body's material, else the part's (Apply Material). |
| [Hidden Lines Removed](../TOOLS.md#hidden-lines-removed-view_hidden_removed) `view_hidden_removed` | Only the edges, without those behind faces: a clean line picture. |
| [Smoothness: Fast](../TOOLS.md#smoothness-fast-view_smooth_fast) `view_smooth_fast` | Draws bodies with the mesh of their update, whatever the zoom. |
| [Smoothness: Automatic](../TOOLS.md#smoothness-automatic-view_smooth_automatic) `view_smooth_automatic` | Draws round shapes as finely as they are looked at, so that no corners are seen. |
| [Smoothness: Fine](../TOOLS.md#smoothness-fine-view_smooth_fine) `view_smooth_fine` | Like Automatic, with half the distance from the exact shape. |
| [Smoothness: Finest](../TOOLS.md#smoothness-finest-view_smooth_finest) `view_smooth_finest` | Like Automatic, with a quarter of the distance from the exact shape. |
| [Section](../TOOLS.md#section-view_section) `view_section` | Cuts the picture of the model open with up to three planes; the model stays whole. |

**Quick access**

| Command | What it does |
|---|---|
| [Undo](../TOOLS.md#undo-undo) `undo` | Takes back the last change. |
| [Redo](../TOOLS.md#redo-redo) `redo` | Does again what Undo took back. |

**Menus**

| Command | What it does |
|---|---|
| [Delete](../TOOLS.md#delete-delete) `delete` | Deletes what is selected. |
| [Properties](../TOOLS.md#properties-object_properties) `object_properties` | Opens the Properties window of the selection: the name, colour, transparency and, for sketches, the line colour, thickness and type. |
| [Specifications](../TOOLS.md#specifications-view_specifications) `view_specifications` | Shows or hides the specification tree. |
| [Origin Axes](../TOOLS.md#origin-axes-view_origin_axes) `view_origin_axes` | Shows or hides the three arrows of the part origin (its X, Y and Z axes). |
| [Center Graph](../TOOLS.md#center-graph-center_graph) `center_graph` | Scrolls the specification tree to the selected feature and opens the branches above it. |
| [Reframe On](../TOOLS.md#reframe-on-reframe_on) `reframe_on` | Fits the view to the selected feature. |
| [Perspective](../TOOLS.md#perspective-view_perspective) `view_perspective` | Perspective projection: far things look smaller. |
| [Parallel](../TOOLS.md#parallel-view_parallel) `view_parallel` | Parallel projection (the default): sizes do not change with distance. |
| [Properties](../TOOLS.md#properties-properties) `properties` | Shows what the document is (its file, format version, permanent id, times, counts) and edits its standard properties: part number, description, nomenclature, revision and custom properties. |
| [Options](../TOOLS.md#options-options) `options` | Opens the Options window: your own preferences, on pages for the program (units, display, files ...) and for the workbenches, kept on this computer for every document. |
| [Keyboard Shortcuts](../TOOLS.md#keyboard-shortcuts-shortcuts) `shortcuts` | Opens the Keyboard Shortcuts window: every command with its shortcut keys, where you give a command your own keys. |
| [Guide](../TOOLS.md#guide-open_guide) `open_guide` | Opens the guide in your browser: a chapter for each field of the program, each with an example step by step. |
| [About OpenKangal](../TOOLS.md#about-openkangal-about) `about` | Opens the About OpenKangal window: the logo, the version of the program, its licence and the font it bundles. |
| [Zoom Area](../TOOLS.md#zoom-area-zoom_area) `zoom_area` | Zooms so that a rectangle dragged in the view fills the view. |
| [Parents/Children](../TOOLS.md#parentschildren-parents_children) `parents_children` | Shows what a feature refers to (its parents) and what refers to it (its children). |
| [Cut](../TOOLS.md#cut-cut) `cut` | Copies the selected features (or a whole body) and deletes them. |
| [Copy](../TOOLS.md#copy-copy) `copy` | Copies the selected features (with the sketches they use), or a whole body with its features, to the clipboard. |
| [Paste](../TOOLS.md#paste-paste) `paste` | Pastes copies of the copied features after the In Work Object ("As specified in Part document"). |
| [Paste Special](../TOOLS.md#paste-special-paste_special) `paste_special` | Pastes what was copied in a way you choose: as specified in the part document (as Paste), As Result With Link, or As Result. |
| [Rename](../TOOLS.md#rename-rename) `rename` | Renames the feature: opens Properties with the keyboard in its Name row. |
| [Next Document](../TOOLS.md#next-document-window_next) `window_next` | Makes the next open document the active one. |
| [Previous Document](../TOOLS.md#previous-document-window_previous) `window_previous` | Makes the previous open document the active one. |
| [Collapse All](../TOOLS.md#collapse-all-tree_collapse_all) `tree_collapse_all` | Closes every branch of the tree. |
| [Expand First Level](../TOOLS.md#expand-first-level-tree_expand_first) `tree_expand_first` | Opens the first level of the tree and closes the rest. |
| [Expand Two Levels](../TOOLS.md#expand-two-levels-tree_expand_second) `tree_expand_second` | Opens two levels of the tree and closes the rest. |
| [Expand All](../TOOLS.md#expand-all-tree_expand_all) `tree_expand_all` | Opens every branch of the tree, those of the sketches too. |
| [Find Duplicate Names](../TOOLS.md#find-duplicate-names-tree_check_names) `tree_check_names` | Finds names that several features share, and selects those features. |
| [Tile Horizontally](../TOOLS.md#tile-horizontally-window_tile_horizontal) `window_tile_horizontal` | Shows the open documents one above the other. |
| [Tile Vertically](../TOOLS.md#tile-vertically-window_tile_vertical) `window_tile_vertical` | Shows the open documents side by side. |
| [Cascade](../TOOLS.md#cascade-window_cascade) `window_cascade` | Shows the open documents behind each other, each a little lower. |
| [Repeat Last Command](../TOOLS.md#repeat-last-command-repeat_last) `repeat_last` | Starts the command used last again. |
| [Customize](../TOOLS.md#customize-customize) `customize` | Your own toolbars, tabs and favourites, and how the window looks. |
| [Command List](../TOOLS.md#command-list-command_list) `command_list` | Every command with its place, shortcut and state, also those without a button. |
| [Standard Layout](../TOOLS.md#standard-layout-standard_layout) `standard_layout` | The ribbon and toolbars as OpenKangal has them, in one click. |
| [Theme of the Background](../TOOLS.md#theme-of-the-background-theme_background) `theme_background` | Menus, ribbon, tree and dialogs are light on a light background of the view and dark on a dark one. |
| [Dark Theme](../TOOLS.md#dark-theme-theme_dark) `theme_dark` | Gives the window dark colours, whatever the background of the view is. |
| [Light Theme](../TOOLS.md#light-theme-theme_light) `theme_light` | Gives the window light colours, whatever the background of the view is. |
| [High Contrast Theme](../TOOLS.md#high-contrast-theme-theme_high_contrast) `theme_high_contrast` | Black and white with strong frames. |
| [Dark Background](../TOOLS.md#dark-background-background_dark) `background_dark` | Gives the 3D view the dark gradient; the window follows unless a theme was chosen by hand. |
| [Light Background](../TOOLS.md#light-background-background_light) `background_light` | Gives the 3D view the light gradient; the window follows unless a theme was chosen by hand. |
| [Filter the Tree](../TOOLS.md#filter-the-tree-tree_filter) `tree_filter` | Leaves only the rows of the tree that have the words you type. |
| [Shading, No Smooth Edges](../TOOLS.md#shading-no-smooth-edges-view_shading_sharp) `view_shading_sharp` | Shaded faces with only the edges where faces meet at an angle. |
| [Material with Edges](../TOOLS.md#material-with-edges-view_material_edges) `view_material_edges` | Faces in the colours of their materials, with edges. |
| [Custom Style](../TOOLS.md#custom-style-view_custom) `view_custom` | Shows the model in your own style. |
| [Previous View](../TOOLS.md#previous-view-view_previous) `view_previous` | Goes back to the view before the last change. |
| [Next View](../TOOLS.md#next-view-view_next) `view_next` | Goes forward again after Previous View. |
| [Zoom In](../TOOLS.md#zoom-in-view_zoom_in) `view_zoom_in` | Shows the model a quarter larger about the middle of the view. |
| [Zoom Out](../TOOLS.md#zoom-out-view_zoom_out) `view_zoom_out` | Shows the model a quarter smaller about the middle of the view. |
| [Turn Left](../TOOLS.md#turn-left-view_turn_left) `view_turn_left` | Turns the model to the left by a step. |
| [Turn Right](../TOOLS.md#turn-right-view_turn_right) `view_turn_right` | Turns the model to the right by a step. |
| [Turn Up](../TOOLS.md#turn-up-view_turn_up) `view_turn_up` | Turns the model up by a step. |
| [Turn Down](../TOOLS.md#turn-down-view_turn_down) `view_turn_down` | Turns the model down by a step. |
| [Roll Left](../TOOLS.md#roll-left-view_roll_left) `view_roll_left` | Rolls the picture to the left by a step. |
| [Roll Right](../TOOLS.md#roll-right-view_roll_right) `view_roll_right` | Rolls the picture to the right by a step. |
| [Look from Behind](../TOOLS.md#look-from-behind-view_reverse) `view_reverse` | Looks at the same place from behind. |
| [Fly](../TOOLS.md#fly-view_fly) `view_fly` | The mouse turns the head and the arrow keys and the wheel go through the model, instead of the model turning. |
| [One View](../TOOLS.md#one-view-view_layout_one) `view_layout_one` | One view fills the window. |
| [Two Views, Side by Side](../TOOLS.md#two-views-side-by-side-view_layout_columns) `view_layout_columns` | Two views of the model side by side. |
| [Two Views, Stacked](../TOOLS.md#two-views-stacked-view_layout_rows) `view_layout_rows` | Two views of the model, one above the other. |
| [Four Views](../TOOLS.md#four-views-view_layout_four) `view_layout_four` | Four views: yours, front, top and right. |
| [Full Screen](../TOOLS.md#full-screen-view_full_screen) `view_full_screen` | The view fills the whole screen; again, or Esc with nothing running, brings the window back. |
| [Section On](../TOOLS.md#section-on-view_section_on) `view_section_on` | Switches the section off and on again where it was. |
| [Magnifier](../TOOLS.md#magnifier-view_magnifier) `view_magnifier` | Shows what is about the cursor enlarged in a corner of the view. |
| [Ground](../TOOLS.md#ground-view_ground) `view_ground` | Shows a grid on the ground under the model. |
| [Depth Effect](../TOOLS.md#depth-effect-view_depth_effect) `view_depth_effect` | Things further away fade into the background. |
| [Frame Time](../TOOLS.md#frame-time-view_frame_time) `view_frame_time` | Writes how long a frame takes in the corner of the view. |
| [Look At](../TOOLS.md#look-at-view_look_at) `view_look_at` | Brings a picked point to the middle of the view; the view then turns about it. |
| [Turn About Axis](../TOOLS.md#turn-about-axis-view_turn_about) `view_turn_about` | Turns the view about an axis of the model by an angle. |
| [Named Views](../TOOLS.md#named-views-view_named) `view_named` | Keeps views under a name with the part or product, and goes back to them. |
| [Customize Style](../TOOLS.md#customize-style-view_custom_style) `view_custom_style` | Makes your own style: faces, transparency, edges, hidden edges, vertices, curves on round faces. |
| [Camera Settings](../TOOLS.md#camera-settings-view_camera) `view_camera` | Sets the view angle, the gliding to a new view, the step of Turn and the magnifier. |
| [Appearance](../TOOLS.md#appearance-view_appearance) `view_appearance` | Sets the colours of the selection and the cursor, and the width of edges. |
| [Lighting](../TOOLS.md#lighting-view_lighting) `view_lighting` | Sets the lamps, their direction and strength, shine, fading with distance, the ground, and the stripes of Zebra. |
| [Display Accuracy](../TOOLS.md#display-accuracy-view_accuracy) `view_accuracy` | Sets how smooth round shapes and curves are drawn, and what is left out while the view moves. |
| [Theme and Background](../TOOLS.md#theme-and-background-view_background) `view_background` | Sets the colours behind the model, and the theme of the window beside them. |
| [Other Selection](../TOOLS.md#other-selection-select_other) `select_other` | Lists everything under the cursor, front to back, and selects the one chosen. |
| [Select All](../TOOLS.md#select-all-select_all) `select_all` | Selects everything the filters and the scope leave. |
| [Invert Selection](../TOOLS.md#invert-selection-select_invert) `select_invert` | Selects what is not selected now, and the other way round. |
| [Tangent Chain](../TOOLS.md#tangent-chain-select_tangent) `select_tangent` | Adds the edges or faces that go on smoothly from the selected ones. |
| [Loop](../TOOLS.md#loop-select_loop) `select_loop` | Adds the closed row of edges a selected edge belongs to, or the edges around a selected face. |
| [Connected Faces](../TOOLS.md#connected-faces-select_connected) `select_connected` | Adds the faces, or edges, that touch the selected ones. |
| [Same Radius](../TOOLS.md#same-radius-select_same_radius) `select_same_radius` | Adds the round faces or circular edges with the radius of the selected ones. |
| [Same Colour](../TOOLS.md#same-colour-select_same_colour) `select_same_colour` | Adds the objects shown in the colour of the selected ones. |
| [Same Type](../TOOLS.md#same-type-select_same_type) `select_same_type` | Adds the faces, edges or features of the same type: planes, cylinders, pads, holes... |
| [Faces of the Same Feature](../TOOLS.md#faces-of-the-same-feature-select_same_feature) `select_same_feature` | Adds the faces that the feature of a selected face made. |
| [Parents](../TOOLS.md#parents-select_parents) `select_parents` | Adds the features the selected ones are built on. |
| [Children](../TOOLS.md#children-select_children) `select_children` | Adds the features that are built on the selected ones. |
| [Polygon Trap](../TOOLS.md#polygon-trap-trap_polygon) `trap_polygon` | Selects what lies in an outline clicked corner by corner. |
| [Free Hand Trap](../TOOLS.md#free-hand-trap-trap_free_hand) `trap_free_hand` | Selects what lies in an outline drawn with the mouse. |
| [Outside Trap](../TOOLS.md#outside-trap-trap_outside) `trap_outside` | The trap takes what lies wholly outside its outline. |
| [Outside Intersecting Trap](../TOOLS.md#outside-intersecting-trap-trap_outside_intersecting) `trap_outside_intersecting` | The trap takes what lies outside its outline or crosses it. |
| [Trap Above Geometry](../TOOLS.md#trap-above-geometry-trap_above_geometry) `trap_above_geometry` | In the Sketcher a drag starts a trap even on an element. |
| [Trap Only What Is Seen](../TOOLS.md#trap-only-what-is-seen-trap_visible_only) `trap_visible_only` | The trap leaves out the faces and edges hidden behind others. |
| [Preselection](../TOOLS.md#preselection-select_preselection) `select_preselection` | Lights the object under the cursor before it is clicked. |
| [Select Everywhere](../TOOLS.md#select-everywhere-scope_all) `scope_all` | Clicks and traps take objects of the whole document. |
| [This Part Only](../TOOLS.md#this-part-only-scope_part) `scope_part` | Clicks and traps take only what belongs to the part being worked on. |
| [This Body Only](../TOOLS.md#this-body-only-scope_body) `scope_body` | Clicks and traps take only what belongs to the body or set in work. |
| [Reset Selection Filters](../TOOLS.md#reset-selection-filters-filter_reset) `filter_reset` | Turns all selection filters on and takes the scope limit away. |
| [Search](../TOOLS.md#search-search) `search` | Finds objects by name or by conditions, and selects, hides, shows or keeps them. |
| [Selection Sets](../TOOLS.md#selection-sets-selection_sets) `selection_sets` | Keeps selections by name with the document, and selects them again. |
| [Group](../TOOLS.md#group-group) `group` | Puts features of one body or set under one row of the tree. |
| [Ungroup](../TOOLS.md#ungroup-ungroup) `ungroup` | Takes the selected features out of their groups. |
| [Isolate in View](../TOOLS.md#isolate-in-view-isolate) `isolate` | Shows only the selected objects; chosen again, everything is as it was. |
| [Hide Others](../TOOLS.md#hide-others-hide_others) `hide_others` | Hides everything but the selected objects. |
| [Show All](../TOOLS.md#show-all-show_all) `show_all` | Shows every hidden object. |
| [Swap Hidden and Shown](../TOOLS.md#swap-hidden-and-shown-swap_hidden) `swap_hidden` | Hides what is shown and shows what is hidden. |
| [Show by Kind](../TOOLS.md#show-by-kind-show_by_kind) `show_by_kind` | Hides or shows all objects of a kind. |

<!-- commands: end -->
