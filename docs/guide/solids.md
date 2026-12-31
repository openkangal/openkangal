# Solids

Most parts are modelled with the tools in this chapter. You turn sketches into solid material or
cut material away, then add holes and round the edges.

## Which tool for which shape

| You have | Tool |
|---|---|
| An outline and a height | Pad, Pocket |
| An outline that revolves around an axis | Shaft, Groove |
| An outline that follows a curve | Rib, Slot |
| A pipe, a handrail or a frame of steel sections | Tube or Bar |
| Two or more outlines to blend together | Multi-sections Solid |
| A round hole, with or without a head or a thread | Hole |
| A supporting wall between two others | Stiffener |
| A block that should be hollow | Shell |
| A solid from a file whose end or bore needs another size | Move Face |
| The same feature many times | Patterns, Mirror |

## Example: a stepped shaft with a keyway

1. Click **Sketch**, then **zx plane**. Draw an **Axis** along the horizontal axis.
2. Click **Profile** and draw the upper half of the shaft: from the origin up to 12, along to 40, up to 15,
   along to 90, down to 10, along to 120, down to the axis and back to the start.
   Add dimensions, then click **Finish Sketch**.
3. Click **Shaft**. It uses the axis in the sketch automatically. Click OK.
4. Click **Chamfer**, then the round edge at the end. Set Length 1 to `1` and click OK.
5. For the keyway, click **Plane**, choose **Offset from plane**, click **yz plane**, enter an Offset of
   `15` and click OK. The new plane touches the thickest step.
6. Click **Sketch**, then the new plane. Click **Elongated Hole** and place its two centres on the axis at
   55 and 75, then click a point 4 mm to the side. Click **Finish Sketch**.
7. Click **Pocket**, enter a Length of `4` and click OK.

If you need a longer shaft later, double-click the sketch and change one number.

## Keep your part organised

- New features are added at the end of the current body. To insert them after an earlier feature,
  select it and choose **Define In Work Object**.
- If part of the shape is easier to model on its own, build it in a second **Body**, then **Add** or
  **Remove** it.
- Several equal holes on one face are one Hole: tick **Several holes by clicks** and click each place.
- **Holes and Threads** lists all holes of the part, equal ones in one row. A row more than you expect is
  a hole that differs. For a printed part, type there by how much the printer makes holes too small.
- A pad or pocket can end at a face also when it is extruded along a slanted **Direction**.
- Add fillets and chamfers last, because they alter edges that other features may need.
- **Deactivate** turns a feature off without deleting it.

## Troubleshooting

| Problem | What to do |
|---|---|
| A feature is red in the tree | Double-click it to see the reason. **Update Diagnosis...** lists all failed features |
| A fillet is refused | Read the message. Usually the radius is too large for the space next to the edge. Add the largest radii first |
| A pocket removes nothing | It points away from the part. Use **Reverse direction** |
| A pattern is missing a copy | The feature says which copy is missing and why. Usually it lies outside the part |
| Many features fail after one change | Fix the first one. The others often recover by themselves |

## Limits

If a shape cannot be built exactly, the program refuses it and tells you why; it never substitutes an
approximation. Threads on holes are stored as data and not modelled. A **Bladed Wheel** is sized with
mean-line rules, which give you a good starting point but not a proven design.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › REFERENCE**

| Command | What it does |
|---|---|
| [Point](../TOOLS.md#point-ref_point) `ref_point` | Creates a reference point: by coordinates, on a curve, on a plane, at the centre of a circle or sphere, between two points, tangent on a curve, or on a surface. |
| [Line](../TOOLS.md#line-ref_line) `ref_line` | Creates a reference line, finite or infinite on either side: through two points, through a point along a direction, normal to a surface, at an angle to a curve, tangent to a curve or to two circles, or bisecting two lines. |
| [Plane](../TOOLS.md#plane-ref_plane) `ref_plane` | Creates a reference plane: offset from a plane, parallel through a point, at an angle about an axis, through three points, two lines, a point and a line, tangent to a surface at a point, normal to a curve, by equation, or the mean plane through points. |
| [Axis System](../TOOLS.md#axis-system-axis_system) `axis_system` | Creates an axis system, by elements or by numbers: an origin point and three right-handed axes, drawn as small X, Y, Z arrows with corner patches for its planes. |
| [External References](../TOOLS.md#external-references-external_links) `external_links` | Lists what the part took from other parts of a product, how each copy stands to its source, and lets it follow, keep its place or forget the source. |
| [Offered Elements](../TOOLS.md#offered-elements-offered_elements) `offered_elements` | Gives faces, edges, vertices and reference elements of the part a name for others. |

**Part Design › CREATE**

| Command | What it does |
|---|---|
| [Shaft](../TOOLS.md#shaft-shaft) `shaft` | Revolves the closed profile of a sketch about an axis and adds the result to the body's solid. |
| [Groove](../TOOLS.md#groove-groove) `groove` | Revolves the closed profile of a sketch about an axis and removes the result from the body's solid. |
| [Hole](../TOOLS.md#hole-hole) `hole` | Drills a hole into the body on a face (planar or curved) or a plane, at the point you click: simple, tapered, counterbored, countersunk or counterdrilled. |
| [Stiffener](../TOOLS.md#stiffener-stiffener) `stiffener` | Adds a rib made from an open profile: the profile is thickened and extruded until it meets the material of the body. |
| [Rib](../TOOLS.md#rib-rib) `rib` | Adds material by sweeping a closed profile (or a thickened open one) along a center curve: a bent pipe, a curved bar, a ring round a rim. |
| [Slot](../TOOLS.md#slot-slot) `slot` | Removes material by sweeping a closed profile (or a thickened open one) along a center curve: a curved groove, a channel, a cut along an edge. |
| [Multi-sections Solid](../TOOLS.md#multi-sections-solid-multi_sections) `multi_sections` | Adds a solid through two or more closed planar sections, in order: a square base that turns into a round neck, a transition between two profiles, a tapered boss. |
| [Removed Multi-sections Solid](../TOOLS.md#removed-multi-sections-solid-removed_multi_sections) `removed_multi_sections` | Removes a solid through two or more closed planar sections, in order: a funnel, a transition port, a tapered pocket that changes shape. |

**Part Design › CREATE › Pads**

| Command | What it does |
|---|---|
| [Pad](../TOOLS.md#pad-pad) `pad` | Extrudes the closed profiles of a sketch into a solid. |
| [Drafted Filleted Pad](../TOOLS.md#drafted-filleted-pad-pad_drafted_filleted) `pad_drafted_filleted` | Makes a pad with drafted side walls and rounded edges in one step. |
| [Multi-Pad](../TOOLS.md#multi-pad-multi_pad) `multi_pad` | Extrudes each region of one profile by its own lengths. |

**Part Design › CREATE › Pockets**

| Command | What it does |
|---|---|
| [Pocket](../TOOLS.md#pocket-pocket) `pocket` | Removes the extruded closed profiles of a sketch from the body's solid. |
| [Drafted Filleted Pocket](../TOOLS.md#drafted-filleted-pocket-pocket_drafted_filleted) `pocket_drafted_filleted` | Makes a pocket with drafted walls and rounded edges in one step. |
| [Multi-Pocket](../TOOLS.md#multi-pocket-multi_pocket) `multi_pocket` | Cuts each region of one profile by its own lengths. |

**Part Design › MODIFY**

| Command | What it does |
|---|---|
| [Edge Fillet](../TOOLS.md#edge-fillet-edge_fillet) `edge_fillet` | Rounds convex edges of the body (fills concave ones): the surface a ball sweeps rolling along the edge, or a conic or curvature continuous section between the lines the ball touches. |
| [Chamfer](../TOOLS.md#chamfer-edge_chamfer) `edge_chamfer` | Cuts back convex edges of the body (fills concave ones) with a sloping face: a chamfer of the given lengths or length and angle. |
| [Shell](../TOOLS.md#shell-shell) `shell` | Hollows the body into walls of a given thickness; the faces you remove are left open. |
| [Thickness](../TOOLS.md#thickness-thickness) `thickness` | Moves chosen faces of the body along their normal: a positive thickness adds material, a negative one removes it. |
| [Draft Angle](../TOOLS.md#draft-angle-draft_angle) `draft_angle` | Tilts faces of the body by a draft angle so that the part comes out of its mould: side faces lean, round faces become cones. |
| [Thread/Tap](../TOOLS.md#threadtap-thread_tap) `thread_tap` | Specifies a thread on a shaft or a tap in a hole: a cylindrical face gets a thread diameter, depth and pitch, shown as a cosmetic thread. |
| [Weld Edge](../TOOLS.md#weld-edge-weld_edge) `weld_edge` | Bevels the narrow side of a plate for a butt weld, from one side or from both, and leaves a blunt land. |
| [Fillet Radii](../TOOLS.md#fillet-radii-fillet_radii) `fillet_radii` | Colours the fillets of the part by radius and lists each radius with the number of its fillets. |
| [Holes and Threads](../TOOLS.md#holes-and-threads-hole_list) `hole_list` | Lists the holes and tapped holes of the part, equal ones in one row with their count, and shows them by a click. |
| [Note on Faces](../TOOLS.md#note-on-faces-part_note) `part_note` | Puts a size, a tolerance frame, a datum, a surface texture or a text on faces of the part, where it can be seen and read in space. |

**Part Design › MODIFY › More Fillets**

| Command | What it does |
|---|---|
| [Variable Radius Fillet](../TOOLS.md#variable-radius-fillet-variable_fillet) `variable_fillet` | Rounds edges with a radius that changes along them: given at vertices of the edges, varying smoothly (cubic) or linearly between them. |
| [Face-Face Fillet](../TOOLS.md#face-face-fillet-face_fillet) `face_fillet` | Rounds between two faces that need not touch: a ball of the given radius rolls between them, over any small step, gap or edge that lies in between. |
| [Tritangent Fillet](../TOOLS.md#tritangent-fillet-tritangent_fillet) `tritangent_fillet` | Replaces a face by a round that touches it and two faces to fillet: the full round over the top of a rib or wall. |

**Part Design › SURFACE-BASED**

| Command | What it does |
|---|---|
| [Split](../TOOLS.md#split-pd_split) `pd_split` | Cuts the body's solid with planes, planar faces or surfaces and keeps one side, or every piece in a body of its own. |
| [Thick Surface](../TOOLS.md#thick-surface-pd_thick_surface) `pd_thick_surface` | Thickens a surface into a solid and adds it to the body. |
| [Close Surface](../TOOLS.md#close-surface-pd_close_surface) `pd_close_surface` | Fills a closed surface into a solid and adds it to the body. |
| [Move Face](../TOOLS.md#move-face-move_face) `move_face` | Moves or turns faces of a solid, or gives bores, pins and rounds another radius, whatever made them. |
| [Remove Face](../TOOLS.md#remove-face-remove_face) `remove_face` | Takes faces away from the solid and closes the gap with their neighbours, as if a boss, rib, pocket or round had never been modelled. |
| [Sew Surface](../TOOLS.md#sew-surface-pd_sew_surface) `pd_sew_surface` | Makes a surface part of the body's boundary, adding the material between them or removing it. |
| [Small Detail](../TOOLS.md#small-detail-small_detail) `small_detail` | Lists the holes, pockets, bosses, letters, rounds, chamfers and slivers of a body below a size, and takes those you choose away together. |
| [Find Features](../TOOLS.md#find-features-found_features) `found_features` | Finds the holes, pockets, bosses, rounds and chamfers of a solid without a history, and makes those you choose ordinary features again, on a plain solid. |
| [Replace Face](../TOOLS.md#replace-face-replace_face) `replace_face` | Replaces faces of the solid by a surface: their neighbours are extended or trimmed to meet it, adding or removing material. |
| [Solid Combine](../TOOLS.md#solid-combine-solid_combine) `solid_combine` | Adds the material common to the extrusions of two profiles, each extruded along the normal of its plane or a direction of its own. |

**Part Design › TRANSFORM**

| Command | What it does |
|---|---|
| [Mirror](../TOOLS.md#mirror-part_mirror) `part_mirror` | Adds the mirror image of the body, or of chosen features, in a plane or planar face; the original stays. |

**Part Design › TRANSFORM › Transformations**

| Command | What it does |
|---|---|
| [Translation](../TOOLS.md#translation-part_translation) `part_translation` | Moves the whole solid of the body along a direction by a distance, from one point to another, or by a vector given as X, Y and Z. |
| [Rotation](../TOOLS.md#rotation-part_rotation) `part_rotation` | Turns the whole solid of the body about an axis by an angle, about an axis from one element to another, or as three points give. |
| [Symmetry](../TOOLS.md#symmetry-part_symmetry) `part_symmetry` | Replaces the whole solid of the body by its mirror image in a plane, its image through a point, or its image turned half a turn about a line. |
| [Scaling](../TOOLS.md#scaling-part_scaling) `part_scaling` | Scales the whole solid of the body: uniformly about a point, or along the normal of a plane with the plane fixed. |
| [Axis To Axis](../TOOLS.md#axis-to-axis-part_axis_to_axis) `part_axis_to_axis` | Moves the whole solid of the body from one axis system to another: what lies at the reference's origin along its axes goes to the target's origin along the target's axes. |
| [Affinity](../TOOLS.md#affinity-part_affinity) `part_affinity` | Scales the whole solid of the body by a separate ratio along X, Y and Z of a frame: an origin, a plane holding X and Y, and the X direction in it. |

**Part Design › TRANSFORM › Patterns**

| Command | What it does |
|---|---|
| [Rectangular Pattern](../TOOLS.md#rectangular-pattern-rect_pattern) `rect_pattern` | Copies the body, or chosen features, in rows along one or two directions. |
| [Circular Pattern](../TOOLS.md#circular-pattern-circ_pattern) `circ_pattern` | Copies the body, or chosen features, around an axis. |
| [User Pattern](../TOOLS.md#user-pattern-user_pattern) `user_pattern` | Copies the body, or chosen features, to the points of a sketch. |
| [Explode Pattern](../TOOLS.md#explode-pattern-explode_pattern) `explode_pattern` | Turns the instances of a pattern into features of their own, each with its own sketch. |

**Part Design › BODIES › Bodies**

| Command | What it does |
|---|---|
| [Body](../TOOLS.md#body-insert_body) `insert_body` | Adds a new, empty body to the part and makes it the In Work Object. |
| [Insert in New Body](../TOOLS.md#insert-in-new-body-insert_in_new_body) `insert_in_new_body` | Takes selected features of a body into a body of their own, which is assembled back in their place. |
| [Change Main Body](../TOOLS.md#change-main-body-change_main_body) `change_main_body` | Makes another body the main body of the part. |

**Part Design › BODIES › Boolean Operations**

| Command | What it does |
|---|---|
| [Add](../TOOLS.md#add-boolean_add) `boolean_add` | Unites a body with another one (by default PartBody): the result is the material of both. |
| [Remove](../TOOLS.md#remove-boolean_remove) `boolean_remove` | Removes a body from another one (by default PartBody): the result is the target's material outside the operated body. |
| [Intersect](../TOOLS.md#intersect-boolean_intersect) `boolean_intersect` | Keeps only the material a body and the target body have in common. |
| [Assemble](../TOOLS.md#assemble-boolean_assemble) `boolean_assemble` | Assembles a body into the target body by the sign of its material: a body of positive material is united, a body of negative material (one that begins with a pocket, groove or hole) is removed. |
| [Union Trim](../TOOLS.md#union-trim-union_trim) `union_trim` | Unites a body with the target body and leaves out chosen pieces that stand out of the other body. |
| [Remove Lump](../TOOLS.md#remove-lump-remove_lump) `remove_lump` | Takes separate pieces (lumps) out of a body that a cut split in two or more. |

**Part Design › INSPECT**

| Command | What it does |
|---|---|
| [Measure Inertia](../TOOLS.md#measure-inertia-measure_inertia) `measure_inertia` | Measures the mass properties of the part, one body, the product or one component: volume, area, mass, centre of gravity, the inertia matrix at the centre of gravity, and the principal moments and axes. |
| [Copy with Middle Sizes](../TOOLS.md#copy-with-middle-sizes-middle_sizes) `middle_sizes` | Opens a copy of the part in which every size with a tolerance is at the middle of its limits. |

**Part Design › INSPECT › Measure**

| Command | What it does |
|---|---|
| [Measure Between](../TOOLS.md#measure-between-measure_between) `measure_between` | Measures the minimum distance between two elements, shows the two closest points in the view, and the angle between them where it is defined. |
| [Measure Item](../TOOLS.md#measure-item-measure_item) `measure_item` | Shows the measures of one element: a point's coordinates, an edge's length and radius, a face's area and defining values, a body's volume and centre of gravity. |

**Part Design › INSPECT › Material**

| Command | What it does |
|---|---|
| [Material from Test](../TOOLS.md#material-from-test-material_from_test) `material_from_test` | Makes the law of a material from measured curves: yielding and hardening of a metal, its settled loops, rubber, relaxation and creep. |

**Part Design › PIPES AND CABLES**

| Command | What it does |
|---|---|
| [Tube or Bar](../TOOLS.md#tube-or-bar-tube) `tube` | Makes a tube or bar along a path from its size alone: round, rectangular or a steel profile from stock. |
| [Pipe Run](../TOOLS.md#pipe-run-pipe_run) `pipe_run` | Lays a run of pipe, air duct, cable tray or conduit through its corners with elbows, flanges and valves of one class, says where it is held, and lists every part with the length it is cut to. |
| [Hose](../TOOLS.md#hose-hose) `hose` | Lays a hose of a fixed length between two couplings, in every place the second one goes to, and says how far it is bent, pulled and twisted there. |
| [Cable Bundle](../TOOLS.md#cable-bundle-cable_bundle) `cable_bundle` | Lays a bundle of wires through a part: from plug to plug over clamps and branches, with the length of every wire. |

**Part Design › WHEELS AND CASINGS**

| Command | What it does |
|---|---|
| [Bladed Wheel](../TOOLS.md#bladed-wheel-bladed_wheel) `bladed_wheel` | Makes a whole bladed wheel as one feature: the turned hub, a crown of twisted blades with root fillets and, if wanted, splitters, an outer ring and a bore, for compressors, turbines, guide vanes, diffusers, fans and pumps. |
| [Volute](../TOOLS.md#volute-volute) `volute` | Makes the spiral housing that collects the flow around a pump wheel, a compressor or a fan and leads it into one pipe, or the room of the flow in it, as one feature sized from the flow. |
| [Stages](../TOOLS.md#stages-stages) `stages` | Sizes several wheels on one shaft for each other and makes them: the wheels of a pump with more than one stage, a fan with the vanes behind it, the two wheels of a turbocharger, or the stages of a small gas turbine. |

**Part Design › ELECTRICAL**

| Command | What it does |
|---|---|
| [Machine Layout](../TOOLS.md#machine-layout-machine_layout) `machine_layout` | Finds a first layout of a motor or generator with magnets on its rotor from torque, speed, voltage and size, and draws rotor, magnets, stator and windings as ordinary bodies with their materials. |
| [Choke or Transformer](../TOOLS.md#choke-or-transformer-core_layout) `core_layout` | Finds core, turns, gap, wire and heat of a choke or a transformer with a ferrite core, and draws core and coils as ordinary bodies with their materials. |
| [Antenna](../TOOLS.md#antenna-antenna_layout) `antenna_layout` | Finds first sizes of a dipole, a patch, a horn, a row of rods or a small loop from the frequency, and draws the antenna as ordinary bodies with their materials. |

**Part Design › OPTICS**

| Command | What it does |
|---|---|
| [Lens Row](../TOOLS.md#lens-row-lens) `lens` | Makes lenses from the rows a designer writes down: for each surface its radius, the way to the next one, the glass and the diameter. |

**Part Design › ITEMS**

| Command | What it does |
|---|---|
| [Part List](../TOOLS.md#part-list-part_bill) `part_bill` | Lists what is bought for the part: the items its Catalogue and Standard Part blocks chose, with maker, order number, number, mass and price. |

**Quick access**

| Command | What it does |
|---|---|
| [Update](../TOOLS.md#update-update) `update` | Updates the part: runs the features marked to update while Tools > Options > Part infrastructure > Update is Manual. |

**Menus**

| Command | What it does |
|---|---|
| [Update Diagnosis](../TOOLS.md#update-diagnosis-update_diagnosis) `update_diagnosis` | Lists the features that could not be updated, each with the reason, and lets you redefine, deactivate, isolate or delete one. |
| [Mend Lost Picks](../TOOLS.md#mend-lost-picks-mend_picks) `mend_picks` | Gives new faces, edges and corners to all features that lost theirs, in one go. |
| [Define In Work Object](../TOOLS.md#define-in-work-object-define_in_work_object) `define_in_work_object` | Makes a body, or a feature of one, the In Work Object: new sketches and features go after it. |
| [Reorder](../TOOLS.md#reorder-reorder) `reorder` | Moves a feature to another place in its body's history, or into another body. |
| [Deactivate](../TOOLS.md#deactivate-deactivate) `deactivate` | Deactivates a feature: the update skips it as if it were not there. |
| [Activate](../TOOLS.md#activate-activate) `activate` | Activates a deactivated feature again. |
| [Replace](../TOOLS.md#replace-replace) `replace` | Puts another element in the place of one that features refer to: another sketch as a pad's profile, another plane or face under a sketch. |
| [Compute Again](../TOOLS.md#compute-again-compute_again) `compute_again` | Computes every feature of the part, or of every part of the product, again and replaces the geometry kept of it. |
| [Compare Open Documents](../TOOLS.md#compare-open-documents-compare_shapes) `compare_shapes` | Shows two open parts, products or drawings over each other and lists what differs. |
| [Net of Features](../TOOLS.md#net-of-features-feature_net) `feature_net` | Shows in one picture which feature reads which, each one below all it reads. |
| [Time per Feature](../TOOLS.md#time-per-feature-feature_times) `feature_times` | Lists how long each feature took to compute, the slowest first. |

<!-- commands: end -->
