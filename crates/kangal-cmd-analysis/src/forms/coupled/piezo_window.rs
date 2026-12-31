// SPDX-License-Identifier: AGPL-3.0-or-later
//! Piezo Part study in the window: its commands, words and icons.

use super::piezo::PiezoEngine;
use crate::analysis::PIEZO;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &PIEZO,
    engine: Engine::Own(&PiezoEngine),
    entries: None,
    create: |_| study(&PIEZO),
    loads: &[|_| load(PIEZO.loads[0]), |_| load(PIEZO.loads[1])],
    group: "tb_ana_piezo",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_piezo", CASE),
        ("ana_piezo_electrode", ELECTRODE),
        ("ana_ceramic_values", VALUES),
    ],
};

/// A plate between two electrodes that gets thicker.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.18, 0.34), (0.82, 0.34)]),
    Stroke::Line(Plain, &[(0.18, 0.66), (0.82, 0.66)]),
    Stroke::Line(Plain, &[(0.18, 0.34), (0.18, 0.66)]),
    Stroke::Line(Plain, &[(0.82, 0.34), (0.82, 0.66)]),
    Stroke::Arrow(Accent, (0.5, 0.3), (0.5, 0.1)),
    Stroke::Arrow(Accent, (0.5, 0.7), (0.5, 0.9)),
];

/// A thin layer on a face, with a wire.
const ELECTRODE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.14, 0.86), (0.14, 0.6), (0.86, 0.6), (0.86, 0.86)],
    ),
    Stroke::Line(Accent, &[(0.2, 0.52), (0.8, 0.52)]),
    Stroke::Line(Accent, &[(0.5, 0.52), (0.5, 0.26)]),
    Stroke::Circle(Accent, (0.5, 0.18), 0.08),
];

/// A block with the arrow of its poling.
const VALUES: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8), (0.2, 0.2)],
    ),
    Stroke::Arrow(Accent, (0.5, 0.7), (0.5, 0.3)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_piezo", "Piezo Part", ""),
    (
        "prompt_ana_case_piezo",
        "Say what is looked for, then OK",
        "",
    ),
    (
        "map_ask_piezo",
        "How does a ceramic move under a voltage, and where does it ring?",
        "",
    ),
    ("tb_ana_piezo", "PIEZO PART", ""),
    ("ana_piezo_electrode", "Electrode", ""),
    ("ana_ceramic_values", "Ceramic Values", ""),
    ("err_ana_no_piezo_case", "Add a Piezo Part study first", ""),
    ("ana_missing_ceramic", "Ceramic Values", ""),
    ("f_ana_piezo_seeks", "Look for", ""),
    (
        "ana_piezo_steady",
        "ways and stresses under steady voltages",
        "",
    ),
    (
        "ana_piezo_motions",
        "natural motions, electrodes joined and open",
        "",
    ),
    ("ana_piezo_swing", "impedance over the frequency", ""),
    (
        "f_ana_piezo_against",
        "Field allowed against the poling (0: not judged)",
        "",
    ),
    ("f_ana_piezo_modes", "Motions", ""),
    ("f_ana_piezo_from", "From", ""),
    ("f_ana_piezo_to", "To", ""),
    ("f_ana_piezo_frequencies", "Frequencies", ""),
    ("f_ana_electrode_state", "The electrode", ""),
    ("ana_electrode_driven", "has a voltage", ""),
    ("ana_electrode_open", "is open: joined to nothing", ""),
    ("f_ana_electrode_voltage", "Voltage", ""),
    ("f_ana_ceramic_axis_x", "Poling along X", ""),
    ("f_ana_ceramic_axis_y", "Poling along Y", ""),
    ("f_ana_ceramic_axis_z", "Poling along Z", ""),
    ("f_ana_ceramic_s11", "s11 in 1e-12 m²/N", ""),
    ("f_ana_ceramic_s12", "s12 in 1e-12 m²/N", ""),
    ("f_ana_ceramic_s13", "s13 in 1e-12 m²/N", ""),
    ("f_ana_ceramic_s33", "s33 in 1e-12 m²/N", ""),
    ("f_ana_ceramic_s55", "s55 in 1e-12 m²/N", ""),
    ("f_ana_ceramic_d31", "d31 in 1e-12 C/N", ""),
    ("f_ana_ceramic_d33", "d33 in 1e-12 C/N", ""),
    ("f_ana_ceramic_d15", "d15 in 1e-12 C/N", ""),
    ("f_ana_ceramic_e11", "Relative permittivity 11, free", ""),
    ("f_ana_ceramic_e33", "Relative permittivity 33, free", ""),
    ("f_ana_ceramic_quality", "Mechanical quality Qm", ""),
    ("f_ana_ceramic_tangent", "Loss tangent", ""),
    ("f_ana_piezo_electrode_table", "Electrodes", ""),
    ("f_ana_piezo_motion_table", "Natural motions", ""),
    ("ana_col_piezo_joined", "Joined", ""),
    ("ana_col_piezo_open", "Open", ""),
    ("ana_col_piezo_coupling", "Coupling", ""),
    ("f_ana_piezo_impedance_chart", "Impedance", ""),
    ("f_ana_piezo_phase_chart", "Phase of the impedance", ""),
    ("f_ana_piezo_moved_chart", "Largest way", ""),
    ("ana_axis_piezo_frequency", "Frequency", ""),
    ("ana_axis_piezo_impedance", "Impedance", ""),
    ("ana_axis_piezo_phase", "Phase in degrees", ""),
    ("ana_axis_piezo_moved", "Largest way", ""),
    ("ana_piezo_moved", "Largest way", ""),
    ("ana_piezo_stress", "Largest stress", ""),
    ("ana_piezo_strongest", "Strongest field", ""),
    ("ana_piezo_capacitance", "Capacitance", ""),
    ("ana_piezo_lowest", "Lowest frequency", ""),
    ("ana_piezo_coupling", "Best coupling", ""),
    ("ana_piezo_least", "Least impedance", ""),
    ("ana_piezo_least_at", "Frequency of the least impedance", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/coupled/piezo.rs",
    "crates/kangal-cmd-analysis/src/forms/coupled/piezo.rs",
    "crates/kangal-analysis/src/coupled/piezo.rs",
    "crates/kangal-coupled/src/piezo/mod.rs",
];
const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_piezo",
        summary: en("Adds a case that computes ceramics which move under a voltage, with the parts they are joined to."),
        when: en("For actuators, buzzers, sensors and ultrasonic transducers: how far they move, how much charge comes out, at which frequencies they ring and how well they couple."),
        steps: &[
            en("Give every body a material; its density counts for the ceramic too."),
            en("Click Piezo Part, say what is looked for, and click OK."),
            en("Click Ceramic Values and pick a face of each ceramic; type the numbers of its data sheet and the way it was poled."),
            en("Click Electrode for each electrode: usually one at 0 V and one at the voltage."),
            en("Hold faces if they are held, then click Compute."),
        ],
        inputs: &[
            en("Ways and stresses under steady voltages: with steady forces and pressures as well."),
            en("Natural motions: the frequencies with the driven electrodes joined, as at a source, and open; from the two follows the coupling."),
            en("Impedance over the frequency: of one electrode with a voltage against the others at 0 V, with the losses."),
            en("Field allowed against the poling: from the maker of the ceramic; the result says where it is passed."),
            en("Size of the elements: from the mesh of the study. They have straight edges; the ways inside them bend."),
        ],
        creates: en("Piezo Part.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Bodies that touch share their nodes: there is no layer of glue unless it is drawn. Two elements over the thickness of a plate give its first thickness motion to 0.4 %. The laws are straight, as in the data sheet: in strong fields a ceramic moves further. The losses are the same at every frequency. A part that nothing holds may float."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form); forms::coupled::piezo -> kangal_analysis::coupled::compute_piezo", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_piezo_electrode",
        summary: en("Puts an electrode on faces of a ceramic."),
        when: en("In a Piezo Part study, for each electrode."),
        steps: &[
            en("Click the faces of one electrode."),
            en("Say whether it has a voltage or is open, type the voltage, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: all of one Electrode are one electrode. They have to be faces of a ceramic, not of the metal on it."),
            en("Voltage: steady, or the size of one that swings. Sensors have an open electrode: its voltage is found."),
        ],
        creates: en("Electrode.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Two electrodes must not touch: leave a gap between their faces. The voltage of the layer itself is even, and it weighs nothing."),
        dev: dev(ON_FACES, FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_ceramic_values",
        summary: en("Says that bodies are poled ceramics, with the numbers of their data sheet."),
        when: en("In a Piezo Part study, for each kind of ceramic and each direction of poling."),
        steps: &[
            en("Click a face of each ceramic poled the same way."),
            en("Type the poling and the numbers, and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body with these values."),
            en("Poling along X, Y and Z: the direction of axis 3, as the arrow on the ceramic shows it; ask the maker when there is none. Turned round, the part moves the other way."),
            en("s11, s12, s13, s33, s55: the compliances at a constant field."),
            en("d31, d33, d15: the charge constants; d31 is below 0."),
            en("Relative permittivities 11 and 33, free to strain (at constant stress), as data sheets give them. The clamped ones are computed."),
            en("Mechanical quality and loss tangent: only for the impedance."),
        ],
        creates: en("Ceramic Values.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The numbers that stand there first are one measured set, not a grade: type those of your ceramic. Numbers that do not go together, so that the ceramic would give energy away, are refused. A body can be poled in one direction only; parts poled round an axis are cut into pieces."),
        dev: dev(ON_FACES, FILES, "Study::loads (Load::Form)"),
    },
];
