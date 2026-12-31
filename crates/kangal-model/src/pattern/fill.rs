// SPDX-License-Identifier: AGPL-3.0-or-later
//! A planar face filled with places (docs/design/pattern-copies.md, section
//! "A filled face"). Every place keeps its number when the face grows: it is
//! counted from the middle outwards, not row by row.

use crate::doc::{FillKind, FillPlaces, MAX_INSTANCES};
use glam::DVec2;
use kangal_kernel::brep::{Curve, Solid};
use kangal_kernel::geom::Plane;
use std::f64::consts::TAU;

/// How finely a curved edge is searched.
const SAMPLES: usize = 64;
/// How much nearer to an edge than asked a place may be, in mm.
const SLACK: f64 = 1e-9;
/// More places than this are not looked at.
const MOST_TRIED: f64 = 1.0e6;

/// The outline of a face in the coordinates of its plane.
pub(super) struct Outline {
    edges: Vec<Side>,
}

struct Side {
    curve: Curve,
    range: (f64, f64),
    straight: bool,
    plane: Plane,
    points: Vec<DVec2>,
}

impl Side {
    fn at(&self, t: f64) -> DVec2 {
        let d = self.curve.eval(t) - self.plane.origin;
        DVec2::new(d.dot(self.plane.x), d.dot(self.plane.y))
    }

    /// How far `p` is from the edge.
    fn distance(&self, p: DVec2) -> f64 {
        if self.straight {
            return to_segment(p, self.points[0], self.points[1]);
        }
        let near = |k: &usize| self.points[*k].distance(p);
        let best = (0..self.points.len())
            .min_by(|a, b| near(a).total_cmp(&near(b)))
            .unwrap_or(0);
        let step = (self.range.1 - self.range.0) / SAMPLES as f64;
        let mut a = self.range.0 + step * best.saturating_sub(1) as f64;
        let mut b = self.range.0 + step * (best + 1).min(SAMPLES) as f64;
        // Between the neighbours of the nearest sample there is one least
        // distance.
        for _ in 0..80 {
            let (l, r) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if self.at(l).distance(p) <= self.at(r).distance(p) {
                b = r;
            } else {
                a = l;
            }
        }
        self.at(0.5 * (a + b)).distance(p).min(near(&best))
    }
}

fn to_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let along = d.length_squared();
    let t = if along > 0.0 {
        ((p - a).dot(d) / along).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + d * t)
}

impl Outline {
    /// The edges of `loops` (edge numbers of `solid`) seen in `plane`.
    pub fn new(solid: &Solid, loops: &[Vec<usize>], plane: Plane) -> Outline {
        let edges = loops.iter().flatten().map(|&e| {
            let e = &solid.edges[e];
            let straight = matches!(e.curve, Curve::Line(_));
            let n = if straight { 1 } else { SAMPLES };
            let mut side = Side {
                curve: e.curve.clone(),
                range: (e.t0, e.t1),
                straight,
                plane,
                points: Vec::new(),
            };
            side.points = (0..=n)
                .map(|k| side.at(e.t0 + (e.t1 - e.t0) * k as f64 / n as f64))
                .collect();
            side
        });
        Outline {
            edges: edges.collect(),
        }
    }

    /// The box of the outline in axes turned by `turn`.
    fn room(&self, turn: DVec2) -> Option<(DVec2, DVec2)> {
        let points = self.edges.iter().flat_map(|e| &e.points);
        let turned = points.map(|p| DVec2::new(p.dot(turn), p.dot(turn.perp())));
        turned.fold(None, |room, p| match room {
            None => Some((p, p)),
            Some((lo, hi)) => Some((p.min(lo), p.max(hi))),
        })
    }

    fn holds(&self, p: DVec2) -> bool {
        let mut inside = false;
        for side in &self.edges {
            for ab in side.points.windows(2) {
                let (a, b) = (ab[0], ab[1]);
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
                {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Is `p` inside and at least `free` from every edge?
    fn takes(&self, p: DVec2, free: f64) -> bool {
        self.holds(p) && self.edges.iter().all(|e| e.distance(p) >= free - SLACK)
    }
}

/// The places on the face: the number of each, counted from the middle, and
/// where it is. `reach` is how far the copy goes out from its middle, `object`
/// where the object's middle is: with it on the grid it has place 0.
pub(super) fn places(
    f: &FillPlaces,
    outline: &Outline,
    reach: f64,
    object: DVec2,
) -> Result<Vec<(u32, DVec2)>, &'static str> {
    let fits = |v: f64| v.is_finite() && v >= 0.0;
    if !(f.step.is_finite() && f.step > 0.0) || !fits(f.border) || !f.angle.is_finite() {
        return Err("err_pattern_fill_values");
    }
    let free = f.border + if f.to_middle { 0.0 } else { reach };
    let turn = DVec2::from_angle(f.angle);
    let (lo, hi) = outline.room(turn).ok_or("err_pattern_fill_face")?;
    let size = hi - lo;
    if (size.x / f.step + 1.0) * (size.y / f.step + 1.0) > MOST_TRIED {
        return Err("err_pattern_fill_many");
    }
    let back = |q: DVec2| turn * q.x + turn.perp() * q.y;
    let own = DVec2::new(object.dot(turn), object.dot(turn.perp()));
    let found: Vec<(u32, DVec2)> = match f.kind {
        FillKind::Rings => {
            let middle = if f.centred { (lo + hi) / 2.0 } else { own };
            rings(f.step, middle, size.length() / f.step + 1.0)
        }
        FillKind::Square | FillKind::Hexagon => grid(f, (lo, hi), free, own),
    };
    let kept: Vec<(u32, DVec2)> = found
        .into_iter()
        .map(|(n, q)| (n, back(q)))
        .filter(|(n, p)| (!f.centred && *n == 0) || outline.takes(*p, free))
        .collect();
    if kept.len() > MAX_INSTANCES as usize {
        return Err("err_pattern_too_many");
    }
    if kept.iter().all(|(n, _)| !f.centred && *n == 0) {
        return Err("err_pattern_fill_none");
    }
    Ok(kept)
}

/// The number of cell `(i, j)` counted round the middle in squares: 0 in the
/// middle, 1 to 8 about it, and so on.
fn around(i: i64, j: i64) -> u32 {
    let m = i.abs().max(j.abs());
    if m == 0 {
        return 0;
    }
    let before = (2 * m - 1) * (2 * m - 1);
    let on = if j == -m && i > -m {
        i + m - 1
    } else if i == m {
        2 * m + j + m - 1
    } else if j == m {
        4 * m + (m - i) - 1
    } else {
        6 * m + (m - j) - 1
    };
    u32::try_from(before + on).unwrap_or(u32::MAX)
}

/// The cells of a square or hexagon grid over the box.
fn grid(f: &FillPlaces, (lo, hi): (DVec2, DVec2), free: f64, own: DVec2) -> Vec<(u32, DVec2)> {
    let hexagon = f.kind == FillKind::Hexagon;
    let step = DVec2::new(
        f.step,
        if hexagon {
            f.step * 0.75f64.sqrt()
        } else {
            f.step
        },
    );
    // Laid evenly in what the border leaves, or through the object.
    let (from, middle) = if f.centred {
        let inner = (hi - lo - DVec2::splat(2.0 * free)).max(DVec2::ZERO);
        let last = (inner / step + 1e-9).floor();
        let first = (lo + hi) / 2.0 - last * step / 2.0;
        let middle = (last / 2.0).floor();
        (first + middle * step, middle)
    } else {
        (own, DVec2::ZERO)
    };
    let before = ((from - lo) / step).ceil() + 1.0;
    let after = ((hi - from) / step).ceil() + 1.0;
    let range = |b: f64, a: f64| (-(b.max(0.0) as i64))..=(a.max(0.0) as i64);
    let mut out = Vec::new();
    for j in range(before.y, after.y) {
        // The rows that are moved: every other one, from the first of the
        // grid, or from the object's.
        let moved = hexagon && (j + middle.y as i64).rem_euclid(2) == 1;
        for i in range(before.x, after.x) {
            let aside = if moved { 0.5 } else { 0.0 };
            let at = DVec2::new(i as f64 + aside, j as f64) * step;
            out.push((around(i, j), from + at));
        }
    }
    out.sort_by_key(|p| p.0);
    out
}

/// Rings `step` apart, `count` of them: on each as many places as keep `step`
/// along it.
fn rings(step: f64, middle: DVec2, count: f64) -> Vec<(u32, DVec2)> {
    let mut out = vec![(0, middle)];
    for m in 1..=count as u32 {
        let places = (TAU * f64::from(m) + 1e-9).floor();
        for k in 0..places as u32 {
            let a = TAU * f64::from(k) / places;
            let at = middle + DVec2::from_angle(a) * (step * f64::from(m));
            out.push((out.len() as u32, at));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};

    /// The top face of a solid that stands on the xy plane.
    fn top(solid: &Solid, z: f64) -> Outline {
        let on_top = |e: &usize| {
            let e = &solid.edges[*e];
            [e.t0, 0.5 * (e.t0 + e.t1), e.t1]
                .iter()
                .all(|t| (e.eval(*t).z - z).abs() < 1e-9)
        };
        let edges = (0..solid.edges.len()).filter(on_top).collect();
        Outline::new(solid, &[edges], Plane::XY)
    }

    fn plate() -> Outline {
        let f = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        top(&make_box(&f, 100.0, 50.0, 10.0).unwrap(), 10.0)
    }

    fn count(kind: FillKind, border: f64, to_middle: bool, reach: f64) -> usize {
        let f = FillPlaces {
            kind,
            step: 10.0,
            border,
            to_middle,
            centred: true,
            ..FillPlaces::default()
        };
        places(&f, &plate(), reach, DVec2::ZERO).unwrap().len()
    }

    #[test]
    fn a_plate_takes_the_places_worked_out_by_hand() {
        assert_eq!(count(FillKind::Square, 5.0, true, 3.0), 50);
        assert_eq!(count(FillKind::Hexagon, 5.0, true, 3.0), 48);
        assert_eq!(count(FillKind::Square, 5.0, false, 3.0), 36);
        assert_eq!(count(FillKind::Hexagon, 5.0, false, 3.0), 34);
    }

    /// A disc of radius 25: the middle, six at 10 and twelve at 20.
    #[test]
    fn rings_fill_a_disc() {
        let f = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        let disc = top(&make_cylinder(&f, 25.0, 10.0).unwrap(), 10.0);
        let f = FillPlaces {
            kind: FillKind::Rings,
            step: 10.0,
            border: 5.0,
            to_middle: true,
            ..FillPlaces::default()
        };
        let made = places(&f, &disc, 3.0, DVec2::ZERO).unwrap();
        assert_eq!(made.len(), 19);
        let wide = FillPlaces { border: 5.1, ..f };
        assert_eq!(places(&wide, &disc, 3.0, DVec2::ZERO).unwrap().len(), 7);
    }

    #[test]
    fn every_cell_has_a_number_of_its_own() {
        let mut all: Vec<u32> = (-3..=3)
            .flat_map(|j| (-3..=3).map(move |i| around(i, j)))
            .collect();
        all.sort_unstable();
        assert_eq!(all, (0..49).collect::<Vec<u32>>());
    }
}
