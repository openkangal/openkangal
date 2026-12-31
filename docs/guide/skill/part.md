<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Draw a part

Solids: pad, pocket, hole, shaft, rib, fillet, shell, pattern, booleans, wheels.

**Begin.** new_document, then a sketch, then a feature on it. Main shape first, holes and fillets last.

**Limits.**

- A shape that cannot be made is refused with a reason; no broken solid is left.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › REFERENCE**

- `ref_point`: Creates a reference point: by coordinates, on a curve, on a plane, at the centre of a circle or sphere, between two points, tangent on a curve, or on a surface
- `ref_line`: Creates a reference line, finite or infinite on either side: through two points, through a point along a direction, normal to a surface, at an angle to a curve, tangent to a curve or to two circles, or bisecting two lines
- `ref_plane`: Creates a reference plane: offset from a plane, parallel through a point, at an angle about an axis, through three points, two lines, a point and a line, tangent to a surface at a point, normal to a curve, by equation, or the mean plane through points
- `axis_system`: Creates an axis system, by elements or by numbers: an origin point and three right-handed axes, drawn as small X, Y, Z arrows with corner patches for its planes
- `external_links`: Lists what the part took from other parts of a product, how each copy stands to its source, and lets it follow, keep its place or forget the source
- `offered_elements`: Gives faces, edges, vertices and reference elements of the part a name for others

**Part Design › CREATE**

- `shaft`: Revolves the closed profile of a sketch about an axis and adds the result to the body's solid
- `groove`: Revolves the closed profile of a sketch about an axis and removes the result from the body's solid
- `hole`: Drills a hole into the body on a face (planar or curved) or a plane, at the point you click: simple, tapered, counterbored, countersunk or counterdrilled
- `stiffener`: Adds a rib made from an open profile: the profile is thickened and extruded until it meets the material of the body
- `rib`: Adds material by sweeping a closed profile (or a thickened open one) along a center curve: a bent pipe, a curved bar, a ring round a rim
- `slot`: Removes material by sweeping a closed profile (or a thickened open one) along a center curve: a curved groove, a channel, a cut along an edge
- `multi_sections`: Adds a solid through two or more closed planar sections, in order: a square base that turns into a round neck, a transition between two profiles, a tapered boss
- `removed_multi_sections`: Removes a solid through two or more closed planar sections, in order: a funnel, a transition port, a tapered pocket that changes shape

**Part Design › CREATE › Pads**

- `pad`: Extrudes the closed profiles of a sketch into a solid
- `pad_drafted_filleted`: Makes a pad with drafted side walls and rounded edges in one step
- `multi_pad`: Extrudes each region of one profile by its own lengths

**Part Design › CREATE › Pockets**

- `pocket`: Removes the extruded closed profiles of a sketch from the body's solid
- `pocket_drafted_filleted`: Makes a pocket with drafted walls and rounded edges in one step
- `multi_pocket`: Cuts each region of one profile by its own lengths

**Part Design › MODIFY**

- `edge_fillet`: Rounds convex edges of the body (fills concave ones): the surface a ball sweeps rolling along the edge, or a conic or curvature continuous section between the lines the ball touches
- `edge_chamfer`: Cuts back convex edges of the body (fills concave ones) with a sloping face: a chamfer of the given lengths or length and angle
- `shell`: Hollows the body into walls of a given thickness; the faces you remove are left open
- `thickness`: Moves chosen faces of the body along their normal: a positive thickness adds material, a negative one removes it
- `draft_angle`: Tilts faces of the body by a draft angle so that the part comes out of its mould: side faces lean, round faces become cones
- `thread_tap`: Specifies a thread on a shaft or a tap in a hole: a cylindrical face gets a thread diameter, depth and pitch, shown as a cosmetic thread
- `weld_edge`: Bevels the narrow side of a plate for a butt weld, from one side or from both, and leaves a blunt land
- `fillet_radii`: Colours the fillets of the part by radius and lists each radius with the number of its fillets
- `hole_list`: Lists the holes and tapped holes of the part, equal ones in one row with their count, and shows them by a click
- `part_note`: Puts a size, a tolerance frame, a datum, a surface texture or a text on faces of the part, where it can be seen and read in space

**Part Design › MODIFY › More Fillets**

- `variable_fillet`: Rounds edges with a radius that changes along them: given at vertices of the edges, varying smoothly (cubic) or linearly between them
- `face_fillet`: Rounds between two faces that need not touch: a ball of the given radius rolls between them, over any small step, gap or edge that lies in between
- `tritangent_fillet`: Replaces a face by a round that touches it and two faces to fillet: the full round over the top of a rib or wall

**Part Design › SURFACE-BASED**

- `pd_split`: Cuts the body's solid with planes, planar faces or surfaces and keeps one side, or every piece in a body of its own
- `pd_thick_surface`: Thickens a surface into a solid and adds it to the body
- `pd_close_surface`: Fills a closed surface into a solid and adds it to the body
- `move_face`: Moves or turns faces of a solid, or gives bores, pins and rounds another radius, whatever made them
- `remove_face`: Takes faces away from the solid and closes the gap with their neighbours, as if a boss, rib, pocket or round had never been modelled
- `pd_sew_surface`: Makes a surface part of the body's boundary, adding the material between them or removing it
- `small_detail`: Lists the holes, pockets, bosses, letters, rounds, chamfers and slivers of a body below a size, and takes those you choose away together
- `found_features`: Finds the holes, pockets, bosses, rounds and chamfers of a solid without a history, and makes those you choose ordinary features again, on a plain solid
- `replace_face`: Replaces faces of the solid by a surface: their neighbours are extended or trimmed to meet it, adding or removing material
- `solid_combine`: Adds the material common to the extrusions of two profiles, each extruded along the normal of its plane or a direction of its own

**Part Design › TRANSFORM**

- `part_mirror`: Adds the mirror image of the body, or of chosen features, in a plane or planar face; the original stays

**Part Design › TRANSFORM › Transformations**

- `part_translation`: Moves the whole solid of the body along a direction by a distance, from one point to another, or by a vector given as X, Y and Z
- `part_rotation`: Turns the whole solid of the body about an axis by an angle, about an axis from one element to another, or as three points give
- `part_symmetry`: Replaces the whole solid of the body by its mirror image in a plane, its image through a point, or its image turned half a turn about a line
- `part_scaling`: Scales the whole solid of the body: uniformly about a point, or along the normal of a plane with the plane fixed
- `part_axis_to_axis`: Moves the whole solid of the body from one axis system to another: what lies at the reference's origin along its axes goes to the target's origin along the target's axes
- `part_affinity`: Scales the whole solid of the body by a separate ratio along X, Y and Z of a frame: an origin, a plane holding X and Y, and the X direction in it

**Part Design › TRANSFORM › Patterns**

- `rect_pattern`: Copies the body, or chosen features, in rows along one or two directions
- `circ_pattern`: Copies the body, or chosen features, around an axis
- `user_pattern`: Copies the body, or chosen features, to the points of a sketch
- `explode_pattern`: Turns the instances of a pattern into features of their own, each with its own sketch

**Part Design › BODIES › Bodies**

- `insert_body`: Adds a new, empty body to the part and makes it the In Work Object
- `insert_in_new_body`: Takes selected features of a body into a body of their own, which is assembled back in their place
- `change_main_body`: Makes another body the main body of the part

**Part Design › BODIES › Boolean Operations**

- `boolean_add`: Unites a body with another one (by default PartBody): the result is the material of both
- `boolean_remove`: Removes a body from another one (by default PartBody): the result is the target's material outside the operated body
- `boolean_intersect`: Keeps only the material a body and the target body have in common
- `boolean_assemble`: Assembles a body into the target body by the sign of its material: a body of positive material is united, a body of negative material (one that begins with a pocket, groove or hole) is removed
- `union_trim`: Unites a body with the target body and leaves out chosen pieces that stand out of the other body
- `remove_lump`: Takes separate pieces (lumps) out of a body that a cut split in two or more

**Part Design › INSPECT**

- `middle_sizes`: Opens a copy of the part in which every size with a tolerance is at the middle of its limits

**Part Design › PIPES AND CABLES**

- `tube`: Makes a tube or bar along a path from its size alone: round, rectangular or a steel profile from stock
- `pipe_run`: Lays a run of pipe, air duct, cable tray or conduit through its corners with elbows, flanges and valves of one class, says where it is held, and lists every part with the length it is cut to
- `hose`: Lays a hose of a fixed length between two couplings, in every place the second one goes to, and says how far it is bent, pulled and twisted there
- `cable_bundle`: Lays a bundle of wires through a part: from plug to plug over clamps and branches, with the length of every wire

**Part Design › WHEELS AND CASINGS**

- `bladed_wheel`: Makes a whole bladed wheel as one feature: the turned hub, a crown of twisted blades with root fillets and, if wanted, splitters, an outer ring and a bore, for compressors, turbines, guide vanes, diffusers, fans and pumps
- `volute`: Makes the spiral housing that collects the flow around a pump wheel, a compressor or a fan and leads it into one pipe, or the room of the flow in it, as one feature sized from the flow
- `stages`: Sizes several wheels on one shaft for each other and makes them: the wheels of a pump with more than one stage, a fan with the vanes behind it, the two wheels of a turbocharger, or the stages of a small gas turbine

**Part Design › ELECTRICAL**

- `machine_layout`: Finds a first layout of a motor or generator with magnets on its rotor from torque, speed, voltage and size, and draws rotor, magnets, stator and windings as ordinary bodies with their materials
- `core_layout`: Finds core, turns, gap, wire and heat of a choke or a transformer with a ferrite core, and draws core and coils as ordinary bodies with their materials
- `antenna_layout`: Finds first sizes of a dipole, a patch, a horn, a row of rods or a small loop from the frequency, and draws the antenna as ordinary bodies with their materials

**Part Design › OPTICS**

- `lens`: Makes lenses from the rows a designer writes down: for each surface its radius, the way to the next one, the glass and the diameter

**Quick access**

- `update`: Updates the part: runs the features marked to update while Tools > Options > Part infrastructure > Update is Manual

**Menus**

- `update_diagnosis`: Lists the features that could not be updated, each with the reason, and lets you redefine, deactivate, isolate or delete one
- `mend_picks`: Gives new faces, edges and corners to all features that lost theirs, in one go
- `define_in_work_object`: Makes a body, or a feature of one, the In Work Object: new sketches and features go after it
- `reorder`: Moves a feature to another place in its body's history, or into another body
- `deactivate`: Deactivates a feature: the update skips it as if it were not there
- `activate`: Activates a deactivated feature again
- `replace`: Puts another element in the place of one that features refer to: another sketch as a pad's profile, another plane or face under a sketch
- `compute_again`: Computes every feature of the part, or of every part of the product, again and replaces the geometry kept of it
- `feature_net`: Shows in one picture which feature reads which, each one below all it reads
- `feature_times`: Lists how long each feature took to compute, the slowest first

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

## Recipe: Holes on a circle, fillet, material

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"hole"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Pad.2:EndCap.1)","at":[0,0,42]}
set_field {"key":"f_hole_extension","value":"Up to last"}
set_field {"key":"f_hole_diameter","value":25}
ok {}
run_command {"command":"hole"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Pad.1:EndCap.1)","at":[38,0,12]}
set_field {"key":"f_hole_extension","value":"Up to last"}
set_field {"key":"f_hole_diameter","value":11}
ok {}
run_command {"command":"circ_pattern"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Hole.1:Side.1)"}
set_field {"key":"f_cp_mode","value":"Complete crown"}
set_field {"key":"f_cp_instances","value":6}
ok {}
run_command {"command":"edge_fillet"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Pad.1:EndCap.1,Pad.2:Side.1)"}
set_field {"key":"f_fillet_radius","value":5}
ok {}
run_command {"command":"apply_material"}
set_field {"key":"f_mat_search","value":"S355"}
set_field {"key":"f_mat_list","value":"Steel S355"}
ok {}
save_file {}
```

`solids` in the state now reports 126 574 mm³ and 0.994 kg. Circular Pattern takes the last feature automatically; the
wall of the bore provides the axis.

## Recipe: Reading an error (refused on purpose)

A 60 mm fillet does not fit on this plate.

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"edge_fillet"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Pad.1:EndCap.1,Pad.1:Side.1)"}
set_field {"key":"f_fillet_radius","value":60}
ok {}
cancel {}
```

`failed` says "This edge cannot be filleted yet". The `f_fillet_state` row of the dialog has the details: which edge, why, and
what to do, "use a radius below the round's". The dialog stays open, so you can set another value and send `ok` again, or
`cancel`. If a feature worked at first and failed later, `failed_features` in the state gives the reason. Report what you could
not do, and do not leave a failed feature in the tree.

## Then

[Measure](measure.md), [Drawing](drawing.md), [Strength](strength.md), [Manufacturing check](manufacture.md), [Assembly](assembly.md), [Parameters](sizes.md). More: [the chapter of the guide](../solids.md).
