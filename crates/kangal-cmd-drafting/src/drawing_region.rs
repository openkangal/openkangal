// SPDX-License-Identifier: AGPL-3.0-or-later
//! The closed area around a point of a view or sheet (Area Fill by
//! region, docs/design/drafting.md section 13).
//!
//! The edges are cut into straight pieces (arcs and circles every 10°),
//! the pieces split where they cross or touch, their ends welded, loose
//! ends pruned, and the faces of the planar graph traced. The area around
//! the point is the smallest bounded face holding it; the outlines of the
//! separate groups of edges inside it (a hole seen end-on) are its holes.

use std::collections::HashMap;
use std::f64::consts::TAU;

use glam::DVec2;

use crate::drawing::CachedPrim;

/// The largest angle of one straight piece of an arc or circle.
const ARC_STEP: f64 = TAU / 36.0;

/// An area: its outline counter-clockwise and its holes clockwise.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub outer: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
}

fn v2(p: [f64; 2]) -> DVec2 {
    DVec2::from_array(p)
}

/// The points along an arc of `radius` about `center` from angle `start`
/// counter-clockwise to `end`.
fn arc_points(center: DVec2, radius: f64, start: f64, end: f64) -> Vec<DVec2> {
    let mut sweep = (end - start).rem_euclid(TAU);
    if sweep < 1e-12 {
        sweep = TAU;
    }
    let n = ((sweep / ARC_STEP).ceil() as usize).clamp(2, 360);
    (0..=n)
        .map(|i| {
            let a = start + sweep * i as f64 / n as f64;
            center + DVec2::new(a.cos(), a.sin()) * radius
        })
        .collect()
}

/// The straight pieces of `prim`.
fn pieces(prim: &CachedPrim, out: &mut Vec<(DVec2, DVec2)>) {
    let mut chain = |pts: &[DVec2]| {
        for w in pts.windows(2) {
            out.push((w[0], w[1]));
        }
    };
    match prim {
        CachedPrim::Line { a, b } => chain(&[v2(*a), v2(*b)]),
        CachedPrim::Arc {
            center,
            radius,
            start,
            end,
        } => chain(&arc_points(v2(*center), *radius, *start, *end)),
        CachedPrim::Circle { center, radius } => chain(&arc_points(v2(*center), *radius, 0.0, TAU)),
        CachedPrim::Polyline { points, closed } => {
            let mut pts: Vec<DVec2> = points.iter().map(|p| v2(*p)).collect();
            if *closed && pts.len() > 2 {
                pts.push(pts[0]);
            }
            chain(&pts);
        }
    }
}

/// Where piece `a0 a1` meets piece `b0 b1`: the parameters along the
/// first piece (0 to 1) of the crossing, or of the ends of either piece
/// that lie on the other within `tol`.
fn meets(a0: DVec2, a1: DVec2, b0: DVec2, b1: DVec2, tol: f64, out: &mut Vec<f64>) {
    let d = a1 - a0;
    let e = b1 - b0;
    let len2 = d.length_squared();
    if len2 < 1e-24 {
        return;
    }
    let along = |q: DVec2| (q - a0).dot(d) / len2;
    let on_a = |q: DVec2| {
        let t = along(q).clamp(0.0, 1.0);
        (a0 + d * t).distance(q) <= tol
    };
    // The ends of the other piece on this one (a T junction or an overlap).
    for q in [b0, b1] {
        if on_a(q) {
            out.push(along(q).clamp(0.0, 1.0));
        }
    }
    let den = d.perp_dot(e);
    if den.abs() > 1e-15 {
        let w = b0 - a0;
        let t = w.perp_dot(e) / den;
        let u = w.perp_dot(d) / den;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            out.push(t);
        }
    }
}

/// Welds points closer than the tolerance into one vertex.
struct Welder {
    tol: f64,
    cells: HashMap<(i64, i64), Vec<usize>>,
    points: Vec<DVec2>,
}

impl Welder {
    fn new(tol: f64) -> Self {
        Welder {
            tol,
            cells: HashMap::new(),
            points: Vec::new(),
        }
    }

    fn cell(&self, p: DVec2) -> (i64, i64) {
        (
            (p.x / self.tol).floor() as i64,
            (p.y / self.tol).floor() as i64,
        )
    }

    fn id(&mut self, p: DVec2) -> usize {
        let (cx, cy) = self.cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(ids) = self.cells.get(&(cx + dx, cy + dy)) {
                    if let Some(&i) = ids
                        .iter()
                        .find(|&&i| self.points[i].distance(p) <= self.tol)
                    {
                        return i;
                    }
                }
            }
        }
        let i = self.points.len();
        self.points.push(p);
        self.cells.entry((cx, cy)).or_default().push(i);
        i
    }
}

/// Twice the signed area of polygon `pts` (positive counter-clockwise).
fn area2(pts: &[DVec2]) -> f64 {
    (0..pts.len())
        .map(|i| pts[i].perp_dot(pts[(i + 1) % pts.len()]))
        .sum()
}

/// Whether `p` lies inside polygon `pts` (even-odd).
pub fn inside(pts: &[DVec2], p: DVec2) -> bool {
    let n = pts.len();
    let mut c = false;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            c = !c;
        }
    }
    c
}

/// The closed area of `prims` around `p`, its points welded within `tol`;
/// `None` when `p` is in no closed area.
pub fn region_at(prims: &[CachedPrim], p: DVec2, tol: f64) -> Option<Area> {
    let mut segs = Vec::new();
    for prim in prims {
        pieces(prim, &mut segs);
    }
    segs.retain(|(a, b)| a.distance(*b) > tol);
    // Split every piece where another one meets it.
    let boxes: Vec<(DVec2, DVec2)> = segs
        .iter()
        .map(|(a, b)| (a.min(*b) - DVec2::splat(tol), a.max(*b) + DVec2::splat(tol)))
        .collect();
    let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; segs.len()];
    for i in 0..segs.len() {
        for j in (i + 1)..segs.len() {
            let (bi, bj) = (boxes[i], boxes[j]);
            if bi.0.x > bj.1.x || bj.0.x > bi.1.x || bi.0.y > bj.1.y || bj.0.y > bi.1.y {
                continue;
            }
            let (a0, a1) = segs[i];
            let (b0, b1) = segs[j];
            let mut ti = Vec::new();
            meets(a0, a1, b0, b1, tol, &mut ti);
            cuts[i].extend(ti);
            let mut tj = Vec::new();
            meets(b0, b1, a0, a1, tol, &mut tj);
            cuts[j].extend(tj);
        }
    }
    let mut weld = Welder::new(tol);
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (i, (a, b)) in segs.iter().enumerate() {
        let mut ts = std::mem::take(&mut cuts[i]);
        ts.sort_by(f64::total_cmp);
        let ids: Vec<usize> = ts.iter().map(|t| weld.id(*a + (*b - *a) * *t)).collect();
        for w in ids.windows(2) {
            if w[0] != w[1] {
                edges.push((w[0].min(w[1]), w[0].max(w[1])));
            }
        }
    }
    edges.sort_unstable();
    edges.dedup();
    let pts = weld.points;
    // Neighbours, loose ends pruned away.
    let mut nb: Vec<Vec<usize>> = vec![Vec::new(); pts.len()];
    for (u, v) in &edges {
        nb[*u].push(*v);
        nb[*v].push(*u);
    }
    let mut stack: Vec<usize> = (0..pts.len()).filter(|&i| nb[i].len() == 1).collect();
    while let Some(u) = stack.pop() {
        if nb[u].len() != 1 {
            continue;
        }
        let v = nb[u][0];
        nb[u].clear();
        nb[v].retain(|&w| w != u);
        if nb[v].len() == 1 {
            stack.push(v);
        }
    }
    // Neighbours counter-clockwise by angle.
    for (u, list) in nb.iter_mut().enumerate() {
        let o = pts[u];
        list.sort_by(|a, b| {
            let (da, db) = (pts[*a] - o, pts[*b] - o);
            da.y.atan2(da.x).total_cmp(&db.y.atan2(db.x))
        });
    }
    // Trace every face: after u -> v, turn to the neighbour of v just
    // clockwise of u, so the face is on the left.
    let mut seen: HashMap<(usize, usize), usize> = HashMap::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();
    for u in 0..pts.len() {
        for &v in &nb[u] {
            if seen.contains_key(&(u, v)) {
                continue;
            }
            let face = faces.len();
            let mut cycle = Vec::new();
            let (mut a, mut b) = (u, v);
            while seen.insert((a, b), face).is_none() {
                cycle.push(a);
                let list = &nb[b];
                let k = list.iter().position(|&w| w == a).unwrap_or(0);
                let next = list[(k + list.len() - 1) % list.len()];
                (a, b) = (b, next);
                if cycle.len() > 4 * edges.len() + 4 {
                    break;
                }
            }
            faces.push(cycle);
        }
    }
    let poly = |f: &Vec<usize>| f.iter().map(|&i| pts[i]).collect::<Vec<DVec2>>();
    let eps = tol * tol;
    // The smallest bounded face holding p.
    let (best, outer) = faces
        .iter()
        .enumerate()
        .map(|(i, f)| (i, poly(f)))
        .filter(|(_, pl)| area2(pl) > eps && inside(pl, p))
        .min_by(|a, b| area2(&a.1).total_cmp(&area2(&b.1)))?;
    // The groups of edges: union-find over the vertices.
    let mut root: Vec<usize> = (0..pts.len()).collect();
    fn find(root: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for (u, list) in nb.iter().enumerate() {
        for &v in list {
            let (a, b) = (find(&mut root, u), find(&mut root, v));
            root[a] = b;
        }
    }
    let own = find(&mut root, faces[best][0]);
    // Each other group's outline (its one face of negative area) inside
    // the area, the outermost ones only.
    let mut holes: Vec<Vec<DVec2>> = Vec::new();
    for f in &faces {
        if find(&mut root, f[0]) == own {
            continue;
        }
        let pl = poly(f);
        if area2(&pl) >= -eps || !inside(&outer, pl[0]) || inside(&pl, p) {
            continue;
        }
        holes.push(pl);
    }
    let all = holes.clone();
    holes.retain(|h| !all.iter().any(|o| o != h && inside(o, h[0])));
    Some(Area { outer, holes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: [f64; 2], b: [f64; 2]) -> CachedPrim {
        CachedPrim::Line { a, b }
    }

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<CachedPrim> {
        vec![
            line([x0, y0], [x1, y0]),
            line([x1, y0], [x1, y1]),
            line([x1, y1], [x0, y1]),
            line([x0, y1], [x0, y0]),
        ]
    }

    #[test]
    fn a_plate_with_a_hole_and_a_rib_fills_the_side_clicked() {
        // A 60 x 40 plate seen from the top, a rib line across it at x =
        // 40 ending on the outline (T junctions), a Ø10 hole in the left
        // part and a stray line sticking out.
        let mut prims = rect(0.0, 0.0, 60.0, 40.0);
        prims.push(line([40.0, 0.0], [40.0, 40.0]));
        prims.push(CachedPrim::Circle {
            center: [20.0, 20.0],
            radius: 5.0,
        });
        prims.push(line([60.0, 20.0], [70.0, 20.0]));
        let left = region_at(&prims, DVec2::new(5.0, 5.0), 1e-3).unwrap();
        let a = area2(&left.outer) / 2.0;
        assert!((a - 40.0 * 40.0).abs() < 1e-6, "left part {a}");
        assert_eq!(left.holes.len(), 1);
        let hole = -area2(&left.holes[0]) / 2.0;
        assert!((hole - std::f64::consts::PI * 25.0).abs() < 2.0, "{hole}");
        let right = region_at(&prims, DVec2::new(50.0, 30.0), 1e-3).unwrap();
        assert!((area2(&right.outer) / 2.0 - 20.0 * 40.0).abs() < 1e-6);
        assert!(right.holes.is_empty());
        // Inside the hole: the hole itself.
        let disc = region_at(&prims, DVec2::new(20.0, 21.0), 1e-3).unwrap();
        assert!(disc.holes.is_empty() && area2(&disc.outer) > 0.0);
        // Outside everything: nothing.
        assert!(region_at(&prims, DVec2::new(80.0, 5.0), 1e-3).is_none());
    }

    #[test]
    fn crossing_lines_split_the_area() {
        let mut prims = rect(0.0, 0.0, 10.0, 10.0);
        prims.push(line([-2.0, 5.0], [12.0, 5.0]));
        prims.push(line([5.0, -2.0], [5.0, 12.0]));
        let q = region_at(&prims, DVec2::new(7.0, 2.0), 1e-3).unwrap();
        assert!((area2(&q.outer) / 2.0 - 25.0).abs() < 1e-9);
    }
}
