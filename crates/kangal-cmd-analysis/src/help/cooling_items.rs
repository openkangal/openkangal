// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: sinks, heat pipes, Peltier coolers and components by their
//! numbers (docs/design/cooling-items.md).

use super::analysis::dev;
use super::study_heat::{CASE, FACES};
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/heat_walls/cooling.rs",
    "crates/kangal-cmd-analysis/src/engines/cooling_items.rs",
    "crates/kangal-cooling/src/lib.rs",
    "docs/design/cooling-items.md",
];

const ROWS: &str = "Study::loads (Load::Form), Item::rows";

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_cooling_item",
        summary: en("Puts a heat sink, a heat pipe or a Peltier cooler on faces by its numbers, without drawing it."),
        when: en("When a part is cooled by something bought or not drawn yet, and its size, its data sheet or its fan are known."),
        steps: &[
            en("Click Cooling Item and the faces it stands on."),
            en("Choose what it is, type its size or the values of its data sheet, and click OK."),
            en("Compute: the solution says how much heat it takes, how warm its faces are, and whether a pipe dries out."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("A sink by its resistance: from its foot to the air, for the air speed you have; the data sheet says for which speed it holds."),
            en("Blown fins: their size and the air through them, as a flow or as the curve of a fan. A curve is measured in air of 1.2 kg/m\u{b3}; another speed, several fans and thinner air are counted from it."),
            en("Fins in still air stand upright, open above and below."),
            en("A heat pipe: its resistance from end to end and the most heat it carries, both from its data sheet or a test."),
            en("A Peltier cooler: largest difference, current and voltage of its data sheet with the hot side they hold for, the current it runs with, and the sink on its hot side."),
            en("Heat spreads: when the faces are smaller than the foot of the sink, its thickness and conductivity say how much is lost on the way outwards."),
        ],
        creates: en("Cooling Item.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("A value that is not known is left at 0, and the study asks for it by name. The numbers of a sink hold when the air goes through its fins; free in a box much of it goes past them and the part gets warmer. Draw the one sink that matters and take the others by numbers. Pins are not known by formula: draw them. The radiation of fins in still air is not counted."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, COOLING_ITEM)); engines::cooling_items -> kangal_cooling", FILES, ROWS),
    },
    ToolHelp {
        id: "ana_part_by_resistances",
        summary: en("Puts a component that makes heat on faces, as two resistances from its inside down and up."),
        when: en("For chips, transistors and other components whose data sheet gives the resistance to their case, when only the board or the housing is drawn."),
        steps: &[
            en("Click Part by Resistances and the faces it stands on."),
            en("Type its heat and the resistance down to these faces."),
            en("When its top gives heat off too, switch that on and type the resistances up to the top and on to the air. Click OK."),
            en("Compute: the solution says how warm it is inside, how its heat is shared, and how far it is from its limit."),
        ],
        inputs: &[
            CASE,
            FACES,
            en("The resistances of the data sheet in K/W; the sides count as closed."),
            en("A limit inside, as the data sheet gives it. None is taken by itself."),
        ],
        creates: en("Part by Resistances.n below Loads of the heat case, one undo step."),
        shortcuts: NONE,
        tips: en("Two resistances are good to 10 to 30 %. Do not type a resistance to the ambient that was measured on a test board: it holds the board already. The part stores no heat, so in a Heat over Time study it follows at once."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, PART_BY_RESISTANCES)); engines::cooling_items -> kangal_cooling::Part", FILES, ROWS),
    },
];
