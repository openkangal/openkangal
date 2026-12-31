// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of Cell Layers and Cell Ageing.

use super::help::FILES;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

pub(super) const LAYERS: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_cell_layers",
    summary: en("Adds a study of what a battery cell gives, worked out from its electrodes and separator."),
    when: en("To see what thicker electrodes, smaller particles or more pores do to capacity, power and heat, or to make the table of a cell nobody has measured yet."),
    steps: &[
        en("Click Cell Layers, type the layers and click OK. The document needs no body for it."),
        en("Click Compute and read the capacity, the voltage at several rates, and whether the negative electrode is safe while charging."),
        en("Copy the Table for Battery Cells into Battery Cells to build a pack of such cells."),
    ],
    inputs: &[
        en("Share that stores and share of the pores: of the volume of the electrode; what is left is binder and carbon."),
        en("Area: of one electrode, all windings together."),
        en("Rates: 1 empties the capacity in one hour."),
    ],
    creates: en("Cell Layers.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("One particle stands for each electrode, with the salt in the electrolyte across the layers. The usual values and the materials are those of one published 21700 cell at 25 °C, graphite with silicon and an oxide rich in nickel. Above about twice the capacity in an hour, and far from 25 °C, it promises too much or too little, and says so."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CELL_LAYERS); forms::battery::layers -> kangal_battery::layers::draw", FILES, "Analysis::studies (analysis::Study)"),
}];

pub(super) const AGEING: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_cell_ageing",
    summary: en("Adds a study of the capacity a battery cell loses over the years, at rest and in use."),
    when: en("To compare ways of keeping and using a cell: cooler, less full, in smaller rounds."),
    steps: &[
        en("Click Cell Ageing, choose the kind of cell, say how it is kept and used, and click OK. The document needs no body for it."),
        en("Click Compute and read the capacity left and the years to the limit."),
    ],
    inputs: &[
        en("Voltage or charge at rest: a full cell ages faster."),
        en("Depth of a round and mean voltage: of the usual discharge and charge."),
        en("Rounds a day: each discharges and charges the cell by that depth."),
        en("Share that has to be left: 0.8 is the usual end of life in a car."),
    ],
    creates: en("Cell Ageing.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The laws were fitted to tests of one make of cell each, and the study warns outside the range of those tests. Another make can lose twice or half as much, so compare with it rather than promise years. For cells with iron phosphate only the loss at rest is known here."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CELL_AGEING); forms::battery::ageing -> kangal_battery::ageing::Law", FILES, "Analysis::studies (analysis::Study)"),
}];
