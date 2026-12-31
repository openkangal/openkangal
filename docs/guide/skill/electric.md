<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Fields and light

Electric and magnetic fields, waves, antennas; lenses and lamps.

**Begin.** As strength: new_analysis and a study of the map; voltages, coils, ports or lamps take the place of loads.

**Tools.** `tool_sets {"on": "analysis"}` lists those that are not in the first set.

**Limits.**

- There is no circuit or board layout.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Analysis › STUDIES**

- `ana_case_electric`: Adds a case that computes the electric field of voltages and charges, in the bodies and in the room around them, and what insulators leak and lose
- `ana_case_magnetic`: Adds a case that computes the magnetic field of steady currents and permanent magnets, in the bodies and in the room around them
- `ana_case_alternating`: Adds a case that computes the magnetic field of currents at a frequency, the currents it drives in metal, and their heat
- `ana_case_resonator`: Adds a case that finds the resonances of electromagnetic waves in a closed space, with their fields and how much they lose
- `ana_case_wave_ports`: Adds a case that computes what goes through the ports of a part over a range of frequencies: its scattering parameters
- `ana_case_antenna`: Adds a case that computes an antenna in open room: its input impedance and reflection over the frequency, gain, pattern and losses
- `ana_case_wave_body`: Adds a case in which a plane electromagnetic wave from far away meets the bodies: the field on them, what they take in, and what they send back
- `ana_case_wave_pattern`: Adds a case in which the bodies are one cell of a pattern that repeats along X and Y without end, and a plane wave comes from above: how much is sent back, let through and taken in, and in which directions
- `ana_case_conductors`: Adds a case that works out the capacitances, resistances and inductances of conductors as a circuit needs them, and the wave impedance of a line
- `ana_case_wave_pulse`: Adds a case in which a short electromagnetic pulse meets a wall of bodies straight on: what comes back, what gets through and what is kept, over a whole band from one run
- `ana_case_cables`: Adds a study of numbers: the voltage at the ends of a cable that a wire beside it, a current on its shield or a wave from outside brings into it
- `ana_case_light_path`: Adds a case that sends light through the lenses and mirrors of the bodies: where it comes together, how sharp it is, and what errors of making cost
- `ana_case_lighting`: Adds a case that sends many rays from lamps through and past the bodies: how bright it gets on each face, how much comes out, where to and in which colour
- `ana_case_machine`: Adds a case that turns the rotor of a motor or generator with magnets and computes voltage, torque, cogging, losses and efficiency from the field in its section
- `ana_case_light_bent`: Adds a case that follows light over mirrors, through prisms and off ruled gratings, wherever the bodies stand
- `ana_case_light_layers`: Adds a case that says how much light a stack of thin layers throws back, lets through and keeps, for each colour and angle
- `ana_case_light_guide`: Adds a case that finds the waves a round fibre or flat layers carry along, or follows light in a rod whose index falls outwards
- `ana_case_light_grating`: Adds a case that says how much light fine grooves send into each order, thrown back and through
- `ana_case_piezo`: Adds a case that computes ceramics which move under a voltage, with the parts they are joined to
- `ana_case_cage`: Adds a case that computes a motor whose rotor carries a cage of bars and rings: torque, current and heat from standing still to the speed of the field
- `ana_case_moving_field`: Adds a study of a magnetic field over time: coils that are switched, the currents they drive in metal, and a body that moves
- `ana_case_antenna_on_body`: Adds a case that finds what large bodies of metal make of the waves of small antennas beside them, or the currents such bodies have by themselves

**Analysis › ELECTRIC FIELD**

- `ana_electrode_voltage`: Sets the voltage of an electrode
- `ana_charge`: Puts an electric charge on a metal body or into an insulator
- `ana_insulator_values`: Gives an insulator electric values of its own, also different along X, Y and Z

**Analysis › Magnetic field**

- `ana_coil`: Makes a body a coil with a known current
- `ana_current_in`: Leads a current into solid metal
- `ana_current_out`: Says where the currents leave solid metal
- `ana_magnet`: Magnetises a body
- `ana_sheet_stack`: Says that a body is a stack of steel sheets
- `ana_outer_field`: Puts the bodies into an even magnetic field from outside
- `ana_steady_circuit`: Joins coils to a source of steady voltage: their currents follow from the resistances
- `ana_iron_stretch`: Lets iron change its length in the field, and shows how far it moves and what stress that makes
- `ana_stretch_held`: Holds faces of iron that stretches in the field

**Analysis › Alternating field**

- `ana_alternating_coil`: Makes a body a coil with a known alternating current
- `ana_alternating_in`: Leads an alternating current into solid metal
- `ana_alternating_out`: Says where alternating currents leave solid metal
- `ana_no_eddy`: Says that no currents go around in a body as a whole
- `ana_circuit`: Joins coils and conductors to a source of voltage: their currents follow from the field
- `ana_skin_rule`: Lets the faces of thick metal stand for it, with nothing computed inside
- `ana_metal_coat`: Lays a sheet of metal, too thin to draw, on faces

**Analysis › Waves**

- `ana_wave_wall`: Says what a face is for an electromagnetic wave
- `ana_wave_material`: Gives a body values for waves of its own: by the frequency, and along X, Y and Z

**Analysis › Wave ports**

- `ana_wave_port`: Makes faces the end of a wave guide or a line that goes on as it is
- `ana_wave_gap`: Puts a source with a resistance between two conductors
- `ana_small_antenna`: Puts an antenna far smaller than the wave, a short rod, beside the bodies
- `ana_line`: Works out impedance, speed and loss of coaxial lines, strips, wires and pairs of strips, and the size for an impedance
- `ana_filter`: Finds the coils and capacitors of a filter, and computes the circuit made of them
- `ana_line_filter`: Finds the pieces of line, or the couplings of resonators, that make a filter, a divider or a coupler, and computes what they do
- `ana_network`: Works with files of scattering parameters, computed or measured: another reference, one behind the other, fixtures taken out, ports closed and joined, and what they say of the part
- `ana_radio_link`: Works out how much of a radio wave arrives over a way, and how far a link reaches

**Analysis › Conductors**

- `ana_conductor_start`: Marks the end of a conductor where its current comes in
- `ana_conductor_end`: Marks where the currents of the conductors leave
- `ana_join_conductors`: Joins the conductors of a computed study as they are wired, shows their matrices for a circuit, and writes them as a circuit file

**Analysis › LENS**

- `ana_light_in`: Says where light goes into a lens, and from which object it comes
- `ana_light_stop`: Names the rim that limits the beam of a lens
- `ana_light_glass`: Says what bodies are made of, as light meets it: a glass of the list, or its numbers
- `ana_light_finish`: Says what faces do with light: mirror, matt, coated, rough or black

**Analysis › LAMPS**

- `ana_light_source`: Makes faces shine, or puts a small lamp before them
- `ana_light_sky`: Lets the light of the sky and of the sun in at faces, such as the panes of a window
- `ana_light_plane`: Measures the light on a plane in the open over a flat face, which stops none of it
- `ana_light_eye`: Sets an eye in the scene that looks at faces: what it sees as a picture, how much light it gets, and how lamps and windows glare

**Analysis › Electric machine**

- `ana_machine_phase`: Says which phase conductors belong to and which way their current goes

**Analysis › BENT PATH**

- `ana_ruled_lines`: Rules fine lines on faces, which send light into orders
- `ana_turning_mirror`: Turns a mirror through a range of angles and tells where the beam goes at each

**Analysis › LAYERS**

- `ana_thin_layers`: Lists thin layers by index, loss and thickness

**Analysis › PIEZO PART**

- `ana_piezo_electrode`: Puts an electrode on faces of a ceramic
- `ana_ceramic_values`: Says that bodies are poled ceramics, with the numbers of their data sheet

**Analysis › Moving field**

- `ana_timed_coil`: Makes a coil of wire of a body, on a voltage or a current that runs over time
- `ana_moving_body`: Lets bodies move together along a line, by the force of the field or at a given speed

## Then

[Flow and heat](flow_heat.md), [Strength](strength.md). More: [the chapter of the guide](../analysis.md).
