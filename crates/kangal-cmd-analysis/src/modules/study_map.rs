// SPDX-License-Identifier: AGPL-3.0-or-later
//! Study Map, the way back to the first page of an analysis
//! (docs/design/study-map.md). A part of module `analysis`.

use super::study_map_text::TEXT;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

pub(super) fn register(r: &mut Registrar) {
    // The session runs it: it only changes the page.
    r.command(Cmd::new("ana_map").on(ANA));
    r.item("tb_ana_cases", 5, "ana_map");
    r.help(crate::help::study_map::ENTRIES);
    r.strings(TEXT);
}
