// SPDX-License-Identifier: AGPL-3.0-or-later
//! Friction and rolling out of a heap one has measured
//! (docs/design/bulk-grains-in-depth.md): a small heap is computed with nine
//! pairs of them, and a plane through the nine slopes says which pairs stand
//! as steep as the real one. One slope never tells both numbers.

use super::{filled, run, Frame, Kind, More, Now, Rub, Settings, Shape, Study, Stuff};
use crate::error::ParticleError;
use crate::room::Room;
use crate::walls::Wall;
use glam::DVec3;

/// The pairs that are tried.
pub const FRICTION: [f64; 3] = [0.2, 0.5, 0.8];
pub const ROLLING: [f64; 3] = [0.02, 0.1, 0.3];

/// How long, deep and high the box is, in grains, and how long it takes, in
/// times a grain needs to fall its height.
const BOX: DVec3 = DVec3::new(20.0, 6.0, 14.0);
const SETTLES: f64 = 2.1;
const RUNS: f64 = 17.0;

/// Balls that run out of a box one side of which is taken away.
#[derive(Clone, Debug)]
pub struct Heaped {
    pub stuff: Stuff,
    /// Of the grains; friction and rolling are put in from outside.
    pub rub: Rub,
    /// m.
    pub size: f64,
    /// m/s².
    pub gravity: f64,
}

/// Four corners, one after the other.
fn quad(name: &str, corners: [DVec3; 4]) -> Wall {
    Wall {
        name: name.into(),
        points: corners.to_vec(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        ..Wall::default()
    }
}

/// The slope the heap stands at in the end, degrees.
pub fn heaped(
    of: &Heaped,
    friction: f64,
    rolling: f64,
    watch: &mut dyn FnMut(&Now) -> bool,
) -> Result<f64, ParticleError> {
    let d = of.size;
    let whole = BOX * d;
    let at = |x: f64, y: f64, z: f64| DVec3::new(x, y, 2.0 * z) * whole;
    let rub = Rub {
        friction,
        rolling,
        ..of.rub
    };
    // Its sides carry nothing of the heap.
    let smooth = Rub {
        friction: 0.0,
        rolling: 0.0,
        ..of.rub
    };
    let side = |name: &str, y: f64| Wall {
        stuff: 1,
        ..quad(
            name,
            [
                at(-1.0, y, 0.0),
                at(2.0, y, 0.0),
                at(2.0, y, 1.0),
                at(-1.0, y, 1.0),
            ],
        )
    };
    let x = |name: &str, x: f64| {
        quad(
            name,
            [
                at(x, 0.0, 0.0),
                at(x, 1.0, 0.0),
                at(x, 1.0, 1.0),
                at(x, 0.0, 1.0),
            ],
        )
    };
    let falls = (2.0 * whole.z / of.gravity).sqrt();
    let gate = Wall {
        gone: Some(SETTLES * falls),
        ..x("gate", 1.0)
    };
    let floor = [
        at(0.0, 0.0, 0.0),
        at(1.0, 0.0, 0.0),
        at(1.0, 1.0, 0.0),
        at(0.0, 1.0, 0.0),
    ];
    let mut study = Study {
        stuffs: vec![of.stuff.clone(), of.stuff.clone()],
        rubs: vec![vec![rub, smooth], vec![smooth, smooth]],
        kinds: vec![Kind {
            shape: Shape::ball(0.5 * d),
            stuff: 0,
            sizes: [0.95, 1.05],
        }],
        walls: vec![
            quad("bottom", floor),
            x("end", 0.0),
            gate,
            side("left", 0.0),
            side("right", 1.0),
        ],
        start: Vec::new(),
        inflows: Vec::new(),
        gravity: DVec3::NEG_Z * of.gravity,
        room: Room {
            lo: DVec3::new(-whole.x, -d, -6.0 * d),
            hi: DVec3::new(2.0 * whole.x, whole.y + d, 3.0 * whole.z),
        },
        end: RUNS * falls,
        more: More::default(),
    };
    study.start = filled(&study, 0, &lattice(whole, 1.06 * d), None, 0, 8);
    let settings = Settings {
        frames: 1,
        samples: 2,
        ..Settings::default()
    };
    let out = run(&study, &settings, watch)?;
    match out.frames.last().and_then(|f| slope(f, whole.x, d)) {
        Some(slope) => Ok(slope),
        None => ParticleError::input("nothing is left of the heap to measure"),
    }
}

/// Places in a box from the origin on, `apart` from each other.
fn lattice(size: DVec3, apart: f64) -> Vec<DVec3> {
    let n = (size / apart).floor().to_array().map(|n| n as usize);
    let place = |i: usize| {
        let at = [i % n[0], i / n[0] % n[1], i / (n[0] * n[1])];
        apart * (DVec3::from(at.map(|k| k as f64)) + 0.5)
    };
    (0..n.iter().product::<usize>()).map(place).collect()
}

/// Of the surface down to the edge, degrees: the straight line through the
/// highest grain of each slice, the first and the last one left out.
fn slope(frame: &Frame, long: f64, d: f64) -> Option<f64> {
    let slices = (long / (1.5 * d)) as usize;
    let mut top = vec![0.0f64; slices];
    for g in &frame.grains {
        let i = (g.at.x / long * slices as f64) as usize;
        if g.at.z > 0.0 && g.at.x > 0.0 && i < slices {
            top[i] = top[i].max(g.at.z);
        }
    }
    let used = &top[1..slices - 1];
    if used.iter().all(|z| *z == 0.0) {
        return None;
    }
    let n = used.len() as f64;
    let (x, y) = ((n - 1.0) / 2.0, used.iter().sum::<f64>() / n);
    let both: f64 = (used.iter().enumerate())
        .map(|(i, z)| (i as f64 - x) * (z - y))
        .sum();
    let own: f64 = (0..used.len()).map(|i| (i as f64 - x).powi(2)).sum();
    Some((-both / own * slices as f64 / long).atan().to_degrees())
}

/// Slope = `flat` + `friction` · µ + `rolling` · µr, degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub flat: f64,
    pub friction: f64,
    pub rolling: f64,
    /// How far the computed slopes lie from it, the root of the mean square,
    /// degrees.
    pub off: f64,
}

/// The plane through points of friction, rolling and slope with the least
/// squares; `None` when they lie on a line.
pub fn fitted(points: &[[f64; 3]]) -> Option<Fit> {
    let n = points.len() as f64;
    let mean = |k: usize| points.iter().map(|p| p[k]).sum::<f64>() / n;
    let m = [mean(0), mean(1), mean(2)];
    let sum =
        |a: usize, b: usize| -> f64 { points.iter().map(|p| (p[a] - m[a]) * (p[b] - m[b])).sum() };
    let (aa, ab, bb) = (sum(0, 0), sum(0, 1), sum(1, 1));
    let under = aa * bb - ab * ab;
    // All of one friction or rolling: what is left of the sum is rounding.
    let even = |own: f64, k: usize| {
        let all: f64 = points.iter().map(|p| p[k] * p[k]).sum();
        own <= 1e-20 * all
    };
    if points.len() < 3 || even(aa, 0) || even(bb, 1) || under <= 1e-12 * aa * bb {
        return None;
    }
    let friction = (sum(0, 2) * bb - sum(1, 2) * ab) / under;
    let rolling = (sum(1, 2) * aa - sum(0, 2) * ab) / under;
    let mut out = Fit {
        flat: m[2] - friction * m[0] - rolling * m[1],
        friction,
        rolling,
        off: 0.0,
    };
    let miss = |p: &[f64; 3]| (p[2] - out.slope(p[0], p[1])).powi(2);
    out.off = (points.iter().map(miss).sum::<f64>() / n).sqrt();
    Some(out)
}

impl Fit {
    pub fn slope(&self, friction: f64, rolling: f64) -> f64 {
        self.flat + self.friction * friction + self.rolling * rolling
    }

    /// Pairs of friction and rolling that stand at `slope`, within what was
    /// tried; empty when none does.
    pub fn pairs(&self, slope: f64) -> Vec<[f64; 2]> {
        let steps = (0..=6).map(|i| FRICTION[0] + 0.1 * f64::from(i));
        let of = |m: f64| [m, (slope - self.flat - self.friction * m) / self.rolling];
        let tried = |p: &[f64; 2]| (ROLLING[0]..=ROLLING[2]).contains(&p[1]);
        steps.map(of).filter(tried).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_is_found_again() {
        let slope = |m: f64, r: f64| 12.0 + 18.0 * m + 25.0 * r;
        let mut points = Vec::new();
        for m in FRICTION {
            points.extend(ROLLING.map(|r| [m, r, slope(m, r)]));
        }
        let fit = fitted(&points).unwrap();
        assert!((fit.flat - 12.0).abs() < 1e-9 && fit.off < 1e-9, "{fit:?}");
        let pairs = fit.pairs(slope(0.5, 0.1));
        assert!(pairs.len() > 2);
        for [m, r] in pairs {
            assert!((slope(m, r) - 23.5).abs() < 1e-9);
        }
        assert!(fit.pairs(80.0).is_empty());
        assert!(fitted(&points[..3]).is_none(), "one friction only");
    }

    #[test]
    fn the_slope_of_a_frame_is_that_of_its_top() {
        let d = 0.01;
        let at = |x: f64, z: f64| super::super::Seen {
            id: 0,
            kind: 0,
            mark: 0,
            size: 1.0,
            at: DVec3::new(x, 0.0, z),
            turn: glam::DQuat::IDENTITY,
            velocity: DVec3::ZERO,
            press: 0.0,
            temperature: 20.0,
            is_broken: false,
        };
        // One grain in the middle of each slice, and one below it.
        let slices = 13;
        let mut frame = Frame::default();
        for i in 0..slices {
            let x = (i as f64 + 0.5) * 0.2 / slices as f64;
            frame.grains.push(at(x, 0.12 - 0.5 * x));
            frame.grains.push(at(x, 0.001));
        }
        let own = slope(&frame, 0.2, d).unwrap();
        assert!((own - 0.5f64.atan().to_degrees()).abs() < 1e-9, "{own}");
        assert!(slope(&Frame::default(), 0.2, d).is_none());
    }
}
