// SPDX-License-Identifier: AGPL-3.0-or-later
//! A belt or a chain as a joint (docs/design/kinematics.md "Belts"): its wheels
//! in the order it runs over them, how long it is, and how far one of them has
//! to move for another length. What it pulls is another matter
//! (`kangal_motion::Belt`).

use super::machine::Machine;
use super::{Joint, JointId, JointKind, Mechanism};
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// A wheel after the first two of a belt.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeltWheel {
    /// The revolute joint it turns in.
    pub joint: JointId,
    /// To the line that does not stretch, or the teeth of a chain wheel in the
    /// measure of the others.
    pub radius: f64,
    /// It presses on the belt from outside and turns the other way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
    /// As that of a gear with the first wheel, radians.
    #[serde(default)]
    pub phase: f64,
}

/// A wheel in the plane of the belt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub centre: DVec2,
    pub radius: f64,
    pub outside: bool,
}

/// A belt round its wheels.
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub length: f64,
    /// How far it lies round each wheel, radians.
    pub wraps: Vec<f64>,
}

/// Below this it is told that a wheel may slip: 120 degrees, our own limit.
pub const LITTLE: f64 = TAU / 3.0;
/// Axes that lean to each other by more are not parallel, radians.
const LEANS: f64 = 1e-6;

/// The way round `wheels`, in the order the belt runs over them; the i18n key
/// of why there is none.
pub fn round(wheels: &[Circle]) -> Result<Round, &'static str> {
    let n = wheels.len();
    if n < 2 || wheels.iter().all(|w| w.outside) {
        return Err("err_kin_belt_two");
    }
    if wheels
        .iter()
        .any(|w| !(w.radius.is_finite() && w.radius > 0.0))
    {
        return Err("err_kin_sizes");
    }
    // Which way it runs round the wheels inside, by their order.
    let inner = wheels.iter().filter(|w| !w.outside).map(|w| w.centre);
    let inner: Vec<DVec2> = inner.collect();
    let turn = |i: usize| (inner[i] - inner[0]).perp_dot(inner[(i + 1) % inner.len()] - inner[0]);
    let around = if (0..inner.len()).map(turn).sum::<f64>() < 0.0 {
        -1.0
    } else {
        1.0
    };
    let side = |w: &Circle| if w.outside { -around } else { around };
    let mut length = 0.0;
    let mut across = Vec::with_capacity(n);
    for (i, a) in wheels.iter().enumerate() {
        let b = &wheels[(i + 1) % n];
        let (ra, rb) = (side(a) * a.radius, side(b) * b.radius);
        let way = b.centre - a.centre;
        let far = way.length();
        let lean = (ra - rb) / far;
        // Not a number where two centres are one.
        if !(lean.abs() <= 1.0) {
            return Err("err_kin_belt_near");
        }
        let e = way / far;
        let normal = e * lean + DVec2::new(e.y, -e.x) * (1.0 - lean * lean).sqrt();
        length += (way + normal * (rb - ra)).length();
        across.push(normal.to_angle());
    }
    let wrap = |i: usize| {
        let turned = across[i] - across[(i + n - 1) % n];
        let own = (side(&wheels[i]) * turned).rem_euclid(TAU);
        // A hair short of a whole turn is a belt that goes straight on.
        if TAU - own < 1e-9 {
            0.0
        } else {
            own
        }
    };
    let wraps: Vec<f64> = (0..n).map(wrap).collect();
    // A third wheel it would have to go nearly all round does not touch it.
    if n > 2 && wraps.iter().any(|w| *w > 1.75 * PI) {
        return Err("err_kin_belt_off");
    }
    length += wraps
        .iter()
        .zip(wheels)
        .map(|(w, c)| w * c.radius)
        .sum::<f64>();
    Ok(Round { length, wraps })
}

/// How far the last of `wheels` has to move for the belt to be `length` long,
/// and which way: of two along the line of their centres, else square to that
/// of its neighbours. `None`: no place near gives it.
pub fn moved_for(wheels: &[Circle], length: f64) -> Option<DVec2> {
    let n = wheels.len();
    let last = *wheels.last()?;
    let way = match n {
        0 | 1 => return None,
        2 => last.centre - wheels[0].centre,
        _ => (wheels[0].centre - wheels[n - 2].centre).perp(),
    };
    let way = way.try_normalize()?;
    let off = |x: f64| {
        let mut all = wheels.to_vec();
        all[n - 1].centre = last.centre + way * x;
        round(&all).ok().map(|r| r.length - length)
    };
    let here = off(0.0)?;
    if here.abs() < 1e-9 {
        return Some(DVec2::ZERO);
    }
    let hair = 1e-6 * last.radius;
    // The way that brings it nearer, in growing steps until past it.
    let sign = match off(hair).or_else(|| off(-hair).map(|v| 2.0 * here - v))? - here {
        more if more * here < 0.0 => 1.0,
        _ => -1.0,
    };
    let (mut near, mut step) = (0.0, 0.05 * last.radius);
    let mut past = None;
    for _ in 0..200 {
        match off(sign * (near + step)) {
            Some(v) if v * here <= 0.0 => {
                past = Some(near + step);
                break;
            }
            Some(_) => {
                near += step;
                step *= 1.2;
            }
            // The wheels would touch, or it would leave the belt.
            None => step *= 0.25,
        }
    }
    let mut past = past?;
    for _ in 0..80 {
        let middle = 0.5 * (near + past);
        match off(sign * middle) {
            Some(v) if v * here > 0.0 => near = middle,
            _ => past = middle,
        }
    }
    let x = sign * 0.5 * (near + past);
    off(x).filter(|v| v.abs() < 1e-6).map(|_| way * x)
}

impl Joint {
    /// A belt of no mechanism yet.
    pub fn belt_of(kind: JointKind, wheels: Vec<BeltWheel>) -> Joint {
        Joint {
            wheels,
            ..Joint::new(0, String::new(), kind)
        }
    }

    /// The wheels of a belt in the order it runs over them: the joint, the
    /// radius and whether it lies outside; none for another joint.
    pub fn belt(&self) -> Vec<(JointId, f64, bool)> {
        let JointKind::Belt {
            first,
            second,
            radii,
            crossed,
            ..
        } = self.kind
        else {
            return Vec::new();
        };
        let mut out = vec![(first, radii[0], false), (second, radii[1], crossed)];
        out.extend(self.wheels.iter().map(|w| (w.joint, w.radius, w.outside)));
        out
    }
}

impl Machine {
    /// Where the wheels of belt `j` are, seen along the axis of the first; an
    /// error when their axes are not parallel or one is not there. With it how
    /// far they lie beside each other along their axes.
    pub fn belt_wheels(&self, j: &Joint) -> Result<(Vec<Circle>, f64), &'static str> {
        let mut found: Vec<(DVec3, DVec3, f64, bool)> = Vec::new();
        for (joint, radius, outside) in j.belt() {
            let (at, axis) = self.turns_about(joint).ok_or("kin_gear_joints")?;
            found.push((at, axis, radius, outside));
        }
        let (origin, z, ..) = *found.first().ok_or("err_kin_belt_two")?;
        if found.iter().any(|f| f.1.cross(z).length() > LEANS) {
            return Err("err_kin_belt_axes");
        }
        let x = z.any_orthonormal_vector();
        let y = z.cross(x);
        let along = found.iter().map(|f| (f.0 - origin).dot(z));
        let (lo, hi) = along.fold((0.0_f64, 0.0_f64), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let circle = |(at, _, radius, outside): &(DVec3, DVec3, f64, bool)| Circle {
            centre: DVec2::new((*at - origin).dot(x), (*at - origin).dot(y)),
            radius: *radius,
            outside: *outside,
        };
        Ok((found.iter().map(circle).collect(), hi - lo))
    }

    /// The wheels after the first two of belt `j` of `m`, meshing as the joints
    /// stand now.
    pub fn belt_phases(&self, m: &Mechanism, j: &Joint) -> Result<Vec<BeltWheel>, &'static str> {
        let phase = |w: &BeltWheel| {
            let phase = self.phase(m, &j.with_first(w).ok_or("kin_gear_joints")?)?;
            Ok(BeltWheel { phase, ..*w })
        };
        j.wheels.iter().map(phase).collect()
    }
}

impl Joint {
    /// The belt between the first wheel and `w` alone.
    pub(super) fn with_first(&self, w: &BeltWheel) -> Option<JointKind> {
        let JointKind::Belt { first, radii, .. } = self.kind else {
            return None;
        };
        Some(JointKind::Belt {
            first,
            second: w.joint,
            radii: [radii[0], w.radius],
            crossed: w.outside,
            phase: w.phase,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, radius: f64, outside: bool) -> Circle {
        Circle {
            centre: DVec2::new(x, y),
            radius,
            outside,
        }
    }

    /// Known answers: methods, Q53.
    #[test]
    fn a_belt_is_as_long_as_its_formula_says() {
        let two = [at(0.0, 0.0, 50.0, false), at(200.0, 0.0, 25.0, false)];
        let open = round(&two).unwrap();
        assert!((open.length - 638.748537).abs() < 1e-6, "{open:?}");
        let wraps: Vec<f64> = open.wraps.iter().map(|w| w.to_degrees()).collect();
        assert!((wraps[0] - 194.3615).abs() < 1e-4 && (wraps[1] - 165.6385).abs() < 1e-4);
        // Crossed, both are wrapped alike: 180 and twice asin(75 / 200) degrees.
        let crossed = round(&[two[0], at(200.0, 0.0, 25.0, true)]).unwrap();
        let wrap = PI + 2.0 * (75.0_f64 / 200.0).asin();
        assert!(crossed.wraps.iter().all(|w| (w - wrap).abs() < 1e-12));
        let long = 75.0 * wrap + 2.0 * (200.0_f64.powi(2) - 75.0_f64.powi(2)).sqrt();
        assert!((crossed.length - long).abs() < 1e-9);
        // With a wheel that presses on it, and the same run the other way round.
        let three = [two[0], two[1], at(100.0, 45.0, 15.0, true)];
        assert!((round(&three).unwrap().length - 639.380607).abs() < 1e-6);
        let back = [three[2], three[1], three[0]].map(|w| Circle {
            centre: DVec2::new(w.centre.x, -w.centre.y),
            ..w
        });
        assert!((round(&back).unwrap().length - 639.380607).abs() < 1e-6);
    }

    #[test]
    fn a_wheel_is_moved_for_the_length_wanted() {
        let two = [at(0.0, 0.0, 50.0, false), at(200.0, 0.0, 25.0, false)];
        let three = [two[0], two[1], at(100.0, 45.0, 15.0, true)];
        let to = moved_for(&three, 650.0).unwrap();
        assert!(
            to.x.abs() < 1e-9 && (45.0 + to.y - 19.838277).abs() < 1e-6,
            "{to}"
        );
        let to = moved_for(&two, 638.748537 + 20.0).unwrap();
        assert!(to.x > 9.0 && to.x < 11.0 && to.y.abs() < 1e-12, "{to}");
        let there = [two[0], at(200.0 + to.x, 0.0, 25.0, false)];
        assert!((round(&there).unwrap().length - 658.748537).abs() < 1e-6);
        // Shorter than round the two wheels where they touch.
        assert!(moved_for(&two, 100.0).is_none());
    }

    #[test]
    fn what_no_belt_goes_round_is_refused() {
        let two = [at(0.0, 0.0, 50.0, false), at(20.0, 0.0, 25.0, false)];
        assert_eq!(round(&two), Err("err_kin_belt_near"));
        assert_eq!(round(&two[..1]), Err("err_kin_belt_two"));
        let three = [
            two[0],
            at(200.0, 0.0, 25.0, false),
            at(100.0, 80.0, 15.0, true),
        ];
        assert_eq!(round(&three), Err("err_kin_belt_off"));
    }
}
