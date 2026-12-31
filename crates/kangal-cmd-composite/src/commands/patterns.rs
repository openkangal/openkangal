// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat patterns of all plies as one drawing for the cutter, one above
//! the other, each with its name and an arrow along the fibres.

use crate::layup::{BookRow, Cut};
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, LineType, Pen, Prim, Sheet, Stroke};

/// Between two patterns, and around them, mm.
const GAP: f64 = 20.0;
/// Height of the names, mm.
const TEXT: f64 = 5.0;
/// Length of the arrow and of its head, mm.
const ARROW: [f64; 2] = [30.0, 5.0];

fn stroke(prim: Prim) -> Stroke {
    Stroke {
        prim,
        pen: Pen::default(),
    }
}

/// A line that is not cut. A cutter goes by the layer, and in the file the
/// kind of line decides the layer: only outlines are full lines.
fn mark(a: DVec2, b: DVec2) -> Stroke {
    let pen = Pen {
        line: LineType::Chain,
        ..Pen::default()
    };
    Stroke {
        prim: Prim::Line { a, b },
        pen,
    }
}

/// The outline moved by `by`, with the arrow and the name as large as on a sheet
/// that is drawn `scale` times as large.
pub(super) fn pattern(cut: &Cut, name: &str, by: DVec2, scale: f64, out: &mut Vec<Stroke>) {
    let [long, head] = ARROW.map(|l| l / scale);
    let text = TEXT / scale;
    for own in &cut.pattern.loops {
        let sides = own.iter().flat_map(|s| &s[..s.len() - 1]);
        out.push(stroke(Prim::Polyline {
            points: sides.map(|p| *p + by).collect(),
            closed: true,
        }));
    }
    let [low, high] = cut.pattern.bounds();
    let middle = 0.5 * (low + high) + by;
    let tip = middle + DVec2::X * 0.5 * long;
    out.push(mark(middle - DVec2::X * 0.5 * long, tip));
    for side in [1.0, -1.0] {
        let end = DVec2::new(-head, 0.4 * side * head);
        out.push(mark(tip, tip + end));
    }
    if name.is_empty() {
        return;
    }
    out.push(stroke(Prim::Text {
        at: DVec2::new(low.x + by.x, high.y + by.y + 0.4 * text),
        text: name.to_owned(),
        height: text,
        angle: 0.0,
        anchor: Anchor::BottomLeft,
    }));
}

/// All plies at 1:1, or those cut from the roll `material`. `None` when one of
/// them has no pattern to cut: a file without it would look complete.
pub fn drawing(rows: &[BookRow], material: Option<&str>) -> Option<Sheet> {
    let own = |r: &&BookRow| material.is_none_or(|m| r.material == m);
    let cuts = rows
        .iter()
        .filter(own)
        .map(|r| Some((r.laid.as_ref().ok()?, &r.name)));
    let cuts: Vec<(&Cut, &String)> = cuts.collect::<Option<_>>()?;
    let mut strokes = Vec::new();
    let mut size = DVec2::splat(GAP);
    for (cut, name) in cuts {
        let [low, high] = cut.pattern.bounds();
        pattern(cut, name, DVec2::new(GAP, size.y) - low, 1.0, &mut strokes);
        size.x = size.x.max(high.x - low.x + 2.0 * GAP);
        size.y += high.y - low.y + TEXT + GAP;
    }
    (!strokes.is_empty()).then_some(Sheet { size, strokes })
}
