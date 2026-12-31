// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: what the air of a room brings with it (docs/design/air-of-rooms.md).

use super::analysis::dev;
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/gases_in.rs",
    "crates/kangal-cmd-analysis/src/engines/flow/air.rs",
    "crates/kangal-analysis/src/flow/air.rs",
    "crates/kangal-flow/src/gases.rs",
    "crates/kangal-flow/src/air/mod.rs",
    "docs/design/air-of-rooms.md",
];

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "ana_gases_in",
    summary: en("Says how moist the air is that enters a flow, and how much of other gases it brings."),
    when: en("For rooms, dryers, extraction hoods and garages: vapour, carbon dioxide from people, exhaust, a leak of gas."),
    steps: &[
        en("Switch on Gases mix into the air in the flow and choose the gases."),
        en("Click Gases that Enter and the same faces as those of an Inlet, an Opening or a Blowing Wall."),
        en("Type the relative humidity and the parts of the gases, and click OK."),
    ],
    inputs: &[
        en("Case: which flow it goes into; asked for only when there are several."),
        en("Faces: those of the inlet, opening or blowing wall it belongs to. Of two that name the same face the later one holds."),
        en("Relative humidity, %, at the temperature of what enters: counts when water vapour is one of the gases."),
        en("First, second and third gas, % of the mass, in the order the flow names them. What is left is air. A Blowing Wall with 100 % is a source of that gas alone."),
    ],
    creates: en("Gases that Enter.n below Loads of the flow, one undo step."),
    shortcuts: NONE,
    tips: en("People breathe out some 40 g of carbon dioxide and 50 g of water an hour each. Ends without this load bring dry air. The water that settles on cold walls is told in g/h; its heat is not handed to the wall, and no drops run down or dry. Viscosity and heat capacity stay those of air: much helium or hydrogen is a first look only."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, GASES_IN)); engines::flow::air -> kangal_analysis::flow::RoomAir", FILES, "Study::loads (Load::Form)"),
}];
