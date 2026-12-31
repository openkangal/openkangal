// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Nest on Sheets (docs/design/nesting.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[NEST];

const NEST: ToolHelp = ToolHelp {
    id: "make_nest",
    summary: en("Lays the flat patterns of the part's sheet metal bodies on stock sheets and writes a cut file for each sheet."),
    when: en("Before sheets are bought or cut: to see how many are needed, how much of them is used, and to give the cutter whole sheets."),
    steps: &[
        en("Click Nest on Sheets. Every sheet metal body is listed; type how many you want of each, 0 for none."),
        en("Type the size of the sheets, the gap between parts and the free border."),
        en("Say how parts may be turned. Not at all or by half a turn keeps the direction of rolling."),
        en("Click a sheet in the list to see it. Save this sheet as DXF writes it at full size, its origin at the corner of the sheet."),
        en("Take this share into Shop Values makes the price of sheet metal parts count with it."),
    ],
    inputs: &[
        en("Parts of another thickness or material get sheets of their own."),
        en("Other orders tried, under More: more take longer and use the sheets better."),
    ],
    creates: en("Nothing in the part. In the file only the outlines are on the layer that is cut; the bend lines and the edge of the stock are on layers of their own."),
    shortcuts: NONE,
    tips: en("The distances said below the picture are measured on the finished layout. Curves are laid as polygons, so round parts keep up to 0.6 percent of their size more distance than asked. Leads, bridges and common cuts are not made. The counts are not kept with the part."),
    dev: Dev {
        code: "commands::nesting (Nesting)",
        files: &[
            "crates/kangal-cmd-make/src/commands/nesting.rs",
            "crates/kangal-make/src/nest/mod.rs",
            "crates/kangal-make/src/nest/place.rs",
            "crates/kangal-make/src/nest/polygon.rs",
            "crates/kangal-make/src/nest/improve.rs",
        ],
        events: "run; set_cell f_nest_parts[Name, Count]; set_field f_nest_length / f_nest_width / f_nest_gap / f_nest_border (Length), f_nest_turns (Choice), f_nest_bends / f_nest_openings (Bool), f_nest_tries (Integer), f_nest_sheets (List: a row); press f_nest_save / f_nest_share; ok keeps the sizes / cancel",
        data: "none; the preference make_shop (SheetNest) by f_nest_share",
        kernel: "kangal_make::nest over kangal_kernel::sheet::FlatPattern",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_nest_tests.rs::plates_are_laid_and_written_for_the_cutter",
            "crates/kangal-make/src/tests/nest.rs::equal_rectangles_fill_the_sheet",
        ],
        notes: &["docs/design/nesting.md"],
    },
};
