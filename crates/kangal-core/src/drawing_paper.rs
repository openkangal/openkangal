// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drawing on its way out (docs/design/hand-over.md, "The paper made at
//! release"): brought up to date on a copy, its title block filled from the
//! vault instead of by hand, and what is not Released marked so across the
//! sheet.

use crate::command::Cx;
use crate::doc::Document;
use crate::drafting_symbols::text;
use crate::drawing::{Drawing, ItemId};
use crate::drawing_display::{layout_sheet, layout_sheet_apart};
use crate::drawing_session::{reproject_view, view_out_of_date};
use crate::drawing_source::Sources;
use crate::drawing_template::RELEASED_ON;
use crate::export::{dxf, pdf};
use crate::i18n::{tr, Lang};
use kangal_kernel::draw2d::{Anchor, Pen, Sheet};
use kangal_vault::State;

/// What the vault says of the revision a drawing is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub state: State,
    /// Its letter.
    pub revision: String,
    /// Who released it and on which day.
    pub released: Option<(String, String)>,
}

impl Stamp {
    /// That of the document of `cx`; `None`: it is in no open vault.
    pub fn of(cx: &Cx) -> Option<Stamp> {
        let at = cx.vault.status.as_ref().filter(|_| cx.vault.open)?;
        let (letter, _) = kangal_vault::revision::split(&at.label)?;
        Some(Stamp {
            state: at.state,
            revision: letter.to_owned(),
            released: at.released.clone(),
        })
    }

    /// The state in words.
    pub fn words(&self) -> String {
        tr(Lang::En, &format!("vault_state_{}", self.state.key())).to_owned()
    }

    /// The same words for the document information of a PDF.
    pub fn subject(&self) -> String {
        let mut out = format!("Revision {}, {}", self.revision, self.words());
        if let Some((by, day)) = &self.released {
            out += &format!(", {day}, {by}");
        }
        out
    }
}

/// `doc` with the fields of its title block filled from `stamp`.
pub fn stamped(doc: &Document, stamp: Option<&Stamp>) -> Document {
    let mut doc = doc.clone();
    let Some(stamp) = stamp else {
        return doc;
    };
    let fields = &mut doc.state.properties.custom;
    let mut set = |key: &str, value: &str| drop(fields.insert(key.into(), value.into()));
    set("State", &stamp.words());
    set("Revision", &stamp.revision);
    if let Some((by, day)) = &stamp.released {
        set("Approved by", by);
        set(RELEASED_ON, day);
    }
    doc
}

/// Writes the state across `sheet`, unless it is Released.
fn mark(sheet: &mut Sheet, stamp: Option<&Stamp>) {
    let Some(stamp) = stamp.filter(|s| s.state != State::Released) else {
        return;
    };
    let words = stamp.words();
    let across = sheet.size.length();
    // About two thirds of the diagonal, in light grey under the drawing.
    let height = across * 0.6 / (words.chars().count().max(4) as f64 * 0.7);
    let pen = Pen {
        color: [215, 215, 215],
        ..Pen::default()
    };
    let slope = sheet.size.y.atan2(sheet.size.x);
    let word = text(sheet.size / 2.0, height, slope, Anchor::Center, &words, pen);
    sheet.strokes.insert(0, word);
}

/// Sheet `id` of `doc` as it goes onto paper; `black`: without colours.
pub fn paper_sheet(
    doc: &Document,
    sources: &Sources,
    id: ItemId,
    stamp: Option<&Stamp>,
    black: bool,
) -> Option<Sheet> {
    let mut sheet = layout_sheet(&stamped(doc, stamp), sources, id)?;
    if black {
        sheet = pdf::in_black(&sheet);
    }
    // The mark stays grey: the drawing is read through it.
    mark(&mut sheet, stamp);
    Some(sheet)
}

/// Every sheet of `doc` as one PDF.
pub fn paper(doc: &Document, sources: &Sources, stamp: Option<&Stamp>) -> Option<Vec<u8>> {
    let mut sheets = Vec::new();
    for s in &doc.drawing()?.sheets {
        sheets.push(paper_sheet(doc, sources, s.id, stamp, false)?);
    }
    let subject = stamp.map(Stamp::subject).unwrap_or_default();
    Some(pdf::write_about(&sheets, &doc.state.name, &subject))
}

/// Sheet `id` of `doc` as DXF, and how many of its dimensions are only drawn
/// there.
pub fn dxf_sheet(
    doc: &Document,
    sources: &Sources,
    id: ItemId,
    stamp: Option<&Stamp>,
) -> Option<(Vec<u8>, usize)> {
    let (sheet, apart) = layout_sheet_apart(&stamped(doc, stamp), sources, id)?;
    let text = dxf::write_with(&sheet, &apart.dims);
    Some((text.into_bytes(), apart.drawn))
}

/// Projects `views` of `d` again, those others are made from first, and
/// gives its tables the rows they have now.
pub fn renew(sources: &Sources, d: &mut Drawing, mut views: Vec<ItemId>) {
    let depth = |mut id: ItemId| {
        let up = |id: ItemId| d.view(id).and_then(|(_, v)| v.kind.parent());
        let mut n = 0;
        while let (Some(p), true) = (up(id), n < 1000) {
            (id, n) = (p, n + 1);
        }
        n
    };
    views.sort_by_key(|id| depth(*id));
    for id in views {
        reproject_view(sources, d, id);
    }
    crate::drawing_session::refresh_boms(sources, d);
    crate::session_drawing_tables::follow(sources, d);
}

/// What keeps a drawing from being right as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    /// Views behind what they show.
    pub behind: Vec<String>,
    /// Documents the views show that are not there.
    pub absent: Vec<String>,
    /// Dimensions and notes that lost what they refer to.
    pub lost: usize,
    /// Dimensions between parts a view shows moved apart.
    pub apart: usize,
}

impl Faults {
    pub fn of(d: &Drawing, sources: &Sources) -> Faults {
        let mut out = Faults::default();
        for v in d.views() {
            out.lost += crate::drawing_dim::lost_count(v);
            out.apart += crate::drawing_dim::apart_count(v);
            if view_out_of_date(sources, v) {
                out.behind.push(v.name.clone());
            }
            let Some(id) = v.source.as_deref().filter(|id| sources.get(id).is_none()) else {
                continue;
            };
            let name = d.link(id).map_or(id, |l| l.name.as_str()).to_owned();
            if !out.absent.contains(&name) {
                out.absent.push(name);
            }
        }
        out
    }

    pub fn none(&self) -> bool {
        *self == Faults::default()
    }

    /// In words.
    pub fn text(&self) -> String {
        let mut out = Vec::new();
        if !self.absent.is_empty() {
            let names = self.absent.join(", ");
            out.push(tr(Lang::En, "drw_out_absent").replace("{}", &names));
        }
        if !self.behind.is_empty() {
            let names = self.behind.join(", ");
            out.push(tr(Lang::En, "drw_out_behind").replace("{}", &names));
        }
        if self.lost > 0 {
            let n = self.lost.to_string();
            out.push(tr(Lang::En, "drw_out_lost").replace("{}", &n));
        }
        if self.apart > 0 {
            let n = self.apart.to_string();
            out.push(tr(Lang::En, "drw_out_apart").replace("{}", &n));
        }
        out.join("; ")
    }
}
