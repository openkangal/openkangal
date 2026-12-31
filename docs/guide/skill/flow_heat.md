<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Flow and heat

Temperatures, cooling, flow through and around, pipe networks, flames, blades, sloshing tanks, cavitation.

**Begin.** As strength: new_analysis and a study of the map; walls, inlets and heat sources take the place of loads.

**Tools.** `tool_sets {"on": "analysis"}` lists those that are not in the first set.

**Limits.**

- A wall thinner than the cells of a flow can leak: take cells no larger than the thinnest wall.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Analysis › STUDIES**

- `ana_case_heat`: Adds a case that finds the temperatures of the part when they no longer change
- `ana_case_heat_time`: Adds a case that follows the temperatures while they change
- `ana_case_flow_through`: Adds a case that finds how a gas or liquid flows through the hollow of a part: speeds, pressures, loss and heat
- `ana_case_flow_around`: Adds a case that finds how a stream flows around the bodies and how hard it pushes on them
- `ana_case_bulk_flow`: Adds a case that follows grains one by one as they fall, slide, roll, pile up and are carried by the parts
- `ana_case_splashing`: Adds a case that follows a liquid with a free surface: how it is poured, sloshes, splashes, and is thrown by parts that move
- `ana_case_flame`: Adds a case that works out a gas flame from its fuel and air: temperature, smoke, amounts, speed, and whether it stays alight
- `ana_case_passage`: Adds a case that computes the flow through a wheel of equal blades in one of its passages: rise of the pressure, power and efficiency over the flow
- `ana_case_board`: Adds a case that computes how warm a circuit board and each of its parts get, and how long their solder lasts
- `ana_case_network`: Adds a study of a liquid or a gas in a network of pipes, valves, tanks, heat exchangers, pumps, fans, compressors, turbines and shafts
- `ana_case_battery_pack`: Adds a study of a battery made of the drawn cells: its voltage and charge under a load, how the cells share the current, and how warm each gets
- `ana_case_battery_safety`: Adds a study of what happens when a cell of a battery gets so hot that its own reactions heat it further, and whether that spreads
- `ana_case_cell_layers`: Adds a study of what a battery cell gives, worked out from its electrodes and separator
- `ana_case_cell_ageing`: Adds a study of the capacity a battery cell loses over the years, at rest and in use
- `ana_case_flow_structure`: Adds a case in which a flow bends the parts it passes and the bent parts change the flow, until both stand still
- `ana_case_fast_warmth`: Tells the temperatures of a part for any course of its power at once, learned from one finished run over time
- `ana_case_fast_field`: Foretells the whole picture of temperatures, stresses or pressures for new inputs at once, learned from finished runs, and tells its error
- `ana_case_free_surface`: Adds a case that follows a liquid and the gas above it in the hollow of the parts: how it sloshes, falls, fills a vessel or runs out of it
- `ana_case_cavitation`: Adds a case that computes a liquid through a passage and the vapour it turns into where its pressure falls below that of its vapour
- `ana_case_who_warms_whom`: Tells how much warmer each heat of a study makes each part, and lists the parts against their limits
- `ana_case_cylinder`: Adds a study of a piston engine's cylinder: pressure over the angle, work, power, heat to the walls, and a sign of knock
- `ana_case_gas_cell`: Adds a study of a fuel cell with a membrane, or of an electrolyser: voltage, power, heat to take away, and the gases and water that go in and out
- `ana_case_coated`: Adds a study of round channels whose coated wall takes a gas out of the air that runs through: how much is taken, and whether the coat or the stream holds it back

**Analysis › HEAT**

- `ana_fixed_temperature`: Gives faces a temperature that stays
- `ana_convection`: Lets air or a liquid that passes by warm or cool faces
- `ana_heat_flow`: Brings a known amount of heat in through faces
- `ana_radiation`: Lets faces radiate heat to their surroundings or to each other, and take it up from there
- `ana_heat_symmetry`: Mirrors radiation where the part was cut in half

**Analysis › HEAT › Cooled Surfaces**

- `ana_blown_surface`: Cools or warms faces in a stream, with the film worked out from its speed
- `ana_turning_surface`: Cools or warms faces that turn, with the film worked out from their speed
- `ana_cooled_wall`: Puts hot gas on a wall that a coolant passes through many small holes, without drawing them
- `ana_boiling_wall`: Cools warm faces with a liquid that boils on them: the bubbles take the more heat the warmer the wall is, and a note warns when there is more heat than they can take
- `ana_film_by_temperature`: Cools or warms faces with a film that depends on how warm the wall is
- `ana_channel_stream`: Lets a fluid flow through a straight channel and grow warmer on its way, without a flow case
- `ana_wall_layers`: Puts thin layers on faces without drawing or meshing them
- `ana_cooling_item`: Puts a heat sink, a heat pipe or a Peltier cooler on faces by its numbers, without drawing it

**Analysis › HEAT › Heat Sources**

- `ana_heat_source`: Makes heat inside bodies
- `ana_regulated_heat`: Heats or cools by a temperature it feels: a thermostat, a regulator or power that is cut back
- `ana_friction_heat`: Makes heat where two bodies rub on each other
- `ana_rubbing_faces`: Makes the heat of faces that rub, from pressing, speed and friction
- `ana_moving_heat`: Runs a spot of heat over faces
- `ana_part_by_resistances`: Puts a component that makes heat on faces, as two resistances from its inside down and up

**Analysis › HEAT › Electric Heating**

- `ana_voltage`: Gives faces an electric voltage, so that a current warms the part
- `ana_electric_current`: Sends an electric current into the part through faces and warms it
- `ana_seebeck_values`: Makes bodies the legs of a cooler or a generator by current: the current carries heat along, and warmth on one side gives a voltage

**Analysis › FLOW**

- `ana_inlet`: Lets a known amount of fluid in through the holes of a face, or draws it out
- `ana_open_end`: Opens an end of a passage into surroundings of a known pressure
- `ana_moving_wall`: Makes walls of a flow turn, slide or be rough
- `ana_blowing_wall`: Lets fluid into a flow through a whole wall, as through a porous one or one with many small holes
- `ana_shining_wall`: Says how much light some walls of a flow send out and take up, where walls shine at each other
- `ana_gases_in`: Says how moist the air is that enters a flow, and how much of other gases it brings
- `ana_flow_zone`: Makes of a body a filter, a fan, a heater or the surroundings of a rotor: the fluid passes through it
- `ana_bladed_disc`: Puts a propeller, a fan or a rotor into a flow without drawing its blades: a disc that pushes and turns the fluid as its blades would
- `ana_moved_part`: Lets a part move through a flow: over time as you say, as a valve that closes, a piston or a wheel; or as the flow pushes it against its weight and a spring
- `ana_grain_wall`: Says what some walls of a flow do with the grains that hit them: keep them or throw them back
- `ana_spray_nozzle`: Lets the grains or drops of a flow come out of the middle of a small face as a cone, a hollow cone or a fan
- `ana_ice_heater`: Warms faces of a body in a cloud from inside, against ice

**Analysis › BULK FLOW**

- `ana_grain_inflow`: Lets grains come in through faces, so many kilograms a second
- `ana_grain_fill`: Fills a vessel with grains before the start
- `ana_particle_outlet`: Says through which faces grains or liquid leave: what touches them is taken away and counted
- `ana_wall_motion`: Lets a part move while grains or liquid are on it: a belt, a drum, a mixer, a screw, a pusher, a shaker
- `ana_gate`: Takes a body away at a time: a slide that opens, a wall of a dam that is pulled
- `ana_grain_warm_wall`: Keeps a part at a temperature, so that it warms or cools the grains that touch it

**Analysis › SPLASHING**

- `ana_liquid_inflow`: Lets liquid come in through flat faces at a speed
- `ana_liquid_fill`: Fills a vessel with liquid before the start; it stands at rest

**Analysis › BLADE PASSAGE**

- `ana_still_body`: Marks the body around a wheel that does not turn
- `ana_blade_row`: Makes a body a row of blades of its own, in front of the wheel of the case or behind it

**Analysis › Circuit board**

- `ana_board_parts`: Shows all parts of a circuit board in one table, to type, paste, copy from another case or read from a file
- `ana_board_part`: Puts a part with its power on a circuit board
- `ana_board_copper`: Gives a rectangle of one layer, or a whole layer, another share of copper
- `ana_board_vias`: Puts plated holes through the board that carry heat to the other side
- `ana_board_body`: Says which of several bodies is the circuit board
- `ana_board_event`: Says one thing that comes back during the year of a circuit board: switching on and off, or days that are cold and hot
- `ana_board_needle`: Presses on a circuit board at one place

**Analysis › Flow Network**

- `ana_net_open_end`: Lets a point of a network end in the open: something outside holds its pressure
- `ana_net_pipe`: Joins two points of a network by a pipe
- `ana_net_fitting`: Joins two points by a bend, a change of width or another short part that costs pressure
- `ana_net_valve`: Joins two points by a valve that is opened, steered, or opens by the pressure
- `ana_net_nozzle`: Joins two points by a hole or a nozzle, with the push of its jet
- `ana_net_seal`: Joins two points by a labyrinth or a narrow gap around something that turns or slides
- `ana_net_tank`: Puts a tank to a point: its pressure and its temperature change with what flows in and out
- `ana_net_source`: Puts a flow into a point, or takes one out, whatever the pressure there is
- `ana_net_heater`: Heats or cools what flows from one point to the other, by a power or by burning fuel
- `ana_net_exchanger`: Passes heat between two streams of a network, which may be of different fluids
- `ana_net_pump`: Joins two points by a pump or a fan
- `ana_net_compressor`: Joins two points by a compressor with its map
- `ana_net_turbine`: Joins two points by a turbine with its map
- `ana_net_shaft`: Adds a shaft that machines, motors and brakes turn together
- `ana_net_motor`: Drives or brakes a shaft from outside the network
- `ana_net_controller`: Keeps a temperature, a pressure, a flow or a speed by opening a valve or turning up a heater or a motor
- `ana_net_disc_room`: Joins two points by the room between a turning disc and a wall
- `ana_net_face`: Lets a pressure push on a ring of a shaft along its axis
- `ana_net_other_fluid`: Gives the circuit a point belongs to a fluid other than that of the study
- `ana_net_metal`: Adds a part that holds heat: a wall, a rotor, a housing, the plates of a cooler
- `ana_net_heat_path`: Lets heat pass between a metal part and a stream, another metal part, the fluid at a point or the surroundings
- `ana_net_holes`: Joins two points by holes in something that turns: they press the fluid outwards and take work for it
- `ana_net_wheel_flow`: Counts the pressure and the momentum of the flow that enters or leaves a wheel in the axial thrust of its shaft
- `ana_net_displacer`: Joins two points by a compressor that sweeps a volume with every turn
- `ana_net_expander`: Joins two points by a steam turbine: nozzles that pass what fits through them, and a wheel that takes work
- `ana_net_cylinder`: Adds a cylinder: a piston that the pressures of two points push out and in, with its mass and its load
- `ana_net_four_way`: Adds a valve with a spool that joins a supply and a tank to the two sides of a cylinder or motor, one way or the other
- `ana_net_oil_pump`: Joins two points by a pump or a motor that moves a volume with every turn
- `ana_net_flow_valve`: Joins two points by a valve that keeps its flow whatever the pressures

**Analysis › Battery**

- `ana_battery_cells`: Says which bodies are the cells of a battery and what they are

**Analysis › FREE SURFACE**

- `ana_free_inlet`: Lets liquid into the room of a Free Surface study, or draws out what is there
- `ana_free_opening`: Opens the room of a Free Surface study to still gas of a known pressure
- `ana_liquid_body`: Makes bodies the liquid a Free Surface study begins with: they are no walls
- `ana_free_level`: Lets the liquid of a Free Surface study go on beyond an open side, up to a level, with waves that come in or go out

## Recipe: Steady heat

The underside is held at 80 °C, and air at 20 °C cools the boss. Enter temperatures in K.

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"new_analysis"}
ok {}
study_map_edit {"edit":"add","kind":"ana_case_heat"}
study_map_edit {"edit":"connect","source":"all","to":"Steady Heat.1"}
study_map_edit {"edit":"open","study":"Steady Heat.1"}
run_command {"command":"ana_fixed_temperature"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#6:StartCap.1)"}
set_field {"key":"f_ana_degrees","value":353.15}
ok {}
run_command {"command":"ana_convection"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#8:EndCap.1)"}
set_field {"key":"f_ana_film","value":25}
set_field {"key":"f_ana_around","value":293.15}
ok {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":10}
ok {}
run_command {"command":"ana_compute"}
ok {}
cancel {}
save_file {"path":"flange_warm.kanalysis"}
```

## Then

[Strength](strength.md), [Sound](sound.md), [Find the best size](best_size.md). More: [the chapter of the guide](../analysis.md).
