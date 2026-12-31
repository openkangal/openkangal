// SPDX-License-Identifier: AGPL-3.0-or-later
//! Line Up, all lengths of a view in rows (docs/design/
//! product-drawing-options.md, Line Up).

use super::drawn_parts::{choose, drawing_of, front, ok, stepped_shaft, view};
use crate::command::SelItem;
use crate::drawing::{self, CachedPrim};
use crate::drawing_dim::{dimension_strokes, DimKind, DimOrientation, Dimension, GeomRef};
use crate::drawing_dim_arrange::texts_overlap;
use crate::workspace::Workspace;
use glam::DVec2;
use kangal_kernel::draw2d::Prim;

/// Twelve lengths along the shaft, all put where they lie over each other;
/// the view and their ids.
fn scattered() -> (Workspace, u64, Vec<u64>) {
    let mut ws = drawing_of(stepped_shaft);
    let id = front(&mut ws, 0, "1:2");
    let ends = [
        (0.0, 60.0),
        (60.0, 100.0),
        (100.0, 160.0),
        (160.0, 220.0),
        (220.0, 280.0),
        (280.0, 340.0),
        (340.0, 400.0),
        (0.0, 100.0),
        (0.0, 220.0),
        (100.0, 280.0),
        (60.0, 340.0),
        (0.0, 400.0),
    ];
    let d = ws.cx.doc.drawing_mut().unwrap();
    let mut ids = Vec::new();
    for (k, (a, b)) in ends.into_iter().enumerate() {
        let line = CachedPrim::Line {
            a: [a, 0.0],
            b: [b, 0.0],
        };
        let refs = vec![GeomRef {
            edge: [0, k],
            point: None,
            last: line,
            among: None,
            crossing: None,
        }];
        let orientation = DimOrientation::Horizontal;
        let new = d.take_id();
        let at = DVec2::new((a + b) / 2.0 + 3.0, 26.0 + 1.5 * (k % 3) as f64);
        let dim = Dimension::new(new, DimKind::Linear { orientation }, refs, at);
        d.view_mut(id).unwrap().dimensions.push(dim);
        ids.push(new);
    }
    (ws, id, ids)
}

fn lengths(ws: &Workspace, id: u64) -> Vec<Dimension> {
    let ids = view(ws, id).dimensions;
    ids.into_iter()
        .filter(|d| d.linear_frame().is_some())
        .collect()
}

/// Do two segments cross inside both?
fn cross(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> bool {
    let side = |(p, q): (DVec2, DVec2), r: DVec2| (q - p).normalize_or_zero().perp_dot(r - p);
    side(a, b.0) * side(a, b.1) < -1e-3 && side(b, a.0) * side(b, a.1) < -1e-3
}

fn faults(ws: &Workspace, id: u64) -> (usize, usize) {
    let v = view(ws, id);
    let all = lengths(ws, id);
    let lines = |d: &Dimension| -> Vec<(DVec2, DVec2)> {
        let of = |p: &Prim| match p {
            Prim::Line { a, b } => Some((*a, *b)),
            _ => None,
        };
        dimension_strokes(&v, d)
            .iter()
            .filter_map(|s| of(&s.prim))
            .collect()
    };
    let (mut over, mut crossed) = (0, 0);
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            over += usize::from(texts_overlap(&v, a, b));
            let of_b = lines(b);
            crossed += usize::from(lines(a).iter().any(|s| of_b.iter().any(|t| cross(*s, *t))));
        }
    }
    (over, crossed)
}

/// How many pairs of lengths interlock: each begins or ends inside the other.
/// On one side of the view the end line of the outer one has to cross the inner
/// one, once for every such pair, however they are ordered.
fn interlocked(all: &[Dimension]) -> usize {
    let span = |d: &Dimension| {
        let (p, q, _) = d.linear_frame().unwrap();
        (p.x.min(q.x), p.x.max(q.x))
    };
    let inside = |x: f64, (lo, hi): (f64, f64)| lo + 1e-6 < x && x < hi - 1e-6;
    let mut count = 0;
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            let (a, b) = (span(a), span(b));
            let from = inside(a.0, b) && inside(b.1, a);
            count += usize::from(from || inside(b.0, a) && inside(a.1, b));
        }
    }
    count
}

#[test]
fn twelve_scattered_lengths_come_into_rows_in_one_step() {
    let (mut ws, id, ids) = scattered();
    let before = lengths(&ws, id);
    assert!(faults(&ws, id).0 > 0, "they lie over each other");
    let depth = ws.cx.doc.undo_depth();
    // The view selected, then one click and OK.
    ws.click_empty();
    ws.cx.selection = vec![SelItem::Feature(drawing::item(id))];
    assert!(ws.run("drw_line_up"));
    ok(&mut ws);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let after = lengths(&ws, id);
    // 0-100 with 60-340, 0-220 with 100-280 and with 60-340.
    assert_eq!(interlocked(&after), 3);
    assert_eq!(faults(&ws, id), (0, 3), "no more than has to be");
    let values =
        |list: &[Dimension]| -> Vec<Option<f64>> { list.iter().map(|d| d.measured()).collect() };
    assert_eq!(values(&after), values(&before));
    // Short inside long: the whole length is the farthest out.
    let out = |d: &Dimension| d.at().y.abs();
    let whole = after.iter().find(|d| d.id == ids[11]).unwrap();
    assert!(after.iter().all(|d| out(d) <= out(whole) + 1e-9));
    // Again changes nothing.
    ws.cx.selection = vec![SelItem::Feature(drawing::item(id))];
    assert!(ws.run("drw_line_up"));
    ok(&mut ws);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
}

#[test]
fn only_the_lengths_clicked_move() {
    let (mut ws, id, ids) = scattered();
    let before = lengths(&ws, id);
    ws.click_empty();
    assert!(ws.run("drw_line_up"));
    choose(&mut ws, "f_drw_lineup_way", 1);
    for k in [1, 11] {
        ws.click(drawing::item(ids[k]), false);
    }
    ok(&mut ws);
    let after = lengths(&ws, id);
    for (a, b) in before.iter().zip(&after) {
        let moved = a.at().distance(b.at()) > 1e-9;
        assert_eq!(moved, [ids[1], ids[11]].contains(&a.id));
    }
}
