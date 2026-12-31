// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report of an analysis (docs/design/analysis-results-kept.md,
//! "Report"): what went in, what came out, what is doubtful, and pictures,
//! in the sections and the order the user chose. A study whose solution is
//! not up to date is listed with its state and without values.
//!
//! `by_itself.rs` writes it after a run, `checks.rs` holds the study against hand calculations, `inputs.rs` writes what goes in, `results.rs` the numbers, `figures.rs`
//! the pictures and curves, `plugins.rs` what plugins computed in the part, `trust.rs` how far to trust it all; `kangal_report` lays the page out: one HTML file
//! that needs nothing outside it.

mod buckling;
mod by_itself;
mod checks;
mod fatigue;
mod figures;
mod flow;
mod form;
mod heat;
mod impact;
mod inputs;
mod materials;
mod nonlinear;
mod plugins;
mod response;
mod results;
mod rotor;
mod trust;

pub(crate) use by_itself::by_itself;

use crate::analysis::{Analysis, ReportSection, ReportSetup, Study};
use crate::analysis_source::Sources;
use crate::analysis_state::current_solution;
use crate::i18n::{tr, Lang};
use crate::picture::{Solved, Words};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_report as page;
use kangal_report::{Block, KeyValue, Level, Note, Section, SectionKind, Value};

/// What a report is made from.
pub(crate) struct Report<'a> {
    pub(crate) lang: Lang,
    /// The units and decimals of the values.
    pub(crate) f: &'a NumberFormat,
    pub(crate) a: &'a Analysis,
    pub(crate) sources: &'a Sources,
    pub(crate) setup: &'a ReportSetup,
    pub(crate) studies: &'a [&'a Study],
    /// With pictures, where the fields are at hand.
    pub(crate) pictures: bool,
}

/// A study with what is known of its solution.
struct Of<'a> {
    study: &'a Study,
    solved: Option<Solved>,
}

/// A row of a name and a value.
fn row(name: &str, value: impl Into<Value>) -> KeyValue {
    KeyValue::new(name, value)
}

fn note(level: Level, text: impl Into<String>) -> Block {
    Note::new(level, text).into()
}

/// A table as the page has it.
fn table_block(caption: &str, table: Table) -> Block {
    let cell = |c: Cell| match c {
        Cell::Text(t) => Value::Text(t),
        Cell::Number { shown, .. } => Value::Written(shown),
    };
    let mut out = page::Table::new(caption);
    out.columns = table.heads.into_iter().map(page::Column::text).collect();
    let rows = table.rows.into_iter();
    out.rows = rows.map(|r| r.into_iter().map(cell).collect()).collect();
    out.into()
}

/// The report on `r.studies` of the analysis `name` as an HTML file; the
/// reason when it cannot be written.
pub(crate) fn html(r: &Report, name: &str) -> Result<String, String> {
    let title = match r.setup.title.trim() {
        "" => format!("{} - {name}", r.t("ana_rep_title")),
        own => own.to_owned(),
    };
    let mut out = page::Report::new(title);
    let author = r.setup.author.trim();
    out.info.author = (!author.is_empty()).then(|| author.to_owned());
    let part = r.a.document.as_ref().map_or("-", |l| &l.name);
    let units = [Q::Length, Q::Force, Q::Pressure, Q::Mass]
        .map(|q| r.f.result_suffix(q).trim_start())
        .join(", ");
    let units = r.with("ana_rep_units_value", &[&units]);
    out.info.more = vec![
        (r.t("ana_rep_part").into(), part.to_owned()),
        (r.t("ana_rep_cases").into(), r.studies.len().to_string()),
        (r.t("ana_rep_units").into(), units),
    ];
    let all: Vec<Of> = (r.studies.iter())
        .map(|study| Of {
            study,
            solved: Solved::of(r.a, study, r.sources),
        })
        .collect();
    let mut settings = page::Settings::default();
    for (which, on) in r.setup.all_sections() {
        let section = r.section(which, &all);
        // Nothing to say, such as the connections of a single body.
        if section.blocks.is_empty() {
            continue;
        }
        if !on {
            // The page says that it was left out, and keeps its warnings.
            settings.hidden.push(section.id.clone());
        }
        settings.order.push(section.id.clone());
        out.push(section);
    }
    if let Some(section) = r.plugins() {
        settings.order.push(section.id.clone());
        out.push(section);
    }
    page::to_html(&out, &settings).map_err(|e| e.to_string())
}

impl<'a> Report<'a> {
    fn t(&self, key: &'static str) -> &'static str {
        tr(self.lang, key)
    }

    /// The text `key` with `values` in its gaps.
    fn with(&self, key: &'static str, values: &[&str]) -> String {
        let text = self.t(key).to_owned();
        (values.iter()).fold(text, |text, v| text.replacen("{}", v, 1))
    }

    fn words(&self) -> Words<'a> {
        Words {
            lang: self.lang,
            format: self.f,
        }
    }

    /// `(1, 2, 3) N`.
    fn triple(&self, q: Q, v: [f64; 3]) -> String {
        format!("({}){}", self.f.result_list(q, &v), self.f.result_suffix(q))
    }

    /// One section with what it says of each study.
    fn section(&self, which: ReportSection, all: &[Of]) -> Section {
        let id = which.key().trim_start_matches("ana_sec_");
        let mut out = Section::named(kind_of(which), id, self.t(which.key()));
        if which == ReportSection::Summary && !self.setup.notes.trim().is_empty() {
            out.push(Block::Text(self.setup.notes.trim().to_owned()));
        }
        if which == ReportSection::Connections {
            // They are those of the analysis, the same in every study.
            out.blocks = self.connections();
            return out;
        }
        for of in all {
            let blocks = self.blocks(which, of);
            if blocks.is_empty() {
                continue;
            }
            if all.len() > 1 {
                out.push(Block::Heading(of.study.name.clone()));
            }
            out.blocks.extend(blocks);
        }
        out
    }

    fn blocks(&self, which: ReportSection, of: &Of) -> Vec<Block> {
        match which {
            ReportSection::Summary => self.summary(of),
            ReportSection::Materials => self.material(of),
            ReportSection::Mesh => self.mesh(of),
            ReportSection::Restraints => self.restraints(of),
            ReportSection::Loads => self.loads(of),
            // Written once for all of them.
            ReportSection::Connections => Vec::new(),
            ReportSection::Results => self.results(of),
            ReportSection::Forces => self.forces(of),
            ReportSection::Pictures if self.pictures => self.figures(of),
            ReportSection::Pictures => Vec::new(),
            ReportSection::Values => {
                let mut out = self.kept_values(of);
                out.extend(self.computations(of.study));
                out.extend(self.hand_checks(of.study));
                out
            }
            ReportSection::Trust => self.trust(of),
        }
    }

    /// Has the study a solution to report?
    fn is_current(&self, of: &Of) -> bool {
        current_solution(self.a, of.study, self.sources).is_some()
    }
}

/// Where a section belongs among those of any report.
fn kind_of(which: ReportSection) -> SectionKind {
    match which {
        ReportSection::Summary => SectionKind::Summary,
        ReportSection::Materials => SectionKind::Materials,
        ReportSection::Mesh => SectionKind::Mesh,
        ReportSection::Connections => SectionKind::Connections,
        ReportSection::Restraints | ReportSection::Loads => SectionKind::Conditions,
        ReportSection::Results | ReportSection::Pictures | ReportSection::Values => {
            SectionKind::Results
        }
        ReportSection::Forces => SectionKind::Reactions,
        ReportSection::Trust => SectionKind::Other,
    }
}
