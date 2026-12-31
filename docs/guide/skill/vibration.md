<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Vibration and rotation

Natural frequencies, shaking, shocks, rotors, bladed wheels, forces in mechanisms.

**Begin.** As strength: new_analysis, add the study to the map, connect it, hold the part, ana_compute.

**Tools.** `tool_sets {"on": "analysis"}` lists those that are not in the first set.

**Limits.**

- A frequency says where it rings, not how far it swings: Harmonic Response tells that.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Analysis › STUDIES**

- `ana_case_frequency`: Adds a case that finds the natural frequencies of the part
- `ana_case_rotor`: Adds a case that finds the speeds at which a turning shaft shakes on its bearings
- `ana_case_harmonic`: Adds a case that finds how much a part swings when something shakes it evenly, at one frequency after the other
- `ana_case_random`: Adds a case that finds how a part stands shaking without order: a rough road, a rocket, a running engine
- `ana_case_shock`: Adds a case that finds the largest stresses of a shock or an earthquake given as a spectrum
- `ana_case_motion`: Adds a case that follows a part while a shaking comes and goes over time
- `ana_case_bladed_wheel`: Adds a case that computes a whole wheel of equal sectors on one of them: its stress while it turns and its motions
- `ana_case_unbalance`: Adds a case that computes how far a shaft swings and what its bearings carry when masses are off its axis, over the speed
- `ana_case_mechanism`: Adds a case that computes a mechanism of the product in motion: the torque or force each drive needs, what every joint carries and, where nothing drives it, how it moves
- `ana_case_wheel_response`: Adds a case that computes how far a part of equal sectors swings, and how high its stress gets, when it turns past loads that stand around it
- `ana_case_rolling`: Adds a case that works out by formulas what every ball, roller or cone roller of a bearing carries at speed, how stiff the bearing is, how long it lives and how much heat it makes
- `ana_case_plain_bearing`: Adds a case that works out how a shaft floats on the oil film of a plain bearing: the thinnest film, its stiffness and damping, the heat and the oil it takes
- `ana_case_squeal`: Adds a study that finds from which friction on bodies pressed on a turning one begin to swing by themselves, and in which motion
- `ana_case_board_shaken`: Adds a case that computes how a circuit board swings when its frame shakes, and how long the leads and the solder of its parts bear it
- `ana_case_uneven_shaft`: Adds a case that finds the speeds at which a shaft that is not round swings up by itself, and how its weight shakes it twice a turn
- `ana_case_blocks`: Adds a study that is drawn as blocks and wires and runs over time: signals, controllers, masses, springs, clutches, motors and heat stores
- `ana_case_vehicle`: Adds a study that takes a road or rail vehicle over a course of speed: energy on 100 km, where it goes, the largest power and force, and how far it coasts
- `ana_case_condensed`: Adds a case that brings a part down to the places it is joined at and a few of its motions

**Analysis › ROTOR**

- `ana_shaft_bearing`: Carries the shaft of a rotor case at a round seat
- `ana_wheel`: Marks bodies of a rotor case as rigid wheels
- `ana_coupled_machine`: Couples a motor, a gear or a load to a shaft that twists
- `ana_swinging_torque`: Puts a torque that swings on a shaft that twists

**Analysis › BLADED WHEEL**

- `ana_sector_cuts`: Marks the faces a sector was cut out of its wheel along

**Analysis › UNBALANCE**

- `ana_unbalance`: Puts a mass off the axis of a turning shaft
- `ana_rotor_blow`: Hits a turning shaft across its axis

**Analysis › MECHANISM**

- `ana_mechanism_contact`: Lets faces of two parts of a mechanism touch, push and rub
- `ana_mechanism_spring`: Puts a spring with a damper between two parts of a mechanism
- `ana_mechanism_force`: Puts a force, pressure or torque on a mechanism whose size follows a table
- `ana_mechanism_teeth`: Lets two toothed wheels of a mechanism push each other as teeth do
- `ana_mechanism_belt`: Puts a belt, rope or chain around wheels of a mechanism
- `ana_mechanism_cam`: Moves a roller by a cam whose lift follows a table

**Analysis › WHEEL RESPONSE**

- `ana_loads_around`: Says what stands around a turning part and pushes on it as it passes
- `ana_unequal_sector`: Says that one sector swings faster or slower alone than the others
- `ana_blade_stream`: Estimates how a stream of air, gas or liquid damps the swinging blades of a wheel or feeds them, and how the wakes of the vanes before it shake them
- `ana_wave_damping`: Gives single waves around a wheel a damping of their own, measured or from another computation

**Analysis › BEARINGS**

- `ana_bearing_support`: Puts a calculated bearing into a soft seat: springs around its outer ring, with a film of oil that is squeezed or without
- `ana_bearing_life`: Reckons the life of a rolling bearing with its oil, the dirt in it and how sure the life has to be

**Analysis › SQUEAL**

- `ana_squeal_turning`: Says which body turns under the others, about what and how fast

**Analysis › CONDENSED PART**

- `ana_kept_place`: Names faces of a condensed part that something else is joined to: a joint, a bearing or another part

**Analysis › Blocks**

- `ana_draw_blocks`: Brings the drawing of the current Blocks over Time study into the canvas
- `ana_leave_blocks`: Closes the drawing and shows the study again

## Recipe: Natural frequencies

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"new_analysis"}
ok {}
study_map_edit {"edit":"add","kind":"ana_case_frequency"}
study_map_edit {"edit":"connect","source":"all","to":"Natural Frequencies.1"}
study_map_edit {"edit":"open","study":"Natural Frequencies.1"}
run_command {"command":"ana_clamp"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#6:StartCap.1)"}
ok {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":10}
ok {}
run_command {"command":"ana_compute"}
ok {}
cancel {}
save_file {"path":"flange_ringing.kanalysis"}
```

The reply to `ok` lists the modes, each with its frequency in Hz and the direction in which most of the mass moves.

## Then

[Strength](strength.md), [Sound](sound.md), [Life and cracks](life.md). More: [the chapter of the guide](../analysis.md).
