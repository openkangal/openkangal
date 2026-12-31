// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a drawing shows on the screen only (docs/design/shop-notes.md): a
//! dotted line under a typed value that differs from the part, and what a
//! dimension or hole note said before the part changed. Nothing of it is
//! printed or written to a file.

use crate::drawing::View;
use crate::drawing_annot::{view_strokes, AnnotKind};
use crate::drawing_dim::{bounds, dimension_strokes};
use crate::session::Session;
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, Pen, Prim, Stroke};

/// Typed over a value, and changed since it was last confirmed.
const TYPED: [u8; 3] = [200, 90, 0];
const CHANGED: [u8; 3] = [0, 110, 200];
/// Sheet mm: a dot and the space after it, and the letters of old values.
const DOT: [f64; 2] = [0.6, 1.2];
const LETTERS: f64 = 2.5;

fn pen(color: [u8; 3]) -> Pen {
    Pen {
        width: 0.35,
        color,
        ..Pen::default()
    }
}

/// The box of the texts among `strokes`, else of all of them.
fn text_box(strokes: &[Stroke]) -> Option<(DVec2, DVec2)> {
    let texts = strokes
        .iter()
        .filter(|s| matches!(s.prim, Prim::Text { .. }));
    let texts: Vec<Stroke> = texts.cloned().collect();
    bounds(&texts).or_else(|| bounds(strokes))
}

fn dotted(a: DVec2, b: DVec2, out: &mut Vec<Stroke>) {
    let long = a.distance(b);
    let d = (b - a).normalize_or_zero();
    let mut at = 0.0;
    while at < long {
        let prim = Prim::Line {
            a: a + d * at,
            b: a + d * (at + DOT[0]).min(long),
        };
        out.push(Stroke {
            prim,
            pen: pen(TYPED),
        });
        at += DOT[0] + DOT[1];
    }
}

fn before(said: &str, (lo, _): (DVec2, DVec2), out: &mut Vec<Stroke>) {
    let was = crate::i18n::tr(crate::i18n::Lang::default(), "drw_screen_was");
    out.push(Stroke {
        prim: Prim::Text {
            at: lo - DVec2::new(0.0, 1.4 * LETTERS),
            height: LETTERS,
            angle: 0.0,
            anchor: Anchor::BottomLeft,
            text: was.replacen("{}", &said.replace('\n', " / "), 1),
        },
        pen: pen(CHANGED),
    });
}

fn of_view(v: &View, out: &mut Vec<Stroke>) {
    let words = v.words();
    for d in &v.dimensions {
        let typed = d.hides_measure(&words);
        if !typed && d.was.is_none() {
            continue;
        }
        let Some((lo, hi)) = text_box(&dimension_strokes(v, d)) else {
            continue;
        };
        if typed {
            let under = lo.y - 0.5;
            dotted(DVec2::new(lo.x, under), DVec2::new(hi.x, under), out);
        }
        if let Some(was) = &d.was {
            before(was, (lo, hi), out);
        }
    }
    for a in &v.annotations {
        if let AnnotKind::HoleNote { was: Some(was), .. } = &a.kind {
            if let Some(b) = text_box(&view_strokes(v, a)) {
                before(was, b, out);
            }
        }
    }
}

impl Session {
    /// What is drawn over the active sheet on the screen, sheet mm; nothing
    /// while a command shows a sheet of its own.
    pub fn drawing_screen_marks(&self) -> Vec<Stroke> {
        let other = self.active.as_ref().and_then(|c| c.sheet_instead());
        let mut out = Vec::new();
        if let (Some(d), None) = (self.cx.doc.drawing(), other) {
            d.active().views.iter().for_each(|v| of_view(v, &mut out));
        }
        out
    }
}
