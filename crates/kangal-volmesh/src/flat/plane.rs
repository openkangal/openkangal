// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points and closed outlines in a plane, as the flat mesher takes them.

/// mm.
pub type P = [f64; 2];

pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

pub fn times(s: f64, a: P) -> P {
    [s * a[0], s * a[1]]
}

pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn length(a: P) -> f64 {
    a[0].hypot(a[1])
}

pub fn distance(a: P, b: P) -> f64 {
    length(sub(a, b))
}

pub fn mix(a: P, b: P, t: f64) -> P {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

pub fn polar(r: f64, angle: f64) -> P {
    [r * angle.cos(), r * angle.sin()]
}

pub fn turned(p: P, angle: f64) -> P {
    let (s, c) = angle.sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

/// From -π to π.
pub fn angle_of(p: P) -> f64 {
    p[1].atan2(p[0])
}

/// `angle` brought into `0..turn`.
pub fn wrapped(angle: f64, turn: f64) -> f64 {
    let a = angle.rem_euclid(turn);
    // A tiny negative angle comes out as `turn` itself.
    if a >= turn {
        0.0
    } else {
        a
    }
}

/// The way from `b` to `a` round the circle, -π to π.
pub fn apart(a: f64, b: f64) -> f64 {
    let d = wrapped(a - b, std::f64::consts::TAU);
    if d > std::f64::consts::PI {
        d - std::f64::consts::TAU
    } else {
        d
    }
}

/// Where the segments `a` and `b` cross, as parts of each.
pub(crate) fn crossing(a: [P; 2], b: [P; 2]) -> Option<(f64, f64)> {
    let (u, v) = (sub(a[1], a[0]), sub(b[1], b[0]));
    let d = cross(u, v);
    if d == 0.0 {
        return None;
    }
    let w = sub(b[0], a[0]);
    let (s, t) = (cross(w, v) / d, cross(w, u) / d);
    ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)).then_some((s, t))
}

/// How far `p` is from the segment `a b`, and at which part of it.
pub(crate) fn to_segment(p: P, a: P, b: P) -> (f64, f64) {
    let d = sub(b, a);
    let l = dot(d, d);
    let t = if l > 0.0 {
        (dot(sub(p, a), d) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (distance(p, mix(a, b, t)), t)
}

/// A flat face: closed outlines, holes among them, without the first point
/// again at the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub loops: Vec<Vec<P>>,
}

fn sides(l: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    (0..l.len()).map(|i| (l[i], l[(i + 1) % l.len()]))
}

/// Twice the area, positive when it goes round to the left, and three times
/// that with the middle.
fn moments(l: &[P]) -> (f64, P) {
    let mut out = (0.0, [0.0; 2]);
    for (a, b) in sides(l) {
        let c = cross(a, b);
        out.0 += c;
        out.1 = add(out.1, times(c, add(a, b)));
    }
    out
}

impl Outline {
    /// A ring of polygons with `sides` corners on the circles, or a disc.
    pub fn ring(inner: f64, outer: f64, sides: usize) -> Outline {
        let circle = |r: f64| -> Vec<P> {
            (0..sides)
                .map(|i| polar(r, std::f64::consts::TAU * i as f64 / sides as f64))
                .collect()
        };
        let mut loops = vec![circle(outer)];
        if inner > 0.0 {
            loops.push(circle(inner));
        }
        Outline { loops }
    }

    /// A piece of a ring from `from` over `span` rad.
    pub fn arc([inner, outer]: [f64; 2], from: f64, span: f64, steps: usize) -> Outline {
        let at = |r: f64, i: usize| polar(r, from + span * i as f64 / steps as f64);
        let mut l: Vec<P> = (0..=steps).map(|i| at(outer, i)).collect();
        l.extend((0..=steps).rev().map(|i| at(inner, i)));
        Outline { loops: vec![l] }
    }

    pub fn turned(&self, angle: f64) -> Outline {
        let own = self.loops.iter();
        Outline {
            loops: own
                .map(|l| l.iter().map(|p| turned(*p, angle)).collect())
                .collect(),
        }
    }

    pub fn has(&self, p: P) -> bool {
        let mut inside = false;
        for (a, b) in self.loops.iter().flat_map(|l| sides(l)) {
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                inside ^= p[0] < x;
            }
        }
        inside
    }

    /// mm² and the middle. The largest loop is the outside, the others holes.
    pub fn area(&self) -> (f64, P) {
        let mut all: Vec<(f64, P)> = self.loops.iter().map(|l| moments(l)).collect();
        all.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
        let (mut area, mut middle) = (0.0, [0.0; 2]);
        for (i, (a, m)) in all.into_iter().enumerate() {
            let sign = if (i == 0) == (a >= 0.0) { 1.0 } else { -1.0 };
            area += sign * a;
            middle = add(middle, times(sign, m));
        }
        if area == 0.0 {
            return (0.0, [0.0; 2]);
        }
        (0.5 * area, times(1.0 / (3.0 * area), middle))
    }

    /// The smallest and the largest distance from the origin; the smallest is 0
    /// when it lies inside.
    pub fn radii(&self) -> [f64; 2] {
        let all = || self.loops.iter().flat_map(|l| sides(l));
        let near = all().map(|(a, b)| to_segment([0.0; 2], a, b).0);
        let near = if self.has([0.0; 2]) {
            0.0
        } else {
            near.fold(f64::INFINITY, f64::min)
        };
        let far = all().map(|(a, _)| length(a));
        [near, far.fold(0.0, |a, b| if b > a { b } else { a })]
    }

    /// Does it go all the way round the origin?
    pub fn is_round(&self) -> bool {
        let (_, outer) = self.outer();
        let hole = |l: &Vec<P>| Outline {
            loops: vec![l.clone()],
        };
        hole(outer).has([0.0; 2])
    }

    /// The loop with the largest area, and its place.
    fn outer(&self) -> (usize, &Vec<P>) {
        let size = |l: &[P]| moments(l).0.abs();
        let all = self.loops.iter().enumerate();
        all.max_by(|a, b| size(a.1).total_cmp(&size(b.1)))
            .expect("an outline has a loop")
    }

    /// The unit direction across which it is thinnest, from its second
    /// moments.
    pub fn thin_way(&self) -> P {
        let (_, c) = self.area();
        let [mut xx, mut xy, mut yy] = [0.0; 3];
        for (k, l) in self.loops.iter().enumerate() {
            let sign = moments(l).0.signum() * if k == self.outer().0 { 1.0 } else { -1.0 };
            for (a, b) in sides(l) {
                let (a, b) = (sub(a, c), sub(b, c));
                let w = sign * cross(a, b);
                xx += w * (a[0] * a[0] + a[0] * b[0] + b[0] * b[0]);
                yy += w * (a[1] * a[1] + a[1] * b[1] + b[1] * b[1]);
                xy += w * (a[0] * a[1] + b[0] * b[1] + 0.5 * (a[0] * b[1] + b[0] * a[1]));
            }
        }
        // The long way is that of the largest second moment.
        let long = 0.5 * (2.0 * xy).atan2(xx - yy);
        [-long.sin(), long.cos()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    #[test]
    fn a_ring_knows_its_area_and_radii() {
        let r = Outline::ring(2.0, 5.0, 720);
        let (area, middle) = r.area();
        assert!((area / (PI * 21.0) - 1.0).abs() < 1e-4);
        assert!(length(middle) < 1e-9 && r.is_round());
        assert!(r.has([3.0, 0.0]) && !r.has([1.0, 0.5]));
        assert!((r.radii()[0] - 2.0).abs() < 1e-3);
        let arc = Outline::arc([2.0, 5.0], 0.0, FRAC_PI_2, 90);
        assert!((arc.area().0 / (PI * 21.0 / 4.0) - 1.0).abs() < 1e-4);
        assert!(!arc.is_round());
    }

    #[test]
    fn a_turned_bar_is_thin_across() {
        let bar = Outline {
            loops: vec![vec![[-5.0, -1.0], [5.0, -1.0], [5.0, 1.0], [-5.0, 1.0]]],
        };
        for a in [0.0, 0.4, 1.3, 2.0] {
            let w = bar.turned(a).thin_way();
            assert!(dot(w, turned([1.0, 0.0], a)).abs() < 1e-12, "{a}");
        }
    }

    #[test]
    fn angles_go_the_short_way() {
        assert!((apart(3.1, -3.1) + 0.083_185).abs() < 1e-5);
        assert_eq!(wrapped(-1e-18, 1.0), 0.0);
    }
}
