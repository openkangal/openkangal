// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Saw List (docs/design/frame.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[SAW];

const SAW: ToolHelp = ToolHelp {
    id: "make_saw_list",
    summary: en("Lists the bars and plates of the frames in the part with count, length and angles, and lays the bars on the lengths they are sold in."),
    when: en("Before profiles are bought and cut for a welded frame."),
    steps: &[
        en("Click Saw List. Equal bars are one row, also when one is the other turned end for end; mirror images are rows of their own."),
        en("Type how many of the part are made, the length of the stock and the width of the saw."),
        en("Read how many stocks are needed and whether fewer are possible. Every row under Stocks says what is cut out of one."),
        en("Save the tables for the workshop: they open in a spreadsheet."),
    ],
    inputs: &[
        en("Another length: stock is sold in several lengths; the plan buys the least length in all."),
        en("The saw cut is counted between two pieces and not after the last one of a stock."),
    ],
    creates: en("Nothing in the part."),
    shortcuts: NONE,
    tips: en("The length is measured on the outside: a frame with mitres needs longer bars than the drawn lines. An end that says shaped is not one flat cut: a cope on a tube, or a corner of three mitres. Bars whose body was deleted are left out."),
    dev: Dev {
        code: "commands::saw_list (SawList); frame::saw (list); kangal_make::stock (plan)",
        files: &[
            "crates/kangal-cmd-make/src/commands/saw_list.rs",
            "crates/kangal-model/src/frame/saw.rs",
            "crates/kangal-make/src/stock/mod.rs",
            "crates/kangal-make/src/stock/search.rs",
            "crates/kangal-make/src/stock/columns.rs",
        ],
        events: "run; set_field f_saw_times (Integer), f_saw_stock / f_saw_stock2 / f_saw_stock3 / f_saw_width / f_saw_trim (Length); press f_saw_save_bars / f_saw_save_plates / f_saw_save_plan; ok keeps the sizes / cancel",
        data: "none",
        kernel: "extents::along and measure::solid_properties of the bars",
        tests: &[
            "crates/kangal-commands/tests/making/session_saw_list_tests.rs::equal_bars_are_one_row_and_go_on_stock",
            "crates/kangal-make/src/tests/stock.rs::the_search_beats_the_longest_first",
        ],
        notes: &["docs/design/frame.md"],
    },
};
