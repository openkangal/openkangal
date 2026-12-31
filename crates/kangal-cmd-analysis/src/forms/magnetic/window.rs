// SPDX-License-Identifier: AGPL-3.0-or-later
//! Magnetic Field study in the window: its commands, words and icons.

use super::MagneticEngine;
use crate::analysis::MAGNETIC;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &MAGNETIC,
    engine: Engine::Own(&MagneticEngine),
    entries: None,
    create: |_| study(&MAGNETIC),
    loads: &[
        |_| load(MAGNETIC.loads[0]),
        |_| load(MAGNETIC.loads[1]),
        |_| load(MAGNETIC.loads[2]),
        |_| load(MAGNETIC.loads[3]),
        |_| load(MAGNETIC.loads[4]),
        |_| load(MAGNETIC.loads[5]),
        |_| load(MAGNETIC.loads[6]),
        |_| load(MAGNETIC.loads[7]),
        |_| load(MAGNETIC.loads[8]),
    ],
    group: "tb_ana_magnetic",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_magnetic", CASE),
        ("ana_coil", COIL),
        ("ana_current_in", CURRENT_IN),
        ("ana_current_out", CURRENT_OUT),
        ("ana_magnet", MAGNET),
        ("ana_sheet_stack", STACK),
        ("ana_outer_field", OUTER),
        ("ana_steady_circuit", CIRCUIT),
        ("ana_iron_stretch", STRETCH),
        ("ana_stretch_held", HELD),
    ],
};

/// A bar that gets longer to both sides.
const STRETCH: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.3, 0.36), (0.7, 0.36), (0.7, 0.64), (0.3, 0.64)]),
    Stroke::Arrow(Accent, (0.26, 0.5), (0.06, 0.5)),
    Stroke::Arrow(Accent, (0.74, 0.5), (0.94, 0.5)),
];

/// The same between two walls.
const HELD: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.2, 0.36), (0.8, 0.36), (0.8, 0.64), (0.2, 0.64)]),
    Stroke::Line(Accent, &[(0.14, 0.2), (0.14, 0.8)]),
    Stroke::Line(Accent, &[(0.86, 0.2), (0.86, 0.8)]),
];

/// A horseshoe with the field between its ends.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.18, 0.88),
            (0.18, 0.42),
            (0.28, 0.2),
            (0.5, 0.12),
            (0.72, 0.2),
            (0.82, 0.42),
            (0.82, 0.88),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.36, 0.88),
            (0.36, 0.46),
            (0.5, 0.32),
            (0.64, 0.46),
            (0.64, 0.88),
        ],
    ),
    Stroke::Line(Plain, &[(0.18, 0.88), (0.36, 0.88)]),
    Stroke::Line(Plain, &[(0.64, 0.88), (0.82, 0.88)]),
    Stroke::Arrow(Accent, (0.4, 0.7), (0.6, 0.7)),
    Stroke::Arrow(Accent, (0.4, 0.84), (0.6, 0.84)),
];

/// Three turns around an axis.
const COIL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.5), (0.92, 0.5)]),
    Stroke::Line(Accent, &[(0.2, 0.8), (0.32, 0.2), (0.4, 0.8)]),
    Stroke::Line(Accent, &[(0.4, 0.8), (0.52, 0.2), (0.6, 0.8)]),
    Stroke::Line(Accent, &[(0.6, 0.8), (0.72, 0.2), (0.8, 0.8)]),
];

/// An arrow into the end of a bar, and out of it.
const CURRENT_IN: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.92, 0.3), (0.5, 0.3), (0.5, 0.7), (0.92, 0.7)]),
    Stroke::Arrow(Accent, (0.08, 0.5), (0.46, 0.5)),
];
const CURRENT_OUT: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.3), (0.5, 0.3), (0.5, 0.7), (0.08, 0.7)]),
    Stroke::Arrow(Accent, (0.54, 0.5), (0.92, 0.5)),
];

/// A bar of two halves with its direction.
const MAGNET: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.3, 0.88),
            (0.3, 0.3),
            (0.7, 0.3),
            (0.7, 0.88),
            (0.3, 0.88),
        ],
    ),
    Stroke::Line(Plain, &[(0.3, 0.6), (0.7, 0.6)]),
    Stroke::Arrow(Accent, (0.5, 0.8), (0.5, 0.08)),
];

/// Sheets one on the other, with the field along them.
const STACK: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.12, 0.2), (0.88, 0.2)]),
    Stroke::Line(Plain, &[(0.12, 0.36), (0.88, 0.36)]),
    Stroke::Line(Plain, &[(0.12, 0.64), (0.88, 0.64)]),
    Stroke::Line(Plain, &[(0.12, 0.8), (0.88, 0.8)]),
    Stroke::Arrow(Accent, (0.16, 0.5), (0.84, 0.5)),
];

/// A source and a coil in one loop.
pub(in crate::forms) const CIRCUIT: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.24, 0.34), (0.24, 0.14), (0.8, 0.14), (0.8, 0.26)],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.8, 0.26),
            (0.64, 0.34),
            (0.92, 0.46),
            (0.64, 0.56),
            (0.92, 0.66),
            (0.8, 0.74),
        ],
    ),
    Stroke::Line(
        Plain,
        &[(0.8, 0.74), (0.8, 0.86), (0.24, 0.86), (0.24, 0.66)],
    ),
    Stroke::Circle(Plain, (0.24, 0.5), 0.16),
];

/// Even arrows from outside against a body.
const OUTER: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.6, 0.3), (0.9, 0.3), (0.9, 0.7), (0.6, 0.7), (0.6, 0.3)],
    ),
    Stroke::Arrow(Accent, (0.08, 0.2), (0.48, 0.2)),
    Stroke::Arrow(Accent, (0.08, 0.5), (0.48, 0.5)),
    Stroke::Arrow(Accent, (0.08, 0.8), (0.48, 0.8)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_iron_stretch", "Iron Stretch", ""),
    ("ana_stretch_held", "Held against Stretch", ""),
    ("f_ana_stretch_most", "Longer by, in millionths", ""),
    ("f_ana_stretch_full", "At the flux density", ""),
    ("f_ana_stretch_table", "Stretched iron", ""),
    ("ana_col_longer_x", "Longer X", ""),
    ("ana_col_longer_y", "Longer Y", ""),
    ("ana_col_longer_z", "Longer Z", ""),
    ("ana_col_stretch_stress", "Largest stress", ""),
    ("ana_magnetic_stretch", "Largest way by stretch", ""),
    ("ana_case_magnetic", "Magnetic Field", ""),
    (
        "prompt_ana_case_magnetic",
        "Say what is around the bodies and where the room ends, then OK",
        "",
    ),
    (
        "map_ask_magnetic",
        "How strong is the magnetic field, what does it pull, and what is the inductance?",
        "",
    ),
    ("tb_ana_magnetic", "Magnetic field", ""),
    ("ana_coil", "Coil", ""),
    ("ana_current_in", "Current In", ""),
    ("ana_current_out", "Current Out", ""),
    ("ana_magnet", "Magnet", ""),
    (
        "ana_missing_coil",
        "a Coil, a Current In, a Magnet or a Field from Outside",
        "",
    ),
    (
        "err_ana_no_magnetic_case",
        "Add a Magnetic Field study first",
        "",
    ),
    ("ana_steady_circuit", "Steady Circuit", ""),
    ("f_ana_circuit_voltage", "Voltage", ""),
    ("f_ana_circuit_joined", "Coils joined", ""),
    ("ana_circuit_row", "in a row", ""),
    ("ana_circuit_beside", "side by side", ""),
    (
        "f_ana_circuit_resistance",
        "Resistance outside of the drawing",
        "",
    ),
    ("f_ana_coil_turned", "Wound the other way round", ""),
    ("f_ana_coil_current", "Current in one turn", ""),
    ("f_ana_coil_turns", "Turns", ""),
    ("f_ana_coil_way", "It is made of", ""),
    ("ana_coil_wound", "wire: the same everywhere", ""),
    ("ana_coil_solid", "one solid ring", ""),
    ("f_ana_coil_filled", "Part of the section that is metal", ""),
    ("f_ana_current", "Current", ""),
    ("f_ana_magnet_way", "Magnetised", ""),
    ("ana_magnet_out_of_face", "out of the picked face", ""),
    ("ana_magnet_x", "along +X", ""),
    ("ana_magnet_y", "along +Y", ""),
    ("ana_magnet_z", "along +Z", ""),
    ("ana_magnet_minus_x", "along -X", ""),
    ("ana_magnet_minus_y", "along -Y", ""),
    ("ana_magnet_minus_z", "along -Z", ""),
    (
        "ana_magnet_from_axis",
        "away from the axis of the picked round face",
        "",
    ),
    ("ana_magnet_to_axis", "towards that axis", ""),
    (
        "f_ana_magnet_remanence",
        "Remanence (0: that of the material)",
        "",
    ),
    (
        "f_ana_room_permeability",
        "Relative permeability around the bodies",
        "",
    ),
    (
        "ana_flux_along",
        "the field runs along them: currents may cross them",
        "",
    ),
    (
        "ana_flux_across",
        "the field stands on them: a plane through the turns of a coil",
        "",
    ),
    ("ana_room_shielded", "a shield no field passes", ""),
    ("ana_room_iron", "a shell of ideal iron", ""),
    ("ana_field_flux", "Magnetic flux density", ""),
    ("ana_field_magnetic", "Magnetic field", ""),
    ("ana_field_current", "Current density", ""),
    ("ana_magnetic_strongest", "Strongest flux density", ""),
    ("ana_magnetic_inductance", "Inductance", ""),
    ("ana_magnetic_pull", "Largest pull on a body", ""),
    ("ana_magnetic_loss", "Heat of the currents", ""),
    ("ana_magnetic_energy", "Energy of the magnetic field", ""),
    (
        "ana_magnetic_coercivity_used",
        "Coercivity used by the field against the magnets",
        "",
    ),
    ("ana_sheet_stack", "Stack of Sheets", ""),
    ("f_ana_stack_filled", "Part of the height that is steel", ""),
    ("f_ana_stack_grain", "Grain of the steel", ""),
    ("ana_stack_no_grain", "none: alike in every direction", ""),
    ("ana_stack_grain_x", "along X", ""),
    ("ana_stack_grain_y", "along Y", ""),
    ("ana_stack_grain_z", "along Z", ""),
    ("ana_stack_grain_typed", "along a typed direction", ""),
    ("f_ana_stack_along_x", "Grain, X", ""),
    ("f_ana_stack_along_y", "Grain, Y", ""),
    ("f_ana_stack_along_z", "Grain, Z", ""),
    ("ana_outer_field", "Field from Outside", ""),
    ("f_ana_outer_x", "Flux density, X", ""),
    ("f_ana_outer_y", "Flux density, Y", ""),
    ("f_ana_outer_z", "Flux density, Z", ""),
    (
        "f_ana_magnets_knee",
        "Width of the knee of magnets, part of the coercivity",
        "",
    ),
    ("f_ana_magnets_before", "Magnets were used before", ""),
    ("f_ana_magnets_before_at", "Temperature they had then", ""),
    (
        "f_ana_magnets_before_times",
        "Currents then, times those of now",
        "",
    ),
    (
        "ana_field_remanence_left",
        "Remanence left, part of the whole",
        "",
    ),
    (
        "ana_magnetic_remanence_left",
        "Least remanence left in a magnet",
        "",
    ),
    (
        "ana_magnetic_shielding",
        "Field outside over the mean field inside",
        "",
    ),
    ("f_ana_magnet_table", "What the magnets have left", ""),
    ("ana_col_left_mean", "Remanence left, mean", ""),
    ("ana_col_left_lowest", "Remanence left, least", ""),
    ("ana_col_beyond_knee", "Volume beyond the knee", ""),
    ("f_ana_winding_table", "Coils and conductors", ""),
    ("f_ana_inductance_table", "Inductances", ""),
    ("f_ana_flux_table", "Fields in the bodies", ""),
    ("ana_col_winding", "Coil or conductor", ""),
    ("ana_col_current", "Current", ""),
    ("ana_col_turns", "Turns", ""),
    ("ana_col_linkage", "Flux through all turns", ""),
    ("ana_col_resistance", "Resistance", ""),
    ("ana_col_loss", "Heat", ""),
    ("ana_col_inductance", "Inductance", ""),
    ("ana_col_coupling", "Coupling", ""),
    ("ana_col_flux", "Strongest flux density", ""),
    ("ana_col_field", "Strongest field", ""),
    ("ana_col_against", "Field against the magnet", ""),
    ("ana_col_coercivity_used", "Coercivity used", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/magnetic.rs",
    "crates/kangal-cmd-analysis/src/forms/magnetic/mod.rs",
    "crates/kangal-analysis/src/electro/magnetic.rs",
    "crates/kangal-electro/src/magnetic/mod.rs",
    "crates/kangal-volmesh/src/space/mod.rs",
];

const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";
const KEPT: &str = "Study::loads (Load::Form)";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_magnetic",
        summary: en("Adds a case that computes the magnetic field of steady currents and permanent magnets, in the bodies and in the room around them."),
        when: en("For coils, electromagnets, magnets and holders, bus bars and actuators at rest: flux density, pull, torque and inductance."),
        steps: &[
            en("Give every body a material: soft iron needs a B-H curve, a magnet a remanence, other metals a relative permeability (material window, Magnetism)."),
            en("Click Magnetic Field, say what is around the bodies, and click OK."),
            en("Click Coil, Current In and Current Out, or Magnet, and pick the faces."),
            en("Click Compute. Results shows the flux density, the field and the current density on the skins, and the tables."),
        ],
        inputs: &[
            en("Relative permeability around the bodies: 1 for air and vacuum."),
            en("Radius of the room over the bodies': the elements reach so far. Beyond it the field goes on by a formula, so 2 is enough for most parts."),
            en("Room ends flat along X, Y, Z: at the ends of the bodies. One end makes a plane of symmetry; both make a slice of something long."),
            en("At the flat ends: the field runs along them where currents cross them, for example a slice of a cable; it stands on them where they cut a coil between its turns or a magnet across its direction."),
            en("At the round outside: open, a shield, or a shell of ideal iron."),
            en("Width of the knee of magnets: over how much field, as a part of the coercivity, a magnet goes from full strength to none. 0.025 fits sintered magnets; bonded and cast ones bend earlier. AlNiCo cannot be described this way."),
            en("Magnets were used before: computes first what they went through, at the temperature they had then and, if you like, with other currents (3 for three times those of now, -1 for the other way), then the state you ask for with what is left of them."),
            en("Size and order of the elements come from the mesh of the study."),
            en("Refine until the numbers stand still: computes on finer and finer meshes, smaller where the field is wrong, until inductances, linkages, forces and energy change by less than the limit from mesh to mesh, twice running. Meshes at most and nodes at most end it before; the notes then tell what still changes. Not with a current that ends inside the room."),
        ],
        creates: en("Magnetic Field.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Plastics, glass and the like count as empty space. Between two parts of iron the gap decides: give the faces beside it small elements. Forces and energies of a cut model are those of the part that is there. Inductances hold for small changes at the currents there are; without iron with a curve they hold for all."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, MAGNETIC); forms::magnetic -> kangal_analysis::electro::compute_magnetic", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_coil",
        summary: en("Makes a body a coil with a known current."),
        when: en("In a Magnetic Field study, for every winding that goes around in itself, drawn as one body without its wires."),
        steps: &[
            en("Click a flat end face or a round face of the coil."),
            en("Type the current of one turn and the number of turns, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of one body. From a flat face the axis goes out of it, through the middle of the body; a round face gives its own axis, upwards. The current goes around it as the fingers of the right hand when the thumb points along it, so inside the coil the field points along the axis."),
            en("Current in one turn: below 0 it goes the other way."),
            en("Turns: 1 for a solid ring."),
            en("It is made of: wire carries the same current everywhere in the section; a solid ring more where the way is short."),
            en("Wound the other way round: turns the current of the coil, also that of a Steady Circuit."),
            en("Part of the section that is metal: only for resistance and heat; about 0.6 for round wire."),
        ],
        creates: en("Coil.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The body has to be a closed ring around the axis. For half a coil at a plane of symmetry use Current In and Current Out on the cut faces."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_current_in",
        summary: en("Leads a current into solid metal."),
        when: en("For bus bars, wires and any conductor drawn as it is; it leaves at a Current Out."),
        steps: &[
            en("Click the faces where the current comes in."),
            en("Type the current and click OK."),
            en("Click Current Out and pick where it leaves."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of a body whose material has a resistivity up to 1 ohm mm."),
            en("Current: all of it together, not for each face; below 0 it flows the other way."),
        ],
        creates: en("Current In.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The current spreads as the resistance wants, also into metal that touches. If the ends lie inside the room, the field is that of the piece alone, without the wires that lead to it."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_current_out",
        summary: en("Says where the currents leave solid metal."),
        when: en("Together with Current In: every current needs a way out."),
        steps: &[en("Click the faces where the currents leave, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of solid metal the currents can reach. All of them have the same voltage."),
        ],
        creates: en("Current Out.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The currents of several Current In can share one way out: each takes the way of least resistance."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_magnet",
        summary: en("Magnetises a body."),
        when: en("In a Magnetic Field study, for every permanent magnet."),
        steps: &[
            en("Click a face of the magnet."),
            en("Choose its direction and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each magnet. Out of the picked face needs a flat one, the directions about an axis a round one."),
            en("Magnetised: the direction inside the magnet, from its south to its north side."),
            en("Remanence: 0 takes that of the material at the temperature of the study. A typed one holds at that temperature and changes with it as the material's does."),
        ],
        creates: en("Magnet.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("With a coercivity in the material a magnet bends down at its knee and loses strength for good beyond it: the result shows what is left. Compute at the hottest temperature it sees; ferrite is weakest when cold. AlNiCo and other magnets without a straight line in their data sheet are not for this case."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_sheet_stack",
        summary: en("Says that a body is a stack of steel sheets."),
        when: en("In a Magnetic Field study, for cores of transformers, chokes and machines drawn as one body: along the sheets they lead the field like steel, through them far worse."),
        steps: &[
            en("Click a flat face that lies along the sheets: the top of the stack, not its edges."),
            en("Type how much of the height is steel and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each stack, flat and along the sheets."),
            en("Part of the height that is steel: 0.95 by default, a rule of ours; 0.97 for thick sheets with a thin coat, less for thin ones."),
            en("Grain of the steel: only for steel that is easier to magnetise one way. The material then needs a second B-H curve across the grain (material window, Magnetism)."),
        ],
        creates: en("Stack of Sheets.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The tables show the mean flux density of steel and gaps, and the result says what the steel itself has. Real grain steel is often worst near 55 degrees to its grain, which the two curves cannot show. Currents that a changing field drives in the sheets are not computed."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_outer_field",
        summary: en("Puts the bodies into an even magnetic field from outside."),
        when: en("In a Magnetic Field study, for shields and housings: how much of the field of the earth or of a magnet nearby gets in."),
        steps: &[
            en("Click Field from Outside and type the flux density along X, Y and Z."),
            en("Click OK, then Compute. A closed shield gets its shielding factor."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Flux density along X, Y and Z: that without the bodies. The earth has about 0.00005 T. Several of them add up."),
        ],
        creates: en("Field from Outside.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The room has to be open and filled with air. With flat ends the field has to run along them, or stand on them when they are said to be stood on. A thin wall needs two layers of elements across it. In a field as weak as that of the earth the start of the B-H curve decides, not the largest permeability of the data sheet."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, KEPT),
    },
    ToolHelp {
        id: "ana_steady_circuit",
        summary: en("Joins coils to a source of steady voltage: their currents follow from the resistances."),
        when: en("In a Magnetic Field study, when the voltage of a coil is known and not its current: relays, valves, coils in a row or side by side."),
        steps: &[
            en("Give each coil its Coil item, with its turns; the body needs a material with a resistivity."),
            en("Click Steady Circuit, pick a face of every coil in it, type the voltage and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: any of the coils, or of the bodies a Current In stands on. Each can be in one circuit."),
            en("Voltage: of the source."),
            en("Coils joined: in a row they all carry one current; side by side each has the same voltage."),
            en("Resistance outside of the drawing: of the source, the leads and any resistor, in a row with all coils."),
        ],
        creates: en("Steady Circuit.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The currents typed at the coils then do not count. Which way a coil pushes the field: see Wound the other way round at the coil. The resistance is that at the temperature of the study; a warm coil takes less current."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_iron_stretch",
        summary: en("Lets iron change its length in the field, and shows how far it moves and what stress that makes."),
        when: en("In a Magnetic Field study, for the hum of cores and for actuators of stretching alloys."),
        steps: &[
            en("Click a face of each body that stretches."),
            en("Type by how much and at which flux density, and click OK."),
            en("Click Held against Stretch for faces that cannot move, then Compute."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body with these values."),
            en("Longer by, in millionths of its length along the field; below 0 it gets shorter. Below the flux density it goes with the square of the field, above it it stays."),
            en("At the flux density: where that length was measured, or where the iron is full."),
        ],
        creates: en("Iron Stretch.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Across the field it gets thinner by half as much, so its volume stays. The values come from a test of the steel: a few millionths for electrical steel. Bodies without the item stay out of it and hold nothing. The elements of the field serve here too."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
    ToolHelp {
        id: "ana_stretch_held",
        summary: en("Holds faces of iron that stretches in the field."),
        when: en("In a Magnetic Field study with Iron Stretch, for the faces that are clamped."),
        steps: &[
            en("Click the faces."),
            en("Click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: no point of them moves."),
        ],
        creates: en("Held against Stretch.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Without any the iron is free: it moves, and only an uneven field strains it."),
        dev: dev(ON_FACES, FILES, KEPT),
    },
];
