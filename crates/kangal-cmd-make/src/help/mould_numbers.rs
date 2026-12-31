// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Mould Numbers (docs/design/mould-details.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[NUMBERS];

const NUMBERS: ToolHelp = ToolHelp {
    id: "make_mould_numbers",
    summary: en("Works out three things about a mould from typed values: how evenly a row of cooling holes cools a wall, the force and the pins that push a part off its core, and the radii of runner branches that fill alike."),
    when: en("Before the holes, pins and runners are drawn, to choose their sizes; a study of heat or filling then checks the real shape."),
    steps: &[
        en("Click Mould Numbers and choose Cooling holes, Ejector pins or Runners."),
        en("Type the sizes, and the values of your steel, plastic and cycle. Those that differ from shop to shop begin at 0 and must be typed."),
        en("Read the results under them; they follow every change. OK keeps the usual values for the next time."),
    ],
    inputs: &[
        en("Cooling holes: a flat wall that takes up heat evenly over equal holes. Near inner corners of a core the wall gets hotter than this: closer holes there, or a study of heat."),
        en("Ejector pins: a thin round sleeve on a core. For other shapes it gives the order of size only."),
        en("Runners: a main runner with equal stretches and a branch at the end of each. The last branch is chosen, the others follow."),
    ],
    creates: en("Nothing: numbers to choose sizes by."),
    shortcuts: NONE,
    tips: en("A runner that parts evenly into ways of equal length needs no such sum and stays in balance for every melt."),
    dev: Dev {
        code: "commands::mould_numbers (MouldNumbers); kangal_mould::tool",
        files: &[
            "crates/kangal-cmd-make/src/commands/mould_numbers.rs",
            "crates/kangal-mould/src/tool/cooling.rs",
            "crates/kangal-mould/src/tool/eject.rs",
            "crates/kangal-mould/src/tool/runner.rs",
        ],
        events: "run; set_field f_mn_kind (Choice), f_mn_hole / _pitch / _depth / _core / _long / _wall / _pin / _free / _main / _stretch / _tap / _last (Length), f_mn_draft (Angle), f_mn_heat / _conductivity / _transfer / _shrink / _plastic / _friction / _steel / _sideways / _flow / _thickness / _power (Number), f_mn_pins / f_mn_taps (Integer), f_mn_closed (Bool); ok / cancel",
        data: "none; Cx::memory (kept rows)",
        kernel: "kangal_mould::tool::{Row, Sleeve, Pins, balance}",
        tests: &[
            "crates/kangal-commands/tests/making/session_mould_numbers_tests.rs::the_numbers_of_a_mould",
            "crates/kangal-mould/src/tool/cooling.rs::a_row_of_holes_cools_a_wall",
            "crates/kangal-mould/src/tool/runner.rs::taps_ask_for_the_same_pressure",
        ],
        notes: &["docs/design/mould-details.md"],
    },
};
