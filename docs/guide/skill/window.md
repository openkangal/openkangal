<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Look, select, arrange

Views, sections, show and hide, search, selection, undo, options.

**Begin.** render_shaded gives a picture from any side; find_subs finds faces by geometry; run_command hide_show with on puts away what covers a face.

**Tools.** `tool_sets {"on": "select,window,settings"}` lists those that are not in the first set.

**Limits.**

- Settings of the window are the person's: change them only when asked.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › GRAPH**

- `fit_graph`: Shows every block of the open graph in the canvas

**Every workbench › SELECT**

- `trap_rectangle`: Selection trap: a rectangle dragged in the view selects what lies entirely inside it
- `trap_intersecting`: Selection trap: a rectangle dragged in the view selects what lies inside it or crosses it

**Every workbench › FILTER**

- `filter_point`: User Selection Filter: allows picking vertices and sketch points in the view
- `filter_curve`: User Selection Filter: allows picking edges and sketches in the view
- `filter_surface`: User Selection Filter: allows picking faces and planes in the view
- `filter_volume`: User Selection Filter: allows picking whole solids in the view
- `filter_feature`: User Selection Filter: allows picking whole features in the view (a solid, a sketch, a plane, an extracted sheet, wire or points)
- `filter_geometry`: User Selection Filter: allows picking faces, edges and vertices of solids, sheets, wires and points in the view

**Bottom bar › VIEW**

- `fit_all`: Zooms so that the whole part fits the view
- `normal_view`: Looks straight at a plane: the sketch being edited, or a selected plane, planar face or sketch
- `view_iso`: Isometric view of the part
- `view_front`: Looks at the part from the front
- `view_back`: Looks at the part from the back
- `view_left`: Looks at the part from the left
- `view_right`: Looks at the part from the right
- `view_top`: Looks at the part from the top
- `view_bottom`: Looks at the part from below
- `hide_show`: Hides the selected features, or shows them again
- `swap_visible_space`: Shows the hidden elements instead of the shown ones, so that they can be selected and shown again

**Bottom bar › DISPLAY**

- `view_shading`: Shaded faces without edges
- `view_shading_edges`: Shaded faces with their edges (the default)
- `view_hidden_edges`: Shaded faces with edges; edges behind faces are drawn faintly
- `view_wireframe`: Edges only, all visible; faces cannot be picked
- `view_shading_material`: Shaded faces without edges, in the colours of their materials: a face with no colour of its own (Properties) takes its body's material, else the part's (Apply Material)
- `view_hidden_removed`: Only the edges, without those behind faces: a clean line picture
- `view_smooth_fast`: Draws bodies with the mesh of their update, whatever the zoom
- `view_smooth_automatic`: Draws round shapes as finely as they are looked at, so that no corners are seen
- `view_smooth_fine`: Like Automatic, with half the distance from the exact shape
- `view_smooth_finest`: Like Automatic, with a quarter of the distance from the exact shape
- `view_section`: Cuts the picture of the model open with up to three planes; the model stays whole

**Quick access**

- `undo`: Takes back the last change
- `redo`: Does again what Undo took back

**Menus**

- `delete`: Deletes what is selected
- `object_properties`: Opens the Properties window of the selection: the name, colour, transparency and, for sketches, the line colour, thickness and type
- `view_specifications`: Shows or hides the specification tree
- `view_origin_axes`: Shows or hides the three arrows of the part origin (its X, Y and Z axes)
- `center_graph`: Scrolls the specification tree to the selected feature and opens the branches above it
- `reframe_on`: Fits the view to the selected feature
- `view_perspective`: Perspective projection: far things look smaller
- `view_parallel`: Parallel projection (the default): sizes do not change with distance
- `properties`: Shows what the document is (its file, format version, permanent id, times, counts) and edits its standard properties: part number, description, nomenclature, revision and custom properties
- `options`: Opens the Options window: your own preferences, on pages for the program (units, display, files ...) and for the workbenches, kept on this computer for every document
- `shortcuts`: Opens the Keyboard Shortcuts window: every command with its shortcut keys, where you give a command your own keys
- `open_guide`: Opens the guide in your browser: a chapter for each field of the program, each with an example step by step
- `about`: Opens the About OpenKangal window: the logo, the version of the program, its licence and the font it bundles
- `zoom_area`: Zooms so that a rectangle dragged in the view fills the view
- `parents_children`: Shows what a feature refers to (its parents) and what refers to it (its children)
- `cut`: Copies the selected features (or a whole body) and deletes them
- `copy`: Copies the selected features (with the sketches they use), or a whole body with its features, to the clipboard
- `paste`: Pastes copies of the copied features after the In Work Object ("As specified in Part document")
- `paste_special`: Pastes what was copied in a way you choose: as specified in the part document (as Paste), As Result With Link, or As Result
- `rename`: Renames the feature: opens Properties with the keyboard in its Name row
- `window_next`: Makes the next open document the active one
- `window_previous`: Makes the previous open document the active one
- `tree_collapse_all`: Closes every branch of the tree
- `tree_expand_first`: Opens the first level of the tree and closes the rest
- `tree_expand_second`: Opens two levels of the tree and closes the rest
- `tree_expand_all`: Opens every branch of the tree, those of the sketches too
- `tree_check_names`: Finds names that several features share, and selects those features
- `window_tile_horizontal`: Shows the open documents one above the other
- `window_tile_vertical`: Shows the open documents side by side
- `window_cascade`: Shows the open documents behind each other, each a little lower
- `repeat_last`: Starts the command used last again
- `customize`: Your own toolbars, tabs and favourites, and how the window looks
- `command_list`: Every command with its place, shortcut and state, also those without a button
- `standard_layout`: The ribbon and toolbars as OpenKangal has them, in one click
- `theme_background`: Menus, ribbon, tree and dialogs are light on a light background of the view and dark on a dark one
- `theme_dark`: Gives the window dark colours, whatever the background of the view is
- `theme_light`: Gives the window light colours, whatever the background of the view is
- `theme_high_contrast`: Black and white with strong frames
- `background_dark`: Gives the 3D view the dark gradient; the window follows unless a theme was chosen by hand
- `background_light`: Gives the 3D view the light gradient; the window follows unless a theme was chosen by hand
- `tree_filter`: Leaves only the rows of the tree that have the words you type
- `view_shading_sharp`: Shaded faces with only the edges where faces meet at an angle
- `view_material_edges`: Faces in the colours of their materials, with edges
- `view_custom`: Shows the model in your own style
- `view_previous`: Goes back to the view before the last change
- `view_next`: Goes forward again after Previous View
- `view_zoom_in`: Shows the model a quarter larger about the middle of the view
- `view_zoom_out`: Shows the model a quarter smaller about the middle of the view
- `view_turn_left`: Turns the model to the left by a step
- `view_turn_right`: Turns the model to the right by a step
- `view_turn_up`: Turns the model up by a step
- `view_turn_down`: Turns the model down by a step
- `view_roll_left`: Rolls the picture to the left by a step
- `view_roll_right`: Rolls the picture to the right by a step
- `view_reverse`: Looks at the same place from behind
- `view_fly`: The mouse turns the head and the arrow keys and the wheel go through the model, instead of the model turning
- `view_layout_one`: One view fills the window
- `view_layout_columns`: Two views of the model side by side
- `view_layout_rows`: Two views of the model, one above the other
- `view_layout_four`: Four views: yours, front, top and right
- `view_full_screen`: The view fills the whole screen; again, or Esc with nothing running, brings the window back
- `view_section_on`: Switches the section off and on again where it was
- `view_magnifier`: Shows what is about the cursor enlarged in a corner of the view
- `view_ground`: Shows a grid on the ground under the model
- `view_depth_effect`: Things further away fade into the background
- `view_frame_time`: Writes how long a frame takes in the corner of the view
- `view_look_at`: Brings a picked point to the middle of the view; the view then turns about it
- `view_turn_about`: Turns the view about an axis of the model by an angle
- `view_named`: Keeps views under a name with the part or product, and goes back to them
- `view_custom_style`: Makes your own style: faces, transparency, edges, hidden edges, vertices, curves on round faces
- `view_camera`: Sets the view angle, the gliding to a new view, the step of Turn and the magnifier
- `view_appearance`: Sets the colours of the selection and the cursor, and the width of edges
- `view_lighting`: Sets the lamps, their direction and strength, shine, fading with distance, the ground, and the stripes of Zebra
- `view_accuracy`: Sets how smooth round shapes and curves are drawn, and what is left out while the view moves
- `view_background`: Sets the colours behind the model, and the theme of the window beside them
- `select_other`: Lists everything under the cursor, front to back, and selects the one chosen
- `select_all`: Selects everything the filters and the scope leave
- `select_invert`: Selects what is not selected now, and the other way round
- `select_tangent`: Adds the edges or faces that go on smoothly from the selected ones
- `select_loop`: Adds the closed row of edges a selected edge belongs to, or the edges around a selected face
- `select_connected`: Adds the faces, or edges, that touch the selected ones
- `select_same_radius`: Adds the round faces or circular edges with the radius of the selected ones
- `select_same_colour`: Adds the objects shown in the colour of the selected ones
- `select_same_type`: Adds the faces, edges or features of the same type: planes, cylinders, pads, holes..
- `select_same_feature`: Adds the faces that the feature of a selected face made
- `select_parents`: Adds the features the selected ones are built on
- `select_children`: Adds the features that are built on the selected ones
- `trap_polygon`: Selects what lies in an outline clicked corner by corner
- `trap_free_hand`: Selects what lies in an outline drawn with the mouse
- `trap_outside`: The trap takes what lies wholly outside its outline
- `trap_outside_intersecting`: The trap takes what lies outside its outline or crosses it
- `trap_above_geometry`: In the Sketcher a drag starts a trap even on an element
- `trap_visible_only`: The trap leaves out the faces and edges hidden behind others
- `select_preselection`: Lights the object under the cursor before it is clicked
- `scope_all`: Clicks and traps take objects of the whole document
- `scope_part`: Clicks and traps take only what belongs to the part being worked on
- `scope_body`: Clicks and traps take only what belongs to the body or set in work
- `filter_reset`: Turns all selection filters on and takes the scope limit away
- `search`: Finds objects by name or by conditions, and selects, hides, shows or keeps them
- `selection_sets`: Keeps selections by name with the document, and selects them again
- `group`: Puts features of one body or set under one row of the tree
- `ungroup`: Takes the selected features out of their groups
- `isolate`: Shows only the selected objects; chosen again, everything is as it was
- `hide_others`: Hides everything but the selected objects
- `show_all`: Shows every hidden object
- `swap_hidden`: Hides what is shown and shows what is hidden
- `show_by_kind`: Hides or shows all objects of a kind

## Then

[Measure](measure.md), [Files and exchange](files.md). More: [the chapter of the guide](../window.md).
