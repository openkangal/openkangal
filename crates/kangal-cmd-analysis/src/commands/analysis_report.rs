// SPDX-License-Identifier: AGPL-3.0-or-later
//! Report (docs/design/analysis-results-kept.md, "Report"): writes an HTML
//! file about one study or all of them; the front end asks where it goes,
//! as for every export. Title, author, notes, target and sections stay in
//! the analysis for the next report.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_setup::write;
use crate::analysis::{ReportSection, ReportSetup, Study};
use crate::analysis_report::{html, Report as Content};
use crate::analysis_state::{status, Status};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request,
};
use crate::i18n::{tr, Lang};

const PICTURES: &str = "f_ana_pictures";
const TITLE: &str = "f_ana_rep_title";
const AUTHOR: &str = "f_ana_rep_author";
const NOTES: &str = "f_ana_rep_notes";
const TARGET: &str = "f_ana_target";
const SECTIONS: &str = "f_ana_rep_sections";
const IN_OUT: &str = "f_ana_rep_in_out";
const UP: &str = "f_ana_rep_up";
const DOWN: &str = "f_ana_rep_down";
const BY_ITSELF: &str = "f_ana_rep_by_itself";

pub struct Report {
    cases: Cases,
    /// All the studies, not the chosen one.
    all: bool,
    pictures: bool,
    setup: ReportSetup,
    sections: Vec<(ReportSection, bool)>,
    section: Option<usize>,
    /// The studies that go in without values.
    stale: String,
    lang: Lang,
}

impl Default for Report {
    fn default() -> Self {
        Report {
            cases: Cases::default(),
            all: true,
            pictures: true,
            setup: ReportSetup::default(),
            sections: Vec::new(),
            section: None,
            stale: String::new(),
            lang: Lang::default(),
        }
    }
}

impl Report {
    fn studies<'a>(&self, cx: &'a Cx) -> Vec<&'a Study> {
        let studies = cx.doc.analysis().map_or(&[][..], |a| &a.studies);
        let chosen = |s: &&Study| self.all || self.cases.chosen() == Some(s.id);
        studies.iter().filter(chosen).collect()
    }

    fn read(&mut self, cx: &Cx) {
        self.cases.follow(cx, |_| true);
        let Some(a) = cx.doc.analysis() else { return };
        let old = |s: &&Study| status(a, s, &cx.analysis) != Status::UpToDate;
        let names: Vec<&str> = (self.studies(cx).into_iter().filter(old))
            .map(|s| s.name.as_str())
            .collect();
        self.stale = names.join(", ");
    }

    /// The setup as it is kept: sections only when they are not the usual
    /// ones.
    fn kept(&self) -> ReportSetup {
        let mut setup = self.setup.clone();
        let usual = ReportSetup::default().all_sections();
        setup.sections = if self.sections == usual {
            Vec::new()
        } else {
            self.sections.clone()
        };
        setup
    }

    fn typed(&self, key: &str) -> Option<&String> {
        match key {
            TITLE => Some(&self.setup.title),
            AUTHOR => Some(&self.setup.author),
            NOTES => Some(&self.setup.notes),
            _ => None,
        }
    }
}

impl Command for Report {
    fn id(&self) -> &'static str {
        "ana_report"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_report"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        self.setup = a.report.clone().unwrap_or_default();
        self.sections = self.setup.all_sections();
        self.all = cx.options.flag(&crate::settings::REPORT_ALL);
        self.pictures = cx.options.flag(&crate::settings::REPORT_PICTURES);
        self.lang = cx.options.language;
        self.cases = Cases::of(cx, |_| true);
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_all_field(self.all, &mut out);
        let mut push = |key, value| out.push(Field { key, value });
        push(PICTURES, FieldValue::Bool(self.pictures));
        push(BY_ITSELF, FieldValue::Bool(self.setup.by_itself));
        if !self.stale.is_empty() {
            push("f_ana_stale", FieldValue::Text);
        }
        out.push(more_heading());
        let mut push = |key, value| out.push(Field { key, value });
        push(TITLE, FieldValue::Edit);
        push(AUTHOR, FieldValue::Edit);
        push(NOTES, FieldValue::Edit);
        push(TARGET, FieldValue::Number(self.setup.target));
        push(
            SECTIONS,
            FieldValue::List {
                rows: self.sections.len(),
                selected: self.section,
            },
        );
        let last = self.sections.len().saturating_sub(1);
        let can = |on: fn(usize, usize) -> bool| FieldValue::Button {
            enabled: self.section.is_some_and(|i| on(i, last)),
        };
        push(IN_OUT, can(|_, _| true));
        push(UP, can(|i, _| i > 0));
        push(DOWN, can(|i, last| i < last));
        out
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        self.typed(key).unwrap_or(&self.stale).clone()
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let own = match key {
            TITLE => &mut self.setup.title,
            AUTHOR => &mut self.setup.author,
            NOTES => &mut self.setup.notes,
            _ => return Ok(()),
        };
        text.trim().clone_into(own);
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == SECTIONS {
            let row = |(section, on): &(ReportSection, bool)| {
                let name = tr(self.lang, section.key());
                text_row(if *on {
                    name.to_owned()
                } else {
                    tr(self.lang, "ana_rep_left_out").replacen("{}", name, 1)
                })
            };
            return self.sections.iter().map(row).collect();
        }
        let mut rows = vec![text_row(tr(self.lang, "ana_all_cases").to_owned())];
        rows.extend(self.cases.rows());
        rows
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (CASES, Some(row)) => {
                self.all = row == 0;
                self.cases.select(row.checked_sub(1));
                self.read(cx);
            }
            (SECTIONS, row) => self.section = row.filter(|r| *r < self.sections.len()),
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let Some(i) = self.section else {
            return Ok(Flow::Continue);
        };
        let to = match key {
            IN_OUT => {
                self.sections[i].1 = !self.sections[i].1;
                i
            }
            UP if i > 0 => i - 1,
            DOWN if i + 1 < self.sections.len() => i + 1,
            _ => i,
        };
        self.sections.swap(i, to);
        self.section = Some(to);
        Ok(Flow::Continue)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (PICTURES, FieldValue::Bool(on)) => self.pictures = on,
            (BY_ITSELF, FieldValue::Bool(on)) => self.setup.by_itself = on,
            (TARGET, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => self.setup.target = v,
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let setup = self.kept();
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        next.report = (setup != ReportSetup::default()).then(|| setup.clone());
        write(cx, next);
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let content = Content {
            lang: cx.options.language,
            f: &cx.options.reading_format(),
            a,
            sources: &cx.analysis,
            setup: &setup,
            studies: &self.studies(cx),
            pictures: self.pictures,
        };
        let name = &cx.doc.state.name;
        let text = html(&content, name).map_err(|why| {
            log::warn!(target: "kangal_core::analysis", "no report: {why}");
            "err_ana_report"
        })?;
        cx.file_request = Some(FileRequest::Export {
            name: format!("{name} report"),
            extension: "html",
            bytes: text.into_bytes(),
        });
        Ok(Flow::Finish)
    }
}
