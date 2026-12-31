// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report a run wrote anew by itself (docs/design/study-projects.md,
//! "Reports by themselves"): it is stored beside the analysis it is about,
//! under a name the program gives. No file can name another place.

use super::Workspace;
use crate::command::FileRequest;
use crate::product::{file_name, folder_of};

/// Where the report of the analysis stored at `location` goes.
pub fn report_place(location: &str) -> String {
    let file = file_name(location);
    let stem = file.rsplit_once('.').map_or(file, |s| s.0);
    let name = format!("{stem} report.html");
    match folder_of(location) {
        Some(folder) => crate::file_management::join(folder, &name),
        None => name,
    }
}

impl Workspace {
    /// The next such report to store. That of an analysis without a file
    /// waits until it has one.
    pub(super) fn take_report(&mut self) -> Option<FileRequest> {
        for e in &mut self.docs {
            let Some(location) = e.session.location.as_deref() else {
                continue;
            };
            let place = report_place(location);
            let Some(text) = e.session.cx.analysis.report.take() else {
                continue;
            };
            e.session.cx.note = Some(("note_ana_report", place.clone()));
            e.session.take_note();
            self.file_doc = Some(e.id);
            return Some(FileRequest::WriteFiles {
                files: vec![(place, text)],
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::report_place;

    #[test]
    fn a_report_goes_beside_its_analysis() {
        let at = |l: &str| report_place(l);
        assert_eq!(at("C:\\work\\Bar.kanalysis"), "C:\\work\\Bar report.html");
        assert_eq!(at("/work/a.b.kanalysis"), "/work/a.b report.html");
        assert_eq!(at("Bar.kanalysis"), "Bar report.html");
    }
}
