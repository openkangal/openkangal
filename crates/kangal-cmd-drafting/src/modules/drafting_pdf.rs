// SPDX-License-Identifier: AGPL-3.0-or-later
//! PDF of Sheets, a part of module `drafting` (docs/design/drafting.md,
//! section 5).

use crate::commands::export_pdf::ExportPdf;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Drafting as DRW;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("drw_export_pdf")
            .on(DRW)
            .create(|_| Box::new(ExportPdf::new())),
    );
    r.item("tb_drw_sheets", 80, "drw_export_pdf");
    r.help(crate::help::drafting_pdf::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("drw_export_pdf", "PDF of Sheets", ""),
    ("drw_export_pdf_title", "PDF of Sheets", ""),
    (
        "prompt_drw_export_pdf",
        "Choose the sheets and how they are written, then click OK",
        "",
    ),
    ("f_drw_pdf_which", "Sheets", ""),
    ("drw_pdf_all", "all", ""),
    ("drw_pdf_active", "the active one", ""),
    ("drw_pdf_these", "these", ""),
    ("f_drw_pdf_numbers", "Numbers (1, 3-5)", ""),
    ("f_drw_pdf_sheets", "Click to take in or leave out", ""),
    ("drw_pdf_in", "\u{2022}", ""),
    ("drw_pdf_out", "\u{2013}", ""),
    ("f_drw_pdf_black", "Black and white", ""),
    ("f_drw_pdf_files", "Files", ""),
    ("drw_pdf_one", "one, a page for each sheet", ""),
    ("drw_pdf_each", "one for each sheet", ""),
    ("f_drw_pdf_name", "File name", ""),
    (
        "err_drw_pdf_numbers",
        "Name at least one sheet of the drawing: 1, 3-5",
        "",
    ),
    ("err_drw_pdf_name", "Type a file name", ""),
];
