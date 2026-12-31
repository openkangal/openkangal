// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two states of a drawing over each other (docs/design/hand-over.md, "Two
//! states of a drawing"): the sheets are matched, laid out and compared by
//! their strokes (`sheet_compare`); dimensions are told by their own id, "40
//! -> 45", and views that only stand elsewhere can be laid on each other.

use crate::doc::Document;
use crate::drafting_symbols::format_number;
use crate::drawing::ItemId;
use crate::drawing_display::layout_by_view;
use crate::drawing_source::Sources;
use crate::i18n::{tr, Lang};
use crate::shape_compare::{View, BOTH, MOVED, NEWER, OLDER};
use crate::sheet_compare::{overlay, Fate, Overlay, Place, TOLERANCE};
use glam::DVec2;
use kangal_kernel::draw2d::{LineType, Pen, Prim, Sheet, Stroke};
use std::ops::Range;

struct SideView {
    id: ItemId,
    name: String,
    at: DVec2,
    strokes: Range<usize>,
    /// Its dimensions as they are written, by id.
    values: Vec<(ItemId, String)>,
}

struct SideSheet {
    id: ItemId,
    name: String,
    sheet: Sheet,
    views: Vec<SideView>,
}

/// One state of a drawing, laid out.
pub struct Side {
    title: String,
    sheets: Vec<SideSheet>,
}

impl Side {
    /// `None`: `doc` is no drawing.
    pub fn of(doc: &Document, sources: &Sources, title: String) -> Option<Side> {
        let mut sheets = Vec::new();
        for s in &doc.drawing()?.sheets {
            let (sheet, parts) = layout_by_view(doc, sources, s.id)?;
            let views = s.views.iter().zip(parts).map(|(v, (id, strokes))| {
                let value = |d: &crate::drawing_dim::Dimension| (d.id, d.label_with(v.words()));
                SideView {
                    id,
                    name: v.name.clone(),
                    at: v.position(),
                    strokes,
                    values: v.dimensions.iter().map(value).collect(),
                }
            });
            sheets.push(SideSheet {
                id: s.id,
                name: s.name.clone(),
                views: views.collect(),
                sheet,
            });
        }
        Some(Side { title, sheets })
    }
}

/// A line of the list, and where on the sheet it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub text: String,
    pub at: Option<(DVec2, DVec2)>,
}

/// One sheet of both states, or a sheet only one of them has.
#[derive(Clone, Debug)]
pub struct SheetPair {
    pub name: String,
    /// It is on one side only.
    pub alone: Option<Fate>,
    size: DVec2,
    placed: Overlay,
    /// With the views laid on each other, when one was moved.
    laid: Option<Overlay>,
    /// Values that changed, by dimension.
    values: Vec<(String, String, String)>,
    moved: Vec<(String, DVec2)>,
}

#[derive(Clone, Debug)]
pub struct DrawingComparison {
    pub old_title: String,
    pub new_title: String,
    pub sheets: Vec<SheetPair>,
}

impl DrawingComparison {
    pub fn differing(&self) -> usize {
        let differs = |s: &&SheetPair| s.alone.is_some() || !s.rows(false).is_empty();
        self.sheets.iter().filter(differs).count()
    }
}

/// `sheet` with the strokes of each view of `old` moved to where its fellow
/// of `new` stands.
fn laid_on(old: &SideSheet, new: &SideSheet) -> Sheet {
    let mut out = old.sheet.clone();
    for v in &old.views {
        let Some(other) = new.views.iter().find(|n| n.id == v.id) else {
            continue;
        };
        for s in &mut out.strokes[v.strokes.clone()] {
            s.prim = s.prim.placed(1.0, other.at - v.at);
        }
    }
    out
}

fn pair(old: &SideSheet, new: &SideSheet) -> SheetPair {
    let (mut values, mut moved) = (Vec::new(), Vec::new());
    for v in &new.views {
        let Some(was) = old.views.iter().find(|o| o.id == v.id) else {
            continue;
        };
        if v.at.distance(was.at) > TOLERANCE {
            moved.push((v.name.clone(), v.at - was.at));
        }
        for (id, value) in &v.values {
            let before = was.values.iter().find(|(o, _)| o == id);
            if let Some((_, before)) = before.filter(|(_, b)| b != value) {
                values.push((v.name.clone(), before.clone(), value.clone()));
            }
        }
    }
    SheetPair {
        name: new.name.clone(),
        alone: None,
        size: new.sheet.size.max(old.sheet.size),
        placed: overlay(&old.sheet, &new.sheet),
        laid: (!moved.is_empty()).then(|| overlay(&laid_on(old, new), &new.sheet)),
        values,
        moved,
    }
}

fn alone(s: &SideSheet, fate: Fate) -> SheetPair {
    let none = Sheet::default();
    let placed = match fate {
        Fate::OnlyOld => overlay(&s.sheet, &none),
        _ => overlay(&none, &s.sheet),
    };
    SheetPair {
        name: s.name.clone(),
        alone: Some(fate),
        size: s.sheet.size,
        placed,
        laid: None,
        values: Vec::new(),
        moved: Vec::new(),
    }
}

/// The two states compared, sheet by sheet: matched by id, for the same
/// document keeps them. `None`: cancelled.
pub fn compare(old: &Side, new: &Side) -> Option<DrawingComparison> {
    let mut sheets = Vec::new();
    for s in &new.sheets {
        if crate::progress::cancelled() {
            return None;
        }
        let was = old.sheets.iter().find(|o| o.id == s.id);
        sheets.push(was.map_or_else(|| alone(s, Fate::OnlyNew), |o| pair(o, s)));
    }
    let gone = |o: &&SideSheet| !new.sheets.iter().any(|s| s.id == o.id);
    let gone = old.sheets.iter().filter(gone);
    sheets.extend(gone.map(|o| alone(o, Fate::OnlyOld)));
    Some(DrawingComparison {
        old_title: old.title.clone(),
        new_title: new.title.clone(),
        sheets,
    })
}

fn en(key: &'static str) -> &'static str {
    tr(Lang::En, key)
}

fn number(v: f64) -> String {
    format_number(v, 0.1, '.')
}

impl SheetPair {
    /// Views were moved, so that they can be laid on each other.
    pub fn can_lay(&self) -> bool {
        self.laid.is_some()
    }

    fn overlay(&self, laid: bool) -> &Overlay {
        self.laid.as_ref().filter(|_| laid).unwrap_or(&self.placed)
    }

    /// What changed, in words; `laid`: with the views on each other.
    pub fn rows(&self, laid: bool) -> Vec<Row> {
        let row = |text| Row { text, at: None };
        if let Some(fate) = self.alone {
            let key = match fate {
                Fate::OnlyOld => "shd_only_old",
                _ => "shd_only_new",
            };
            return vec![row(en(key).to_owned())];
        }
        let mut out = Vec::new();
        for (view, before, now) in &self.values {
            out.push(row(format!("{view}: {before} -> {now}")));
        }
        for (view, by) in &self.moved {
            let text = en("shd_moved").replacen("{}", view, 1);
            let by = format!("{}, {}", number(by.x), number(by.y));
            out.push(row(text.replacen("{}", &by, 1)));
        }
        let places = self.overlay(laid).places.iter();
        out.extend(places.filter_map(|p| self.place_row(p)));
        out
    }

    /// The row of a place; `None` when the values that changed say it all.
    fn place_row(&self, p: &Place) -> Option<Row> {
        // The words that are no value told in a row of its own.
        let words = [0, 1].map(|k| {
            let told = |w: &String| {
                let mut values = self.values.iter();
                values.any(|(_, b, n)| if k == 0 { b == w } else { n == w })
            };
            let all = p.words[k].iter().filter(|w| !told(w));
            all.collect::<Vec<&String>>()
        });
        let left = |k: usize, n: usize| n - (p.words[k].len() - words[k].len());
        let (old, new) = (left(0, p.old), left(1, p.new));
        let mut said = Vec::new();
        for (key, n) in [("shd_old", old), ("shd_new", new), ("shd_pen", p.restyled)] {
            if n > 0 {
                said.push(en(key).replace("{}", &n.to_string()));
            }
        }
        if said.is_empty() {
            return None;
        }
        let at = (p.min + p.max) / 2.0;
        let mut text = format!("{}, {}: {}", number(at.x), number(at.y), said.join(", "));
        let quoted = |k: usize| {
            let all = words[k].iter().take(3).map(|w| format!("\"{w}\""));
            all.collect::<Vec<_>>().join(" ")
        };
        match (words[0].is_empty(), words[1].is_empty()) {
            (true, true) => {}
            (false, true) => text += &format!("; {} ->", quoted(0)),
            (true, false) => text += &format!("; -> {}", quoted(1)),
            _ => text += &format!("; {} -> {}", quoted(0), quoted(1)),
        }
        Some(Row {
            text,
            at: Some((p.min, p.max)),
        })
    }

    /// The sheet of both, in the colours of a comparison of shapes; `framed`:
    /// a place to point out.
    pub fn picture(&self, laid: bool, view: View, framed: Option<(DVec2, DVec2)>) -> Sheet {
        let mut strokes = Vec::new();
        // What both have first: the changes lie over it.
        for common in [true, false] {
            for p in &self.overlay(laid).pieces {
                let (color, shown) = match p.fate {
                    Fate::Common => (BOTH, view != View::Differences),
                    Fate::OnlyOld => (OLDER, view != View::Newer),
                    Fate::OnlyNew => (NEWER, view != View::Older),
                    Fate::Restyled => (MOVED, true),
                };
                if shown && (p.fate == Fate::Common) == common {
                    let mut s = p.stroke.clone();
                    s.pen.color = color;
                    strokes.push(s);
                }
            }
        }
        if let Some((min, max)) = framed {
            let (lo, hi) = (min - DVec2::splat(2.0), max + DVec2::splat(2.0));
            let points = vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
            let pen = Pen {
                line: LineType::Dashed,
                width: 0.25,
                color: [0, 0, 0],
            };
            let closed = true;
            let prim = Prim::Polyline { points, closed };
            strokes.push(Stroke { prim, pen });
        }
        Sheet {
            size: self.size,
            strokes,
        }
    }
}
