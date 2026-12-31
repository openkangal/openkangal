<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Strength

Will it hold: stress, bending, yielding, buckling, impact, burst, bolts and welds, piles, wet ground.

**Begin.** With the part in front: new_analysis; study_map_edit adds a study and connects geometry, material and mesh; then restraints, loads, ana_compute.

**Tools.** `tool_sets {"on": "analysis"}` lists those that are not in the first set.

**Limits.**

- Static takes small motions and a material that does not yield; Nonlinear Static does not.
- A stress that rises with every finer mesh is a sharp corner or a support, no result.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Analysis › MODEL**

- `ana_part`: Chooses the part or product the analysis is about
- `ana_material`: Chooses the material the body is computed with
- `ana_small_detail`: Computes a body without its small holes, rounds, chamfers, letters and slivers, or as a plain box or bar of the same mass
- `ana_edit`: Opens the dialog of what is selected in the analysis tree
- `ana_switch`: Switches the selected restraints and loads off, or on again

**Analysis › CONNECTIONS**

- `ana_find`: Finds the faces of the bodies that touch, and the bolts, and connects them
- `ana_connection`: Joins faces of two bodies, or changes how they are joined
- `ana_bolt`: Joins two parts with a bolt that is computed as a beam, and judges it by rules
- `ana_weld`: Joins two parts with a fillet weld, a butt weld or a row of spot welds, and judges it by rules
- `ana_joint`: Joins two parts with a hinge, a ball joint, a slider or a bushing, or a part with the ground
- `ana_strut`: Puts a spring, a damper or both between two parts, along the line between them
- `ana_bodies`: Sets which bodies take part in the analysis, their materials and element sizes
- `ana_face_group`: Gives faces a name, to use them in several restraints, loads and connections
- `ana_all_items`: Shows all connections, restraints and loads in one table and changes many at once
- `ana_half_model`: Holds the faces a part was cut at the way the other half would
- `ana_contact_check`: Shows how the faces of all connections lie on each other, before anything is computed

**Analysis › MESH**

- `ana_mesh`: Sets the body that is meshed and the size and type of its elements
- `ana_make_mesh`: Makes the mesh of a case at once, without computing it, and draws its elements
- `ana_local_size`: Gives faces and edges of the part smaller elements
- `ana_size_region`: Gives the elements inside a ball, a box, a cylinder or another body their own size
- `ana_layers`: Puts layers of thin elements along faces
- `ana_hole_rings`: Puts rings of ordered elements round holes, for the stress at their rims
- `ana_join_faces`: Joins narrow faces and short edges with what lies beside them, for the mesh only
- `ana_quality`: Shows how good the mesh of a case is; makes it first when it is not made
- `ana_swept_layers`: Fills a body with layers of bricks and wedges from one face to the one across

**Analysis › STUDIES**

- `ana_map`: Shows all studies of the analysis as cards, with what each still needs and what goes from one into another
- `ana_chain`: Makes a design graph of this analysis and offers its studies as wired blocks
- `ana_case_static`: Adds a static case to the analysis
- `ana_case_combined`: Adds up the solutions of other cases, each times a factor
- `ana_case_buckling`: Adds a case that says how many times the loads can grow until the part gives way sideways
- `ana_study_from`: Makes a new case that takes over the result of the current one
- `ana_template_insert`: Makes the studies of a template from a small form
- `ana_template_save`: Keeps one study or a chain of them as a template with a small form
- `ana_compare_studies`: Shows side by side every setting in which two studies differ
- `ana_case_nonlinear`: Adds a case that follows a part while its loads grow: where it yields, how far it bends, what its bolts, welds, joints and faces carry, how it creeps, and the load at which it gives way
- `ana_load_steps`: Makes a nonlinear case go by steps: in each, every load and every bolt goes to a value of its own, one after the other
- `ana_case_drop`: Adds a case that lets the part or assembly fall onto a hard floor and follows the blow: force, stresses, lasting strain and rebound
- `ana_case_impact`: Adds a case in which one body flies against the others, or everything against a hard wall, and follows the blow
- `ana_case_containment`: Adds an Impact study in which a piece breaks off a turning body: does what is around it hold the piece, and what is left of the balance?
- `ana_case_thin_part`: Adds a case for parts of thin walls: it finds the middle of the walls and their thickness on the solid and computes them as shells
- `ana_case_thin_blow`: Adds a case in which parts of thin walls fly against a hard wall, or are struck by a rigid block, and follows how they fold
- `ana_case_frame`: Adds a case that computes bars and pipes as beams: it finds the line and the sections of each body and needs no mesh
- `ana_case_burst`: Adds a case that says at which speed a turning body yields and at which it bursts, and whether that is enough
- `ana_case_running_gap`: Adds a case that follows the gap between a turning part and its housing over a run from cold to hot, and says whether they rub
- `ana_case_board_pressed`: Adds a case that computes how a circuit board bends under forces at rest, and how much that strains it at the corners of its parts
- `ana_case_nonlinear_motion`: Adds a case that follows bodies step by step in time while they swing, snap through, turn far and yield
- `ana_case_worst`: Shows at every place the largest stress and displacement of several cases, and which case it comes from
- `ana_case_load_scatter`: Shows at every place how much the stress scatters when loads do, and how many parts are above a limit there
- `ana_case_floating`: Adds a case that puts the parts into still water: how deep and how level they lie, the arm that turns them back when they heel, what loose liquid takes from it, and how the hull bends
- `ana_case_wheel_strength`: Adds a case that computes the strength of a whole wheel of equal sectors on one of them, with loads on all or only some sectors, and the loads at which it buckles
- `ana_case_settling`: Adds a case that follows wet ground as it settles under a load while the water leaves its pores
- `ana_case_moisture`: Adds a case that follows moisture into plastics and computes how they swell and what stresses that makes
- `ana_case_winding`: Adds a study of numbers: how a layer wound over a cylinder and its ends lies, how thick it gets toward the openings, and with how many bands it closes
- `ana_case_curing`: Adds a study of numbers: how warm a laminate gets inside while its resin cures, how far it cures, and when it sets
- `ana_case_cured_corner`: Adds a study of numbers: by how much the corner of a laminate closes when it cools and shrinks, and the angle of the tool that makes up for it

**Analysis › RESTRAINTS**

- `ana_clamp`: Holds faces so that no point of them moves
- `ana_slider`: Lets the points of faces slide along the face but not leave it
- `ana_displacement`: Holds or moves faces along chosen directions and leaves the others free
- `ana_elastic`: Rests faces on something that gives way
- `ana_cut_held`: Lets the cut faces of a detail move as a coarse study of the whole part says
- `ana_carried_mass`: Lets faces carry a mass that is not modelled
- `ana_free_part`: Computes a part that nothing holds, or not in every direction

**Analysis › RESTRAINTS › Made Of**

- `ana_bars_inside`: Puts bars into a body without modelling or meshing them
- `ana_face_coat`: Gives faces a thin layer that stiffens the body
- `ana_plies_in_body`: Computes the solid of a Layup with the stiffness and the strength of each of its plies

**Analysis › LOADS**

- `ana_pressure`: Presses on faces, square to them everywhere
- `ana_force`: Spreads a force over faces, edges or corners
- `ana_remote`: Applies a force and a moment that act at a point to faces, edges or corners
- `ana_force_pair`: Pulls two sides of a part together, or pushes them apart, with two equal forces
- `ana_acceleration`: Loads the whole part with its own weight or another acceleration
- `ana_rotation`: Loads the whole part with the forces of turning about an axis
- `ana_temperature`: Warms or cools the whole part evenly

**Analysis › LOADS › Uneven Pressures**

- `ana_pressure_along`: Presses on faces along one direction, whatever way they look
- `ana_bearing`: Presses on the side of a hole or a shaft as a pin does
- `ana_liquid`: Presses on faces with a liquid at rest: more the deeper they lie
- `ana_closed_room`: Fills a room that faces close all round with a gas or a liquid, which presses by the volume that is left

**Analysis › FATIGUE**

- `ana_load_event`: Says something that happens to the part and how often: its states one after the other, made of up to four cases
- `ana_judged_faces`: Says by which faces the verdict of a Fatigue study goes, or which it leaves out

**Analysis › Thin Walls**

- `ana_chosen_wall`: Says of a wall of a Thin Part study which side leads, how thick it counts and where its middle lies, instead of leaving it to be found

**Analysis › FRAME**

- `ana_end_hinge`: Lets the end of a bar of a Frame study turn or slide against what it is joined to or held by: a pin, a ball joint, a slide, or a joint that gives way
- `ana_ground`: Puts soil around a bar of a Frame study: it answers when the bar moves sideways or along
- `ana_sea_waves`: Lets even waves pass the round bars of a Frame study and pushes each of them by the water that goes by

**Analysis › RUNNING GAP**

- `ana_gap_turning`: Marks the faces of the turning part at the gap and says how it runs
- `ana_gap_standing`: Marks the faces of the housing at the gap
- `ana_gap_along`: Lets further bodies turn with the turning side

**Analysis › FLOATING**

- `ana_float_body`: Says that bodies of a Floating study are no part of the hull: cargo, the room of a tank, or empty room
- `ana_float_opening`: Marks faces of a Floating study where water would come in
- `ana_float_weight`: Adds a mass at a place to a Floating study

**Analysis › SETTLING GROUND**

- `ana_drained_faces`: Says through which faces the water leaves
- `ana_wet_ground`: Gives bodies the values of ground full of water

**Analysis › MOISTURE**

- `ana_wet_faces`: Keeps faces wet, or at the dampness of the air
- `ana_moisture_values`: Says how bodies take moisture up and swell

**Analysis › SOLUTION**

- `ana_compute`: Meshes the body and computes one case or all of them
- `ana_results`: Shows the deformed part in colours with the numbers of a solution
- `ana_run_list`: Computes several cases one after another or side by side while you go on working, and shows what waits, what runs, what failed and why
- `ana_computers`: Lets computers of your house or office compute for each other: a long study runs on the strong one while you go on working on yours
- `ana_points`: Reads a result at chosen points and keeps them in the tree
- `ana_path`: Shows a result, or the force and moment through cuts, along an edge or through the part as a curve
- `ana_sensor`: Watches a value of a case in the tree
- `ana_give_out`: Writes a fast model as a file that other programs run, by the open standard for the exchange of models
- `ana_report`: Writes a report of the analysis as an HTML file
- `ana_wall_limits`: Holds the stress through walls against your own table of limits

**Analysis › DESIGN AND CHECKS**

- `ana_vary`: Computes the cases for several values of anything: dimensions, loads, settings, element sizes, materials; judges the designs by any result, and finds the value at which one reaches a limit
- `ana_solution_quality`: Says whether the results of a case can be relied on, why, and what to do next
- `ana_runs`: Shows how the values of a case went over its computations: as a table, as a curve, and by how much the last one differs from an earlier one
- `ana_hand`: Holds a computed case against a formula from a textbook

**Menus**

- `new_analysis`: Makes an analysis of a part or a product and opens it in Analysis

## Recipe: Static study with a mesh check

The flange stands on its plate, and 20 kN push the boss sideways. A new study is not connected to anything: `connect`
gives it geometry, material and mesh.

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"new_analysis"}
ok {}
study_map_edit {"edit":"add","kind":"ana_case_static"}
study_map_edit {"edit":"connect","source":"all","to":"Static.1"}
study_map_edit {"edit":"open","study":"Static.1"}
run_command {"command":"ana_clamp"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#6:StartCap.1)"}
ok {}
run_command {"command":"ana_force"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#8:EndCap.1)"}
set_field {"key":"f_ana_force_x","value":20000}
ok {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":8}
ok {}
run_command {"command":"ana_compute"}
ok {}
cancel {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":6}
ok {}
run_command {"command":"ana_compute"}
ok {}
cancel {}
study_map {}
save_file {"path":"flange_strength.kanalysis"}
```

After `ok`, the reply of `ana_compute` contains the results: the largest displacement, the largest stress and its location, the
reactions and the estimated error of the mesh. With 6 mm elements the stress is 92.4 MPa, with 4 mm elements 92.3 MPa, so
the mesh is fine enough. A stress that keeps rising as you refine the mesh is at a sharp corner or a support and means
nothing. `ana_solution_quality` explains this in words. Before you compute, `study_map` lists what is missing.

The force and the moment through cuts are read along a path. The table `f_ana_cut_table` and the charts come with the reply:

```text
run_command {"command":"ana_path"}
set_field {"key":"f_ana_path_read","value":"ana_read_cuts"}
set_field {"key":"f_ana_from_x","value":10}
set_field {"key":"f_ana_end_x","value":110}
set_field {"key":"f_ana_cut_count","value":11}
ok {}
```

`study_map_edit` can do everything a click on a card can: `settings` and `step` open the dialog, `compute` computes one study
together with its inputs, and `move` and `arrange` position the cards.

```text
study_map_edit {"edit":"step","study":"Static.1","step":"mesh"}
study_map_edit {"edit":"compute","study":"Static.1"}
study_map_edit {"edit":"move","study":"Static.1","at":[400,0]}
```

## Then

[Life and cracks](life.md), [Vibration and rotation](vibration.md), [Find the best size](best_size.md), [Shape by computing](shape.md). More: [the chapter of the guide](../analysis.md).
