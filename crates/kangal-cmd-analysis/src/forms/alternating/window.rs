// SPDX-License-Identifier: AGPL-3.0-or-later
//! Alternating Field study in the window: its commands, words and icons.

use super::AlternatingEngine;
use crate::analysis::ALTERNATING;
use crate::engines::Engine;
use crate::forms::magnetic::CIRCUIT;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &ALTERNATING,
    engine: Engine::Own(&AlternatingEngine),
    entries: None,
    create: |_| study(&ALTERNATING),
    loads: &[
        |_| load(ALTERNATING.loads[0]),
        |_| load(ALTERNATING.loads[1]),
        |_| load(ALTERNATING.loads[2]),
        |_| load(ALTERNATING.loads[3]),
        |_| load(ALTERNATING.loads[4]),
        |_| load(ALTERNATING.loads[5]),
        |_| load(ALTERNATING.loads[6]),
    ],
    group: "tb_ana_alternating",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_alternating", CASE),
        ("ana_alternating_coil", COIL),
        ("ana_alternating_in", CURRENT_IN),
        ("ana_alternating_out", CURRENT_OUT),
        ("ana_no_eddy", STILL),
        ("ana_circuit", CIRCUIT),
        ("ana_skin_rule", BY_SKIN),
        ("ana_metal_coat", COAT),
    ],
};

const WAVE: [(f32, f32); 9] = [
    (0.08, 0.3),
    (0.15, 0.16),
    (0.24, 0.1),
    (0.34, 0.16),
    (0.5, 0.3),
    (0.66, 0.44),
    (0.76, 0.5),
    (0.85, 0.44),
    (0.92, 0.3),
];

/// A swing above a plate with the ring it drives.
const CASE: &[Stroke] = &[
    Stroke::Line(Accent, &WAVE),
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.92),
            (0.24, 0.6),
            (0.94, 0.6),
            (0.76, 0.92),
            (0.06, 0.92),
        ],
    ),
    Stroke::Circle(Accent, (0.5, 0.76), 0.1),
];

/// Turns under a swing.
const COIL: &[Stroke] = &[
    Stroke::Line(Accent, &WAVE),
    Stroke::Line(Plain, &[(0.2, 0.9), (0.3, 0.58), (0.4, 0.9)]),
    Stroke::Line(Plain, &[(0.4, 0.9), (0.5, 0.58), (0.6, 0.9)]),
    Stroke::Line(Plain, &[(0.6, 0.9), (0.7, 0.58), (0.8, 0.9)]),
];

/// An arrow into the end of a bar, and out of it, under a swing.
const CURRENT_IN: &[Stroke] = &[
    Stroke::Line(Accent, &WAVE),
    Stroke::Line(Plain, &[(0.92, 0.6), (0.5, 0.6), (0.5, 0.92), (0.92, 0.92)]),
    Stroke::Arrow(Plain, (0.08, 0.76), (0.46, 0.76)),
];
const CURRENT_OUT: &[Stroke] = &[
    Stroke::Line(Accent, &WAVE),
    Stroke::Line(Plain, &[(0.08, 0.6), (0.5, 0.6), (0.5, 0.92), (0.08, 0.92)]),
    Stroke::Arrow(Plain, (0.54, 0.76), (0.92, 0.76)),
];

/// A bar with the current along its rim alone.
const BY_SKIN: &[Stroke] = &[
    Stroke::Circle(Accent, (0.5, 0.5), 0.4),
    Stroke::Circle(Accent, (0.5, 0.5), 0.34),
    Stroke::Line(Plain, &[(0.36, 0.36), (0.64, 0.64)]),
    Stroke::Line(Plain, &[(0.64, 0.36), (0.36, 0.64)]),
];

/// A thin layer on a block.
const COAT: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.14, 0.42),
            (0.86, 0.42),
            (0.86, 0.86),
            (0.14, 0.86),
            (0.14, 0.42),
        ],
    ),
    Stroke::Line(Accent, &[(0.14, 0.3), (0.86, 0.3)]),
    Stroke::Line(Accent, &[(0.14, 0.24), (0.86, 0.24)]),
];

/// A stack of sheets.
const STILL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.2), (0.86, 0.2)]),
    Stroke::Line(Accent, &[(0.14, 0.35), (0.86, 0.35)]),
    Stroke::Line(Plain, &[(0.14, 0.5), (0.86, 0.5)]),
    Stroke::Line(Accent, &[(0.14, 0.65), (0.86, 0.65)]),
    Stroke::Line(Plain, &[(0.14, 0.8), (0.86, 0.8)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_alternating", "Alternating Field", ""),
    (
        "prompt_ana_case_alternating",
        "Type the frequency, say what is around the bodies, then OK",
        "",
    ),
    (
        "map_ask_alternating",
        "What do alternating currents drive in metal, and how much heat do they make?",
        "",
    ),
    ("tb_ana_alternating", "Alternating field", ""),
    ("ana_alternating_coil", "Alternating Coil", ""),
    ("ana_alternating_in", "Alternating Current In", ""),
    ("ana_alternating_out", "Alternating Current Out", ""),
    ("ana_no_eddy", "No Eddy Currents", ""),
    ("ana_circuit", "Circuit", ""),
    ("ana_skin_rule", "Metal by Its Skin", ""),
    ("ana_metal_coat", "Thin Metal Coat", ""),
    ("f_ana_circuit_effective", "Voltage, effective value", ""),
    (
        "f_ana_circuit_inductance",
        "Coil outside of the drawing",
        "",
    ),
    (
        "f_ana_circuit_capacitance",
        "Capacitor in a row (0: none)",
        "",
    ),
    (
        "f_ana_coat_conductivity",
        "Conductivity, MS/m (copper 58, aluminium 36)",
        "",
    ),
    ("f_ana_alternating_shape", "Shape over time", ""),
    ("ana_shape_sine", "a sine", ""),
    (
        "ana_shape_square",
        "switched: a square with slanted edges",
        "",
    ),
    (
        "f_ana_alternating_edge",
        "Part of the period one edge takes",
        "",
    ),
    ("f_ana_circuit_table", "Circuits", ""),
    ("ana_col_circuit", "Circuit", ""),
    ("ana_col_source_power", "Power of the source", ""),
    ("ana_col_power_factor", "Power factor", ""),
    ("ana_col_swings_at", "Swings by itself at", ""),
    ("f_ana_waves_table", "Waves of the square", ""),
    ("ana_col_wave_from", "From", ""),
    ("ana_col_wave_to", "To", ""),
    (
        "ana_missing_alternating",
        "an Alternating Coil or an Alternating Current In",
        "",
    ),
    (
        "err_ana_no_alternating_case",
        "Add an Alternating Field study first",
        "",
    ),
    ("f_ana_alternating_frequency", "Frequency", ""),
    (
        "f_ana_coil_effective",
        "Current in one turn, effective value",
        "",
    ),
    ("f_ana_current_effective", "Current, effective value", ""),
    ("f_ana_ahead", "Degrees it runs ahead", ""),
    ("f_ana_still_made_of", "Because it is made of", ""),
    ("ana_still_sheets", "thin sheets along the flux", ""),
    (
        "ana_still_nothing",
        "strands or powder: its heat is not computed",
        "",
    ),
    (
        "ana_still_core",
        "ferrite or powder whose loss is known",
        "",
    ),
    (
        "f_ana_core_loss",
        "Its loss at 100 kHz and a peak of 200 mT",
        "",
    ),
    (
        "f_ana_core_of_frequency",
        "It grows with the frequency to the power of",
        "",
    ),
    (
        "f_ana_core_of_flux",
        "It grows with the flux density to the power of",
        "",
    ),
    ("f_ana_coil_wire", "The wire is", ""),
    (
        "ana_coil_wire_thin",
        "so thin that its heat is that of a steady current",
        "",
    ),
    (
        "ana_coil_wire_round",
        "round, and makes more heat at a frequency",
        "",
    ),
    (
        "f_ana_coil_diameter",
        "Diameter of a strand, metal alone",
        "",
    ),
    ("f_ana_coil_strands", "Strands side by side in a turn", ""),
    (
        "f_ana_coil_steady",
        "Steady current beside it, in one turn",
        "",
    ),
    (
        "f_ana_alternating_over",
        "Curves over the frequency too",
        "",
    ),
    ("f_ana_alternating_from", "Curves from", ""),
    ("f_ana_alternating_to", "Curves to", ""),
    (
        "f_ana_alternating_points",
        "Frequencies in between and at the ends",
        "",
    ),
    ("f_ana_over_frequency_table", "Over the frequency", ""),
    (
        "f_ana_resistance_chart",
        "Resistance over the frequency",
        "",
    ),
    (
        "f_ana_inductance_chart",
        "Inductance over the frequency",
        "",
    ),
    ("f_ana_eddy_heat_chart", "Heat over the frequency", ""),
    ("ana_col_loss_of_all", "Heat of all bodies", ""),
    ("f_ana_still_thickness", "Thickness of a sheet", ""),
    ("ana_field_eddy_heat", "Heat in the metal", ""),
    ("ana_alternating_loss", "Heat of the field", ""),
    ("ana_alternating_strongest", "Peak flux density", ""),
    ("ana_alternating_resistance", "Resistance", ""),
    (
        "ana_alternating_ratio",
        "Resistance over that of a steady current",
        "",
    ),
    (
        "ana_alternating_pull",
        "Largest pull on a body, mean over time",
        "",
    ),
    (
        "ana_alternating_skin_ratio",
        "Elements over the depth of the skin",
        "",
    ),
    ("ana_alternating_angle", "Degrees of the swing", ""),
    (
        "f_ana_impedance_over_table",
        "Voltage at one for 1 A in the other, over the frequency",
        "",
    ),
    (
        "f_ana_impedance_table",
        "Voltage at one for 1 A in the other",
        "",
    ),
    ("f_ana_eddy_table", "Heat in the bodies", ""),
    ("f_ana_mean_force_table", "Forces, mean over time", ""),
    ("ana_col_effective", "Effective current", ""),
    ("ana_col_ahead", "Degrees ahead", ""),
    ("ana_col_steady_resistance", "With steady current", ""),
    ("ana_col_reactance", "Reactance", ""),
    ("ana_col_peak_flux", "Peak flux density", ""),
    ("ana_col_skin", "Depth of the skin", ""),
    ("ana_col_skin_elements", "Elements there", ""),
    ("ana_col_skin_ratio", "Elements over the skin", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/alternating.rs",
    "crates/kangal-cmd-analysis/src/forms/alternating/mod.rs",
    "crates/kangal-analysis/src/electro/alternating.rs",
    "crates/kangal-electro/src/magnetic/alternating/wound.rs",
    "crates/kangal-electro/src/magnetic/alternating/mod.rs",
    "crates/kangal-cmd-analysis/src/engines/heat_losses.rs",
];

const CIRCUIT_FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/alternating.rs",
    "crates/kangal-cmd-analysis/src/forms/alternating/mod.rs",
    "crates/kangal-analysis/src/electro/circuits.rs",
    "crates/kangal-analysis/src/electro/faces.rs",
    "crates/kangal-electro/src/magnetic/alternating/circuits.rs",
    "crates/kangal-electro/src/magnetic/alternating/faces.rs",
];

const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";
const KEPT: &str = "Study::loads (Load::Form)";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_alternating",
        summary: en("Adds a case that computes the magnetic field of currents at a frequency, the currents it drives in metal, and their heat."),
        when: en("For induction heating, transformers, shields, bus bars and coils: heat, resistance and inductance at the frequency, and where in the metal the current runs."),
        steps: &[
            en("Give every body a material: a metal needs a resistivity and a B-H curve or a relative permeability (material window, Electricity and Magnetism)."),
            en("Click Alternating Field, type the frequency, and click OK."),
            en("Click Alternating Coil, or Alternating Current In and Alternating Current Out, and pick the faces."),
            en("Click No Eddy Currents and pick a face of every body made of sheets, strands or powder."),
            en("Click Compute. Results shows the field over the swing and the heat, and says whether the elements are small enough."),
            en("To see how warm it gets, add a Steady Heat study and choose this study at Heated by the losses of."),
            en("If the metal gets so warm that its resistance is another one, open this study again and choose the Steady Heat study at Answered by: Compute then runs both in turn until they agree."),
        ],
        inputs: &[
            en("Frequency: of the pictures, the numbers and the heat that goes into a study of heat; the currents are sines."),
            en("Shape over time: a sine; or a square with slanted edges, as switches make it. Then the values typed are the heights of the square, and the heat is the sum of all its waves, computed at some of them and run in between."),
            en("Part of the period one edge takes: 0.02 by default. The steeper the edges, the more waves count; look at the rise time over the period."),
            en("Curves over the frequency too: resistance, inductance and heat at so many frequencies from the first to the last, with even factors between them, each computed anew on the same mesh. The elements must follow the skin at the highest one; the result says from where on they do not."),
            en("Relative permeability around the bodies: 1 for air and vacuum."),
            en("Radius of the room over the bodies': the elements reach so far. Beyond it the field goes on by a formula, so 2 is enough for most parts."),
            en("Room ends flat along X, Y, Z: at the ends of the bodies. Both ends make a slice of something long. Metal that leads from one end to the other carries no current in all unless it has a Current In."),
            en("At the flat ends: the field runs along them where currents cross them; it stands on them where they cut a coil between its turns."),
            en("At the round outside: open, a shield, or a shell of ideal iron."),
            en("Bodies as warm as in: a study of heat. Each body has the values of its material at its mean temperature there; without one all have those of the temperature of the analysis."),
            en("Answered by: a Steady Heat study that takes the losses of this one; its temperatures come back. They agree when these move by less than the limit, measured from the temperature of the analysis. The values of the next round are those that came, a part of the change, or found from the rounds before; Found when needed takes them as they came while that is fast. The notes of the results tell the rounds and how far it still moved."),
            en("Size and order of the elements come from the mesh of the study. Current runs in a skin at the faces: 9 mm deep in copper at 50 Hz, 0.3 mm at 50 kHz, far less in iron."),
            en("Refine until the numbers stand still: computes on finer and finer meshes, smaller where the field is wrong, until impedances, losses, forces and energy change by less than the limit from mesh to mesh, twice running. Meshes at most and nodes at most end it before; the notes then tell what still changes. It is done at the highest frequency of the curves, where the skins are thinnest; all else is computed on the last mesh."),
        ],
        creates: en("Alternating Field.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Currents are effective values; the pictures show the field at each moment of the swing, so their peaks are 1.41 times as high. Only small elements at the heated faces count: set their size there, and make the others large. Magnets, the hysteresis of iron with a B-H curve and the distorted waves of full iron are not computed."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, ALTERNATING); forms::alternating -> kangal_analysis::electro::compute_alternating", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_alternating_coil",
        summary: en("Makes a body a coil with a known alternating current."),
        when: en("In an Alternating Field study, for every winding that goes around in itself, and for a closed solid ring with a known current."),
        steps: &[
            en("Click a flat end face or a round face of the coil."),
            en("Type the effective current of one turn, and the number of turns, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of one body. From a flat face the axis goes out of it, through the middle of the body; a round face gives its own axis, upwards. The current goes around it as the fingers of the right hand when the thumb points along it."),
            en("Current in one turn: the effective value, 0.71 times the peak of the sine."),
            en("Degrees it runs ahead: 0, 120 and 240 for the three coils of a three-phase machine."),
            en("It is made of: wire carries the same current everywhere in the section; in one solid ring it crowds together as the field lets it."),
            en("Turns: only for wire."),
            en("Part of the section that is metal: only for resistance and heat; about 0.6 for round wire. Not asked for when the wire is told: it follows from the turns."),
            en("The wire is: so thin that its heat is that of a steady current; or round, with the diameter of a strand without its coat and the strands side by side in each turn. Then its own field and that of all other turns crowd the current in each strand, which adds heat and resistance."),
            en("Wound the other way round: turns the current of the coil, also that of a Circuit."),
            en("Steady current beside it: 0 by default. With one, as in a choke, the steady field is computed first and the alternating currents are taken as small ones on top of it: iron then answers with the slope of its curve there, which can be far less than its permeability. Iron that remembers answers a little less still. All of the coils count together."),
        ],
        creates: en("Alternating Coil.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Between many layers a wire makes much more heat than alone, also when it is thinner than the skin: without its diameter the result says up to which wire its heat holds. Strands count as twisted, so that all carry the same current; wires thicker than three skins are only estimated. A closed ring without a current of its own needs no load at all: the field drives one in it."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_alternating_in",
        summary: en("Leads an alternating current into solid metal."),
        when: en("In an Alternating Field study, for bus bars, wires and any conductor drawn as it is; it leaves at an Alternating Current Out."),
        steps: &[
            en("Click the faces where the current comes in."),
            en("Type the effective current and click OK."),
            en("Click Alternating Current Out and pick where it leaves."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of a body whose material has a resistivity up to 1 ohm mm. The voltage is the same all over them."),
            en("Current: the effective value of all of it together."),
            en("Degrees it runs ahead: 180 turns the current round."),
        ],
        creates: en("Alternating Current In.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The current runs where the field lets it: at the faces, and towards a conductor whose current goes the other way. If the ends lie inside the room, each current needs one face to come in and one to leave, and the field is that of the piece alone."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_alternating_out",
        summary: en("Says where alternating currents leave solid metal."),
        when: en("Together with Alternating Current In: every current needs a way out."),
        steps: &[en("Click the faces where the currents leave, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of solid metal the currents can reach. The voltage is the same all over them."),
        ],
        creates: en("Alternating Current Out.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("One item can hold the ways out of several conductors."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_no_eddy",
        summary: en("Says that no currents go around in a body as a whole."),
        when: en("In an Alternating Field study, for cores of sheets, for ferrite and powder, and for stranded parts."),
        steps: &[
            en("Click a face of the body."),
            en("Choose what it is made of, type the thickness of a sheet, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body."),
            en("Because it is made of: thin sheets along the flux, whose own currents make heat by a formula; strands or powder, whose heat is not computed; or ferrite or powder with the three numbers of its data sheet."),
            en("Thickness of a sheet: of the metal, without its coat."),
            en("Its loss at 100 kHz and a peak of 200 mT, with the two powers it grows with: read from the curves of the data sheet at the temperature of the core. The powers are the slopes of the curves on their logarithmic paper, near the frequency and the flux density there will be."),
        ],
        creates: en("No Eddy Currents.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The loss of ferrite is that of a sine about 0: a steady field on top of it makes more, and so do other waves. Seen from the coils, the resistance holds no loss of sheets and cores; the heat of the bodies does. The formula for sheets holds for those much thinner than the skin and for flux that runs along them; flux across the sheets makes more. The hysteresis of the iron comes on top: see the losses in the data sheet of the steel."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_circuit",
        summary: en("Joins coils and conductors to a source of voltage: their currents follow from the field."),
        when: en("In an Alternating Field study, when the voltage is known and not the current: coils at the mains, transformers with a load, coils in a row or side by side, and coils with a capacitor."),
        steps: &[
            en("Give each coil its Alternating Coil, or each conductor its Alternating Current In."),
            en("Click Circuit, pick a face of every one in it, type the voltage and click OK."),
            en("Compute. The table Circuits shows current, power and power factor."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: any of the bodies whose currents it gives. Each can be in one circuit; the currents typed there do not count."),
            en("Voltage: the effective value; the height of a square one. 0 for a coil closed over its load, as the second one of a transformer."),
            en("Degrees it runs ahead: of the voltage."),
            en("Coils joined: in a row they all carry one current; side by side each has the same voltage, and the field parts the current among them."),
            en("Resistance, coil and capacitor outside of the drawing: in a row with the source. A capacitor of 0 means that there is none."),
        ],
        creates: en("Circuit.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Whether coils push with or against each other lies in Wound the other way round at the coil. The loss of sheets and cores is not seen by the circuit. Near the frequency at which coil and capacitor swing by themselves the current is held by the resistance alone; the result warns."),
        dev: dev(ON_FACES, CIRCUIT_FILES, KEPT),
    },
    ToolHelp {
        id: "ana_skin_rule",
        summary: en("Lets the faces of thick metal stand for it, with nothing computed inside."),
        when: en("In an Alternating Field study, when the skin is far thinner than the metal: at high frequencies, and in thick bars and housings. Its elements need not follow the skin."),
        steps: &[
            en("Click a face of each body that is thicker than about three skins, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body. It may carry a current that comes and leaves at flat ends of the room, or goes round in a ring, but touch no other metal, and its material needs a permeability, not a B-H curve."),
        ],
        creates: en("Metal by Its Skin.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The result says how many skins thick each body is. Round metal of a few skins is computed as if it were flat: at five skins of radius its resistance comes out a tenth too low."),
        dev: dev(ON_FACES, CIRCUIT_FILES, KEPT),
    },
    ToolHelp {
        id: "ana_metal_coat",
        summary: en("Lays a sheet of metal, too thin to draw, on faces."),
        when: en("In an Alternating Field study, for foils, plated plastics and thin shields: the currents in them and how much of the field they keep out."),
        steps: &[
            en("Click the coated faces, on a body in which no currents go around."),
            en("Type thickness and conductivity, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of plastics or another body without currents. What touches each other hangs together; an open rim carries no current across."),
            en("Thickness of the coat: up to a third of the skin, 3 mm of copper at 50 Hz."),
            en("Conductivity: in MS/m."),
        ],
        creates: en("Thin Metal Coat.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Only for metal that is not magnetic: a thin sheet of steel leads the field too, and has to be drawn. The heat goes into the body below. Where the coat reaches two flat ends of the room, its current closes there."),
        dev: dev(ON_FACES, CIRCUIT_FILES, KEPT),
    },
];
