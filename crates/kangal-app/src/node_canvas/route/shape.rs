// SPDX-License-Identifier: AGPL-3.0-or-later
//! What becomes of corners: where the ways of a net part, and round bends.

use super::{Boxes, Path};
use eframe::egui::{pos2, Pos2, Rect, Vec2};

const RADIUS: f32 = 8.0;
/// A bend is drawn with so many pieces.
const PIECES: usize = 6;

/// The length of a way along both axes.
pub(super) fn length(path: &[Pos2]) -> f32 {
    let of = |p: &[Pos2]| (p[1].x - p[0].x).abs() + (p[1].y - p[0].y).abs();
    path.windows(2).map(of).sum()
}

/// `path` without points that are no corners.
pub(super) fn corners_only(path: Path) -> Path {
    let mut out = Path::new();
    for p in path {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out[..] {
            // On through b, and not back over it.
            let on = (b.x == a.x && p.x == b.x && (p.y - b.y) * (b.y - a.y) > 0.0)
                || (b.y == a.y && p.y == b.y && (p.x - b.x) * (b.x - a.x) > 0.0);
            if on {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

fn direction(a: Pos2, b: Pos2) -> Vec2 {
    let of = |d: f32| if d == 0.0 { 0.0 } else { d.signum() };
    Vec2::new(of(b.x - a.x), of(b.y - a.y))
}

/// Where two ways from one output part, and how far that is along them.
pub(super) fn parting(a: &[Pos2], b: &[Pos2]) -> (Pos2, f32) {
    let mut far = 0.0;
    let mut at = a.first().copied().unwrap_or_default();
    for (p, q) in a.windows(2).zip(b.windows(2)) {
        if p[0] != q[0] || direction(p[0], p[1]) != direction(q[0], q[1]) {
            break;
        }
        let both = length(p).min(length(q));
        at = p[0] + direction(p[0], p[1]) * both;
        far += both;
        if p[1] != q[1] {
            break;
        }
    }
    (at, far)
}

/// The points where a way leaves the trunk of its net, each once.
pub(super) fn splits(paths: &[Path]) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::new();
    for (n, path) in paths.iter().enumerate() {
        let parts = paths[..n].iter().map(|other| parting(other, path));
        let last = parts
            .filter(|p| p.1 > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1));
        out.extend(last.map(|l| l.0).filter(|at| !out.contains(at)));
    }
    out
}

/// How large the bend at `b`, from `a` to `c`, can be before it cuts the
/// corner of a box on its inner side. In parts of the radius along the two
/// arms the bend is the curve sqrt(u) + sqrt(v) = 1.
fn largest_bend([a, b, c]: [Pos2; 3], boxes: &Boxes) -> f32 {
    let (back, on) = (direction(b, a), direction(b, c));
    // How far the box reaches along an arm, from its near side to its far.
    let along = |r: &Rect, arm: Vec2| {
        let [p, q] = [r.min, r.max].map(|p| (p - b).dot(arm));
        (p.min(q), p.max(q))
    };
    let free = |r: &Rect| {
        let (u, v) = (along(r, back), along(r, on));
        let is_inside = u.1 > 0.0 && v.1 > 0.0;
        let near = u.0.max(0.0).sqrt() + v.0.max(0.0).sqrt();
        is_inside.then_some(near * near)
    };
    boxes.values().filter_map(free).fold(RADIUS, f32::min)
}

/// `path` with round bends, but for the corners where the trunk splits: a
/// dot stands there.
pub(super) fn rounded(path: &[Pos2], splits: &[Pos2], boxes: &Boxes) -> Path {
    let mut out: Path = path.first().copied().into_iter().collect();
    for w in path.windows(3) {
        let (a, b, c) = (w[0], w[1], w[2]);
        if splits.contains(&b) {
            out.push(b);
            continue;
        }
        let room = 0.5 * length(&[a, b]).min(length(&[b, c]));
        let r = largest_bend([a, b, c], boxes).min(room);
        let (start, end) = (b + direction(b, a) * r, b + direction(b, c) * r);
        out.extend((0..=PIECES).map(|i| {
            let t = i as f32 / PIECES as f32;
            let (u, v) = ((1.0 - t) * (1.0 - t), t * t);
            let mid = 2.0 * t * (1.0 - t);
            pos2(
                u * start.x + mid * b.x + v * end.x,
                u * start.y + mid * b.y + v * end.y,
            )
        }));
    }
    if path.len() > 1 {
        out.extend(path.last());
    }
    out
}
