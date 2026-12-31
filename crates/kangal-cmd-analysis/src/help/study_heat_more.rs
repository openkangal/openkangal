// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: heat that follows a temperature, a pressing or the way of a
//! fluid, and layers that are not drawn (docs/design/heat.md, "Regulated
//! heat", "Thin layers", "Streams in channels").

use super::analysis::dev;
use super::study_heat::{CASE, FACES};
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/heat_walls/regulated.rs",
    "crates/kangal-model/src/analysis/forms/heat_walls/more.rs",
    "crates/kangal-cmd-analysis/src/engines/heat_more.rs",
    "crates/kangal-cmd-analysis/src/engines/heat_said.rs",
    "crates/kangal-heat/src/switch.rs",
    "crates/kangal-heat/src/regulate.rs",
    "crates/kangal-heat/src/over_time/events.rs",
    "crates/kangal-heat/src/coat.rs",
    "crates/kangal-heat/src/stream.rs",
];

const ROWS: &str = "Study::loads (Load::Form), Item::rows";

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_regulated_heat",
        summary: en("Heats or cools by a temperature it feels: a thermostat, a regulator or power that is cut back."),
        when: en("For heaters with a thermostat, fans that start when it gets warm, chips and motors whose power is cut back, and heat that grows or falls with the temperature of the part."),
        steps: &[
            en("Click Regulated Heat; click a face of each body it heats, or the faces it acts through."),
            en("Say how it acts and how much, how it is regulated and what it feels, and click OK."),
            en("Compute: the solution says how often it switched, or which part of it acts."),
        ],
        inputs: &[
            CASE,
            en("It acts as: heat inside the bodies of the faces, without faces in all; heat through the faces; or a film on them, as of a fan. Negative heat is taken out."),
            en("On and off: on at the lower limit, off at the upper one, between them as it was; what cools does it the other way round."),
            en("Less and less: nothing acts at the temperature given, all of it so many K away."),
            en("By a table: the part that acts at each temperature, 1 for all of it; straight between the rows, the ends stay."),
            en("It feels: the warmest place, the mean of its faces, a place typed, which must lie in a body, or each place itself, for heat made inside bodies by a band or a table."),
            en("The sensor lags behind, It switches later: both let the temperature swing past the limits."),
        ],
        creates: en("Regulated Heat.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("On and off have no steady state: Steady Heat gives the share of the time it is on and the temperatures between the swings; Heat over Time shows the swings, each switching at its own moment whatever the steps. A place right beside the heater switches far more often than one where a real sensor sits. Heat that grows faster with the temperature than the part can lose it runs up to the end of its table, and the solution says so."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, REGULATED_HEAT)); engines::heat_more -> kangal_heat::Switch", FILES, ROWS),
    },
    ToolHelp {
        id: "ana_rubbing_faces",
        summary: en("Makes the heat of faces that rub, from pressing, speed and friction."),
        when: en("For brakes, clutches, plain guides and seals, when you know how hard they are pressed and how fast they slide but not the heat."),
        steps: &[
            en("Connect the two bodies so that heat passes between the faces."),
            en("Click Rubbing Faces and the faces of one side of the connection."),
            en("Type the friction number, the pressing and the sliding speed, and click OK."),
        ],
        inputs: &[
            CASE,
            en("Faces of one side of a connection that passes heat; one friction heat for each connection."),
            en("Follows a schedule: a table of time, pressing and speed, as of a braking. Straight between two rows, two rows at one time are a jump. A Steady Heat study uses the last row."),
        ],
        creates: en("Rubbing Faces.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The heat is even over the common area. On a disc the outside slides faster than the inside: split its face into rings and give each its speed. When you know the heat itself, use Friction Heat."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, RUBBING_FACES)); engines::heat_more -> kangal_heat::Rubbing::PerArea", FILES, ROWS),
    },
    ToolHelp {
        id: "ana_film_by_temperature",
        summary: en("Cools or warms faces with a film that depends on how warm the wall is."),
        when: en("For boiling, quenching and sprays, or any film you have as a table over the temperature of the wall."),
        steps: &[
            en("Click Film by Temperature and the faces."),
            en("Type the temperature of the fluid, type or paste the table, and click OK."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Table: the temperature of the wall in K and the film at it. Straight between the rows; beyond them the ends stay."),
        ],
        creates: en("Film by Temperature.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("A film is told against one temperature of the fluid: take the one the table was measured with. A film that falls steeply with the temperature, as where boiling breaks down, can have two states; the study finds one of them."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, FILM_BY_TEMPERATURE)); engines::heat_more -> kangal_heat::Coefficient::OverTemperature", FILES, ROWS),
    },
    ToolHelp {
        id: "ana_channel_stream",
        summary: en("Lets a fluid flow through a straight channel and grow warmer on its way, without a flow case."),
        when: en("For cooling bores in moulds, plates and housings, when the fluid leaves noticeably warmer than it enters."),
        steps: &[
            en("Click Channel Stream and the faces of the bore."),
            en("Type the flow, the temperature it enters with, the direction and the diameter, choose the fluid, and click OK."),
            en("Compute: the solution says how warm it leaves."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("The film: from the flow in a round bore, or the one you know."),
            en("Fluid: air at a pressure, water from 0 to 100 \u{b0}C, or your own values; taken at the temperature it enters with."),
        ],
        creates: en("Channel Stream.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("What the walls give is just what the fluid takes up. The way is straight: for a bent channel make one stream for each straight piece and type the temperature the last one leaves with. Branches belong into a Flow Network."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, CHANNEL_STREAM)); engines::heat_more -> kangal_heat::Stream", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_wall_layers",
        summary: en("Puts thin layers on faces without drawing or meshing them."),
        when: en("For paint, scale, plating, linings and insulation that are too thin for elements of their own."),
        steps: &[
            en("Click Wall Layers and the faces."),
            en("Type or paste the layers, one row each from the body outwards, and click OK."),
            en("Put Convection, Radiation or other loads on the same faces: they act on the outside of the layers."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("Table: thickness, conductivity, density and heat capacity. With 0 for the last two a layer stores no heat; only Heat over Time asks for them."),
            en("The layers conduct along themselves: off, heat only crosses them."),
        ],
        creates: en("Wall Layers.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("Exact for an even wall. Draw the layer where heat enters on a spot smaller than three times its thickness, or changes faster than it can pass through. A load must stand on layered faces only or on bare ones only. What lies between two bodies is said in their connection."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, WALL_LAYERS)); engines::heat_more -> kangal_heat::Coat", FILES, ROWS),
    },
    ToolHelp {
        id: "ana_seebeck_values",
        summary: en("Makes bodies the legs of a cooler or a generator by current: the current carries heat along, and warmth on one side gives a voltage."),
        when: en("For coolers and generators of thermoelectric legs, and for thermocouples."),
        steps: &[
            en("Draw the legs, their metal strips and the plates, and give each its material with conductivity and electrical resistivity."),
            en("Click Seebeck Values, one face of each leg of one kind, and type its value; do the same for the legs of the other kind, with the other sign."),
            en("Add Electric Current and Voltage at the ends of the chain, what holds the two sides at their temperatures, and compute."),
        ],
        inputs: &[
            CASE,
            en("Faces: one face stands for its whole body."),
            en("The value in \u{b5}V/K at 0 \u{b0}C, above 0 for p type and below 0 for n type, and how it changes with the temperature in \u{b0}C and its square."),
        ],
        creates: en("Seebeck Values.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("The heat a cooler takes up is that through the load on its cold side. The heat of the current in the results is voltage times current, below 0 for a generator; voltage over current is then no resistance alone. Metal strips and solder cost a cooler a tenth or more of its cooling, so draw them. With more current than the best the cold side gets warmer again."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, SEEBECK_VALUES)); engines::heat_current -> kangal_heat::electric::Circuit::seebeck", &["crates/kangal-model/src/analysis/forms/heat_walls/seebeck.rs", "crates/kangal-cmd-analysis/src/engines/heat_current.rs", "crates/kangal-heat/src/electric/warm_side.rs", "crates/kangal-heat/src/mixed.rs"], "Study::loads (Load::Form)"),
    },
];
