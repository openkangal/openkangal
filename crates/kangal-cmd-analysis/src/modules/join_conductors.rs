// SPDX-License-Identifier: AGPL-3.0-or-later
//! Join Conductors (docs/design/electro.md, "Conductors joined").

use crate::commands::join_conductors::JoinConductors;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const ID: &str = "ana_join_conductors";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(ANA)
            .create(|_| Box::new(JoinConductors::default())),
    );
    r.item("tb_ana_conductors", 60, ID);
    r.strings(TEXT);
    r.help(HELP);
    r.icons(&[(ID, ICON)]);
}

/// Two bars, joined at one end.
const ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.24), (0.7, 0.24)]),
    Stroke::Line(Plain, &[(0.14, 0.4), (0.7, 0.4)]),
    Stroke::Line(Plain, &[(0.14, 0.62), (0.7, 0.62)]),
    Stroke::Line(Plain, &[(0.14, 0.78), (0.7, 0.78)]),
    Stroke::Line(
        Accent,
        &[(0.7, 0.32), (0.88, 0.32), (0.88, 0.7), (0.7, 0.7)],
    ),
    Stroke::Arrow(Accent, (0.22, 0.32), (0.56, 0.32)),
    Stroke::Arrow(Accent, (0.56, 0.7), (0.22, 0.7)),
];

const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Join Conductors", ""),
    (
        "prompt_ana_join_conductors",
        "Click a conductor and say how it is wired; the matrices follow at once",
        "",
    ),
    (
        "err_ana_join_none",
        "Compute a Conductor Matrix or an Alternating Field with conductors first",
        "",
    ),
    ("f_ana_join_frequency", "Frequency in Hz", ""),
    ("f_ana_join_wires", "Currents", ""),
    ("f_ana_join_carries", "This conductor", ""),
    ("ana_join_in", "carries the current of a circuit", ""),
    ("ana_join_open", "carries none", ""),
    ("ana_join_shorted", "is shorted at both ends", ""),
    ("f_ana_join_circuit", "Circuit", ""),
    ("f_ana_join_back", "The current comes back through it", ""),
    (
        "f_ana_join_beside",
        "Side by side with those of the same number (0: alone)",
        "",
    ),
    ("f_ana_join_bodies", "Voltages", ""),
    ("f_ana_join_holds", "This body", ""),
    ("ana_join_own", "has a voltage", ""),
    ("ana_join_grounded", "is grounded", ""),
    ("ana_join_floating", "floats, without a charge", ""),
    ("f_ana_join_group", "Number of the voltage", ""),
    (
        "f_ana_join_impedances",
        "Resistances and inductances, joined",
        "",
    ),
    ("f_ana_join_capacitances", "Capacitances, joined", ""),
    ("f_ana_join_said", "To know", ""),
    ("f_ana_join_save", "Save as a circuit file", ""),
    ("f_ana_join_no_file", "No file", ""),
    ("ana_col_join_circuit", "Circuit", ""),
    ("ana_col_join_voltage", "Voltage", ""),
    ("ana_col_join_with", "With", ""),
    ("ana_join_ground", "ground", ""),
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: ID,
    summary: en("Joins the conductors of a computed study as they are wired, shows their matrices for a circuit, and writes them as a circuit file."),
    when: en("After a Conductor Matrix or an Alternating Field: for a bus bar there and back, strands side by side, a shield grounded at both ends or floating, without computing the field again."),
    steps: &[
        en("Compute a Conductor Matrix with Conductor Start and Conductor End, or an Alternating Field with its currents."),
        en("Click Join Conductors."),
        en("Click a row under Currents and say what it carries: which circuit, out or back, side by side with which others, or shorted at both ends."),
        en("Click a row under Voltages and say whether the body has a voltage, is grounded or floats. Bodies with the same number are joined."),
        en("Read the tables, and click Save as a circuit file if a circuit program is to go on with them."),
    ],
    inputs: &[
        en("Case: which study the matrices come from; asked for only when there are several."),
        en("Frequency: side by side and in a shield the current parts by resistance at rest and by inductance when fast. A Conductor Matrix knows only currents that fill the sections; an Alternating Field gives the values at its own frequency."),
        en("Side by side: conductors of one circuit and one direction with the same number share its current."),
        en("Shorted at both ends: a shield or a ground wire; currents are driven in it."),
    ],
    creates: en("Nothing in the document. The file holds resistances, coils with how they couple, and capacitors, in two parts whose pins you join."),
    shortcuts: NONE,
    tips: en("An inductance has a meaning only for a closed way: let the current come back through another conductor. For a file that holds from rest to high frequency compute an Alternating Field with a curve over the frequency, about three points in each power of ten: each circuit becomes a chain of resistances beside coils that can never give out energy."),
    dev: dev("commands::join_conductors::JoinConductors -> kangal_electro::circuit", &["crates/kangal-cmd-analysis/src/commands/join_conductors/mod.rs", "crates/kangal-electro/src/circuit/mod.rs"], "none"),
}];
