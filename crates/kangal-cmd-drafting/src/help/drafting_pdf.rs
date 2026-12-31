// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entry of PDF of Sheets (docs/design/drafting.md, section 5).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "drw_export_pdf",
    summary: en("Writes chosen sheets of the drawing as PDF, in colour or in black, in one file or one for each sheet."),
    when: en("To send only some sheets, or to file them by drawing number and revision. For the whole drawing in one step use File > Export PDF."),
    steps: &[
        en("Choose the sheets: all, the active one, or these, by their numbers or by a click in the list."),
        en("Choose black and white, and one file or one for each sheet."),
        en("Check the file name and click OK."),
    ],
    inputs: &[
        en("Sheets: numbers and runs, such as 1, 3-5."),
        en("Black and white: every line, text and area in black; white areas stay white."),
        en("File name: the drawing number and the revision of the title block are proposed. With one file for each sheet the name of the sheet follows."),
    ],
    creates: en("PDF files at the true paper sizes; the drawing is not changed. You are asked where the first file goes; the others go beside it, and none of them replaces a file that is there."),
    shortcuts: NONE,
    tips: en("Black and white and the files are kept for the next time."),
    dev: Dev {
        code: "commands::export_pdf::ExportPdf; export::pdf::{in_black, write}; FileRequest::ExportFiles",
        files: &[
            "crates/kangal-cmd-drafting/src/commands/export_pdf.rs",
            "crates/kangal-exchange/src/export/pdf.rs",
            "crates/kangal-core/src/drawing_display.rs",
        ],
        events: "run; set_field (f_drw_pdf_which, f_drw_pdf_files Choice, f_drw_pdf_black Bool); set_field_text (f_drw_pdf_numbers, f_drw_pdf_name); select_row (f_drw_pdf_sheets); ok, for an agent with a path",
        data: "ToolMemory::rows",
        kernel: "",
        tests: &["crates/kangal-commands/tests/drafting/session_drawing_pdf_tests.rs::two_sheets_of_three_go_into_one_file_in_black"],
        notes: &["docs/design/drafting.md"],
    },
}];
