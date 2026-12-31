// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric Field study in the window: its commands, words and icons.

use super::ElectricEngine;
use crate::analysis::{Filled, StudyKind, ELECTRIC};
use crate::command::Command;
use crate::commands::analysis_studies::StudySetup;
use crate::engines::Engine;
use crate::forms::{load, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &ELECTRIC,
    engine: Engine::Own(&ElectricEngine),
    entries: None,
    create: |_| in_air(),
    loads: &[
        |_| load(ELECTRIC.loads[0]),
        |_| load(ELECTRIC.loads[1]),
        |_| load(ELECTRIC.loads[2]),
    ],
    group: "tb_ana_electric",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_electric", CASE),
        ("ana_electrode_voltage", VOLTAGE),
        ("ana_charge", CHARGE),
        ("ana_insulator_values", INSULATOR),
    ],
};

/// A new study looks for the start in air as well; one of a file asks for it
/// only when it says so.
fn in_air() -> Box<dyn Command> {
    let usual = Filled::usual(&ELECTRIC);
    let own = usual.with("gas", 1.0).unwrap_or(usual);
    Box::new(StudySetup::new(StudyKind::Form(own)))
}

/// Two plates and the field between them, bulging at the ends.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.2, 0.18), (0.8, 0.18)]),
    Stroke::Line(Plain, &[(0.2, 0.82), (0.8, 0.82)]),
    Stroke::Arrow(Accent, (0.4, 0.26), (0.4, 0.74)),
    Stroke::Arrow(Accent, (0.6, 0.26), (0.6, 0.74)),
    Stroke::Line(Accent, &[(0.2, 0.24), (0.1, 0.4), (0.1, 0.6), (0.2, 0.76)]),
    Stroke::Line(Accent, &[(0.8, 0.24), (0.9, 0.4), (0.9, 0.6), (0.8, 0.76)]),
];

/// A flash that strikes a face.
const VOLTAGE: &[Stroke] = &[
    Stroke::Line(
        Accent,
        &[(0.58, 0.1), (0.36, 0.46), (0.6, 0.46), (0.42, 0.76)],
    ),
    Stroke::Line(Plain, &[(0.14, 0.86), (0.86, 0.86)]),
];

/// A plus in a circle on a face.
const CHARGE: &[Stroke] = &[
    Stroke::Circle(Accent, (0.5, 0.42), 0.26),
    Stroke::Line(Accent, &[(0.36, 0.42), (0.64, 0.42)]),
    Stroke::Line(Accent, &[(0.5, 0.28), (0.5, 0.56)]),
    Stroke::Line(Plain, &[(0.14, 0.86), (0.86, 0.86)]),
];

/// Layers between two plates, and a drop that gets through.
const INSULATOR: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.14), (0.86, 0.14)]),
    Stroke::Line(Accent, &[(0.14, 0.32), (0.86, 0.32)]),
    Stroke::Line(Accent, &[(0.14, 0.5), (0.86, 0.5)]),
    Stroke::Line(Accent, &[(0.14, 0.68), (0.86, 0.68)]),
    Stroke::Line(Plain, &[(0.14, 0.86), (0.86, 0.86)]),
    Stroke::Arrow(Plain, (0.5, 0.2), (0.5, 0.8)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_electric", "Electric Field", ""),
    (
        "prompt_ana_case_electric",
        "Say what is around the bodies and where the room ends, then OK",
        "",
    ),
    (
        "map_ask_electric",
        "Where is the electric field strongest, and what is the capacitance?",
        "",
    ),
    ("tb_ana_electric", "ELECTRIC FIELD", ""),
    ("ana_electrode_voltage", "Voltage", ""),
    ("ana_charge", "Charge", ""),
    ("ana_insulator_values", "Insulator Values", ""),
    (
        "f_ana_voltage_ahead",
        "Degrees it runs ahead, when it alternates",
        "",
    ),
    ("f_ana_electric_stands", "The voltages", ""),
    ("ana_electric_at_once", "have just been switched on", ""),
    (
        "ana_electric_settled",
        "are direct and have settled: insulators leak",
        "",
    ),
    (
        "ana_electric_alternating",
        "alternate: insulators leak and lose",
        "",
    ),
    ("f_ana_electric_frequency", "Frequency", ""),
    ("f_ana_insulator_differs", "Other values along Y and Z", ""),
    (
        "f_ana_insulator_permittivity",
        "Relative permittivity (0: of the material)",
        "",
    ),
    (
        "f_ana_insulator_permittivity_y",
        "Permittivity along Y (0: as along X)",
        "",
    ),
    (
        "f_ana_insulator_permittivity_z",
        "Permittivity along Z (0: as along X)",
        "",
    ),
    (
        "f_ana_insulator_resistivity",
        "Resistivity in ohm m (0: of the material)",
        "",
    ),
    (
        "f_ana_insulator_resistivity_y",
        "Resistivity along Y (0: as along X)",
        "",
    ),
    (
        "f_ana_insulator_resistivity_z",
        "Resistivity along Z (0: as along X)",
        "",
    ),
    (
        "f_ana_insulator_loss",
        "Loss tangent (0: of the material)",
        "",
    ),
    ("ana_electric_loss", "Heat in the insulators", ""),
    ("ana_electric_leak_resistance", "Leak resistance", ""),
    ("ana_electric_loss_tangent", "Loss tangent of the whole", ""),
    ("f_ana_leak_table", "Resistances of the insulators", ""),
    ("f_ana_leak_current_table", "Currents of the electrodes", ""),
    ("f_ana_leak_heat_table", "Heat of the insulators", ""),
    ("ana_col_leak_resistance", "Resistance", ""),
    ("ana_col_leak_current", "Current", ""),
    ("ana_col_leak_share", "Part of it that makes heat", ""),
    ("ana_col_leak_heat", "Heat", ""),
    ("ana_missing_voltage", "a Voltage or a Charge", ""),
    (
        "err_ana_no_electric_case",
        "Add an Electric Field study first",
        "",
    ),
    ("f_ana_voltage", "Voltage", ""),
    ("f_ana_charge", "Charge", ""),
    ("f_ana_charge_place", "In an insulator it sits", ""),
    ("ana_charge_on_faces", "on the faces", ""),
    ("ana_charge_inside", "all through the body", ""),
    (
        "f_ana_room_permittivity",
        "Relative permittivity around the bodies",
        "",
    ),
    (
        "f_ana_room_strength",
        "Strength around them, for a first look (0: none)",
        "",
    ),
    (
        "f_ana_gap_gas",
        "Voltage at which the gas around starts",
        "",
    ),
    ("ana_gap_not", "not looked for", ""),
    ("ana_gap_air", "of dry air", ""),
    ("ana_gap_typed", "of a gas with typed constants", ""),
    ("f_ana_gap_pressure", "Pressure of the gas, absolute", ""),
    ("f_ana_gap_temperature", "Temperature of the gas", ""),
    ("f_ana_gap_a", "A in 1/(kPa cm)", ""),
    ("f_ana_gap_b", "B in V/(kPa cm)", ""),
    (
        "f_ana_gap_back",
        "Electrons back for each that comes in",
        "",
    ),
    ("ana_gap_voltage", "Voltage at which the gas starts", ""),
    ("ana_gap_times", "That over the voltages of the study", ""),
    ("f_ana_spark_table", "Where the gas starts", ""),
    ("ana_col_gap_from", "At", ""),
    ("ana_col_gap_x", "X", ""),
    ("ana_col_gap_y", "Y", ""),
    ("ana_col_gap_z", "Z", ""),
    ("ana_col_gap_field", "Field there then", ""),
    ("ana_col_gap_reach", "Electrons grow over", ""),
    ("ana_col_gap_growth", "Growth (power of e)", ""),
    ("ana_col_gap_line", "Whole line", ""),
    ("f_ana_room_size", "Radius of the room over the bodies'", ""),
    ("f_ana_room_cut_x", "Room ends flat along X", ""),
    ("f_ana_room_cut_y", "Room ends flat along Y", ""),
    ("f_ana_room_cut_z", "Room ends flat along Z", ""),
    ("ana_room_not_cut", "nowhere", ""),
    ("ana_room_cut_low", "at the lower end of the bodies", ""),
    ("ana_room_cut_high", "at the upper end of the bodies", ""),
    ("ana_room_cut_both", "at both ends", ""),
    ("f_ana_room_flat", "At the flat ends", ""),
    ("ana_field_along", "mirror image with equal charges", ""),
    (
        "ana_field_across",
        "0 V: mirror image with opposite charges",
        "",
    ),
    ("f_ana_room_outside", "At the round outside", ""),
    ("ana_field_open", "open: goes on without end", ""),
    ("ana_room_insulated", "no field passes", ""),
    ("ana_room_grounded", "0 V: a grounded shell", ""),
    ("ana_field_potential", "Electric potential", ""),
    ("ana_field_electric", "Electric field", ""),
    ("ana_field_strength_used", "Dielectric strength used", ""),
    ("ana_electric_strongest", "Strongest field", ""),
    ("ana_electric_strength_used", "Dielectric strength used", ""),
    ("ana_electric_capacitance", "Capacitance", ""),
    ("ana_electric_energy", "Energy of the field", ""),
    ("f_ana_electrode_table", "Electrodes", ""),
    ("f_ana_capacitance_table", "Capacitances", ""),
    ("f_ana_field_table", "Fields", ""),
    ("f_ana_force_table", "Forces", ""),
    ("ana_col_electrode", "Electrode", ""),
    ("ana_col_voltage", "Voltage", ""),
    ("ana_col_charge", "Charge", ""),
    ("ana_col_to", "To", ""),
    ("ana_col_between", "Between them", ""),
    ("ana_col_maxwell", "Maxwell matrix", ""),
    ("ana_col_where", "In", ""),
    ("ana_col_strongest", "Strongest field", ""),
    ("ana_col_strength_used", "Strength used", ""),
    ("ana_col_torque_x", "Torque X", ""),
    ("ana_col_torque_y", "Torque Y", ""),
    ("ana_col_torque_z", "Torque Z", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/electric.rs",
    "crates/kangal-cmd-analysis/src/forms/electric/mod.rs",
    "crates/kangal-analysis/src/electro/mod.rs",
    "crates/kangal-electro/src/electric/mod.rs",
    "crates/kangal-electro/src/electric/leaking.rs",
    "crates/kangal-analysis/src/electro/leaking.rs",
    "crates/kangal-analysis/src/electro/gap.rs",
    "crates/kangal-electro/src/gas/mod.rs",
    "crates/kangal-volmesh/src/space/mod.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_electric",
        summary: en("Adds a case that computes the electric field of voltages and charges, in the bodies and in the room around them, and what insulators leak and lose."),
        when: en("For capacitors, cables, insulators, sensors and high-voltage parts: capacitances, forces between plates, and whether the field breaks through."),
        steps: &[
            en("Give every body a material: metals conduct, all others need a relative permittivity (material window, Electricity)."),
            en("Click Electric Field, say what is around the bodies, and click OK."),
            en("Click Voltage and pick a face of each electrode; one of them usually has 0 V."),
            en("Click Compute. Results shows the field, the potential and the strength used on the skins, and the tables."),
        ],
        inputs: &[
            en("The voltages have just been switched on: insulators part the field by their permittivities, as under a surge. Are direct and have settled: after minutes to days they part it by how badly they conduct, which can be quite another field; every insulator then needs a resistivity. Alternate: both count, and with the loss tangent they make heat, at the frequency; the voltages are effective values."),
            en("Relative permittivity around the bodies: 1 for air and vacuum, about 2.2 for transformer oil."),
            en("Strength around them, for a first look: the strongest place is held against it. For air about 3 kV/mm between flat plates a centimetre apart. At wires and rounded edges it is far too strict, so it is not judged once the start of the gas is known; 0: none."),
            en("Voltage at which the gas around starts: lines of the field are followed from the strong places, and electrons have to grow in number far enough along one of them. Dry air, or another gas by its two constants A and B and the electrons an electrode gives back for each ion (0.01 is usual)."),
            en("Pressure, absolute, and temperature of the gas: thin air starts sooner."),
            en("Radius of the room over the bodies': the elements reach so far. Beyond it the field goes on by a formula, so 2 is enough for most parts."),
            en("Room ends flat along X, Y, Z: at the ends of the bodies. One end makes a plane of symmetry; both make a slice of something long, for example a cable."),
            en("At the flat ends: the other half is a mirror image with equal charges, or it is at 0 V."),
            en("At the round outside: open, closed to the field, or a grounded shell."),
            en("Size and order of the elements come from the mesh of the study."),
            en("Refine until the numbers stand still: computes on finer and finer meshes, smaller where the field is wrong, until capacitances, or the currents that leak, forces and energy change by less than the limit from mesh to mesh, twice running. Meshes at most and nodes at most end it before; the notes then tell what still changes."),
        ],
        creates: en("Electric Field.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("At a sharp edge of a conductor the field has no limit: the number grows with finer elements, and the start of the gas has no answer there. Round the edge, by 0.1 mm if nothing is known of it. Between even plates the gas breaks through at the voltage it starts at; at a wire or an edge it only glows there at first. Metal without a voltage hangs free and takes its own. The room itself never leaks. The heat of a leak or of a loss goes into a study of heat at Heated by the field of. Open space around a slice needs charges that add up to zero."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, ELECTRIC); forms::electric -> kangal_analysis::electro::compute_electric", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_electrode_voltage",
        summary: en("Sets the voltage of an electrode."),
        when: en("In an Electric Field study, once for each electrode with a known voltage."),
        steps: &[
            en("Click the faces of one electrode."),
            en("Type the voltage and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one face of a metal body stands for the whole body; faces of an insulator get a thin coating at this voltage. All faces of one Voltage are one electrode."),
            en("Voltage: also 0 or below 0; of one that alternates the effective value."),
            en("Degrees it runs ahead: only of a voltage that alternates; 0, 120 and 240 for three phases."),
        ],
        creates: en("Voltage.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Two electrodes with different voltages must not touch. Capacitances are between the electrodes, so give each its own Voltage."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_charge",
        summary: en("Puts an electric charge on a metal body or into an insulator."),
        when: en("When the charge is known and the voltage is not: a charged body cut off from its source, or charge that stuck to a plastic."),
        steps: &[
            en("Click the faces."),
            en("Type the charge, say where it sits in an insulator, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of metal, or of insulators; not both in one item."),
            en("Charge: all of it together, not for each face."),
            en("In an insulator it sits: evenly on the faces, or evenly through the whole body. On metal it spreads by itself."),
        ],
        creates: en("Charge.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Only for voltages that have just been switched on: in insulators that leak a charge does not stay. With charges alone the voltage is counted from far away; in a closed or cut room give one electrode a voltage."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_insulator_values",
        summary: en("Gives an insulator electric values of its own, also different along X, Y and Z."),
        when: en("In an Electric Field study, for laminates and paper, whose values differ along and across the sheets, and when the leak or the loss of a data sheet is better than that of the material."),
        steps: &[
            en("Click a face of the insulator."),
            en("Type the values that are known, leave the others at 0, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body with these values."),
            en("Other values along Y and Z: the axes are those of the part or the product; the first value is then that along X."),
            en("Relative permittivity: 1 or more."),
            en("Resistivity in ohm m, for the leak: 1e12 to 1e16 for dry plastics, down to 1e8 for moist paper. It has no effect on voltages that have just been switched on."),
            en("Loss tangent, for the heat of a voltage that alternates, at its frequency and temperature."),
        ],
        creates: en("Insulator Values.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Resistivities of insulators are rough and fall tenfold with some ten degrees of warmth: compute with the lowest and the highest one. The material still has to have a permittivity, or the study counts as incomplete."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
