// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report as it will be written: sections chosen, ordered and numbered, warnings gathered.
//! All writers use it, so a figure has the same number in each of them.
//! Design note: docs/design/analysis-report.md.

use crate::escape::slug;
use crate::model::{Block, Level, Report, Section, SectionKind, Settings};
use crate::text;

pub(crate) struct Outline<'a> {
    pub sections: Vec<Placed<'a>>,
    /// Titles of the sections switched off.
    pub left_out: Vec<&'a str>,
    /// Every warning of the report, also those of sections switched off.
    pub warnings: Vec<Warning<'a>>,
}

pub(crate) struct Placed<'a> {
    pub number: usize,
    pub anchor: String,
    pub title: &'a str,
    pub items: Vec<Item<'a>>,
    /// Whether the warnings of the other sections are listed here.
    pub gathers: bool,
}

pub(crate) struct Item<'a> {
    /// Number of the heading, table or figure; 0 for other blocks.
    pub number: usize,
    pub block: &'a Block,
}

pub(crate) struct Warning<'a> {
    pub level: Level,
    pub text: &'a str,
    pub section: &'a str,
    /// Number and anchor of the section, when it is shown.
    pub place: Option<(usize, String)>,
    /// Given in a section about warnings, where it is shown already.
    own: bool,
}

impl<'a> Outline<'a> {
    pub fn new(report: &'a Report, settings: &Settings) -> Outline<'a> {
        let named = |list: &[String], id: &str, kind: SectionKind| {
            list.iter().position(|n| n == id || n == kind.key())
        };
        let hidden = |s: &&Section| named(&settings.hidden, &s.id, s.kind).is_some();
        let mut shown: Vec<(SectionKind, &str, Option<&Section>)> = report
            .sections
            .iter()
            .filter(|s| !hidden(s))
            .map(|s| (s.kind, s.id.as_str(), Some(s)))
            .collect();

        let gathers = report.sections.iter().any(|s| {
            s.kind != SectionKind::Warnings && s.blocks.iter().any(|b| warning(b).is_some())
        });
        let given = report
            .sections
            .iter()
            .any(|s| s.kind == SectionKind::Warnings);
        let key = SectionKind::Warnings.key();
        if gathers && !given && named(&settings.hidden, key, SectionKind::Warnings).is_none() {
            shown.push((SectionKind::Warnings, key, None));
        }
        // A stable sort: sections of one kind stay as they were given.
        shown.sort_by_key(|(kind, id, _)| {
            let place = named(&settings.order, id, *kind).unwrap_or(settings.order.len());
            (place, *kind)
        });

        // Another section may have the id the gathered warnings get.
        let taken = report.sections.iter().any(|s| slug(&s.id) == slug(key));
        let (mut tables, mut figures) = (0, 0);
        let mut sections = Vec::new();
        for (i, (kind, id, section)) in shown.iter().enumerate() {
            let mut headings = 0;
            let blocks: &'a [Block] = section.map_or(&[], |s| &s.blocks);
            let items = blocks.iter().map(|block| {
                let counter = match block {
                    Block::Heading(_) => &mut headings,
                    Block::Table(_) => &mut tables,
                    Block::LineChart(_) | Block::BarChart(_) | Block::Picture(_) => &mut figures,
                    _ => return Item { number: 0, block },
                };
                *counter += 1;
                Item {
                    number: *counter,
                    block,
                }
            });
            let items = items.collect();
            let first =
                *kind == SectionKind::Warnings && !sections.iter().any(|p: &Placed| p.gathers);
            sections.push(Placed {
                number: i + 1,
                anchor: match section {
                    None if taken => format!("section-{}-all", slug(id)),
                    _ => format!("section-{}", slug(id)),
                },
                title: section.map_or(text::WARNINGS, |s| s.title.as_str()),
                items,
                gathers: first && gathers,
            });
        }

        let mut warnings = Vec::new();
        for s in &report.sections {
            let anchor = format!("section-{}", slug(&s.id));
            let place = sections.iter().find(|p| p.anchor == anchor);
            for (level, text) in s.blocks.iter().filter_map(warning) {
                warnings.push(Warning {
                    level,
                    text,
                    section: &s.title,
                    place: place.map(|p| (p.number, p.anchor.clone())),
                    own: s.kind == SectionKind::Warnings,
                });
            }
        }
        // The worst first, otherwise in the order they were given.
        warnings.sort_by_key(|w| std::cmp::Reverse(w.level));
        Outline {
            sections,
            left_out: report
                .sections
                .iter()
                .filter(hidden)
                .map(|s| s.title.as_str())
                .collect(),
            warnings,
        }
    }

    /// The warnings a gathering section lists: those not given in a section about warnings.
    pub fn gathered(&self) -> impl Iterator<Item = &Warning<'a>> {
        self.warnings.iter().filter(|w| !w.own)
    }
}

fn warning(block: &Block) -> Option<(Level, &str)> {
    match block {
        Block::Note(n) if n.level > Level::Note => Some((n.level, &n.text)),
        _ => None,
    }
}
