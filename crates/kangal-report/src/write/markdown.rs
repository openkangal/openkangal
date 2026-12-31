// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report as Markdown, with pictures and charts as files beside it.
//! Design note: docs/design/analysis-report.md.

use super::{cell, head_rows, heads, numbers, title, ReportFile};
use crate::check::{check, ReportError};
use crate::escape::markdown as esc;
use crate::model::{Block, KeyValue, Report, Settings, Table};
use crate::number::{Numbers, Style};
use crate::outline::{Outline, Placed};
use crate::picture::PictureFormat;
use crate::text;

/// Folder of the figures, relative to the text.
const FOLDER: &str = "figures";

/// The text, and the figures it points to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Markdown {
    pub text: String,
    pub files: Vec<ReportFile>,
}

/// Writes the same content as [`crate::to_html`], with the same numbers of figures and tables.
pub fn to_markdown(report: &Report, settings: &Settings) -> Result<Markdown, ReportError> {
    check(report, settings)?;
    let outline = Outline::new(report, settings);
    let mut w = Writer {
        numbers: numbers(settings),
        parts: vec![format!("# {}", esc(title(&report.info)))],
        files: Vec::new(),
    };
    if let Some(subtitle) = &report.info.subtitle {
        w.parts.push(esc(subtitle));
    }
    let rows = head_rows(&report.info, &outline);
    let rows = rows
        .iter()
        .map(|(n, v)| format!("- {}: {}", esc(n), esc(v)));
    w.parts.push(rows.collect::<Vec<_>>().join("\n"));
    if settings.contents {
        let line = |s: &Placed| format!("- {} {}", s.number, esc(s.title));
        let lines: Vec<String> = outline.sections.iter().map(line).collect();
        w.parts.push(format!("## {}", text::CONTENTS));
        w.parts.push(lines.join("\n"));
    }
    for section in &outline.sections {
        w.section(section, &outline);
    }
    Ok(Markdown {
        text: w.parts.join("\n\n") + "\n",
        files: w.files,
    })
}

struct Writer {
    numbers: Numbers,
    /// Blocks of the text, parted by empty lines in the end.
    parts: Vec<String>,
    files: Vec<ReportFile>,
}

impl Writer {
    fn section(&mut self, section: &Placed, outline: &Outline) {
        self.parts
            .push(format!("## {} {}", section.number, esc(section.title)));
        if section.gathers {
            for w in outline.gathered() {
                let place = text::from_section(w.place.as_ref().map(|p| p.0), w.section);
                self.remark(text::level(w.level), &format!("{} ({place})", w.text));
            }
        }
        if section.items.is_empty() && !section.gathers {
            self.parts.push(text::EMPTY_SECTION.to_string());
        }
        for item in &section.items {
            let n = item.number;
            match item.block {
                Block::Heading(t) => {
                    let line = format!("### {}.{n} {}", section.number, esc(t));
                    self.parts.push(line);
                }
                Block::Text(t) => {
                    let paragraphs = super::html::paragraphs(t);
                    self.parts.extend(paragraphs.iter().map(|p| esc(p)));
                }
                Block::List(rows) => {
                    let rows: Vec<String> = rows.iter().map(|r| format!("- {}", esc(r))).collect();
                    self.parts.push(rows.join("\n"));
                }
                Block::KeyValues(rows) => self.key_values(rows),
                Block::Table(t) => {
                    self.caption(text::TABLE, n, &t.caption);
                    self.table(t);
                }
                Block::LineChart(c) => {
                    self.figure(n, "svg", c.svg(&self.numbers).into_bytes(), &c.caption);
                    self.caption(text::FIGURE, n, &c.caption);
                }
                Block::BarChart(c) => {
                    self.figure(n, "svg", c.svg(&self.numbers).into_bytes(), &c.caption);
                    self.caption(text::FIGURE, n, &c.caption);
                }
                Block::Picture(p) => {
                    let format = PictureFormat::of(&p.bytes).map_or("png", |f| f.extension());
                    self.figure(n, format, p.bytes.clone(), p.alt());
                    if let Some(scale) = &p.scale {
                        let bytes = scale.svg(&self.numbers).into_bytes();
                        self.file(format!("figure-{n}-scale.svg"), bytes, &scale.label);
                    }
                    self.caption(text::FIGURE, n, &p.caption);
                }
                Block::ColourScale(s) => {
                    let place = self.files.len() + 1;
                    let bytes = s.svg(&self.numbers).into_bytes();
                    self.file(format!("scale-{place}.svg"), bytes, &s.label);
                }
                Block::Note(note) => self.remark(text::level(note.level), &note.text),
            }
        }
    }

    fn remark(&mut self, level: &str, text: &str) {
        self.parts.push(format!("> **{level}:** {}", esc(text)));
    }

    fn caption(&mut self, kind: &str, number: usize, caption: &str) {
        self.parts
            .push(format!("**{kind} {number}.** {}", esc(caption)));
    }

    fn figure(&mut self, number: usize, extension: &str, bytes: Vec<u8>, alt: &str) {
        self.file(format!("figure-{number}.{extension}"), bytes, alt);
    }

    fn file(&mut self, name: String, bytes: Vec<u8>, alt: &str) {
        let name = format!("{FOLDER}/{name}");
        self.parts.push(format!("![{}]({name})", esc(alt)));
        self.files.push(ReportFile { name, bytes });
    }

    fn key_values(&mut self, rows: &[KeyValue]) {
        let notes = rows.iter().any(|r| !r.note.is_empty());
        let mut lines = vec![format!("| {} | {} |", text::NAME, text::VALUE)];
        lines.push("|---|---|".to_string());
        if notes {
            lines[0] += &format!(" {} |", text::NOTE);
            lines[1] += "---|";
        }
        for r in rows {
            let value = r.value.write(&self.numbers, true, Style::Print);
            let mut line = format!("| {} | {} |", esc(&r.name), esc(&value));
            if notes {
                line += &format!(" {} |", esc(&r.note));
            }
            lines.push(line);
        }
        self.parts.push(lines.join("\n"));
    }

    fn table(&mut self, table: &Table) {
        let row = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
        let heads = heads(table, &self.numbers);
        let mut lines = vec![row(heads.iter().map(|h| esc(h)).collect())];
        let sides = (0..heads.len()).map(|i| match table.is_numeric(i) {
            true => "---:|",
            false => "---|",
        });
        lines.push(format!("|{}", sides.collect::<String>()));
        for (values, total) in table
            .rows
            .iter()
            .map(|r| (r, false))
            .chain(table.totals.iter().map(|r| (r, true)))
        {
            let cells = values.iter().enumerate().map(|(i, v)| {
                let text = esc(&cell(table, i, v, &self.numbers, Style::Print));
                match total && !text.is_empty() {
                    true => format!("**{text}**"),
                    false => text,
                }
            });
            lines.push(row(cells.collect()));
        }
        self.parts.push(lines.join("\n"));
    }
}
