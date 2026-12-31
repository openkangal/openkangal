# Analysis

Will the part hold? Will it vibrate, get hot or make noise? An analysis answers questions like these. It is a separate
document linked to your part or product. All its studies are laid out on one map, and the results of one study can feed
the next.

## Example: a flange with a sideways load

Open the flange from [Your first part](start.md). It already has a material.

1. Choose **New Analysis** in the File menu and click OK. The **Study Map** opens.
2. Double-click **Static** on the left. A card appears, with missing inputs shown in red.
3. Drag **All of it** from the top of the list onto the card. This connects the geometry, the material and the mesh.
   The program never makes these connections for you.
4. Double-click the card to see the part. Click **Clamp**, then the underside of the plate, then OK.
5. Click **Distributed Force**, then the top face of the boss. Set X to `20000` N and click OK.
6. Click **Mesh**, set the size to `8` mm and click OK. Click **Compute**, then OK.
7. Read the largest stress: 90.1 MPa. S355 steel yields at 355 MPa, so the flange is well within its limit.
8. Can you trust this number? Set the mesh size to `6` and compute again: 92.4 MPa. At `4`, you get 92.3 MPa. The
   result has stopped changing, so the mesh is fine enough.
9. **Report** saves everything to an HTML file.

## Can you trust the result?

- **Solution Quality** tells you how reliable the result is, and what might be wrong with it.
- **Compare with Hand Calculation** checks it against a textbook formula.
- If a stress keeps rising as you refine the mesh, it is at a sharp inner corner or a support and means nothing.
  Model the fillet, or read the stress a short distance away.
- Check the reaction forces. They must balance your loads.
- Is your part a sheet, long and wide beside its thickness? A Static study makes it too stiff. Compute says so and
  offers **Make a Thin Part Study of It**.
- **Values along a Path** can read the force and the moment through cuts. Pull, shear, bending and torque in a section
  are what a hand calculation or a design code asks for, and they show whether a load goes where you think it does.

## Choosing a study

| Your question | Study |
|---|---|
| **Structure** | |
| Does it hold, and how far does it bend? | Static |
| What if the material yields or the part bends a long way? | Nonlinear Static |
| What if it is dropped? | Drop Test |
| What if something hits it? | Impact |
| What do several load cases do together? | Load Combination |
| Which of several load cases is the worst, and where? | Worst Case |
| At what load does it buckle? | Buckling |
| How does a part swing far, snap through or yield while time goes by? | Nonlinear Motion |
| How does a thin-walled part, such as sheet metal, carry its loads? | Thin Part |
| How do thin walls, bars and thick blocks carry a load together? | Thin Part, with **Bodies** set one by one |
| What if a sheet has a pad, or counts with another thickness than drawn? | Thin Part with Chosen Wall |
| How does a frame of bars or profiles carry its loads? | Frame |
| What if a bar is held by a pin, or its joint is soft? | Frame with End Hinge |
| **Vibration** | |
| What are its natural frequencies? | Natural Frequencies |
| How strongly does it vibrate next to a running machine? | Harmonic Response |
| Can it survive a rough ride? | Random Vibration |
| Can it survive a shock given as a spectrum? | Shock |
| How does it move while a load comes and goes? | Motion over Time |
| At what speeds does a shaft start to vibrate? | Rotor Dynamics |
| How far does an unbalanced shaft deflect? | Unbalance Response |
| How does a wheel with equal sectors cope with rotation? | Wheel Vibration |
| What loads do the drives and joints of a mechanism carry? | Mechanism |
| **Heat** | |
| How hot does it get in the end? | Steady Heat |
| How does it warm up or cool down? | Heat over Time |
| **Flow** | |
| How much pressure does it take to push a fluid through it? | Flow through a Part |
| How hard does wind or water push on it? | Flow around a Part |
| How far does a flow bend a soft part, and what does that do to the flow? | Flow and Structure |
| What does a valve, piston or flap feel while it moves in a fluid? | Flow through a Part with Moved Part |
| **Electricity** | |
| Where is the electric field strongest, and what is the capacitance? | Electric Field |
| **Sound** | |
| At what frequencies does the air or liquid inside resonate? | Room Resonances |
| How loud is it inside, and how much does a silencer block? | Room Sound |
| How loud is a vibrating part from the outside? | Sent Sound |
| At what frequencies does a filled tank vibrate? | Filled Part |
| **Service life** | |
| How many load cycles can it take? | Fatigue |
| How long does it last under a random vibration? | Random Fatigue |
| Does it hold with a crack in it, and for how long? | Crack Growth |
| How severe is a crack, and which way will it grow? | Crack |
| **Shape** | |
| Where is material needed, and where can it be removed? | Optimise Shape |

## Using one result in another study

Drag from Results on one card to another card. For example, a heat study can pass its temperatures to a static study,
and a static study can pass its stresses to a fatigue study. **Study from This Result** does the same from the tree. Compute
also updates any earlier study that is out of date.

**Parameter Study** computes several values of a dimension and finds the one at which a limit is reached. To let the
program change the design by itself, see [Design graph](design-graph.md).

## Before you compute

**Compute** says about how many elements the study will have, how much memory its equations need and how long it will take. The
time comes from the studies of the same kind you computed on this computer, so the first one has none, and it gets better with
each. A nonlinear study is told by the round, because nobody knows before how many it needs. The list of earlier times never
leaves your computer; **Run List** can empty it.

Under **Check** stands what is missing and what looks wrong: a part that can still move, forces that cancel, a load a million
times smaller than the others, a pull that already passes the yield strength, a wall with too few elements across it. Choose a
row and click **Open Its Window** to mend it.

## Looking inside a result

In **Results**, under More, **Section** cuts the picture open: square to X, Y or Z, or **Square to a direction** that you type.
For the plane of a flat face, click the box **Plane of a face** and then the face. **At** moves the plane along its direction.

**What the value adds up to** stands below. On the section: its area, the mean, the smallest and the largest value. In a flow:
how much goes through it, and the mean by what flows. Take that one for a temperature or a share: it is what you get when the
fluid is mixed, while the mean by area counts the slow edges too much. In the bodies: the volume, the mean by volume, and with
**Only above a limit** how much of the volume lies beyond it.

**Own formula** shows a value you write yourself. The names it may read stand under it:

| You want | Formula | Its unit |
|---|---|---|
| The share of the yield strength that is used | `mises(S) / Yield` | |
| The strain along X of a steel part | `(S.xx - Poisson * (S.yy + S.zz)) / Young` | |
| The distance from the Z axis | `sqrt(x^2 + y^2)` | `mm` |
| The stress along X, only where the stress is high | `if(mises(S) > 100 MPa, S.xx, 0 MPa)` | `MPa` |
| Total pressure of a flow of water | `p + 1000 kg/m3 * dot(u, u) / 2` | `Pa` |
| Where a flow turns | `Q` | `1/s2` |

Write units with the numbers that have one. The program checks them through the whole formula and says what does not fit. A place
without a value, such as a division by zero, is left out of the picture and counted. The functions are `sqrt abs min max round
floor ceil exp ln log10 sign sin cos tan asin acos atan atan2`, for a stress `mises tresca mean` and `principal(S, 1)`, for a
direction `length dot cross`, and `if(a < b, c, d)`.

**Without the movement as a whole** takes the turn and the shift of all bodies together out of the displacement and tells them, so
only the deformation is left. In a flow over time, **As dye let in since the first moment** draws the lines dye would show.
Keep more moments when the flow swings fast: between two of them it is taken to change evenly.

**Compare with** another case also works when the two meshes differ. The largest difference stands in the table with its place.

## Computing while you work

Tick **Compute beside my work, in the run list** in Compute, and OK does not wait: the studies are computed while you go on, and
the status bar says how far they are. **Run List** shows them all, from every open analysis. There you can change the order, hold
one back, stop one, or set how many are computed at the same time and how much memory they may use together. A study that
fails says why and does not stop the others. If you change the part while its study runs, the result is marked out of date.

Each study is computed in a process of its own, so a study that crashes or runs out of memory leaves the program and your
documents alone.

To compute a file without opening the program, see [Compute a file from a command line](command-line.md).

## Analysing several parts together

Open the product before you create the analysis. **Find Connections** suggests where parts touch. **Bolt**, **Weld** and
**Joint** connect them in other ways. Parts that are not connected are free to drift apart; the check before Compute warns
you about them.

## Getting closer to the real part

- **A part that only rests on something.** Switch on **Only presses, does not pull** in Surface Slider or Elastic Support.
  The part can then lift off where it is pulled. This works in Static and Nonlinear Static.
- **Wood, plies and other materials with a direction.** Open **Bodies**, choose the body and say where its material
  points: along an axis system or round a line, with an angle. The rows appear only for a material with directions.
- **A casting or a print with small holes.** Import its scan into the part as a mesh and lay it onto the body. In **Bodies**, below
  More, switch on **Small holes, from a scan** and click **Find the holes**. The body gets softer and lighter where they are.
- **Metal that is hit fast** carries more than in a slow test. Give the material its **Strength at speed**; Impact and Drop
  Test count it. The materials that come with the program have no such constants: take them from a test or a source you trust.
- **Damping.** Harmonic Response, Random Vibration, Shock and Motion over Time can take the damping of each material instead of one value for
  the whole part. Shock also lets you choose how the natural motions are added up.

## Troubleshooting

| Problem | What to do |
|---|---|
| A row on the card is red | Click it to open the dialog that still needs input |
| "Can still move" | The part is not held firmly enough. Clamp a face, or fix it in all three directions |
| The result is out of date | The part, the mesh or a load has changed. Compute again |
| It says no balance was found | Look at the place it names: something there gives way, slides or bends too far for one step |
| It takes very long | Use a coarser mesh, and **Local Mesh Size** only where detail matters |
| The stress at one point is extremely high | See [Can you trust the result?](#can-you-trust-the-result) |

## Limits

Every study makes assumptions, which are listed in its dialog. Static, for example, assumes small movements and a
material that does not yield; Nonlinear Static does not. The results help you make decisions, but they do not replace any test
that a standard or regulation requires.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Analysis › MODEL**

| Command | What it does |
|---|---|
| [Analysed Document](../TOOLS.md#analysed-document-ana_part) `ana_part` | Chooses the part or product the analysis is about. |
| [Analysis Material](../TOOLS.md#analysis-material-ana_material) `ana_material` | Chooses the material the body is computed with. |
| [Small Detail](../TOOLS.md#small-detail-ana_small_detail) `ana_small_detail` | Computes a body without its small holes, rounds, chamfers, letters and slivers, or as a plain box or bar of the same mass. |
| [Definition](../TOOLS.md#definition-ana_edit) `ana_edit` | Opens the dialog of what is selected in the analysis tree. |
| [Switch Off / On](../TOOLS.md#switch-off--on-ana_switch) `ana_switch` | Switches the selected restraints and loads off, or on again. |

**Analysis › CONNECTIONS**

| Command | What it does |
|---|---|
| [Find Connections](../TOOLS.md#find-connections-ana_find) `ana_find` | Finds the faces of the bodies that touch, and the bolts, and connects them. |
| [Connection](../TOOLS.md#connection-ana_connection) `ana_connection` | Joins faces of two bodies, or changes how they are joined. |
| [Bolt](../TOOLS.md#bolt-ana_bolt) `ana_bolt` | Joins two parts with a bolt that is computed as a beam, and judges it by rules. |
| [Weld](../TOOLS.md#weld-ana_weld) `ana_weld` | Joins two parts with a fillet weld, a butt weld or a row of spot welds, and judges it by rules. |
| [Joint](../TOOLS.md#joint-ana_joint) `ana_joint` | Joins two parts with a hinge, a ball joint, a slider or a bushing, or a part with the ground. |
| [Spring and Damper](../TOOLS.md#spring-and-damper-ana_strut) `ana_strut` | Puts a spring, a damper or both between two parts, along the line between them. |
| [Bodies](../TOOLS.md#bodies-ana_bodies) `ana_bodies` | Sets which bodies take part in the analysis, their materials and element sizes. |
| [Face Group](../TOOLS.md#face-group-ana_face_group) `ana_face_group` | Gives faces a name, to use them in several restraints, loads and connections. |
| [All Connections and Loads](../TOOLS.md#all-connections-and-loads-ana_all_items) `ana_all_items` | Shows all connections, restraints and loads in one table and changes many at once. |
| [Half Model](../TOOLS.md#half-model-ana_half_model) `ana_half_model` | Holds the faces a part was cut at the way the other half would. |
| [Check Contacts](../TOOLS.md#check-contacts-ana_contact_check) `ana_contact_check` | Shows how the faces of all connections lie on each other, before anything is computed. |

**Analysis › MESH**

| Command | What it does |
|---|---|
| [Mesh](../TOOLS.md#mesh-ana_mesh) `ana_mesh` | Sets the body that is meshed and the size and type of its elements. |
| [Make Mesh](../TOOLS.md#make-mesh-ana_make_mesh) `ana_make_mesh` | Makes the mesh of a case at once, without computing it, and draws its elements. |
| [Local Mesh Size](../TOOLS.md#local-mesh-size-ana_local_size) `ana_local_size` | Gives faces and edges of the part smaller elements. |
| [Mesh Size in a Region](../TOOLS.md#mesh-size-in-a-region-ana_size_region) `ana_size_region` | Gives the elements inside a ball, a box, a cylinder or another body their own size. |
| [Thin Layers](../TOOLS.md#thin-layers-ana_layers) `ana_layers` | Puts layers of thin elements along faces. |
| [Hole Rings](../TOOLS.md#hole-rings-ana_hole_rings) `ana_hole_rings` | Puts rings of ordered elements round holes, for the stress at their rims. |
| [Join Faces for the Mesh](../TOOLS.md#join-faces-for-the-mesh-ana_join_faces) `ana_join_faces` | Joins narrow faces and short edges with what lies beside them, for the mesh only. |
| [Mesh Quality](../TOOLS.md#mesh-quality-ana_quality) `ana_quality` | Shows how good the mesh of a case is; makes it first when it is not made. |
| [Swept Layers](../TOOLS.md#swept-layers-ana_swept_layers) `ana_swept_layers` | Fills a body with layers of bricks and wedges from one face to the one across. |

**Analysis › STUDIES**

| Command | What it does |
|---|---|
| [Study Map](../TOOLS.md#study-map-ana_map) `ana_map` | Shows all studies of the analysis as cards, with what each still needs and what goes from one into another. |
| [Studies as a Graph](../TOOLS.md#studies-as-a-graph-ana_chain) `ana_chain` | Makes a design graph of this analysis and offers its studies as wired blocks. |
| [Static](../TOOLS.md#static-ana_case_static) `ana_case_static` | Adds a static case to the analysis. |
| [Natural Frequencies](../TOOLS.md#natural-frequencies-ana_case_frequency) `ana_case_frequency` | Adds a case that finds the natural frequencies of the part. |
| [Load Combination](../TOOLS.md#load-combination-ana_case_combined) `ana_case_combined` | Adds up the solutions of other cases, each times a factor. |
| [Buckling](../TOOLS.md#buckling-ana_case_buckling) `ana_case_buckling` | Adds a case that says how many times the loads can grow until the part gives way sideways. |
| [Study from This Result](../TOOLS.md#study-from-this-result-ana_study_from) `ana_study_from` | Makes a new case that takes over the result of the current one. |
| [Study from Template](../TOOLS.md#study-from-template-ana_template_insert) `ana_template_insert` | Makes the studies of a template from a small form. |
| [Save Studies as Template](../TOOLS.md#save-studies-as-template-ana_template_save) `ana_template_save` | Keeps one study or a chain of them as a template with a small form. |
| [Compare Studies](../TOOLS.md#compare-studies-ana_compare_studies) `ana_compare_studies` | Shows side by side every setting in which two studies differ. |
| [Steady Heat](../TOOLS.md#steady-heat-ana_case_heat) `ana_case_heat` | Adds a case that finds the temperatures of the part when they no longer change. |
| [Heat over Time](../TOOLS.md#heat-over-time-ana_case_heat_time) `ana_case_heat_time` | Adds a case that follows the temperatures while they change. |
| [Rotor Dynamics](../TOOLS.md#rotor-dynamics-ana_case_rotor) `ana_case_rotor` | Adds a case that finds the speeds at which a turning shaft shakes on its bearings. |
| [Nonlinear Static](../TOOLS.md#nonlinear-static-ana_case_nonlinear) `ana_case_nonlinear` | Adds a case that follows a part while its loads grow: where it yields, how far it bends, what its bolts, welds, joints and faces carry, how it creeps, and the load at which it gives way. |
| [Flow through a Part](../TOOLS.md#flow-through-a-part-ana_case_flow_through) `ana_case_flow_through` | Adds a case that finds how a gas or liquid flows through the hollow of a part: speeds, pressures, loss and heat. |
| [Load Steps](../TOOLS.md#load-steps-ana_load_steps) `ana_load_steps` | Makes a nonlinear case go by steps: in each, every load and every bolt goes to a value of its own, one after the other. |
| [Flow around a Part](../TOOLS.md#flow-around-a-part-ana_case_flow_around) `ana_case_flow_around` | Adds a case that finds how a stream flows around the bodies and how hard it pushes on them. |
| [Harmonic Response](../TOOLS.md#harmonic-response-ana_case_harmonic) `ana_case_harmonic` | Adds a case that finds how much a part swings when something shakes it evenly, at one frequency after the other. |
| [Random Vibration](../TOOLS.md#random-vibration-ana_case_random) `ana_case_random` | Adds a case that finds how a part stands shaking without order: a rough road, a rocket, a running engine. |
| [Shock](../TOOLS.md#shock-ana_case_shock) `ana_case_shock` | Adds a case that finds the largest stresses of a shock or an earthquake given as a spectrum. |
| [Motion over Time](../TOOLS.md#motion-over-time-ana_case_motion) `ana_case_motion` | Adds a case that follows a part while a shaking comes and goes over time. |
| [Drop Test](../TOOLS.md#drop-test-ana_case_drop) `ana_case_drop` | Adds a case that lets the part or assembly fall onto a hard floor and follows the blow: force, stresses, lasting strain and rebound. |
| [Impact](../TOOLS.md#impact-ana_case_impact) `ana_case_impact` | Adds a case in which one body flies against the others, or everything against a hard wall, and follows the blow. |
| [Containment](../TOOLS.md#containment-ana_case_containment) `ana_case_containment` | Adds an Impact study in which a piece breaks off a turning body: does what is around it hold the piece, and what is left of the balance? |
| [Fatigue](../TOOLS.md#fatigue-ana_case_fatigue) `ana_case_fatigue` | Adds a case that tells how often the loads of another case can come and go before the part cracks. |
| [Wheel Vibration](../TOOLS.md#wheel-vibration-ana_case_bladed_wheel) `ana_case_bladed_wheel` | Adds a case that computes a whole wheel of equal sectors on one of them: its stress while it turns and its motions. |
| [Unbalance Response](../TOOLS.md#unbalance-response-ana_case_unbalance) `ana_case_unbalance` | Adds a case that computes how far a shaft swings and what its bearings carry when masses are off its axis, over the speed. |
| [Mechanism](../TOOLS.md#mechanism-ana_case_mechanism) `ana_case_mechanism` | Adds a case that computes a mechanism of the product in motion: the torque or force each drive needs, what every joint carries and, where nothing drives it, how it moves. |
| [Thin Part](../TOOLS.md#thin-part-ana_case_thin_part) `ana_case_thin_part` | Adds a case for parts of thin walls: it finds the middle of the walls and their thickness on the solid and computes them as shells. |
| [Thin Part Blow](../TOOLS.md#thin-part-blow-ana_case_thin_blow) `ana_case_thin_blow` | Adds a case in which parts of thin walls fly against a hard wall, or are struck by a rigid block, and follows how they fold. |
| [Frame](../TOOLS.md#frame-ana_case_frame) `ana_case_frame` | Adds a case that computes bars and pipes as beams: it finds the line and the sections of each body and needs no mesh. |
| [Crack Growth](../TOOLS.md#crack-growth-ana_case_crack_growth) `ana_case_crack_growth` | Adds a case about a crack that was found or has to be reckoned with: whether the part holds, how large the crack may become and how many cycles that takes. |
| [Crack](../TOOLS.md#crack-ana_case_crack) `ana_case_crack` | Adds a case that puts a crack into the mesh of the part and computes how hard its front is pulled at every place, whether it holds, and how the front grows. |
| [Room Resonances](../TOOLS.md#room-resonances-ana_case_room_modes) `ana_case_room_modes` | Adds a case that finds the frequencies at which the air or liquid in a space rings, and where it is loud then. |
| [Room Sound](../TOOLS.md#room-sound-ana_case_room_sound) `ana_case_room_sound` | Adds a case that finds how loud it is in a space at given frequencies, and what a silencer keeps back. |
| [Sent Sound](../TOOLS.md#sent-sound-ana_case_sent_sound) `ana_case_sent_sound` | Adds a case that finds the sound a swinging part sends out: its power, the level at places around it and the directions. |
| [Electric Field](../TOOLS.md#electric-field-ana_case_electric) `ana_case_electric` | Adds a case that computes the electric field of voltages and charges, in the bodies and in the room around them, and what insulators leak and lose. |
| [Magnetic Field](../TOOLS.md#magnetic-field-ana_case_magnetic) `ana_case_magnetic` | Adds a case that computes the magnetic field of steady currents and permanent magnets, in the bodies and in the room around them. |
| [Alternating Field](../TOOLS.md#alternating-field-ana_case_alternating) `ana_case_alternating` | Adds a case that computes the magnetic field of currents at a frequency, the currents it drives in metal, and their heat. |
| [Optimise Shape](../TOOLS.md#optimise-shape-ana_case_shape) `ana_case_shape` | Adds a case that takes away the material of a body that its loads do not need. |
| [Filled Part](../TOOLS.md#filled-part-ana_case_filled_part) `ana_case_filled_part` | Adds a case that finds the natural frequencies of a part together with the air or liquid it holds. |
| [Adjoint](../TOOLS.md#adjoint-ana_case_adjoint) `ana_case_adjoint` | Shows for every place of the surface, and for every parameter of the design, how a result of a computed study changes when it moves. |
| [Wheel Response](../TOOLS.md#wheel-response-ana_case_wheel_response) `ana_case_wheel_response` | Adds a case that computes how far a part of equal sectors swings, and how high its stress gets, when it turns past loads that stand around it. |
| [Flow Noise](../TOOLS.md#flow-noise-ana_case_flow_noise) `ana_case_flow_noise` | Adds a case that estimates how loud a fan, a free jet of air or a straight pipe with flow is, from published rules. |
| [Judged Sound](../TOOLS.md#judged-sound-ana_case_judged_sound) `ana_case_judged_sound` | Adds a case that says how a sound is felt: how loud, how sharp, how rough, and whether a tone stands out of it. |
| [Burst Speed](../TOOLS.md#burst-speed-ana_case_burst) `ana_case_burst` | Adds a case that says at which speed a turning body yields and at which it bursts, and whether that is enough. |
| [Creep Life](../TOOLS.md#creep-life-ana_case_creep_life) `ana_case_creep_life` | Adds a case that says how long a hot part under load lasts, over any course of loads and temperatures, and how far it creeps. |
| [Weld Fatigue](../TOOLS.md#weld-fatigue-ana_case_weld_fatigue) `ana_case_weld_fatigue` | Adds a case that says how many times the loads can come until a weld cracks at its toe or from its root. |
| [Resonator](../TOOLS.md#resonator-ana_case_resonator) `ana_case_resonator` | Adds a case that finds the resonances of electromagnetic waves in a closed space, with their fields and how much they lose. |
| [Waves Through Ports](../TOOLS.md#waves-through-ports-ana_case_wave_ports) `ana_case_wave_ports` | Adds a case that computes what goes through the ports of a part over a range of frequencies: its scattering parameters. |
| [Antenna](../TOOLS.md#antenna-ana_case_antenna) `ana_case_antenna` | Adds a case that computes an antenna in open room: its input impedance and reflection over the frequency, gain, pattern and losses. |
| [Body in a Wave](../TOOLS.md#body-in-a-wave-ana_case_wave_body) `ana_case_wave_body` | Adds a case in which a plane electromagnetic wave from far away meets the bodies: the field on them, what they take in, and what they send back. |
| [Pattern in a Wave](../TOOLS.md#pattern-in-a-wave-ana_case_wave_pattern) `ana_case_wave_pattern` | Adds a case in which the bodies are one cell of a pattern that repeats along X and Y without end, and a plane wave comes from above: how much is sent back, let through and taken in, and in which directions. |
| [Conductor Matrix](../TOOLS.md#conductor-matrix-ana_case_conductors) `ana_case_conductors` | Adds a case that works out the capacitances, resistances and inductances of conductors as a circuit needs them, and the wave impedance of a line. |
| [Pulse through a Wall](../TOOLS.md#pulse-through-a-wall-ana_case_wave_pulse) `ana_case_wave_pulse` | Adds a case in which a short electromagnetic pulse meets a wall of bodies straight on: what comes back, what gets through and what is kept, over a whole band from one run. |
| [Cables](../TOOLS.md#cables-ana_case_cables) `ana_case_cables` | Adds a study of numbers: the voltage at the ends of a cable that a wire beside it, a current on its shield or a wave from outside brings into it. |
| [Printing](../TOOLS.md#printing-ana_case_printing) `ana_case_printing` | Adds a case that builds a part layer by layer on a plate and cuts it off: how it warps, which stresses stay in it, where it gets too hot, where the blade may hit it or it may crack, and what it takes in time and money. |
| [Bulk Flow](../TOOLS.md#bulk-flow-ana_case_bulk_flow) `ana_case_bulk_flow` | Adds a case that follows grains one by one as they fall, slide, roll, pile up and are carried by the parts. |
| [Splashing](../TOOLS.md#splashing-ana_case_splashing) `ana_case_splashing` | Adds a case that follows a liquid with a free surface: how it is poured, sloshes, splashes, and is thrown by parts that move. |
| [Forming](../TOOLS.md#forming-ana_case_forming) `ana_case_forming` | Adds a case that presses a flat sheet into its shape between a punch, a die and a blank holder, trims it and takes it out of the tools. |
| [Blank Estimate](../TOOLS.md#blank-estimate-ana_case_blank) `ana_case_blank` | Adds a case that lays a formed sheet flat in one step: the outline of the blank it takes, and roughly how thin it gets. |
| [Light Path](../TOOLS.md#light-path-ana_case_light_path) `ana_case_light_path` | Adds a case that sends light through the lenses and mirrors of the bodies: where it comes together, how sharp it is, and what errors of making cost. |
| [Lighting](../TOOLS.md#lighting-ana_case_lighting) `ana_case_lighting` | Adds a case that sends many rays from lamps through and past the bodies: how bright it gets on each face, how much comes out, where to and in which colour. |
| [Rolling Bearing](../TOOLS.md#rolling-bearing-ana_case_rolling) `ana_case_rolling` | Adds a case that works out by formulas what every ball, roller or cone roller of a bearing carries at speed, how stiff the bearing is, how long it lives and how much heat it makes. |
| [Plain Bearing](../TOOLS.md#plain-bearing-ana_case_plain_bearing) `ana_case_plain_bearing` | Adds a case that works out how a shaft floats on the oil film of a plain bearing: the thinnest film, its stiffness and damping, the heat and the oil it takes. |
| [Flame](../TOOLS.md#flame-ana_case_flame) `ana_case_flame` | Adds a case that works out a gas flame from its fuel and air: temperature, smoke, amounts, speed, and whether it stays alight. |
| [Blade Passage](../TOOLS.md#blade-passage-ana_case_passage) `ana_case_passage` | Adds a case that computes the flow through a wheel of equal blades in one of its passages: rise of the pressure, power and efficiency over the flow. |
| [Running Gap](../TOOLS.md#running-gap-ana_case_running_gap) `ana_case_running_gap` | Adds a case that follows the gap between a turning part and its housing over a run from cold to hot, and says whether they rub. |
| [Squeal](../TOOLS.md#squeal-ana_case_squeal) `ana_case_squeal` | Adds a study that finds from which friction on bodies pressed on a turning one begin to swing by themselves, and in which motion. |
| [Circuit Board](../TOOLS.md#circuit-board-ana_case_board) `ana_case_board` | Adds a case that computes how warm a circuit board and each of its parts get, and how long their solder lasts. |
| [Board Vibration](../TOOLS.md#board-vibration-ana_case_board_shaken) `ana_case_board_shaken` | Adds a case that computes how a circuit board swings when its frame shakes, and how long the leads and the solder of its parts bear it. |
| [Board Bending](../TOOLS.md#board-bending-ana_case_board_pressed) `ana_case_board_pressed` | Adds a case that computes how a circuit board bends under forces at rest, and how much that strains it at the corners of its parts. |
| [Even Out Stress](../TOOLS.md#even-out-stress-ana_case_even) `ana_case_even` | Adds a case that moves faces of a body until the stress along them is even: a fillet or a hole without a peak. |
| [Flow Network](../TOOLS.md#flow-network-ana_case_network) `ana_case_network` | Adds a study of a liquid or a gas in a network of pipes, valves, tanks, heat exchangers, pumps, fans, compressors, turbines and shafts. |
| [Nonlinear Motion](../TOOLS.md#nonlinear-motion-ana_case_nonlinear_motion) `ana_case_nonlinear_motion` | Adds a case that follows bodies step by step in time while they swing, snap through, turn far and yield. |
| [Worst Case](../TOOLS.md#worst-case-ana_case_worst) `ana_case_worst` | Shows at every place the largest stress and displacement of several cases, and which case it comes from. |
| [Random Fatigue](../TOOLS.md#random-fatigue-ana_case_random_life) `ana_case_random_life` | Adds a case that says how long a part lasts under a random vibration, a steady swing, or both. |
| [Electric Machine](../TOOLS.md#electric-machine-ana_case_machine) `ana_case_machine` | Adds a case that turns the rotor of a motor or generator with magnets and computes voltage, torque, cogging, losses and efficiency from the field in its section. |
| [Battery Pack](../TOOLS.md#battery-pack-ana_case_battery_pack) `ana_case_battery_pack` | Adds a study of a battery made of the drawn cells: its voltage and charge under a load, how the cells share the current, and how warm each gets. |
| [Battery Safety](../TOOLS.md#battery-safety-ana_case_battery_safety) `ana_case_battery_safety` | Adds a study of what happens when a cell of a battery gets so hot that its own reactions heat it further, and whether that spreads. |
| [Cell Layers](../TOOLS.md#cell-layers-ana_case_cell_layers) `ana_case_cell_layers` | Adds a study of what a battery cell gives, worked out from its electrodes and separator. |
| [Cell Ageing](../TOOLS.md#cell-ageing-ana_case_cell_ageing) `ana_case_cell_ageing` | Adds a study of the capacity a battery cell loses over the years, at rest and in use. |
| [Improve Shape](../TOOLS.md#improve-shape-ana_case_improve) `ana_case_improve` | Adds a case that moves chosen faces of a body step by step until a result is better: less stress, stiffer, or lighter at the same result. |
| [Weigh Changes](../TOOLS.md#weigh-changes-ana_case_weigh) `ana_case_weigh` | Sets up to four adjoints side by side: which dimension helps one result and harms another, and which way improves all of them. |
| [Flow and Structure](../TOOLS.md#flow-and-structure-ana_case_flow_structure) `ana_case_flow_structure` | Adds a case in which a flow bends the parts it passes and the bent parts change the flow, until both stand still. |
| [Mould Filling](../TOOLS.md#mould-filling-ana_case_moulding) `ana_case_moulding` | Adds a case that presses a molten plastic into the mould of the part: when it is where, which pressure and clamping force it takes, where fronts meet, where air is caught, what stays empty, and how the part shrinks, sinks and warps when it is cold. |
| [Gate Search](../TOOLS.md#gate-search-ana_case_gate_search) `ana_case_gate_search` | Adds a case that finds the place of a gate from which a plastic part fills with the least pressure. |
| [Cell Constants](../TOOLS.md#cell-constants-ana_case_cell) `ana_case_cell` | Adds a case that finds the stiffness, expansion and conductivity of a lattice, a honeycomb, a layered block or a filled resin as if it were one even material, and on request the frequencies it does not let pass. |
| [Load Scatter](../TOOLS.md#load-scatter-ana_case_load_scatter) `ana_case_load_scatter` | Shows at every place how much the stress scatters when loads do, and how many parts are above a limit there. |
| [Fast Warmth](../TOOLS.md#fast-warmth-ana_case_fast_warmth) `ana_case_fast_warmth` | Tells the temperatures of a part for any course of its power at once, learned from one finished run over time. |
| [Fast Field](../TOOLS.md#fast-field-ana_case_fast_field) `ana_case_fast_field` | Foretells the whole picture of temperatures, stresses or pressures for new inputs at once, learned from finished runs, and tells its error. |
| [Free Surface](../TOOLS.md#free-surface-ana_case_free_surface) `ana_case_free_surface` | Adds a case that follows a liquid and the gas above it in the hollow of the parts: how it sloshes, falls, fills a vessel or runs out of it. |
| [Cavitation](../TOOLS.md#cavitation-ana_case_cavitation) `ana_case_cavitation` | Adds a case that computes a liquid through a passage and the vapour it turns into where its pressure falls below that of its vapour. |
| [Fibres in Resin](../TOOLS.md#fibres-in-resin-ana_case_mixture) `ana_case_mixture` | Adds a case that finds stiffness, expansion and conductivity of a filled plastic, a ply, a cloth in resin or a metal of grains, by formula. |
| [Melting and Sintering](../TOOLS.md#melting-and-sintering-ana_case_melting) `ana_case_melting` | Adds a case that works out by formula how wide and deep a beam melts, how a layer cools by radiation, how two metals bow as they cool, or how a part of powder shrinks and sags in the oven. |
| [Floating](../TOOLS.md#floating-ana_case_floating) `ana_case_floating` | Adds a case that puts the parts into still water: how deep and how level they lie, the arm that turns them back when they heel, what loose liquid takes from it, and how the hull bends. |
| [Optimise Heat Path](../TOOLS.md#optimise-heat-path-ana_case_heat_path) `ana_case_heat_path` | Adds a case that finds where the material of a body must stay to lead its heat away. |
| [Wheel Strength](../TOOLS.md#wheel-strength-ana_case_wheel_strength) `ana_case_wheel_strength` | Adds a case that computes the strength of a whole wheel of equal sectors on one of them, with loads on all or only some sectors, and the loads at which it buckles. |
| [Shaft Not Round](../TOOLS.md#shaft-not-round-ana_case_uneven_shaft) `ana_case_uneven_shaft` | Adds a case that finds the speeds at which a shaft that is not round swings up by itself, and how its weight shakes it twice a turn. |
| [Sound on a Body](../TOOLS.md#sound-on-a-body-ana_case_sound_on_body) `ana_case_sound_on_body` | Adds a case that finds the sound pressure on a hard part in the open when sound from far away meets it. |
| [Sound Through a Panel](../TOOLS.md#sound-through-a-panel-ana_case_sound_through) `ana_case_sound_through` | Adds a case that estimates how much sound one or two flat panels keep back, in thirds of an octave and as one rated number. |
| [Who Warms Whom](../TOOLS.md#who-warms-whom-ana_case_who_warms_whom) `ana_case_who_warms_whom` | Tells how much warmer each heat of a study makes each part, and lists the parts against their limits. |
| [Bent Light Path](../TOOLS.md#bent-light-path-ana_case_light_bent) `ana_case_light_bent` | Adds a case that follows light over mirrors, through prisms and off ruled gratings, wherever the bodies stand. |
| [Thin Layers](../TOOLS.md#thin-layers-ana_case_light_layers) `ana_case_light_layers` | Adds a case that says how much light a stack of thin layers throws back, lets through and keeps, for each colour and angle. |
| [Light Guide](../TOOLS.md#light-guide-ana_case_light_guide) `ana_case_light_guide` | Adds a case that finds the waves a round fibre or flat layers carry along, or follows light in a rod whose index falls outwards. |
| [Grating Orders](../TOOLS.md#grating-orders-ana_case_light_grating) `ana_case_light_grating` | Adds a case that says how much light fine grooves send into each order, thrown back and through. |
| [Piezo Part](../TOOLS.md#piezo-part-ana_case_piezo) `ana_case_piezo` | Adds a case that computes ceramics which move under a voltage, with the parts they are joined to. |
| [Settling Ground](../TOOLS.md#settling-ground-ana_case_settling) `ana_case_settling` | Adds a case that follows wet ground as it settles under a load while the water leaves its pores. |
| [Moisture and Swelling](../TOOLS.md#moisture-and-swelling-ana_case_moisture) `ana_case_moisture` | Adds a case that follows moisture into plastics and computes how they swell and what stresses that makes. |
| [Winding](../TOOLS.md#winding-ana_case_winding) `ana_case_winding` | Adds a study of numbers: how a layer wound over a cylinder and its ends lies, how thick it gets toward the openings, and with how many bands it closes. |
| [Curing](../TOOLS.md#curing-ana_case_curing) `ana_case_curing` | Adds a study of numbers: how warm a laminate gets inside while its resin cures, how far it cures, and when it sets. |
| [Cured Corner](../TOOLS.md#cured-corner-ana_case_cured_corner) `ana_case_cured_corner` | Adds a study of numbers: by how much the corner of a laminate closes when it cools and shrinks, and the angle of the tool that makes up for it. |
| [Blocks over Time](../TOOLS.md#blocks-over-time-ana_case_blocks) `ana_case_blocks` | Adds a study that is drawn as blocks and wires and runs over time: signals, controllers, masses, springs, clutches, motors and heat stores. |
| [Cage Motor](../TOOLS.md#cage-motor-ana_case_cage) `ana_case_cage` | Adds a case that computes a motor whose rotor carries a cage of bars and rings: torque, current and heat from standing still to the speed of the field. |
| [Vehicle over a Course](../TOOLS.md#vehicle-over-a-course-ana_case_vehicle) `ana_case_vehicle` | Adds a study that takes a road or rail vehicle over a course of speed: energy on 100 km, where it goes, the largest power and force, and how far it coasts. |
| [Dies and Screws](../TOOLS.md#dies-and-screws-ana_case_dies) `ana_case_dies` | Adds a case that says by formula what pressure a melt or paste needs in a die, how outlets share it, what a screw carries and how hard a drawn thread pulls. |
| [Blown Sheet](../TOOLS.md#blown-sheet-ana_case_blown_sheet) `ana_case_blown_sheet` | Adds a case that says by formula how thin a hot sheet gets in a cone or a trough, or what pressure a balloon of rubber takes. |
| [Moving Field](../TOOLS.md#moving-field-ana_case_moving_field) `ana_case_moving_field` | Adds a study of a magnetic field over time: coils that are switched, the currents they drive in metal, and a body that moves. |
| [Antenna on a Body](../TOOLS.md#antenna-on-a-body-ana_case_antenna_on_body) `ana_case_antenna_on_body` | Adds a case that finds what large bodies of metal make of the waves of small antennas beside them, or the currents such bodies have by themselves. |
| [Engine Cylinder](../TOOLS.md#engine-cylinder-ana_case_cylinder) `ana_case_cylinder` | Adds a study of a piston engine's cylinder: pressure over the angle, work, power, heat to the walls, and a sign of knock. |
| [Fuel Cell](../TOOLS.md#fuel-cell-ana_case_gas_cell) `ana_case_gas_cell` | Adds a study of a fuel cell with a membrane, or of an electrolyser: voltage, power, heat to take away, and the gases and water that go in and out. |
| [Coated Channel](../TOOLS.md#coated-channel-ana_case_coated) `ana_case_coated` | Adds a study of round channels whose coated wall takes a gas out of the air that runs through: how much is taken, and whether the coat or the stream holds it back. |
| [Condensed Part](../TOOLS.md#condensed-part-ana_case_condensed) `ana_case_condensed` | Adds a case that brings a part down to the places it is joined at and a few of its motions. |

**Analysis › RESTRAINTS**

| Command | What it does |
|---|---|
| [Clamp](../TOOLS.md#clamp-ana_clamp) `ana_clamp` | Holds faces so that no point of them moves. |
| [Surface Slider](../TOOLS.md#surface-slider-ana_slider) `ana_slider` | Lets the points of faces slide along the face but not leave it. |
| [Displacement](../TOOLS.md#displacement-ana_displacement) `ana_displacement` | Holds or moves faces along chosen directions and leaves the others free. |
| [Elastic Support](../TOOLS.md#elastic-support-ana_elastic) `ana_elastic` | Rests faces on something that gives way. |
| [Cut Face of a Detail](../TOOLS.md#cut-face-of-a-detail-ana_cut_held) `ana_cut_held` | Lets the cut faces of a detail move as a coarse study of the whole part says. |
| [Carried Mass](../TOOLS.md#carried-mass-ana_carried_mass) `ana_carried_mass` | Lets faces carry a mass that is not modelled. |
| [Free Part](../TOOLS.md#free-part-ana_free_part) `ana_free_part` | Computes a part that nothing holds, or not in every direction. |

**Analysis › RESTRAINTS › Made Of**

| Command | What it does |
|---|---|
| [Reinforcing Bars](../TOOLS.md#reinforcing-bars-ana_bars_inside) `ana_bars_inside` | Puts bars into a body without modelling or meshing them. |
| [Coat](../TOOLS.md#coat-ana_face_coat) `ana_face_coat` | Gives faces a thin layer that stiffens the body. |
| [Plies in Body](../TOOLS.md#plies-in-body-ana_plies_in_body) `ana_plies_in_body` | Computes the solid of a Layup with the stiffness and the strength of each of its plies. |

**Analysis › LOADS**

| Command | What it does |
|---|---|
| [Pressure](../TOOLS.md#pressure-ana_pressure) `ana_pressure` | Presses on faces, square to them everywhere. |
| [Distributed Force](../TOOLS.md#distributed-force-ana_force) `ana_force` | Spreads a force over faces, edges or corners. |
| [Force and Moment](../TOOLS.md#force-and-moment-ana_remote) `ana_remote` | Applies a force and a moment that act at a point to faces, edges or corners. |
| [Pair of Forces](../TOOLS.md#pair-of-forces-ana_force_pair) `ana_force_pair` | Pulls two sides of a part together, or pushes them apart, with two equal forces. |
| [Acceleration](../TOOLS.md#acceleration-ana_acceleration) `ana_acceleration` | Loads the whole part with its own weight or another acceleration. |
| [Rotation](../TOOLS.md#rotation-ana_rotation) `ana_rotation` | Loads the whole part with the forces of turning about an axis. |
| [Temperature Change](../TOOLS.md#temperature-change-ana_temperature) `ana_temperature` | Warms or cools the whole part evenly. |

**Analysis › LOADS › Uneven Pressures**

| Command | What it does |
|---|---|
| [Directed Pressure](../TOOLS.md#directed-pressure-ana_pressure_along) `ana_pressure_along` | Presses on faces along one direction, whatever way they look. |
| [Bearing Load](../TOOLS.md#bearing-load-ana_bearing) `ana_bearing` | Presses on the side of a hole or a shaft as a pin does. |
| [Liquid Pressure](../TOOLS.md#liquid-pressure-ana_liquid) `ana_liquid` | Presses on faces with a liquid at rest: more the deeper they lie. |
| [Closed Room](../TOOLS.md#closed-room-ana_closed_room) `ana_closed_room` | Fills a room that faces close all round with a gas or a liquid, which presses by the volume that is left. |

**Analysis › HEAT**

| Command | What it does |
|---|---|
| [Fixed Temperature](../TOOLS.md#fixed-temperature-ana_fixed_temperature) `ana_fixed_temperature` | Gives faces a temperature that stays. |
| [Convection](../TOOLS.md#convection-ana_convection) `ana_convection` | Lets air or a liquid that passes by warm or cool faces. |
| [Heat Flow](../TOOLS.md#heat-flow-ana_heat_flow) `ana_heat_flow` | Brings a known amount of heat in through faces. |
| [Radiation](../TOOLS.md#radiation-ana_radiation) `ana_radiation` | Lets faces radiate heat to their surroundings or to each other, and take it up from there. |
| [Symmetry Plane](../TOOLS.md#symmetry-plane-ana_heat_symmetry) `ana_heat_symmetry` | Mirrors radiation where the part was cut in half. |

**Analysis › HEAT › Cooled Surfaces**

| Command | What it does |
|---|---|
| [Blown Surface](../TOOLS.md#blown-surface-ana_blown_surface) `ana_blown_surface` | Cools or warms faces in a stream, with the film worked out from its speed. |
| [Turning Surface](../TOOLS.md#turning-surface-ana_turning_surface) `ana_turning_surface` | Cools or warms faces that turn, with the film worked out from their speed. |
| [Cooled Wall](../TOOLS.md#cooled-wall-ana_cooled_wall) `ana_cooled_wall` | Puts hot gas on a wall that a coolant passes through many small holes, without drawing them. |
| [Boiling Wall](../TOOLS.md#boiling-wall-ana_boiling_wall) `ana_boiling_wall` | Cools warm faces with a liquid that boils on them: the bubbles take the more heat the warmer the wall is, and a note warns when there is more heat than they can take. |
| [Film by Temperature](../TOOLS.md#film-by-temperature-ana_film_by_temperature) `ana_film_by_temperature` | Cools or warms faces with a film that depends on how warm the wall is. |
| [Channel Stream](../TOOLS.md#channel-stream-ana_channel_stream) `ana_channel_stream` | Lets a fluid flow through a straight channel and grow warmer on its way, without a flow case. |
| [Wall Layers](../TOOLS.md#wall-layers-ana_wall_layers) `ana_wall_layers` | Puts thin layers on faces without drawing or meshing them. |
| [Cooling Item](../TOOLS.md#cooling-item-ana_cooling_item) `ana_cooling_item` | Puts a heat sink, a heat pipe or a Peltier cooler on faces by its numbers, without drawing it. |

**Analysis › HEAT › Heat Sources**

| Command | What it does |
|---|---|
| [Heat Source](../TOOLS.md#heat-source-ana_heat_source) `ana_heat_source` | Makes heat inside bodies. |
| [Regulated Heat](../TOOLS.md#regulated-heat-ana_regulated_heat) `ana_regulated_heat` | Heats or cools by a temperature it feels: a thermostat, a regulator or power that is cut back. |
| [Friction Heat](../TOOLS.md#friction-heat-ana_friction_heat) `ana_friction_heat` | Makes heat where two bodies rub on each other. |
| [Rubbing Faces](../TOOLS.md#rubbing-faces-ana_rubbing_faces) `ana_rubbing_faces` | Makes the heat of faces that rub, from pressing, speed and friction. |
| [Moving Heat](../TOOLS.md#moving-heat-ana_moving_heat) `ana_moving_heat` | Runs a spot of heat over faces. |
| [Part by Resistances](../TOOLS.md#part-by-resistances-ana_part_by_resistances) `ana_part_by_resistances` | Puts a component that makes heat on faces, as two resistances from its inside down and up. |

**Analysis › HEAT › Electric Heating**

| Command | What it does |
|---|---|
| [Voltage](../TOOLS.md#voltage-ana_voltage) `ana_voltage` | Gives faces an electric voltage, so that a current warms the part. |
| [Electric Current](../TOOLS.md#electric-current-ana_electric_current) `ana_electric_current` | Sends an electric current into the part through faces and warms it. |
| [Seebeck Values](../TOOLS.md#seebeck-values-ana_seebeck_values) `ana_seebeck_values` | Makes bodies the legs of a cooler or a generator by current: the current carries heat along, and warmth on one side gives a voltage. |

**Analysis › FLOW**

| Command | What it does |
|---|---|
| [Inlet](../TOOLS.md#inlet-ana_inlet) `ana_inlet` | Lets a known amount of fluid in through the holes of a face, or draws it out. |
| [Opening](../TOOLS.md#opening-ana_open_end) `ana_open_end` | Opens an end of a passage into surroundings of a known pressure. |
| [Wall](../TOOLS.md#wall-ana_moving_wall) `ana_moving_wall` | Makes walls of a flow turn, slide or be rough. |
| [Blowing Wall](../TOOLS.md#blowing-wall-ana_blowing_wall) `ana_blowing_wall` | Lets fluid into a flow through a whole wall, as through a porous one or one with many small holes. |
| [Shining Wall](../TOOLS.md#shining-wall-ana_shining_wall) `ana_shining_wall` | Says how much light some walls of a flow send out and take up, where walls shine at each other. |
| [Gases that Enter](../TOOLS.md#gases-that-enter-ana_gases_in) `ana_gases_in` | Says how moist the air is that enters a flow, and how much of other gases it brings. |
| [Flow Zone](../TOOLS.md#flow-zone-ana_flow_zone) `ana_flow_zone` | Makes of a body a filter, a fan, a heater or the surroundings of a rotor: the fluid passes through it. |
| [Bladed Disc](../TOOLS.md#bladed-disc-ana_bladed_disc) `ana_bladed_disc` | Puts a propeller, a fan or a rotor into a flow without drawing its blades: a disc that pushes and turns the fluid as its blades would. |
| [Moved Part](../TOOLS.md#moved-part-ana_moved_part) `ana_moved_part` | Lets a part move through a flow: over time as you say, as a valve that closes, a piston or a wheel; or as the flow pushes it against its weight and a spring. |
| [Wall for Grains](../TOOLS.md#wall-for-grains-ana_grain_wall) `ana_grain_wall` | Says what some walls of a flow do with the grains that hit them: keep them or throw them back. |
| [Spray Nozzle](../TOOLS.md#spray-nozzle-ana_spray_nozzle) `ana_spray_nozzle` | Lets the grains or drops of a flow come out of the middle of a small face as a cone, a hollow cone or a fan. |
| [Heater against Ice](../TOOLS.md#heater-against-ice-ana_ice_heater) `ana_ice_heater` | Warms faces of a body in a cloud from inside, against ice. |

**Analysis › ROTOR**

| Command | What it does |
|---|---|
| [Shaft Bearing](../TOOLS.md#shaft-bearing-ana_shaft_bearing) `ana_shaft_bearing` | Carries the shaft of a rotor case at a round seat. |
| [Wheel](../TOOLS.md#wheel-ana_wheel) `ana_wheel` | Marks bodies of a rotor case as rigid wheels. |
| [Coupled Machine](../TOOLS.md#coupled-machine-ana_coupled_machine) `ana_coupled_machine` | Couples a motor, a gear or a load to a shaft that twists. |
| [Swinging Torque](../TOOLS.md#swinging-torque-ana_swinging_torque) `ana_swinging_torque` | Puts a torque that swings on a shaft that twists. |

**Analysis › FATIGUE**

| Command | What it does |
|---|---|
| [Load Event](../TOOLS.md#load-event-ana_load_event) `ana_load_event` | Says something that happens to the part and how often: its states one after the other, made of up to four cases. |
| [Judged Faces](../TOOLS.md#judged-faces-ana_judged_faces) `ana_judged_faces` | Says by which faces the verdict of a Fatigue study goes, or which it leaves out. |

**Analysis › BLADED WHEEL**

| Command | What it does |
|---|---|
| [Sector Cuts](../TOOLS.md#sector-cuts-ana_sector_cuts) `ana_sector_cuts` | Marks the faces a sector was cut out of its wheel along. |

**Analysis › UNBALANCE**

| Command | What it does |
|---|---|
| [Unbalance](../TOOLS.md#unbalance-ana_unbalance) `ana_unbalance` | Puts a mass off the axis of a turning shaft. |
| [Blow on Shaft](../TOOLS.md#blow-on-shaft-ana_rotor_blow) `ana_rotor_blow` | Hits a turning shaft across its axis. |

**Analysis › MECHANISM**

| Command | What it does |
|---|---|
| [Contact of Parts](../TOOLS.md#contact-of-parts-ana_mechanism_contact) `ana_mechanism_contact` | Lets faces of two parts of a mechanism touch, push and rub. |
| [Spring between Parts](../TOOLS.md#spring-between-parts-ana_mechanism_spring) `ana_mechanism_spring` | Puts a spring with a damper between two parts of a mechanism. |
| [Force by Table](../TOOLS.md#force-by-table-ana_mechanism_force) `ana_mechanism_force` | Puts a force, pressure or torque on a mechanism whose size follows a table. |
| [Teeth of Wheels](../TOOLS.md#teeth-of-wheels-ana_mechanism_teeth) `ana_mechanism_teeth` | Lets two toothed wheels of a mechanism push each other as teeth do. |
| [Belt on Wheels](../TOOLS.md#belt-on-wheels-ana_mechanism_belt) `ana_mechanism_belt` | Puts a belt, rope or chain around wheels of a mechanism. |
| [Cam and Roller](../TOOLS.md#cam-and-roller-ana_mechanism_cam) `ana_mechanism_cam` | Moves a roller by a cam whose lift follows a table. |

**Analysis › Thin Walls**

| Command | What it does |
|---|---|
| [Chosen Wall](../TOOLS.md#chosen-wall-ana_chosen_wall) `ana_chosen_wall` | Says of a wall of a Thin Part study which side leads, how thick it counts and where its middle lies, instead of leaving it to be found. |

**Analysis › FRAME**

| Command | What it does |
|---|---|
| [End Hinge](../TOOLS.md#end-hinge-ana_end_hinge) `ana_end_hinge` | Lets the end of a bar of a Frame study turn or slide against what it is joined to or held by: a pin, a ball joint, a slide, or a joint that gives way. |
| [Ground](../TOOLS.md#ground-ana_ground) `ana_ground` | Puts soil around a bar of a Frame study: it answers when the bar moves sideways or along. |
| [Sea Waves](../TOOLS.md#sea-waves-ana_sea_waves) `ana_sea_waves` | Lets even waves pass the round bars of a Frame study and pushes each of them by the water that goes by. |

**Analysis › CRACKS**

| Command | What it does |
|---|---|
| [Crack Place](../TOOLS.md#crack-place-ana_crack_place) `ana_crack_place` | Says where in the part the crack of a case is. |
| [Load Blocks](../TOOLS.md#load-blocks-ana_crack_blocks) `ana_crack_blocks` | Types the unlike loads of one repeat that make a crack grow, block by block. |

**Analysis › SOUND**

| Command | What it does |
|---|---|
| [Room Opening](../TOOLS.md#room-opening-ana_room_opening) `ana_room_opening` | Says where the space of a sound study ends in a hole of the part, and whether that hole is open. |

**Analysis › SOUND IN A SPACE**

| Command | What it does |
|---|---|
| [Sound Source](../TOOLS.md#sound-source-ana_room_source) `ana_room_source` | Makes sound with a wall that swings, or lets a wave in through a hole. |
| [Sound Absorber](../TOOLS.md#sound-absorber-ana_room_absorber) `ana_room_absorber` | Gives walls that swallow a part of the sound. |
| [Endless Pipe](../TOOLS.md#endless-pipe-ana_room_endless) `ana_room_endless` | Lets the space go on for ever at a hole: nothing comes back. |
| [Point Source](../TOOLS.md#point-source-ana_room_point_source) `ana_room_point_source` | Puts a small source of sound somewhere in the space. |
| [Microphone](../TOOLS.md#microphone-ana_sound_microphone) `ana_sound_microphone` | Listens at a place: its level gets a line of its own in the curves and a row in the table. |

**Analysis › SOUND SENT OUT**

| Command | What it does |
|---|---|
| [Sounding Faces](../TOOLS.md#sounding-faces-ana_sounding_faces) `ana_sounding_faces` | Lets only some faces of a swinging part send out sound; the others are taken as still. |

**Analysis › ELECTRIC FIELD**

| Command | What it does |
|---|---|
| [Voltage](../TOOLS.md#voltage-ana_electrode_voltage) `ana_electrode_voltage` | Sets the voltage of an electrode. |
| [Charge](../TOOLS.md#charge-ana_charge) `ana_charge` | Puts an electric charge on a metal body or into an insulator. |
| [Insulator Values](../TOOLS.md#insulator-values-ana_insulator_values) `ana_insulator_values` | Gives an insulator electric values of its own, also different along X, Y and Z. |

**Analysis › Magnetic field**

| Command | What it does |
|---|---|
| [Coil](../TOOLS.md#coil-ana_coil) `ana_coil` | Makes a body a coil with a known current. |
| [Current In](../TOOLS.md#current-in-ana_current_in) `ana_current_in` | Leads a current into solid metal. |
| [Current Out](../TOOLS.md#current-out-ana_current_out) `ana_current_out` | Says where the currents leave solid metal. |
| [Magnet](../TOOLS.md#magnet-ana_magnet) `ana_magnet` | Magnetises a body. |
| [Stack of Sheets](../TOOLS.md#stack-of-sheets-ana_sheet_stack) `ana_sheet_stack` | Says that a body is a stack of steel sheets. |
| [Field from Outside](../TOOLS.md#field-from-outside-ana_outer_field) `ana_outer_field` | Puts the bodies into an even magnetic field from outside. |
| [Steady Circuit](../TOOLS.md#steady-circuit-ana_steady_circuit) `ana_steady_circuit` | Joins coils to a source of steady voltage: their currents follow from the resistances. |
| [Iron Stretch](../TOOLS.md#iron-stretch-ana_iron_stretch) `ana_iron_stretch` | Lets iron change its length in the field, and shows how far it moves and what stress that makes. |
| [Held against Stretch](../TOOLS.md#held-against-stretch-ana_stretch_held) `ana_stretch_held` | Holds faces of iron that stretches in the field. |

**Analysis › Alternating field**

| Command | What it does |
|---|---|
| [Alternating Coil](../TOOLS.md#alternating-coil-ana_alternating_coil) `ana_alternating_coil` | Makes a body a coil with a known alternating current. |
| [Alternating Current In](../TOOLS.md#alternating-current-in-ana_alternating_in) `ana_alternating_in` | Leads an alternating current into solid metal. |
| [Alternating Current Out](../TOOLS.md#alternating-current-out-ana_alternating_out) `ana_alternating_out` | Says where alternating currents leave solid metal. |
| [No Eddy Currents](../TOOLS.md#no-eddy-currents-ana_no_eddy) `ana_no_eddy` | Says that no currents go around in a body as a whole. |
| [Circuit](../TOOLS.md#circuit-ana_circuit) `ana_circuit` | Joins coils and conductors to a source of voltage: their currents follow from the field. |
| [Metal by Its Skin](../TOOLS.md#metal-by-its-skin-ana_skin_rule) `ana_skin_rule` | Lets the faces of thick metal stand for it, with nothing computed inside. |
| [Thin Metal Coat](../TOOLS.md#thin-metal-coat-ana_metal_coat) `ana_metal_coat` | Lays a sheet of metal, too thin to draw, on faces. |

**Analysis › SHAPE**

| Command | What it does |
|---|---|
| [Keep Material](../TOOLS.md#keep-material-ana_keep_material) `ana_keep_material` | Marks faces at which an Optimise Shape case leaves the material. |

**Analysis › WHEEL RESPONSE**

| Command | What it does |
|---|---|
| [Loads Around](../TOOLS.md#loads-around-ana_loads_around) `ana_loads_around` | Says what stands around a turning part and pushes on it as it passes. |
| [Unequal Sector](../TOOLS.md#unequal-sector-ana_unequal_sector) `ana_unequal_sector` | Says that one sector swings faster or slower alone than the others. |
| [Blade Stream](../TOOLS.md#blade-stream-ana_blade_stream) `ana_blade_stream` | Estimates how a stream of air, gas or liquid damps the swinging blades of a wheel or feeds them, and how the wakes of the vanes before it shake them. |
| [Wave Damping](../TOOLS.md#wave-damping-ana_wave_damping) `ana_wave_damping` | Gives single waves around a wheel a damping of their own, measured or from another computation. |

**Analysis › Weld Toes**

| Command | What it does |
|---|---|
| [Weld Toe](../TOOLS.md#weld-toe-ana_weld_toe) `ana_weld_toe` | Says where a weld ends on a plate, of which class it is and how the stress beside it is read. |
| [Weld Root](../TOOLS.md#weld-root-ana_weld_root) `ana_weld_root` | Judges a seam that is not welded through where it cracks from inside: by the force in its throat. |

**Analysis › Waves**

| Command | What it does |
|---|---|
| [Wave Wall](../TOOLS.md#wave-wall-ana_wave_wall) `ana_wave_wall` | Says what a face is for an electromagnetic wave. |
| [Wave Material](../TOOLS.md#wave-material-ana_wave_material) `ana_wave_material` | Gives a body values for waves of its own: by the frequency, and along X, Y and Z. |

**Analysis › Wave ports**

| Command | What it does |
|---|---|
| [Wave Port](../TOOLS.md#wave-port-ana_wave_port) `ana_wave_port` | Makes faces the end of a wave guide or a line that goes on as it is. |
| [Gap Port](../TOOLS.md#gap-port-ana_wave_gap) `ana_wave_gap` | Puts a source with a resistance between two conductors. |
| [Small Antenna](../TOOLS.md#small-antenna-ana_small_antenna) `ana_small_antenna` | Puts an antenna far smaller than the wave, a short rod, beside the bodies. |
| [Line Calculator](../TOOLS.md#line-calculator-ana_line) `ana_line` | Works out impedance, speed and loss of coaxial lines, strips, wires and pairs of strips, and the size for an impedance. |
| [Filter Design](../TOOLS.md#filter-design-ana_filter) `ana_filter` | Finds the coils and capacitors of a filter, and computes the circuit made of them. |
| [Filter of Lines](../TOOLS.md#filter-of-lines-ana_line_filter) `ana_line_filter` | Finds the pieces of line, or the couplings of resonators, that make a filter, a divider or a coupler, and computes what they do. |
| [Network Tables](../TOOLS.md#network-tables-ana_network) `ana_network` | Works with files of scattering parameters, computed or measured: another reference, one behind the other, fixtures taken out, ports closed and joined, and what they say of the part. |
| [Radio Link](../TOOLS.md#radio-link-ana_radio_link) `ana_radio_link` | Works out how much of a radio wave arrives over a way, and how far a link reaches. |

**Analysis › Conductors**

| Command | What it does |
|---|---|
| [Conductor Start](../TOOLS.md#conductor-start-ana_conductor_start) `ana_conductor_start` | Marks the end of a conductor where its current comes in. |
| [Conductor End](../TOOLS.md#conductor-end-ana_conductor_end) `ana_conductor_end` | Marks where the currents of the conductors leave. |
| [Join Conductors](../TOOLS.md#join-conductors-ana_join_conductors) `ana_join_conductors` | Joins the conductors of a computed study as they are wired, shows their matrices for a circuit, and writes them as a circuit file. |

**Analysis › PRINTING**

| Command | What it does |
|---|---|
| [Kept on Plate](../TOOLS.md#kept-on-plate-ana_printing_kept) `ana_printing_kept` | Says which faces stay on the plate when the part is cut off. |
| [Faces That Fit](../TOOLS.md#faces-that-fit-ana_printing_fits) `ana_printing_fits` | Says which faces must come out right when the part is bent against its warping. |
| [Drawn Supports](../TOOLS.md#drawn-supports-ana_printing_supports) `ana_printing_supports` | Says which bodies are supports that were drawn: they are built with the parts they touch and leave with the plate. |
| [Test Strip](../TOOLS.md#test-strip-ana_test_strip) `ana_test_strip` | Finds how much a layer shrinks on your own printer, from a strip you printed, cut free and measured. |

**Analysis › BULK FLOW**

| Command | What it does |
|---|---|
| [Grain Inflow](../TOOLS.md#grain-inflow-ana_grain_inflow) `ana_grain_inflow` | Lets grains come in through faces, so many kilograms a second. |
| [Grain Fill](../TOOLS.md#grain-fill-ana_grain_fill) `ana_grain_fill` | Fills a vessel with grains before the start. |
| [Outlet](../TOOLS.md#outlet-ana_particle_outlet) `ana_particle_outlet` | Says through which faces grains or liquid leave: what touches them is taken away and counted. |
| [Moving Wall](../TOOLS.md#moving-wall-ana_wall_motion) `ana_wall_motion` | Lets a part move while grains or liquid are on it: a belt, a drum, a mixer, a screw, a pusher, a shaker. |
| [Gate](../TOOLS.md#gate-ana_gate) `ana_gate` | Takes a body away at a time: a slide that opens, a wall of a dam that is pulled. |
| [Warm Wall](../TOOLS.md#warm-wall-ana_grain_warm_wall) `ana_grain_warm_wall` | Keeps a part at a temperature, so that it warms or cools the grains that touch it. |

**Analysis › SPLASHING**

| Command | What it does |
|---|---|
| [Liquid Inflow](../TOOLS.md#liquid-inflow-ana_liquid_inflow) `ana_liquid_inflow` | Lets liquid come in through flat faces at a speed. |
| [Liquid Fill](../TOOLS.md#liquid-fill-ana_liquid_fill) `ana_liquid_fill` | Fills a vessel with liquid before the start; it stands at rest. |

**Analysis › SHEET FORMING**

| Command | What it does |
|---|---|
| [Blank](../TOOLS.md#blank-ana_forming_blank) `ana_forming_blank` | Says which body is the flat sheet. |
| [Punch](../TOOLS.md#punch-ana_forming_punch) `ana_forming_punch` | Says which faces push the sheet. |
| [Die](../TOOLS.md#die-ana_forming_die) `ana_forming_die` | Says which faces the sheet is drawn over or into. |
| [Blank Holder](../TOOLS.md#blank-holder-ana_forming_holder) `ana_forming_holder` | Says which faces press the rim of the sheet against the die. |
| [Blank Symmetry](../TOOLS.md#blank-symmetry-ana_forming_mirror) `ana_forming_mirror` | Says where the sheet was cut to compute only a part of it. |
| [Draw Bead](../TOOLS.md#draw-bead-ana_forming_bead) `ana_forming_bead` | Brakes the sheet along a line on its way into the die, as a bead in the blank holder does. |
| [Trim Line](../TOOLS.md#trim-line-ana_forming_cut) `ana_forming_cut` | Cuts the sheet along a closed line after a press. |

**Analysis › BLANK ESTIMATE**

| Command | What it does |
|---|---|
| [Formed Faces](../TOOLS.md#formed-faces-ana_formed_faces) `ana_formed_faces` | Says which faces are the formed sheet. |

**Analysis › LENS**

| Command | What it does |
|---|---|
| [Light In](../TOOLS.md#light-in-ana_light_in) `ana_light_in` | Says where light goes into a lens, and from which object it comes. |
| [Aperture Stop](../TOOLS.md#aperture-stop-ana_light_stop) `ana_light_stop` | Names the rim that limits the beam of a lens. |
| [Clear Body](../TOOLS.md#clear-body-ana_light_glass) `ana_light_glass` | Says what bodies are made of, as light meets it: a glass of the list, or its numbers. |
| [Light Finish](../TOOLS.md#light-finish-ana_light_finish) `ana_light_finish` | Says what faces do with light: mirror, matt, coated, rough or black. |

**Analysis › LAMPS**

| Command | What it does |
|---|---|
| [Light Source](../TOOLS.md#light-source-ana_light_source) `ana_light_source` | Makes faces shine, or puts a small lamp before them. |
| [Daylight](../TOOLS.md#daylight-ana_light_sky) `ana_light_sky` | Lets the light of the sky and of the sun in at faces, such as the panes of a window. |
| [Work Plane](../TOOLS.md#work-plane-ana_light_plane) `ana_light_plane` | Measures the light on a plane in the open over a flat face, which stops none of it. |
| [Eye](../TOOLS.md#eye-ana_light_eye) `ana_light_eye` | Sets an eye in the scene that looks at faces: what it sees as a picture, how much light it gets, and how lamps and windows glare. |

**Analysis › BEARINGS**

| Command | What it does |
|---|---|
| [Bearing Support](../TOOLS.md#bearing-support-ana_bearing_support) `ana_bearing_support` | Puts a calculated bearing into a soft seat: springs around its outer ring, with a film of oil that is squeezed or without. |
| [Life Factors](../TOOLS.md#life-factors-ana_bearing_life) `ana_bearing_life` | Reckons the life of a rolling bearing with its oil, the dirt in it and how sure the life has to be. |

**Analysis › BLADE PASSAGE**

| Command | What it does |
|---|---|
| [Still Body](../TOOLS.md#still-body-ana_still_body) `ana_still_body` | Marks the body around a wheel that does not turn. |
| [Blade Row](../TOOLS.md#blade-row-ana_blade_row) `ana_blade_row` | Makes a body a row of blades of its own, in front of the wheel of the case or behind it. |

**Analysis › RUNNING GAP**

| Command | What it does |
|---|---|
| [Turning Side](../TOOLS.md#turning-side-ana_gap_turning) `ana_gap_turning` | Marks the faces of the turning part at the gap and says how it runs. |
| [Standing Side](../TOOLS.md#standing-side-ana_gap_standing) `ana_gap_standing` | Marks the faces of the housing at the gap. |
| [Turns Along](../TOOLS.md#turns-along-ana_gap_along) `ana_gap_along` | Lets further bodies turn with the turning side. |

**Analysis › SQUEAL**

| Command | What it does |
|---|---|
| [Turning Body](../TOOLS.md#turning-body-ana_squeal_turning) `ana_squeal_turning` | Says which body turns under the others, about what and how fast. |

**Analysis › Circuit board**

| Command | What it does |
|---|---|
| [Table of Board Parts](../TOOLS.md#table-of-board-parts-ana_board_parts) `ana_board_parts` | Shows all parts of a circuit board in one table, to type, paste, copy from another case or read from a file. |
| [Board Part](../TOOLS.md#board-part-ana_board_part) `ana_board_part` | Puts a part with its power on a circuit board. |
| [Copper Area](../TOOLS.md#copper-area-ana_board_copper) `ana_board_copper` | Gives a rectangle of one layer, or a whole layer, another share of copper. |
| [Vias](../TOOLS.md#vias-ana_board_vias) `ana_board_vias` | Puts plated holes through the board that carry heat to the other side. |
| [Board](../TOOLS.md#board-ana_board_body) `ana_board_body` | Says which of several bodies is the circuit board. |
| [Board Event](../TOOLS.md#board-event-ana_board_event) `ana_board_event` | Says one thing that comes back during the year of a circuit board: switching on and off, or days that are cold and hot. |
| [Board Force](../TOOLS.md#board-force-ana_board_needle) `ana_board_needle` | Presses on a circuit board at one place. |

**Analysis › Moving Faces**

| Command | What it does |
|---|---|
| [Moving Faces](../TOOLS.md#moving-faces-ana_moving_faces) `ana_moving_faces` | Says which faces an Even Out Stress or an Improve Shape case may move. |

**Analysis › Flow Network**

| Command | What it does |
|---|---|
| [Open End](../TOOLS.md#open-end-ana_net_open_end) `ana_net_open_end` | Lets a point of a network end in the open: something outside holds its pressure. |
| [Pipe](../TOOLS.md#pipe-ana_net_pipe) `ana_net_pipe` | Joins two points of a network by a pipe. |
| [Bend or Fitting](../TOOLS.md#bend-or-fitting-ana_net_fitting) `ana_net_fitting` | Joins two points by a bend, a change of width or another short part that costs pressure. |
| [Valve](../TOOLS.md#valve-ana_net_valve) `ana_net_valve` | Joins two points by a valve that is opened, steered, or opens by the pressure. |
| [Hole or Nozzle](../TOOLS.md#hole-or-nozzle-ana_net_nozzle) `ana_net_nozzle` | Joins two points by a hole or a nozzle, with the push of its jet. |
| [Seal](../TOOLS.md#seal-ana_net_seal) `ana_net_seal` | Joins two points by a labyrinth or a narrow gap around something that turns or slides. |
| [Tank](../TOOLS.md#tank-ana_net_tank) `ana_net_tank` | Puts a tank to a point: its pressure and its temperature change with what flows in and out. |
| [Flow Source](../TOOLS.md#flow-source-ana_net_source) `ana_net_source` | Puts a flow into a point, or takes one out, whatever the pressure there is. |
| [Heater or Burner](../TOOLS.md#heater-or-burner-ana_net_heater) `ana_net_heater` | Heats or cools what flows from one point to the other, by a power or by burning fuel. |
| [Heat Exchanger](../TOOLS.md#heat-exchanger-ana_net_exchanger) `ana_net_exchanger` | Passes heat between two streams of a network, which may be of different fluids. |
| [Pump or Fan](../TOOLS.md#pump-or-fan-ana_net_pump) `ana_net_pump` | Joins two points by a pump or a fan. |
| [Compressor](../TOOLS.md#compressor-ana_net_compressor) `ana_net_compressor` | Joins two points by a compressor with its map. |
| [Turbine](../TOOLS.md#turbine-ana_net_turbine) `ana_net_turbine` | Joins two points by a turbine with its map. |
| [Shaft](../TOOLS.md#shaft-ana_net_shaft) `ana_net_shaft` | Adds a shaft that machines, motors and brakes turn together. |
| [Motor or Brake](../TOOLS.md#motor-or-brake-ana_net_motor) `ana_net_motor` | Drives or brakes a shaft from outside the network. |
| [Controller](../TOOLS.md#controller-ana_net_controller) `ana_net_controller` | Keeps a temperature, a pressure, a flow or a speed by opening a valve or turning up a heater or a motor. |
| [Room beside a Disc](../TOOLS.md#room-beside-a-disc-ana_net_disc_room) `ana_net_disc_room` | Joins two points by the room between a turning disc and a wall. |
| [Face under Pressure](../TOOLS.md#face-under-pressure-ana_net_face) `ana_net_face` | Lets a pressure push on a ring of a shaft along its axis. |
| [Other Fluid](../TOOLS.md#other-fluid-ana_net_other_fluid) `ana_net_other_fluid` | Gives the circuit a point belongs to a fluid other than that of the study. |
| [Metal Part](../TOOLS.md#metal-part-ana_net_metal) `ana_net_metal` | Adds a part that holds heat: a wall, a rotor, a housing, the plates of a cooler. |
| [Heat Path](../TOOLS.md#heat-path-ana_net_heat_path) `ana_net_heat_path` | Lets heat pass between a metal part and a stream, another metal part, the fluid at a point or the surroundings. |
| [Turning Holes](../TOOLS.md#turning-holes-ana_net_holes) `ana_net_holes` | Joins two points by holes in something that turns: they press the fluid outwards and take work for it. |
| [Flow through a Wheel](../TOOLS.md#flow-through-a-wheel-ana_net_wheel_flow) `ana_net_wheel_flow` | Counts the pressure and the momentum of the flow that enters or leaves a wheel in the axial thrust of its shaft. |
| [Compressor by Volume](../TOOLS.md#compressor-by-volume-ana_net_displacer) `ana_net_displacer` | Joins two points by a compressor that sweeps a volume with every turn. |
| [Steam Turbine](../TOOLS.md#steam-turbine-ana_net_expander) `ana_net_expander` | Joins two points by a steam turbine: nozzles that pass what fits through them, and a wheel that takes work. |
| [Cylinder](../TOOLS.md#cylinder-ana_net_cylinder) `ana_net_cylinder` | Adds a cylinder: a piston that the pressures of two points push out and in, with its mass and its load. |
| [Four-Way Valve](../TOOLS.md#four-way-valve-ana_net_four_way) `ana_net_four_way` | Adds a valve with a spool that joins a supply and a tank to the two sides of a cylinder or motor, one way or the other. |
| [Oil Pump or Motor](../TOOLS.md#oil-pump-or-motor-ana_net_oil_pump) `ana_net_oil_pump` | Joins two points by a pump or a motor that moves a volume with every turn. |
| [Flow Control Valve](../TOOLS.md#flow-control-valve-ana_net_flow_valve) `ana_net_flow_valve` | Joins two points by a valve that keeps its flow whatever the pressures. |

**Analysis › Electric machine**

| Command | What it does |
|---|---|
| [Phase](../TOOLS.md#phase-ana_machine_phase) `ana_machine_phase` | Says which phase conductors belong to and which way their current goes. |

**Analysis › Battery**

| Command | What it does |
|---|---|
| [Battery Cells](../TOOLS.md#battery-cells-ana_battery_cells) `ana_battery_cells` | Says which bodies are the cells of a battery and what they are. |

**Analysis › MOULDING**

| Command | What it does |
|---|---|
| [Injection Gate](../TOOLS.md#injection-gate-ana_mould_gate) `ana_mould_gate` | Says where the melt comes into the mould. |
| [Runner](../TOOLS.md#runner-ana_mould_runner) `ana_mould_runner` | Says which bodies are runners: they lead the melt to the parts and fall off afterwards. |

**Analysis › GATE SEARCH**

| Command | What it does |
|---|---|
| [Faces for Gates](../TOOLS.md#faces-for-gates-ana_gate_faces) `ana_gate_faces` | Says on which faces the gate may be that Gate Search looks for. |

**Analysis › FREE SURFACE**

| Command | What it does |
|---|---|
| [Liquid Inlet](../TOOLS.md#liquid-inlet-ana_free_inlet) `ana_free_inlet` | Lets liquid into the room of a Free Surface study, or draws out what is there. |
| [Open Mouth](../TOOLS.md#open-mouth-ana_free_opening) `ana_free_opening` | Opens the room of a Free Surface study to still gas of a known pressure. |
| [Liquid Body](../TOOLS.md#liquid-body-ana_liquid_body) `ana_liquid_body` | Makes bodies the liquid a Free Surface study begins with: they are no walls. |
| [Water Level](../TOOLS.md#water-level-ana_free_level) `ana_free_level` | Lets the liquid of a Free Surface study go on beyond an open side, up to a level, with waves that come in or go out. |

**Analysis › FIBRES IN RESIN**

| Command | What it does |
|---|---|
| [Fibre Layers](../TOOLS.md#fibre-layers-ana_mixture_layers) `ana_mixture_layers` | Types how the fibres lie in each layer of a moulded wall, to see how it shrinks and bows when it cools. |

**Analysis › FLOATING**

| Command | What it does |
|---|---|
| [Body Aboard](../TOOLS.md#body-aboard-ana_float_body) `ana_float_body` | Says that bodies of a Floating study are no part of the hull: cargo, the room of a tank, or empty room. |
| [Place To Keep Dry](../TOOLS.md#place-to-keep-dry-ana_float_opening) `ana_float_opening` | Marks faces of a Floating study where water would come in. |
| [Weight Aboard](../TOOLS.md#weight-aboard-ana_float_weight) `ana_float_weight` | Adds a mass at a place to a Floating study. |

**Analysis › BENT PATH**

| Command | What it does |
|---|---|
| [Ruled Lines](../TOOLS.md#ruled-lines-ana_ruled_lines) `ana_ruled_lines` | Rules fine lines on faces, which send light into orders. |
| [Turning Mirror](../TOOLS.md#turning-mirror-ana_turning_mirror) `ana_turning_mirror` | Turns a mirror through a range of angles and tells where the beam goes at each. |

**Analysis › LAYERS**

| Command | What it does |
|---|---|
| [Stack of Layers](../TOOLS.md#stack-of-layers-ana_thin_layers) `ana_thin_layers` | Lists thin layers by index, loss and thickness. |

**Analysis › PIEZO PART**

| Command | What it does |
|---|---|
| [Electrode](../TOOLS.md#electrode-ana_piezo_electrode) `ana_piezo_electrode` | Puts an electrode on faces of a ceramic. |
| [Ceramic Values](../TOOLS.md#ceramic-values-ana_ceramic_values) `ana_ceramic_values` | Says that bodies are poled ceramics, with the numbers of their data sheet. |

**Analysis › SETTLING GROUND**

| Command | What it does |
|---|---|
| [Drained Faces](../TOOLS.md#drained-faces-ana_drained_faces) `ana_drained_faces` | Says through which faces the water leaves. |
| [Wet Ground](../TOOLS.md#wet-ground-ana_wet_ground) `ana_wet_ground` | Gives bodies the values of ground full of water. |

**Analysis › MOISTURE**

| Command | What it does |
|---|---|
| [Wet Faces](../TOOLS.md#wet-faces-ana_wet_faces) `ana_wet_faces` | Keeps faces wet, or at the dampness of the air. |
| [Moisture Values](../TOOLS.md#moisture-values-ana_moisture_values) `ana_moisture_values` | Says how bodies take moisture up and swell. |

**Analysis › PLASTICS BY FORMULA**

| Command | What it does |
|---|---|
| [Outlets of a Die](../TOOLS.md#outlets-of-a-die-ana_die_outlets) `ana_die_outlets` | Lists the channels that lead from one room of a die to the outside. |
| [Measured Flow Curve](../TOOLS.md#measured-flow-curve-ana_measured_flow) `ana_measured_flow` | Takes a flow curve from a rheometer: shear stress over the shear rate. |

**Analysis › Moving field**

| Command | What it does |
|---|---|
| [Coil over Time](../TOOLS.md#coil-over-time-ana_timed_coil) `ana_timed_coil` | Makes a coil of wire of a body, on a voltage or a current that runs over time. |
| [Moving Body](../TOOLS.md#moving-body-ana_moving_body) `ana_moving_body` | Lets bodies move together along a line, by the force of the field or at a given speed. |

**Analysis › CONDENSED PART**

| Command | What it does |
|---|---|
| [Kept Place](../TOOLS.md#kept-place-ana_kept_place) `ana_kept_place` | Names faces of a condensed part that something else is joined to: a joint, a bearing or another part. |

**Analysis › Blocks**

| Command | What it does |
|---|---|
| [Draw Blocks](../TOOLS.md#draw-blocks-ana_draw_blocks) `ana_draw_blocks` | Brings the drawing of the current Blocks over Time study into the canvas. |
| [Leave Blocks](../TOOLS.md#leave-blocks-ana_leave_blocks) `ana_leave_blocks` | Closes the drawing and shows the study again. |

**Analysis › SOLUTION**

| Command | What it does |
|---|---|
| [Compute](../TOOLS.md#compute-ana_compute) `ana_compute` | Meshes the body and computes one case or all of them. |
| [Results](../TOOLS.md#results-ana_results) `ana_results` | Shows the deformed part in colours with the numbers of a solution. |
| [Run List](../TOOLS.md#run-list-ana_run_list) `ana_run_list` | Computes several cases one after another or side by side while you go on working, and shows what waits, what runs, what failed and why. |
| [Other Computers](../TOOLS.md#other-computers-ana_computers) `ana_computers` | Lets computers of your house or office compute for each other: a long study runs on the strong one while you go on working on yours. |
| [Values at Points](../TOOLS.md#values-at-points-ana_points) `ana_points` | Reads a result at chosen points and keeps them in the tree. |
| [Values along a Path](../TOOLS.md#values-along-a-path-ana_path) `ana_path` | Shows a result, or the force and moment through cuts, along an edge or through the part as a curve. |
| [Sensor](../TOOLS.md#sensor-ana_sensor) `ana_sensor` | Watches a value of a case in the tree. |
| [Sound File](../TOOLS.md#sound-file-ana_sound_file) `ana_sound_file` | Writes the sound of a Judged Sound study as a WAV file for any player. |
| [Shape into Part](../TOOLS.md#shape-into-part-ana_shape_to_part) `ana_shape_to_part` | Puts the body an Optimise Shape, Even Out Stress or Improve Shape case worked out into its part. |
| [Lattice from Result](../TOOLS.md#lattice-from-result-ana_lattice_from_result) `ana_lattice_from_result` | Fills the analysed body with a pattern whose walls or struts are thick where a result is high and thin where it is low. |
| [Material from Cell](../TOOLS.md#material-from-cell-ana_cell_material) `ana_cell_material` | Puts the constants of a lattice, a honeycomb, a layered cell or fibres in resin into your library as a material with directions. |
| [Give Out a Model](../TOOLS.md#give-out-a-model-ana_give_out) `ana_give_out` | Writes a fast model as a file that other programs run, by the open standard for the exchange of models. |
| [Report](../TOOLS.md#report-ana_report) `ana_report` | Writes a report of the analysis as an HTML file. |
| [Limits through a Wall](../TOOLS.md#limits-through-a-wall-ana_wall_limits) `ana_wall_limits` | Holds the stress through walls against your own table of limits. |

**Analysis › DESIGN AND CHECKS**

| Command | What it does |
|---|---|
| [Parameter Study](../TOOLS.md#parameter-study-ana_vary) `ana_vary` | Computes the cases for several values of anything: dimensions, loads, settings, element sizes, materials; judges the designs by any result, and finds the value at which one reaches a limit. |
| [Solution Quality](../TOOLS.md#solution-quality-ana_solution_quality) `ana_solution_quality` | Says whether the results of a case can be relied on, why, and what to do next. |
| [Values over Computations](../TOOLS.md#values-over-computations-ana_runs) `ana_runs` | Shows how the values of a case went over its computations: as a table, as a curve, and by how much the last one differs from an earlier one. |
| [Compare with Hand Calculation](../TOOLS.md#compare-with-hand-calculation-ana_hand) `ana_hand` | Holds a computed case against a formula from a textbook. |
| [Bend Against Warping](../TOOLS.md#bend-against-warping-ana_against_warp) `ana_against_warp` | Puts the printed part into its document bent the other way, so that it warps into the wanted shape; or in the shape it must have before its loads. |

**Menus**

| Command | What it does |
|---|---|
| [New Analysis](../TOOLS.md#new-analysis-new_analysis) `new_analysis` | Makes an analysis of a part or a product and opens it in Analysis. |

<!-- commands: end -->
