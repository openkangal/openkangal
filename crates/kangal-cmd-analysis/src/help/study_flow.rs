// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the flows and what stands at their openings and walls
//! (docs/design/flow-case.md).

use super::analysis::dev;
use super::{en, Text, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/kinds/flow.rs",
    "crates/kangal-model/src/analysis/kinds/flow_eddies.rs",
    "crates/kangal-model/src/analysis/kinds/flow_shine.rs",
    "crates/kangal-cmd-analysis/src/commands/flow_rows.rs",
    "crates/kangal-cmd-analysis/src/commands/flow_fire_rows.rs",
    "crates/kangal-cmd-analysis/src/commands/flow_air_rows.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/mod.rs",
    "crates/kangal-analysis/src/flow/compute.rs",
    "crates/kangal-flow/src/lib.rs",
];
const LOAD_FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/commands/analysis_supports.rs",
    "crates/kangal-cmd-analysis/src/commands/analysis_flow_values.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/input.rs",
];

const GRAIN_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/grain_wall.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/grains.rs",
    "crates/kangal-analysis/src/flow/grains.rs",
    "crates/kangal-flow/src/read/tracks/strike.rs",
    "docs/design/flow-case.md",
];

const SPRAY_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/spray_nozzle.rs",
    "crates/kangal-model/src/analysis/kinds/flow_sprays.rs",
    "crates/kangal-cmd-analysis/src/commands/flow_spray_rows.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/grains.rs",
    "crates/kangal-analysis/src/flow/grains/pass.rs",
    "crates/kangal-flow/src/spray/mod.rs",
    "docs/design/flow-sprays.md",
];

const ICE_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/ice_heater.rs",
    "crates/kangal-model/src/analysis/kinds/flow_ice.rs",
    "crates/kangal-cmd-analysis/src/commands/flow_ice_rows.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/ice.rs",
    "crates/kangal-analysis/src/flow/ice.rs",
    "crates/kangal-ice/src/lib.rs",
    "docs/design/flow-ice.md",
];

const DISC_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/bladed_disc.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/wheels.rs",
    "crates/kangal-flow/src/blades/mod.rs",
    "docs/design/flow-case.md",
];
const MOVED_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/moved_part.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/moved.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/pushed_part.rs",
    "crates/kangal-analysis/src/flow_structure/moving.rs",
    "crates/kangal-analysis/src/flow_structure/pushed.rs",
    "crates/kangal-analysis/src/flow/shuts.rs",
    "crates/kangal-flow/src/moving/mod.rs",
    "docs/design/flow-structure.md",
];

const CASE: Text = en("Case: which flow it goes into; asked for only when there are several.");
const FLUID: Text = en("Fluid: air, water, turbine oil or kerosene from the material library at the temperature typed, or own values.");
const FAST: Text = en("The gas is pressed together: its density follows its pressure, as it must above some 100 m/s, in nozzles, valves and with shocks. An opening with a high pressure is then a reservoir. It takes no zones and no heat in the bodies. Law of the gas: a thin one is right within 2 % up to a tenth of the critical pressure; for refrigerants, carbon dioxide and gas from bottles choose Under pressure and type the critical temperature, the critical pressure and the acentric factor from a table; the heat capacity is then that of the thin gas. A gas that would turn to liquid is told, not computed. Over time its waves are followed when sound crosses no more than a cell in a step, which the remarks tell; openings can let waves out instead of throwing them back.");
const HEAT: Text = en("Heat: not computed, carried by the flow, or carried while warm fluid also rises. With it the bodies can conduct heat too, each as its own material does; where two touch, a connection says what holds the heat up. Its values can follow its temperature, the density too: for hot gas and for oil that gets thin. Its friction can warm it: for thick liquids in narrow gaps.");
const SHINE: Text = en("Walls shine at each other: with heat, warm walls send light to colder ones and out of the openings, which counts as much as still air does. Type the part of a black body's light they send out: 0.9 for paint, plastics and oxide, 0.1 for bright metal; Shining Wall says otherwise for some faces. Openings are as warm as what would come in there, or as typed. In thick smoke say how much of the light is swallowed on each metre. The sun shines from a direction with a strength, or by place, day and hour under a clear sky; type what clouds keep away and what comes through glass. Not for a fast gas, a flame, which has light of its own, or a section.");
const TIME: Text = en("Follow it over time: how long, in how many steps, and how many moments are kept for pictures. It begins from the steady flow or at rest; bodies that conduct heat may begin with a temperature of their own, to see them warm up. Its steps are all alike, then shorter than the fluid needs for a few cells, or each as long as an error allows. Moved Part lets parts move meanwhile.");
const READ: Text = en("What is read from a flow over time: means and swings from the time typed on, or over the later half, with pictures of the mean flow and of how far its pressure swings; pressure and speed at a place; how far the pressure swings everywhere at one frequency; and around a body how loud the force on it is far away. Of a long body a slice will do: type its width, the length of the real body, and over which width the eddies go alike, some three to five times the thickness of a round rod.");
const CARRIED: Text = en("Carries a substance: how two streams mix; each Inlet says how much of it enters. Follow small grains: which of them are caught, leave or go round.");
const GRAINS: Text = en("Of the grains: their diameter in \u{b5}m, or a spread about it with the smallest and the largest; how alike they are is 1 to 2 for what is milled, 3 to 4 for what is sieved. Eddies throw them about in a turbulent flow. At a wall they stay, or bounce with the parts of their speed typed, or as sand does on metal; Wall for Grains says otherwise for some faces. Another run of chance shows how far the shares can be trusted, and more grains make them surer.");
const SPRAYS: Text = en("Tell what they do: how many kg of them come with each kg of fluid. The flow feels them: from about a tenth of its weight on they slow it, and warm or cool it; both are then computed by turns, of a steady flow that is neither pressed together nor burns. They wear the walls: hard mineral grains only, by the hardness of the wall, worst at flat angles; the wear comes in mm for 1000 hours, for a constant of the pair of materials you type. They are drops, of water or a liquid of your own: they dry and boil in a flow with heat, their vapour being what the flow carries; fast gas breaks them; and they join.");
const ICE: Text = en("It carries a cloud that leaves ice: air between -50 and 0 \u{b0}C with cold drops, for wings, blades, masts, cables and probes. Type the liquid water in the air, the size of the drops and how long it lasts. The program follows the drops to the walls, balances heat and water there, and tells how thick the ice gets, what runs on and where it dries. Several shots compute the flow anew around the ice. The bodies take no heat, unless they are kept cold. Not told: horns of clear ice in depth, crystals, large drops that splash, ice that comes off, turning rows and blocked screens.");
const AIR: Text = en("Gases mix into the air: up to three, each with its own spreading; Gases that Enter says how much of them each inlet brings, and how moist the air is. With their weight switched on light gases rise. Water vapour settles on walls colder than its dew point, when heat is computed.");
const ROOM: Text = en("Of a room: how old the air is in each place, and how long it takes to change all of it; and with heat how warm people feel, by what they do (1 met: sitting, 1.2: office work, 2: walking slowly) and wear (0.5 clo: summer, 1: winter), with how many a draught troubles.");
const FIRE: Text = en("A fuel burns in it, of air only: methane, propane, hydrogen or kerosene vapour, for burners, stoves, boilers and furnaces. Each Inlet says how much of it is the stream of fuel: 1 for the fuel, 0 for the air, between them for a mixture. It burns as soon as it is mixed, or no faster than it reacts, by which a flame can also go out. The hot gas gives off light to the walls.");
const CELLS: Text =
    en("Cells: coarse, usual or fine, or a size; and how often those at walls are halved.");

const ONSET: Text = en("Its layers turn turbulent: at the front edge, as usual; at a place you know, such as a tripping wire; or where it is found from how stirred the stream arrives. A calm layer rubs far less, so drag of wings, blades and smooth bodies hangs on it. It needs Thin layers on the walls, On all, into the film, the usual equations and smooth walls. Good tunnels and open air are stirred by about 0.1 %, behind a fan by about 5 %; the remarks tell what arrived, where friction rises, and how much of the wall is calm.");
const SECTION: Text = en("Computed on a flat section, for what is alike along x, y or z, or on a slice of what is round, for pipes, nozzles and round bodies: far fewer cells, so small ones cost little. Amounts and forces are then those of one metre, or of all the way around. A round section refuses walls that are not round, and neither shows a wake that breaks up or a jet that bends aside.");
const FINER: Text = en("Cells get smaller by themselves: more of them across gaps, where faces bend, and, with Refine until the numbers stand, where the values of the flow bend and jump. The flow is then computed several times, the remarks tell how many cells there were and what each force and loss was, and it ends when they stand. Refine needs a steady flow without a flame.");
const CLOSING: Text = en("Close gaps that leak: a drawing often has slits between bodies, through which the flow runs out. Type how wide such gaps are at most, and a place in the fluid that is wider. They are closed with walls, each told with its place: see that none is a passage you want.");

const LAYERS: Text = en("Thin layers on the walls: flat cells that follow the wall, for friction, heat at the wall and where a flow leaves it. Those of the mesh are the Thin Layers put on faces there. Or on all walls, so low that the first lies in the film where friction alone rules (y+ about 1, many cells), or for the law of the wall (y+ about 40, few); the heights are told in the result, with where they had no room and what y+ came out. Not for a fast gas, a flame, or heat that runs through the bodies too.");

const ROUNDS: Text = en("The rounds end when forces and loss stand still, when they are known to 1, 0.3 or 0.1 %, which the remarks then tell, or when all balances. They begin from rest, from the same flow in cells four times and twice as large, which also tells what the size of the cells does to the numbers, from the last result of the study, to go on after more rounds or a small change, or from another flow. Shorter steps are for a flow that blows up; it is begun anew from its best state by itself, too.");
const KIND: Text = en("Kind of flow: by its Reynolds number, laminar or turbulent; near the change compute both. Without friction: for pressures and lift of fast, thin layers in a first look; it tells no drag, no loss and no heat.");

const TURBULENCE: Text = en("Its turbulence is told by: the usual equations, right for most; one quick equation, for bodies in a stream, not for jets and passages; equations with free factors, to fit a flow you have measured without touching the layer on an even wall; or one equation for each stress, for cyclones and strong swirl, which takes longer and is not for a fast gas or around a rotor. Swirl and bent walls, corners of ducts and warm layers over cold ones can be taken in; each is shown only where it counts. Over time, in even steps and without heat, there may be none: the large eddies are followed themselves, for wakes and mixing where a mean says too little. That takes cells of a tenth of an eddy, thin ones at walls and very many steps, up to days; the remarks say how much was followed. An averaged flow is computed before and stirred up by chance; eddies enter with each Inlet as strongly as its speed wavers. Compute again by other equations: the remarks then give each force and loss by all of them and how far they lie apart. That says how much hangs on the choice, not how far off all of them are.");

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_flow_through",
        summary: en("Adds a case that finds how a gas or liquid flows through the hollow of a part: speeds, pressures, loss and heat."),
        when: en("For pipes, manifolds, valves, housings and coolers."),
        steps: &[
            en("Click Flow through a Part, choose the fluid and click OK."),
            en("Click Inlet and the flat face the hole is in, and say how much enters; click Opening for each other end."),
            en("Click Compute. Results opens on the speed in a cut through the middle; choose the pressure, arrows or lines of the flow there."),
        ],
        inputs: &[
            FLUID,
            FAST,
            en("The body is the fluid itself: for a body drawn as the inside; its ends are then its flat faces."),
            HEAT,
            SHINE,
            KIND,
            TURBULENCE,
            CELLS,
            SECTION,
            CLOSING,
            FINER,
            LAYERS,
            ROUNDS,
            TIME,
            READ,
            CARRIED,
            GRAINS,
            SPRAYS,
            FIRE,
            AIR,
            ROOM,
        ],
        creates: en("Flow through a Part.n with its own loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The hollow must be closed but for its ends: a gap is named with its place. Compute once more with Fine cells: what changes little is right. Losses at sharp branches of a turbulent flow come out too small, which the remarks say."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::FlowThrough); engines::flow -> kangal_analysis::flow::compute_flow", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_case_flow_around",
        summary: en("Adds a case that finds how a stream flows around the bodies and how hard it pushes on them."),
        when: en("For wind on a part, bodies in water, vehicles, and warm parts in still or moving air."),
        steps: &[
            en("Click Flow around a Part, type the speed, choose its way and what the bodies stand on, and click OK."),
            en("Click Compute, then look at force, drag number and pictures in Results."),
        ],
        inputs: &[
            en("Speed of the stream in m/s and the axis it goes along. With 0 only warm fluid that rises moves."),
            en("Turned up, turned to its left: how far its way is off that axis, in degrees below 90; up is away from Down. Drag and lift are then along and square to the turned stream."),
            en("Stands on: nothing, a still floor, or a road that moves along with the stream. Down says on which side it is."),
            en("The other half is beyond: for bodies that are drawn as one half, the side where their mirror image begins. The stream must go along that plane."),
            FLUID,
            FAST,
            HEAT,
            SHINE,
            KIND,
            TURBULENCE,
            ONSET,
            CELLS,
            SECTION,
            FINER,
            LAYERS,
            ROUNDS,
            TIME,
            READ,
            CARRIED,
            GRAINS,
            SPRAYS,
            ICE,
            AIR,
        ],
        creates: en("Flow around a Part.n with its own solution and sensors; one undo step. It needs no loads; those of heat warm its walls."),
        shortcuts: NONE,
        tips: en("Behind a blunt body a flow swings by itself and never comes to rest: the remarks say so, and the force is then a mean of nothing certain. The drag number is over the area seen along the stream."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::FlowAround); engines::flow -> kangal_analysis::flow::compute_flow", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_inlet",
        summary: en("Lets a known amount of fluid in through the holes of a face, or draws it out."),
        when: en("Where a pump or a fan says how much flows."),
        steps: &[
            en("Click Inlet, click the flat face the hole is in or the wall of the passage, type how much enters and how warm it is, and click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces: a flat face stands for all of its holes, the wall of a passage for its one end in a flat face."),
            en("Speed, volume or mass: for volume and mass all faces together. A negative amount leaves."),
            en("Temperature of what enters: counts when heat is computed."),
            en("Of it the carried substance or the stream of fuel: from 0 to 1; counts when the flow carries one or a fuel burns in it."),
            en("Its speed wavers by: 1 % in calm air, 5 % usually, 10 % behind grids and bends; counts in a turbulent flow."),
            en("It turns: for air behind a wheel or a twist; the steepness is the same all over the opening, by the right hand about the way in."),
        ],
        creates: en("Inlet.n below Loads of the flow, one undo step."),
        shortcuts: NONE,
        tips: en("It enters with the same speed everywhere. Where the full profile matters, make the passage before it some ten bores longer. At least one end must be an Opening."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Inlet)), rows in analysis_flow_values", LOAD_FILES, "Study::loads (Load::Inlet)"),
    },
    ToolHelp {
        id: "ana_open_end",
        summary: en("Opens an end of a passage into surroundings of a known pressure."),
        when: en("For every end where the pressure is known and not the amount."),
        steps: &[
            en("Click Opening, click the flat face the hole is in or the wall of the passage, type the pressure and click OK."),
        ],
        inputs: &[
            CASE,
            en("Pressure over that around, Pa: 0 for an end in the open."),
            en("Temperature: of what comes in, should fluid enter there."),
            en("The pressure holds on average only: for an end behind a bend or with swirl, where it differs from side to side. The pressure is then that in the opening itself."),
            en("A grille takes: its loss as so many times the dynamic pressure before it; 0 without one."),
        ],
        creates: en("Opening.n below Loads of the flow, one undo step."),
        shortcuts: NONE,
        tips: en("With openings alone the difference of their pressures drives the flow, and Results says how much passes. Put an opening some bores behind a bend or branch, so that the eddies behind it have ended."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::OpenEnd)), rows in analysis_flow_values", LOAD_FILES, "Study::loads (Load::OpenEnd)"),
    },
    ToolHelp {
        id: "ana_moving_wall",
        summary: en("Makes walls of a flow turn, slide or be rough."),
        when: en("For shafts and discs that turn in a fluid, belts, and cast or worn passages."),
        steps: &[
            en("Click Wall, click the faces, type how fast they turn or slide or how rough they are, and click OK."),
        ],
        inputs: &[
            CASE,
            en("Turns about its axis: that of the first round face, by the right hand."),
            en("Slides along X, Y, Z: only along the faces themselves; a wall cannot push fluid away."),
            en("Height of its sand grains: 0 is smooth. Drawn steel about 0.05 mm, cast iron 0.25 mm."),
            en("Mirror plane, no wall: for the flat face where one half of a body of fluid is cut off. The flow slides along it without friction."),
        ],
        creates: en("Wall.n below Loads of the flow, one undo step."),
        shortcuts: NONE,
        tips: en("Only faces that stay where they are while they move can be given: a shaft, not a blade. Roughness counts in turbulent flow alone."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::MovingWall)), rows in analysis_flow_values", LOAD_FILES, "Study::loads (Load::MovingWall)"),
    },
    ToolHelp {
        id: "ana_blowing_wall",
        summary: en("Lets fluid into a flow through a whole wall, as through a porous one or one with many small holes."),
        when: en("For walls cooled by a film of air, burner plates, diffusers, spargers and filters that are blown clean."),
        steps: &[
            en("Click Blowing Wall, click the faces, type how much enters and how warm it is, and click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces: all the fluid touches; they are walls no longer."),
            en("Mass, all faces together, or the speed over the whole wall: not that in a hole, which is larger."),
            en("Temperature of what enters: counts when heat is computed."),
            en("Of it the carried substance or the stream of fuel: from 0 to 1."),
            en("Enters through the whole wall, or in a Blade Passage of a gas that is pressed together through a row of holes in each blade. The wall then stays a wall, and every hole gives its jet to the flow."),
            en("Holes: how many on one blade, their diameter, their angle to the wall and the way they lean along it. The first and the last are placed in percent of the faces, along the axis the way the fluid goes and outwards; the others lie evenly between them. Pick the faces of one side of the blade."),
            en("They are told the mass flow of all blades, or the total pressure behind them: then a hole that meets more pressure blows less."),
        ],
        creates: en("Blowing Wall.n below Loads of the flow, one undo step."),
        shortcuts: NONE,
        tips: en("It enters evenly and slowly: single jets, and whether they come off the wall, are not seen, so that a cooling film looks better than behind a few large holes. Draw those and make them inlets, or in a Blade Passage let it enter through holes: Results tells whether their jets lie on the wall. Cells larger than a third of the diameter smear the jets."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, BLOWING)); kangal_analysis::flow (Does::Blows)", LOAD_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_shining_wall",
        summary: en("Says how much light some walls of a flow send out and take up, where walls shine at each other."),
        when: en("For bright metal beside painted walls, shields against heat, and white or coated roofs in the sun."),
        steps: &[
            en("Switch on Walls shine at each other in the flow, with heat."),
            en("Click Shining Wall, click the faces, type the part and click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces: walls the fluid touches; all others keep the part typed in the flow."),
            en("Part of a black body's light: 0.9 for paint, plastics and oxide, 0.1 for bright metal, 0 for a mirror to all sides."),
            en("Of the sun: the same part, or one of its own. White paint takes up little of the sun and sends out much; bare metal the other way round."),
        ],
        creates: en("Shining Wall.n below Loads of the flow, one undo step."),
        shortcuts: NONE,
        tips: en("Light is thrown back evenly to all sides, not as by a mirror. A wall that slips is one: the plane the flow is mirrored at."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, SHINING_WALL)); kangal_analysis::flow (Does::Shines)", LOAD_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_bladed_disc",
        summary: en("Puts a propeller, a fan or a rotor into a flow without drawing its blades: a disc that pushes and turns the fluid as its blades would."),
        when: en("When you want to know what a wheel does to the flow around it, and what thrust and torque it has there, but not the flow at each blade."),
        steps: &[
            en("Draw a flat round body where the blades turn, as wide as the wheel."),
            en("Click Bladed Disc, click a face of that body and choose the way it blows."),
            en("Type the speed, the number of blades and the table of a blade. Click OK."),
        ],
        inputs: &[
            CASE,
            en("Blade: radius and chord in mm and the angle to the plane it turns in, in degrees, from the hub to the tip, two rows or more. Its values run straight between the rows."),
            en("Turns: always a positive number; the choice below says which way round, seen along the way it blows. The blades are set for that way."),
            en("Turn the blades until it pushes: all blades are turned by the same angle until the thrust you type is reached; the notes tell the angle."),
            en("The section of the blade: lift for each degree (a thin one has 0.11, blades of small fans less), the angle without lift, the largest lift, and the drag. They are guesses until you have data of your blade."),
            en("Less load at the tips: the fluid goes round the end of a blade, so the last part of it pushes less. Switch it off for a wheel in a close housing."),
        ],
        creates: en("Bladed Disc.n below Loads of the flow, one undo step. Its body is no wall in this flow."),
        shortcuts: NONE,
        tips: en("Make the body three cells thick or more. The notes tell thrust, torque, power, how much of the disc is loaded beyond the largest lift, and around a part what the same wheel would do alone in the stream. The push is a mean over the turn: no wake of single blades and no swing as they pass. Not on a section, with a gas that is pressed together, or with parts that move."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, BLADED_DISC)); engines::flow::wheels -> kangal_flow::BladedDisc", DISC_FILES, "Study::loads (Load::Form), Item::rows"),
    },
    ToolHelp {
        id: "ana_moved_part",
        summary: en("Lets a part move through a flow: over time as you say, as a valve that closes, a piston or a wheel; or as the flow pushes it against its weight and a spring."),
        when: en("When the push on a part, the torque of a flap or the surge of pressure depends on how fast it moves. Where a check valve or a float stands, too. A wheel that turns in a round housing is a Flow Zone, which costs far less."),
        steps: &[
            en("Draw the part as a body of its own, where it stands at time 0, and switch on Follow it over time in the flow. A part the flow pushes can also look for its place in a steady flow."),
            en("Click Moved Part and click a face of each part that moves so."),
            en("Choose whether it shifts along an axis or turns, and what moves it. Click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces: any face stands for its whole part."),
            en("It shifts along X, Y or Z, or turns about the axis of its faces or about X, Y or Z through a point."),
            en("Table: time in s and how far it is then from where it is drawn, in mm or degrees. Between two rows it runs smoothly and never beyond them; before the first and after the last it rests."),
            en("Swings: so far to both sides, so often a second."),
            en("At a steady speed: on and on. For a wheel type its blades: the notes tell the mean over the last turn and what swings once, twice and three times as often as a blade passes. Take 60 steps for each blade that passes and two turns or more."),
            en("As the flow pushes it: its mass from the material of the part or typed, the way its weight pulls, a spring with the place where it is loose, a damping, and two stops measured from where it is drawn. What the fluid it pushes aside weighs is taken off. Free in all ways: without spring and stops."),
            en("Comes back with: 0 stays at the stop, 1 comes back as fast as it hit."),
            en("Its faces shut a narrow gap: as soon as the faces you clicked come nearer to another part than this, nothing passes any more; the gap opens again at one and a half times that. Click the faces that seal."),
        ],
        creates: en("Moved Part.n below Loads of the flow, one undo step."),
        shortcuts: NONE,
        tips: en("In one step it should run through no more than one cell; the notes say when it does, and how much volume got lost where cells opened and closed. They also give the largest push and moment and the work; the force over time is that on the moved parts. In a steady flow a part between two stops is looked for in five places and then where its forces balance; the notes list them. Without shutting its gap, one narrower than a cell is open or closed by chance: half a cell is a good width. A thin film in a shut gap is not computed. An inlet with a fixed amount cannot be shut off: use Openings with a pressure on both ends of a valve. Not with heat, a fuel, a gas that is pressed together, zones or grains. Flow and Structure bends parts."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, MOVED_PART)); engines::flow::moved -> kangal_analysis::flow_structure::moving", MOVED_FILES, "Study::loads (Load::Form), Item::rows"),
    },
    ToolHelp {
        id: "ana_spray_nozzle",
        summary: en("Lets the grains or drops of a flow come out of the middle of a small face as a cone, a hollow cone or a fan."),
        when: en("For spray cooling, scrubbers, humidifiers, painting, blasting, and dust that is blown in at one place."),
        steps: &[
            en("Switch on Follow small grains in the flow, type their size and density, and say below Tell what they do whether they are drops."),
            en("Draw the end of the nozzle as a small flat face that the fluid touches."),
            en("Click Spray Nozzle, click that face, type the angle, the speed and the amount, and click OK."),
        ],
        inputs: &[
            CASE,
            en("Face: flat; the spray sets out from its middle, square to it, into the fluid."),
            en("Shape and the angle from side to side: 0 to a few degrees is a jet. A fan can be turned about its way."),
            en("Diameter of the hole, speed, kg/s and temperature of what comes out."),
        ],
        creates: en("Spray Nozzle.n below Loads of the flow, one undo step. With several, the grains followed are shared out by their amounts."),
        shortcuts: NONE,
        tips: en("With a nozzle no grains come in with the fluid. The size of the drops is that typed in the flow, for example from the data sheet of the nozzle: how a sheet of liquid falls into drops is not computed. Several flows of air through the nozzle itself need an Inlet beside it."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, SPRAY_NOZZLE)); engines::flow::grains -> kangal_analysis::flow::Jet", SPRAY_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_ice_heater",
        summary: en("Warms faces of a body in a cloud from inside, against ice."),
        when: en("To find the heat that keeps a leading edge, a probe or a lens free of ice, or what a given heat does."),
        steps: &[
            en("In Flow around a Part switch on It carries a cloud that leaves ice."),
            en("Click Heater against Ice, click the faces that are heated, say at what they are kept or how much heat they get, and click OK."),
            en("Click Compute. Results tells the heat and the coldest place of these faces; the picture Ice shows what freezes behind them."),
        ],
        inputs: &[
            CASE,
            en("Faces: of two heaters that name the same face the later one holds."),
            en("Kept at a temperature: above freezing, up to 50 \u{b0}C. The heat that takes is told; a few degrees keep the water running, far more dry it on the spot."),
            en("Heat from inside, in W/m\u{b2}: the temperature of the wall is told. With too little of it ice grows on the heated faces too."),
        ],
        creates: en("Heater against Ice.n below Loads of the flow, one undo step."),
        shortcuts: NONE,
        tips: en("Water that runs off the heated faces freezes behind them, the usual fault: look at the picture there. Heat does not spread in the skin. The numbers are for the design desk and show no aircraft or machine fit for ice."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, ICE_HEATER)); engines::flow::ice -> kangal_analysis::flow::Icing", ICE_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_grain_wall",
        summary: en("Says what some walls of a flow do with the grains that hit them: keep them or throw them back."),
        when: en("For a sticky or wet wall that catches dust among bare ones, a rubber lining, or a trap where grains bounce until they fall in."),
        steps: &[
            en("Switch on Follow small grains in the flow and say what walls do as a rule."),
            en("Click Wall for Grains, click the faces that do otherwise, choose what they do and click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces: the walls it holds for. Of two that name the same face the later one holds."),
            en("Stay; bounce with the parts of the speed kept square to the wall and along it, from 0 to 1; or bounce as sand does on metal, which loses most when it hits head on. Neither the parts nor the numbers for metal are confirmed for your grains: vary them."),
            en("Wet it: drops join a film that runs along the wall by its weight and the pull of the gas. From the Weber number typed on a drop splashes, and the part typed comes back."),
        ],
        creates: en("Wall for Grains.n below Loads of the flow, one undo step."),
        shortcuts: NONE,
        tips: en("A grain that comes back too slowly to leave the wall slides along it without friction and stays where it stops. Fine dust below some 10 \u{b5}m mostly stays where it hits; hard grains above 50 \u{b5}m mostly bounce."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, GRAIN_WALL)); engines::flow::grains -> kangal_analysis::flow::Grains", GRAIN_FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_flow_zone",
        summary: en("Makes of a body a filter, a fan, a heater or the surroundings of a rotor: the fluid passes through it."),
        when: en("Where the fine inside of a part would take too many cells, and for wheels that turn."),
        steps: &[
            en("Draw a body where the filter or fan is, or around the wheel."),
            en("Click Flow Zone, click a face of that body, choose what it is, type its values and click OK."),
        ],
        inputs: &[
            CASE,
            en("Filter or packing: the loss for each metre of it as a\u{b7}v + b\u{b7}v\u{b2}, from its data sheet; the same in all directions."),
            en("Fan: how much it raises the pressure, and the way it blows. The body should be a disc or box square to that way."),
            en("Around a rotor: turns per minute about the axis of the body's round face. With several positions of the wheel the steady flow is computed once for each, spread from one blade to the next, and the notes tell mean and range of pressure rise, torque and side push: for a wheel in a scroll. The wheel must then be a body of its own. All walls that lie whole inside turn with it; a Wall with zeros stands still."),
            en("Heater: the heat it makes, W; counts when heat is computed."),
            en("Bed of grains: their size and the empty part; the loss follows from both and from the fluid. Grains thrown in leave about 40 % empty."),
            en("Plate with holes: the open part of its area, 2 to 95 %, for sharp holes in a thin plate. The body may be thicker than the plate: the whole loss is spread over it. The speed along the plate stays as it is."),
            en("Honeycomb: the loss along its passages as of a filter, and how many times as much across them."),
            en("Fan by its curve: the pressure when nothing passes and the flow when nothing holds it back; between them a parabola. The flow finds the point where the fan and the way agree. At other turns both change with them."),
        ],
        creates: en("Flow Zone.n below Loads of the flow, one undo step. Its body is no wall in this flow."),
        shortcuts: NONE,
        tips: en("Let a filter or fan reach a little into the wall around it, else fluid slips past its rim. Keep the zone of a rotor clear of walls that stand still. With one position the wheel is looked at as it is drawn."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Zone)), rows in flow_zone_values; engines::flow::zones", LOAD_FILES, "Study::loads (Load::Zone)"),
    },
];
