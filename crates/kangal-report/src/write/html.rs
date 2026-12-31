// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report as one HTML page that needs no other file and no network.
//! Design note: docs/design/analysis-report.md.

use std::fmt::Write;

use super::{cell, head_rows, heads, numbers, title};
use crate::base64;
use crate::check::{check, ReportError};
use crate::escape::html as esc;
use crate::model::{Block, KeyValue, Level, Report, Settings, Table};
use crate::number::{Numbers, Style};
use crate::outline::{Item, Outline, Placed};
use crate::picture::{Picture, PictureFormat, PictureWidth};
use crate::text;

const STYLE: &str = include_str!("report.css");
/// Charts with more rows of values than this show none below them; the CSV files have them all.
const MOST_VALUES: usize = 60;

/// Writes the page. The same report and settings always give the same bytes.
pub fn to_html(report: &Report, settings: &Settings) -> Result<String, ReportError> {
    check(report, settings)?;
    let outline = Outline::new(report, settings);
    let mut w = Writer {
        numbers: numbers(settings),
        out: String::new(),
    };
    let title = esc(title(&report.info));
    // The policy forbids every request, whatever a later change puts into the page.
    w.line(&format!(
        "<!DOCTYPE html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         img-src data:; style-src 'unsafe-inline'\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"generator\" content=\"{}\">\n<title>{title}</title>\n\
         <style>\n{STYLE}</style>\n</head>",
        text::LANGUAGE,
        text::GENERATOR,
    ));
    let class = match settings.section_pages {
        true => " class=\"section-pages\"",
        false => "",
    };
    w.line(&format!(
        "<body{class}>\n<main>\n<header>\n<h1>{title}</h1>"
    ));
    if let Some(subtitle) = &report.info.subtitle {
        w.line(&format!("<p class=\"subtitle\">{}</p>", esc(subtitle)));
    }
    w.line("<dl>");
    for (name, value) in head_rows(&report.info, &outline) {
        w.line(&format!("<dt>{}</dt><dd>{}</dd>", esc(&name), esc(&value)));
    }
    w.line("</dl>\n</header>");
    if settings.contents {
        w.contents(&outline);
    }
    for section in &outline.sections {
        w.section(section, &outline);
    }
    w.line("</main>\n</body>\n</html>");
    Ok(w.out)
}

/// The paragraphs of a text: parted by empty lines.
pub(super) fn paragraphs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![String::new()];
    for line in text.lines() {
        if line.trim().is_empty() {
            out.push(String::new());
        } else if let Some(last) = out.last_mut() {
            if !last.is_empty() {
                last.push('\n');
            }
            last.push_str(line);
        }
    }
    out.retain(|p| !p.is_empty());
    out
}

struct Writer {
    numbers: Numbers,
    out: String,
}

impl Writer {
    fn line(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn contents(&mut self, outline: &Outline) {
        self.line(&format!("<nav>\n<h2>{}</h2>\n<ul>", text::CONTENTS));
        for s in &outline.sections {
            let _ = write!(
                self.out,
                "<li><a href=\"#{}\"><span>{}</span> {}</a>",
                s.anchor,
                s.number,
                esc(s.title)
            );
            let headings: Vec<(usize, &str)> = s
                .items
                .iter()
                .filter_map(|i| match i.block {
                    Block::Heading(t) => Some((i.number, t.as_str())),
                    _ => None,
                })
                .collect();
            if !headings.is_empty() {
                self.line("\n<ul>");
                for (n, t) in headings {
                    self.line(&format!(
                        "<li><a href=\"#{}-{n}\"><span>{}.{n}</span> {}</a></li>",
                        s.anchor,
                        s.number,
                        esc(t)
                    ));
                }
                self.out.push_str("</ul>");
            }
            self.line("</li>");
        }
        self.line("</ul>\n</nav>");
    }

    fn section(&mut self, section: &Placed, outline: &Outline) {
        self.line(&format!(
            "<section id=\"{}\">\n<h2><span>{}</span> {}</h2>",
            section.anchor,
            section.number,
            esc(section.title)
        ));
        if section.gathers {
            for w in outline.gathered() {
                let place = esc(&text::from_section(
                    w.place.as_ref().map(|p| p.0),
                    w.section,
                ));
                let place = match &w.place {
                    Some((_, anchor)) => format!("<a href=\"#{anchor}\">{place}</a>"),
                    None => place,
                };
                self.remark(w.level, w.text, &format!(" <small>{place}</small>"));
            }
        }
        if section.items.is_empty() && !section.gathers {
            self.line(&format!("<p>{}</p>", text::EMPTY_SECTION));
        }
        for item in &section.items {
            self.item(section, item);
        }
        self.line("</section>");
    }

    fn item(&mut self, section: &Placed, item: &Item) {
        let n = item.number;
        match item.block {
            Block::Heading(t) => self.line(&format!(
                "<h3 id=\"{}-{n}\"><span>{}.{n}</span> {}</h3>",
                section.anchor,
                section.number,
                esc(t)
            )),
            Block::Text(t) => {
                for p in paragraphs(t) {
                    self.line(&format!("<p>{}</p>", esc(&p).replace('\n', "<br>\n")));
                }
            }
            Block::List(rows) => {
                self.line("<ul>");
                for row in rows {
                    self.line(&format!("<li>{}</li>", esc(row)));
                }
                self.line("</ul>");
            }
            Block::KeyValues(rows) => self.key_values(rows),
            Block::Table(t) => {
                let caption = numbered(text::TABLE, n, &t.caption);
                self.table(t, &format!(" id=\"table-{n}\""), &caption);
            }
            Block::LineChart(c) => {
                self.chart(n, &c.svg(&self.numbers), &c.caption, &c.table());
            }
            Block::BarChart(c) => {
                self.chart(n, &c.svg(&self.numbers), &c.caption, &c.table());
            }
            Block::Picture(p) => self.picture(n, p),
            Block::ColourScale(s) => {
                let svg = s.svg(&self.numbers);
                self.line(&format!("<div class=\"scale\">{svg}</div>"));
            }
            Block::Note(note) => self.remark(note.level, &note.text, ""),
        }
    }

    /// `more` is HTML already.
    fn remark(&mut self, level: Level, text: &str, more: &str) {
        let class = match level {
            Level::Note => "note",
            Level::Warning => "note warning",
            Level::Critical => "note critical",
        };
        self.line(&format!(
            "<p class=\"{class}\"><strong>{}:</strong> {}{more}</p>",
            text::level(level),
            esc(text).replace('\n', "<br>\n")
        ));
    }

    fn key_values(&mut self, rows: &[KeyValue]) {
        let notes = rows.iter().any(|r| !r.note.is_empty());
        self.line("<div class=\"wide\"><table class=\"values\"><tbody>");
        for r in rows {
            let value = r.value.write(&self.numbers, true, Style::Print);
            let note = match notes {
                true => format!("<td class=\"source\">{}</td>", esc(&r.note)),
                false => String::new(),
            };
            self.line(&format!(
                "<tr><th scope=\"row\">{}</th><td>{}</td>{note}</tr>",
                esc(&r.name),
                esc(&value)
            ));
        }
        self.line("</tbody></table></div>");
    }

    /// `id` is an attribute or empty, `caption` is HTML already.
    fn table(&mut self, table: &Table, id: &str, caption: &str) {
        let side: Vec<&str> = (0..table.columns.len())
            .map(|i| match table.is_numeric(i) {
                true => " class=\"n\"",
                false => "",
            })
            .collect();
        self.line(&format!("<div class=\"wide\"><table{id}>"));
        if !caption.is_empty() {
            self.line(&format!("<caption>{caption}</caption>"));
        }
        self.out.push_str("<thead><tr>");
        for (head, side) in heads(table, &self.numbers).iter().zip(&side) {
            let _ = write!(self.out, "<th scope=\"col\"{side}>{}</th>", esc(head));
        }
        self.line("</tr></thead>\n<tbody>");
        let rows = table.rows.iter().map(|r| ("<tr>", r));
        let totals = table.totals.iter().map(|r| ("<tr class=\"total\">", r));
        for (open, row) in rows.chain(totals) {
            self.out.push_str(open);
            for (i, value) in row.iter().enumerate() {
                let text = cell(table, i, value, &self.numbers, Style::Print);
                let _ = write!(self.out, "<td{}>{}</td>", side[i], esc(&text));
            }
            self.line("</tr>");
        }
        self.line("</tbody></table></div>");
    }

    /// `svg` comes from this crate and has its texts escaped.
    fn chart(&mut self, n: usize, svg: &str, caption: &str, values: &Table) {
        self.line(&format!("<figure id=\"figure-{n}\">\n{svg}"));
        let caption = numbered(text::FIGURE, n, caption);
        self.line(&format!("<figcaption>{caption}</figcaption>"));
        if values.rows.len() <= MOST_VALUES {
            self.line(&format!("<details><summary>{}</summary>", text::VALUES));
            self.table(values, "", "");
            self.line("</details>");
        }
        self.line("</figure>");
    }

    fn picture(&mut self, n: usize, picture: &Picture) {
        let class = match picture.width {
            PictureWidth::Full => "",
            PictureWidth::Half => " class=\"half\"",
        };
        let mime = PictureFormat::of(&picture.bytes).map_or("image/png", |f| f.mime());
        self.line(&format!(
            "<figure id=\"figure-{n}\"{class}>\n<div class=\"marked\"><img alt=\"{}\" \
             src=\"data:{mime};base64,{}\">",
            esc(picture.alt()),
            base64::encode(&picture.bytes)
        ));
        for label in &picture.labels {
            let [x, y] = label.at.map(|v| 100.0 * v.clamp(0.0, 1.0));
            // Towards the middle, so that none leaves the picture.
            let side = if x > 60.0 { " class=\"left\"" } else { "" };
            self.line(&format!(
                "<span{side} style=\"left:{x:.1}%;top:{y:.1}%\">{}</span>",
                esc(&label.text)
            ));
        }
        self.line("</div>");
        if let Some(scale) = &picture.scale {
            let svg = scale.svg(&self.numbers);
            self.line(&svg);
        }
        let caption = numbered(text::FIGURE, n, &picture.caption);
        self.line(&format!("<figcaption>{caption}</figcaption>\n</figure>"));
    }
}

/// `Figure 3. caption` as HTML.
fn numbered(kind: &str, number: usize, caption: &str) -> String {
    format!("<b>{kind} {number}.</b> {}", esc(caption))
}
