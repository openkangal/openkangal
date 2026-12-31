// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Cables study in the window: its command, words, help and icon.

use super::{cables, icons};
use crate::analysis::CABLES;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CABLES,
    engine: Engine::Solutions(cables::compute),
    entries: None,
    create: |_| study(&CABLES),
    loads: &[],
    group: "tb_ana_waves",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_cables", icons::CABLES)],
};

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_cables", "Cables", ""),
    (
        "prompt_ana_case_cables",
        "Say what disturbs the cable, type its sizes and its ends, then OK",
        "",
    ),
    (
        "map_ask_cables",
        "How much does one wire, a current on a shield or a wave bring into a cable?",
        "",
    ),
    ("f_ana_cables_what", "What disturbs it", ""),
    ("ana_cables_beside", "a wire beside it", ""),
    ("ana_cables_shield", "a current on its shield", ""),
    ("ana_cables_wave", "a wave along it", ""),
    ("f_ana_cables_length", "Length", ""),
    ("f_ana_cables_radius", "Radius of the wire (driven one)", ""),
    ("f_ana_cables_height", "Its middle over the metal", ""),
    ("f_ana_cables_other_radius", "Radius of the quiet wire", ""),
    (
        "f_ana_cables_other_height",
        "Its middle over the metal, quiet wire",
        "",
    ),
    ("f_ana_cables_apart", "Distance along the metal", ""),
    ("f_ana_cables_here", "Resistor at the near end", ""),
    ("f_ana_cables_there", "Resistor at the far end", ""),
    (
        "f_ana_cables_other_here",
        "Quiet wire, resistor at the near end",
        "",
    ),
    (
        "f_ana_cables_other_there",
        "Quiet wire, resistor at the far end",
        "",
    ),
    ("f_ana_cables_pulse", "The driven wire gets", ""),
    ("ana_cables_ramp", "a voltage that rises", ""),
    ("ana_cables_discharge", "the discharge of a person", ""),
    ("ana_cables_surge", "a surge of 1.2/50 us", ""),
    ("ana_cables_surge_current", "a surge current of 8/20 us", ""),
    ("ana_cables_table", "a typed voltage over time", ""),
    ("f_ana_cables_ramp_to", "It rises to", ""),
    ("f_ana_cables_rise", "In ns", ""),
    ("f_ana_cables_charged", "The person is charged to", ""),
    ("f_ana_cables_surge_to", "Highest voltage of the surge", ""),
    (
        "f_ana_cables_surge_current_to",
        "Highest current of the surge",
        "",
    ),
    ("f_ana_cables_table", "Voltage over time (ns, V)", ""),
    ("f_ana_cables_shield", "The shield is", ""),
    ("ana_cables_tube", "a closed tube", ""),
    ("ana_cables_braid", "a braid", ""),
    ("f_ana_cables_inner", "Inside radius of the tube", ""),
    ("f_ana_cables_wall", "Thickness of its wall", ""),
    (
        "f_ana_cables_steady",
        "Resistance of the braid in mohm/m",
        "",
    ),
    ("f_ana_cables_wire", "Diameter of its wires", ""),
    (
        "f_ana_cables_holes",
        "Its holes in nH/m, measured (0: closed)",
        "",
    ),
    (
        "f_ana_cables_resistivity",
        "Resistivity of the shield in ohm mm2/m",
        "",
    ),
    ("f_ana_cables_on_shield", "Current on the shield", ""),
    (
        "f_ana_cables_strength",
        "Electric field of the wave in V/m",
        "",
    ),
    ("f_ana_cables_from", "Lowest frequency", ""),
    ("f_ana_cables_to", "Highest frequency", ""),
    ("f_ana_cables_wires", "The wires", ""),
    ("ana_col_cables_wire", "Wire", ""),
    ("ana_col_cables_impedance", "Impedance", ""),
    ("ana_col_cables_inductance", "Inductance in nH/m", ""),
    ("ana_col_cables_capacitance", "Capacitance in pF/m", ""),
    (
        "f_ana_cables_frequency",
        "Voltage at the ends over the frequency",
        "",
    ),
    ("f_ana_cables_time", "Voltage at the ends over time", ""),
    ("ana_axis_cables_frequency", "Frequency", ""),
    ("ana_axis_cables_volts", "Voltage in V", ""),
    (
        "ana_cables_highest",
        "Highest voltage over the frequencies",
        "",
    ),
    ("ana_cables_near", "Highest at the near end over time", ""),
    ("ana_cables_far", "Highest at the far end over time", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/waves/cables.rs",
    "crates/kangal-cmd-analysis/src/forms/waves/cables.rs",
    "crates/kangal-waves/src/lines/cables/mod.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_cables",
    summary: en("Adds a study of numbers: the voltage at the ends of a cable that a wire beside it, a current on its shield or a wave from outside brings into it."),
    when: en("Before a bundle is laid: how far apart signal and power wires have to be, whether a shield is good enough, and what a discharge does nearby."),
    steps: &[
        en("Click Cables, choose what disturbs the cable, type sizes, resistors and frequencies, and click OK."),
        en("Click Compute. The charts show the voltage at both ends over the frequency and, for a wire beside it, over time."),
        en("Read which part is the larger one, that of the loops or that of the nearness: it says what to change."),
    ],
    inputs: &[
        en("Length, radii, and how high the wires run over flat metal."),
        en("Resistors at the ends: the near end is the one where the driven wire has its source."),
        en("The driven wire gets: a voltage that rises evenly, the discharge of a charged person, one of two surges, or a table in ns and V. Discharge and surge current are currents: they go into the near resistor and the wire side by side."),
        en("The shield: a tube by its wall, or a braid. What gets through the holes of a braid is typed from a data sheet or a measurement."),
        en("Current on the shield, the same all along it."),
        en("Electric field of the wave: it stands upright on the metal, and the wave runs along the wire from the near to the far end."),
    ],
    creates: en("Cables.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The wires are bare and lose nothing, and the study ends where the metal is a tenth of a wave away. Wires nearer than four radii need a Conductor Matrix of the drawn wires. The pulses are formulas from papers with the shape of common tests; a study is no test. Twisted pairs, bundles with wires at random and cables that act back on the field around them are not in it."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CABLES); forms::waves::cables -> kangal_waves::lines::cables", FILES, "Study::curve, Analysis::studies"),
}];
