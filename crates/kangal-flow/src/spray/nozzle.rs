// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drops as they leave a nozzle: spread over its hole and its cone, the same in every run.

use glam::DVec3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NozzleShape {
    /// Evenly over a cone; a jet when it is narrow.
    #[default]
    Full,
    /// On the skin of a cone.
    Hollow,
    /// In a flat fan.
    Flat,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nozzle {
    /// The middle of the hole, m.
    pub at: DVec3,
    /// The way it points.
    pub along: DVec3,
    pub shape: NozzleShape,
    /// From one side of the cone to the other, rad.
    pub opening: f64,
    /// How far a flat fan is turned about its way, rad.
    pub turned: f64,
    /// Diameter of the hole, m.
    pub hole: f64,
    /// m/s.
    pub speed: f64,
}

impl Nozzle {
    /// Where drop `k` of `count` starts, and its velocity.
    pub fn start(&self, k: usize, count: usize) -> (DVec3, DVec3) {
        let along = self.along.normalize_or(DVec3::Z);
        let (u, v) = along.any_orthonormal_pair();
        let part = (k as f64 + 0.5) / count.max(1) as f64;
        let half = 0.5 * self.opening;
        // By the golden angle no two drops lie on one ray.
        let round = 2.399_963_229_728_653 * k as f64;
        let (aside, off, angle) = match self.shape {
            NozzleShape::Full => {
                let angle = (1.0 - part * (1.0 - half.cos())).clamp(-1.0, 1.0).acos();
                (u * round.cos() + v * round.sin(), part.sqrt(), angle)
            }
            NozzleShape::Hollow => (u * round.cos() + v * round.sin(), 1.0, half),
            NozzleShape::Flat => {
                let across = u * self.turned.cos() + v * self.turned.sin();
                let to = 2.0 * part - 1.0;
                (across * to.signum(), to.abs(), half * to.abs())
            }
        };
        let way = along * angle.cos() + aside * angle.sin();
        (self.at + aside * (0.5 * self.hole * off), way * self.speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cone_is_filled_evenly_and_a_hollow_one_is_not() {
        let mut n = Nozzle {
            at: DVec3::ZERO,
            along: DVec3::X,
            shape: NozzleShape::Full,
            opening: 60f64.to_radians(),
            turned: 0.0,
            hole: 1e-3,
            speed: 20.0,
        };
        let angle = |v: DVec3| (v.x / v.length()).acos().to_degrees();
        let all: Vec<_> = (0..1000).map(|k| n.start(k, 1000)).collect();
        assert!(all.iter().all(|(p, v)| {
            angle(*v) <= 30.0 + 1e-9 && (v.length() - 20.0).abs() < 1e-9 && p.length() <= 5.1e-4
        }));
        // As many within half of its solid angle as outside.
        let half = (1.0 - 0.5 * (1.0 - 30f64.to_radians().cos()))
            .acos()
            .to_degrees();
        let within = all.iter().filter(|(_, v)| angle(*v) < half).count();
        assert!((within as i32 - 500).abs() <= 1, "{within}");
        // The spray as a whole goes straight on.
        let sum: DVec3 = all.iter().map(|a| a.1).sum::<DVec3>() / 1000.0;
        assert!(sum.y.abs() < 0.1 && sum.z.abs() < 0.1, "{sum}");
        n.shape = NozzleShape::Hollow;
        assert!((angle(n.start(7, 100).1) - 30.0).abs() < 1e-9);
        n.shape = NozzleShape::Flat;
        let (a, b) = (n.start(0, 2).1, n.start(1, 2).1);
        assert!((a.cross(b).normalize().dot(DVec3::X)).abs() < 1e-9);
    }
}
