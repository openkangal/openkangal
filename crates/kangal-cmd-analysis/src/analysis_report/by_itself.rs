// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report made anew after a run, without its window
//! (docs/design/study-projects.md, "Reports by themselves"): on all studies
//! and as it was set in Report. The workspace stores it beside the analysis.

use super::{html, Report};
use crate::analysis::Study;
use crate::command::Cx;

/// Writes it when the analysis asks for it.
pub(crate) fn by_itself(cx: &mut Cx) {
    let Some(a) = cx.doc.analysis() else { return };
    let Some(setup) = a.report.as_ref().filter(|r| r.by_itself) else {
        return;
    };
    let studies: Vec<&Study> = a.studies.iter().collect();
    let content = Report {
        lang: cx.options.language,
        f: &cx.options.reading_format(),
        a,
        sources: &cx.analysis,
        setup,
        studies: &studies,
        pictures: cx.options.flag(&crate::settings::REPORT_PICTURES),
    };
    match html(&content, &cx.doc.state.name) {
        Ok(text) => cx.analysis.report = Some(text),
        Err(why) => {
            log::warn!(target: "kangal_core::analysis", "no report: {why}");
            cx.note = Some(("ana_note_no_report", why));
        }
    }
}
