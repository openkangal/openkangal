// SPDX-License-Identifier: AGPL-3.0-or-later
//! What two bodies with flat faces share.

use super::Solid;
use glam::{DQuat, DVec3};

/// An edge counts only when it parts two bodies clearly better than a face:
/// else a face that lies on a face would be taken for a corner.
const EDGE: f64 = 0.95;
/// Of walls a body of this reach is not deeper in than this part of it: what
/// is, is the side of a wall whose top it stands on.
const DEEP: f64 = 0.05;

/// A body where it is now.
#[derive(Clone, Debug)]
pub(in crate::grains) struct Placed<'a> {
    solid: &'a Solid,
    at: DVec3,
    points: Vec<DVec3>,
    normals: Vec<DVec3>,
}

/// What is shared, as the first body sees it.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::grains) struct Patch {
    /// To the first body, of length 1.
    pub normal: DVec3,
    /// m³ and m².
    pub volume: f64,
    pub area: f64,
    /// The mean depth, by the volume, m.
    pub depth: f64,
    pub place: DVec3,
}

impl<'a> Placed<'a> {
    pub fn new(solid: &'a Solid, size: f64, at: DVec3, turn: DQuat) -> Placed<'a> {
        Placed {
            solid,
            at,
            points: (solid.points.iter())
                .map(|p| at + turn * (*p * size))
                .collect(),
            normals: solid.normals.iter().map(|n| turn * *n).collect(),
        }
    }

    /// The same seen from somewhere else.
    pub fn seen(&self, place: impl Fn(DVec3) -> DVec3, turn: DQuat) -> Placed<'a> {
        Placed {
            solid: self.solid,
            at: place(self.at),
            points: self.points.iter().map(|p| place(*p)).collect(),
            normals: self.normals.iter().map(|n| turn * *n).collect(),
        }
    }

    fn face(&self, f: usize) -> Vec<DVec3> {
        let own = self.solid.faces[f].iter();
        own.map(|n| self.points[*n as usize]).collect()
    }

    /// The furthest corner along `way`.
    fn furthest(&self, way: DVec3) -> f64 {
        let all = self.points.iter().map(|p| p.dot(way));
        all.fold(f64::NEG_INFINITY, f64::max)
    }
}

/// The part of `polygon` on the side of the plane where `way` points away
/// from.
fn cut(polygon: &[DVec3], on: DVec3, way: DVec3) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, p) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()];
        let (a, b) = ((*p - on).dot(way), (q - on).dot(way));
        if a <= 0.0 {
            out.push(*p);
        }
        if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
            out.push(*p + (q - *p) * (a / (a - b)));
        }
    }
    out
}

/// What of `body` lies below a flat polygon that looks along `normal`,
/// straight below it: the sum over the faces of the body that look down, each
/// cut to the polygon. `None` when nothing does.
fn below(polygon: &[DVec3], normal: DVec3, body: &Placed) -> Option<Patch> {
    let on = polygon[0];
    let (mut volume, mut area, mut place, mut square) = (0.0, 0.0, DVec3::ZERO, 0.0);
    for (f, own) in body.normals.iter().enumerate() {
        if own.dot(normal) > -1e-9 {
            continue;
        }
        let mut part = cut(&body.face(f), on, normal);
        for (i, a) in polygon.iter().enumerate() {
            if part.len() < 3 {
                break;
            }
            let b = polygon[(i + 1) % polygon.len()];
            part = cut(&part, *a, (b - *a).cross(normal));
        }
        for k in 1..part.len().max(2) - 1 {
            let t = [part[0], part[k], part[k + 1]];
            let size = 0.5 * (t[1] - t[0]).cross(t[2] - t[0]).dot(normal).abs();
            let deep = t.map(|p| (on - p).dot(normal).max(0.0));
            let sum: f64 = deep.iter().sum();
            area += size;
            volume += size * sum / 3.0;
            let each = |k: usize| (t[k] + normal * (0.5 * deep[k])) * (deep[k] + sum);
            place += (0..3).map(each).sum::<DVec3>() * (size / 12.0);
            square += size / 12.0 * (deep.iter().map(|d| d * d).sum::<f64>() + sum * sum);
        }
    }
    (volume > 0.0).then(|| Patch {
        normal,
        volume,
        area,
        depth: square / volume,
        place: place / volume,
    })
}

/// The faces of `a`, each cut to what of it lies in `b`.
fn within(a: &Placed, b: &Placed) -> Vec<Vec<DVec3>> {
    let sides = b.normals.iter().enumerate();
    let sides = sides.map(|(f, n)| (b.points[b.solid.faces[f][0] as usize], *n));
    // Most faces of `b` have all of `a` on their inner side.
    let cuts: Vec<(DVec3, DVec3)> = sides
        .filter(|(on, n)| a.furthest(*n) > on.dot(*n))
        .collect();
    let faces = (0..a.normals.len()).map(|f| {
        let mut part = a.face(f);
        for (on, n) in &cuts {
            if part.len() < 3 {
                break;
            }
            part = cut(&part, *on, *n);
        }
        part
    });
    faces.filter(|p| p.len() > 2).collect()
}

/// The body two of them share: its volume, how fast that grows with the way along `way`, and its
/// middle. `None` when there is none.
fn common(a: &Placed, b: &Placed, way: DVec3) -> Option<(f64, f64, DVec3)> {
    // From near by, so that no small difference is lost.
    let from = 0.5 * (a.at + b.at);
    let (mut volume, mut area, mut place) = (0.0, 0.0, DVec3::ZERO);
    for (own, other, counts) in [(a, b, false), (b, a, true)] {
        for part in within(own, other) {
            for k in 1..part.len() - 1 {
                let [p, q, r] = [part[0], part[k], part[k + 1]].map(|p| p - from);
                let piece = p.dot(q.cross(r)) / 6.0;
                volume += piece;
                place += (p + q + r) * (0.25 * piece);
                if counts {
                    area += (0.5 * (q - p).cross(r - p).dot(way)).max(0.0);
                }
            }
        }
    }
    (volume > 0.0 && area > 0.0).then(|| (volume, area, from + place / volume))
}

/// The least way that parts them, `None` when they are apart.
pub(in crate::grains) fn between(a: &Placed, b: &Placed) -> Option<Patch> {
    // Faces first: how far the other body is in, which face, and whose.
    let mut least: Option<(f64, usize, bool)> = None;
    for (own, other, is_first) in [(a, b, true), (b, a, false)] {
        for (f, n) in own.normals.iter().enumerate() {
            let level = own.points[own.solid.faces[f][0] as usize].dot(*n);
            let deep = level + other.furthest(-*n);
            if deep <= 0.0 {
                return None;
            }
            if least.is_none_or(|l| deep < l.0) {
                least = Some((deep, f, is_first));
            }
        }
    }
    let (deep, face, is_first) = least?;
    let mut edge: Option<(f64, DVec3)> = None;
    let [turned_a, turned_b] = [a, b].map(ways);
    for u in &turned_a {
        for v in &turned_b {
            let Some(way) = u.cross(*v).try_normalize() else {
                continue;
            };
            // From the second to the first.
            let way = if way.dot(a.at - b.at) < 0.0 {
                -way
            } else {
                way
            };
            let own = b.furthest(way) + a.furthest(-way);
            if own <= 0.0 {
                return None;
            }
            if edge.is_none_or(|e| own < e.0) {
                edge = Some((own, way));
            }
        }
    }
    if let Some((own, normal)) = edge.filter(|e| e.0 < EDGE * deep) {
        // What they share, as with a face: two blocks that turn from edge on edge to face on face
        // would else be pushed much harder all at once, and win energy.
        return common(a, b, normal).map(|(volume, area, place)| Patch {
            normal,
            volume,
            area,
            depth: own,
            place,
        });
    }
    match is_first {
        true => below(&a.face(face), a.normals[face], b).map(|p| Patch {
            normal: -p.normal,
            ..p
        }),
        false => below(&b.face(face), b.normals[face], a),
    }
}

/// The ways of the edges of a body as it lies now.
fn ways(p: &Placed) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::new();
    for [a, b] in &p.solid.edges {
        let way = (p.points[*b as usize] - p.points[*a as usize]).normalize_or_zero();
        if !out.iter().any(|w| w.dot(way).abs() > 1.0 - 1e-9) {
            out.push(way);
        }
        if out.len() == p.solid.ways.len() {
            break;
        }
    }
    out
}

/// What the body, as seen from a wall, has below these triangles of it; `reach`
/// is that of the body. Triangles that look the same way are one place, told
/// with the one that has the most of it.
pub(in crate::grains) fn on_wall(
    body: &Placed,
    triangles: impl Iterator<Item = (u32, [DVec3; 3])>,
    reach: f64,
    alike: f64,
) -> Vec<(Patch, u32)> {
    let mut out: Vec<(Patch, u32, f64)> = Vec::new();
    for (number, [a, b, c]) in triangles {
        let Some(normal) = (b - a).cross(c - a).try_normalize() else {
            continue;
        };
        // A wall holds from both sides: that of the middle of the body counts.
        let side = (body.at - a).dot(normal);
        if side.abs() > reach {
            continue;
        }
        let (normal, corners) = match side < 0.0 {
            true => (-normal, [a, c, b]),
            false => (normal, [a, b, c]),
        };
        let Some(own) = below(&corners, normal, body).filter(|p| p.depth < DEEP * reach) else {
            continue;
        };
        let same = out.iter_mut().find(|o| o.0.normal.dot(normal) > alike);
        let Some((all, most, size)) = same else {
            out.push((own, number, own.volume));
            continue;
        };
        if own.volume > *size {
            (*most, *size) = (number, own.volume);
        }
        let sum = all.volume + own.volume;
        let mean = |p: f64, q: f64| (p * all.volume + q * own.volume) / sum;
        *all = Patch {
            normal: (all.normal * all.volume + own.normal * own.volume).normalize(),
            volume: sum,
            area: all.area + own.area,
            depth: mean(all.depth, own.depth),
            place: (all.place * all.volume + own.place * own.volume) / sum,
        };
    }
    out.into_iter().map(|(p, n, _)| (p, n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(size: DVec3) -> Solid {
        let (points, faces) = Solid::block(size);
        Solid::of(points, faces).unwrap().0
    }

    #[test]
    fn faces_edges_and_gaps_are_told_apart() {
        let solid = block(DVec3::new(2.0, 1.0, 1.0));
        let low = Placed::new(&solid, 1.0, DVec3::ZERO, DQuat::IDENTITY);
        let flat =
            |x: f64, z: f64| Placed::new(&solid, 1.0, DVec3::new(x, 0.0, z), DQuat::IDENTITY);
        assert!(between(&low, &flat(0.0, 1.01)).is_none());
        // Half of it lies on the lower one, 0.01 deep.
        let p = between(&low, &flat(1.0, 0.99)).unwrap();
        assert!(p.normal.distance(DVec3::NEG_Z) < 1e-12);
        assert!((p.volume - 0.01).abs() < 1e-12 && (p.area - 1.0).abs() < 1e-12);
        assert!(
            p.place.distance(DVec3::new(0.5, 0.0, 0.495)) < 1e-9,
            "{p:?}"
        );
        let q = between(&flat(1.0, 0.99), &low).unwrap();
        assert!(q.normal.distance(DVec3::Z) < 1e-12 && (q.volume - 0.01).abs() < 1e-12);
        // Edge down across an edge that is up.
        let half = std::f64::consts::FRAC_PI_4;
        let up = Placed::new(&solid, 1.0, DVec3::ZERO, DQuat::from_rotation_x(half));
        let turn = DQuat::from_rotation_z(2.0 * half) * DQuat::from_rotation_x(half);
        let at = DVec3::new(0.2, -0.1, 0.5f64.sqrt() * 2.0 - 0.02);
        let over = Placed::new(&solid, 1.0, at, turn);
        let p = between(&over, &up).unwrap();
        assert!(p.normal.distance(DVec3::Z) < 1e-9, "{p:?}");
        assert!((p.depth - 0.02).abs() < 1e-9);
        // Two right angles crossed: 2 t wide by 2 (d - t) at the height t.
        let d = 0.02f64;
        assert!(
            (p.volume / (2.0 / 3.0 * d.powi(3)) - 1.0).abs() < 1e-6,
            "{p:?}"
        );
        assert!((p.area / (2.0 * d * d) - 1.0).abs() < 1e-6, "{p:?}");
        assert!(p.place.distance(DVec3::new(0.2, 0.0, 0.5f64.sqrt() - 0.01)) < 1e-6);
    }

    /// On a floor of two triangles a tipped block has the wedge that is below.
    #[test]
    fn a_wall_is_one_place_however_it_is_drawn() {
        let solid = block(DVec3::ONE);
        let corners = [(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)];
        let [a, b, c, d] = corners.map(|(x, y)| DVec3::new(x, y, 0.0));
        // One of them looks down.
        let floor = [(0, [a, b, c]), (1, [a, d, c])];
        let level = Placed::new(&solid, 1.0, DVec3::Z * 0.499, DQuat::IDENTITY);
        let own = on_wall(&level, floor.into_iter(), 0.9, 0.985);
        assert_eq!(own.len(), 1);
        assert!((own[0].0.volume - 1e-3).abs() < 1e-12, "{own:?}");
        assert!(own[0].0.place.truncate().length() < 1e-9);
        let tip = 0.02f64;
        let turn = DQuat::from_rotation_y(tip);
        let tipped = Placed::new(&solid, 1.0, DVec3::Z * 0.5 * tip.cos(), turn);
        let own = on_wall(&tipped, floor.into_iter(), 0.9, 0.985);
        // Half of the lower face, down to 0.5 sin deep.
        let want = 0.5 * (0.5 * tip.cos()) * (0.5 * tip.sin());
        assert!((own[0].0.volume / want - 1.0).abs() < 1e-3, "{own:?}");
        assert!(own[0].0.place.x > 0.3);
    }
}
