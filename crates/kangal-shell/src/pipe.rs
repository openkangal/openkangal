// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bends of round pipes: under a moment the round section goes oval, so a bend
//! turns more than a straight pipe and is stressed more (docs/design/frame-case.md,
//! "Pipes and bends").
//!
//! The wall moves by a series along the section; its amplitudes follow from the
//! smallest energy, with the inner pressure that holds the section round.

use crate::beam::BeamForces;
use crate::profile::Section;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Terms of the series: enough for `t R / r²` down to 0.05 to six digits.
const TERMS: usize = 12;
/// Places around the section its stress is looked at.
const AROUND: usize = 72;

/// A bend, with the sizes and the material it goes oval by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// Of its line, mm.
    pub radius: f64,
    /// Radians.
    pub angle: f64,
}

/// How the section of a bend goes oval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oval {
    /// How many times it turns as much as a straight pipe, when it is long.
    pub times: f64,
    /// Of the wall along the section, over `bow · R · r`.
    ways: [f64; TERMS],
}

impl Oval {
    /// `flat`: `t R / r²`; `held`: `p R² / (E r t)`, what the pressure does.
    pub fn new(flat: f64, held: f64, poisson: f64) -> Oval {
        let plate = flat * flat / (1.0 - poisson * poisson);
        let own = |n: f64| {
            let steep = 4.0 * n * n - 1.0;
            2.0 * n * n
                + 0.5
                + plate / 12.0 * (2.0 * n * steep).powi(2)
                + held * 4.0 * n * n * steep
        };
        let next = |n: f64| 0.25 * (1.0 - 2.0 * n) * (2.0 * n + 3.0);
        // Three diagonals: from the last row up to the first, then back down.
        let mut pivots = [0.0; TERMS];
        for k in (0..TERMS).rev() {
            let n = (k + 1) as f64;
            pivots[k] = own(n)
                - match k + 1 < TERMS {
                    true => next(n).powi(2) / pivots[k + 1],
                    false => 0.0,
                };
        }
        let mut ways = [0.0; TERMS];
        ways[0] = -1.5 / pivots[0];
        for k in 1..TERMS {
            ways[k] = -next(k as f64) * ways[k - 1] / pivots[k];
        }
        Oval {
            times: 1.0 / (1.0 + 1.5 * ways[0]),
            ways,
        }
    }

    /// The strain along the pipe over `bow · r`, and the bow of the ring over
    /// `bow · R / r`, at the angle `f` from the axis of bending; for a moment in
    /// the plane of the bend, then for one across it.
    fn at(&self, f: f64) -> [[f64; 2]; 2] {
        let mut out = [[f.sin(), 0.0], [f.cos(), 0.0]];
        for (k, b) in self.ways.iter().enumerate() {
            let n = (k + 1) as f64;
            let [low, high] = [(2.0 * n - 1.0) * f, (2.0 * n + 1.0) * f];
            let [more, less] = [1.0 + 2.0 * n, 1.0 - 2.0 * n];
            out[0][0] += 0.5 * b * (more * low.sin() + less * high.sin());
            out[1][0] += 0.5 * b * (more * low.cos() + less * high.cos());
            let steep = 2.0 * n * (4.0 * n * n - 1.0);
            out[0][1] -= b * steep * (2.0 * n * f).cos();
            out[1][1] += b * steep * (2.0 * n * f).sin();
        }
        out
    }
}

/// `arc (degrees), A, b, c` of the part `A (R/r)^b h^c` of [`Oval::times`] that is
/// left when straight pipes at both ends keep them round (Kireev and others, 2013).
const ARCS: [[f64; 4]; 6] = [
    [15.0, 0.414, 0.264, 0.2],
    [30.0, 0.492, 0.238, 0.05],
    [45.0, 0.570, 0.188, 0.0],
    [60.0, 0.665, 0.144, 0.0],
    [90.0, 0.786, 0.081, 0.0],
    [180.0, 0.97, 0.0, 0.0],
];

/// A round pipe with what is in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pipe {
    /// Radii, mm.
    pub outer: f64,
    pub inner: f64,
    pub young: f64,
    pub poisson: f64,
    /// Inside, over that around it, MPa.
    pub pressure: f64,
}

impl Pipe {
    pub fn wall(&self) -> f64 {
        self.outer - self.inner
    }

    /// To the middle of the wall.
    pub fn middle(&self) -> f64 {
        0.5 * (self.outer + self.inner)
    }

    pub fn area(&self) -> f64 {
        PI * (self.outer.powi(2) - self.inner.powi(2))
    }

    /// The second moment of area.
    pub fn second(&self) -> f64 {
        0.25 * PI * (self.outer.powi(4) - self.inner.powi(4))
    }

    /// The push of the pressure on what closes an end, N.
    pub fn push(&self) -> f64 {
        self.pressure * PI * self.inner.powi(2)
    }

    /// The strain along the pipe that the hoop stress of the pressure makes when
    /// nothing holds it.
    pub fn free(&self) -> f64 {
        let steel = self.outer.powi(2) - self.inner.powi(2);
        -2.0 * self.poisson * self.pressure * self.inner.powi(2) / (self.young * steel)
    }

    /// `t R / r²` of a bend.
    pub fn flatness(&self, bend: Bend) -> f64 {
        self.wall() * bend.radius / self.middle().powi(2)
    }

    /// `stiffened`: the pressure holds the section round.
    pub fn oval(&self, bend: Bend, stiffened: bool) -> Oval {
        let pressure = if stiffened {
            self.pressure.max(0.0)
        } else {
            0.0
        };
        let held = pressure * bend.radius.powi(2) / (self.young * self.middle() * self.wall());
        Oval::new(self.flatness(bend), held, self.poisson)
    }

    /// How many times a bend between straight pipes turns as much as a straight
    /// pipe of its length.
    pub fn softness(&self, bend: Bend, oval: &Oval) -> f64 {
        let slim = (bend.radius / self.middle()).clamp(2.0, 12.0);
        let left = |[_, a, b, c]: [f64; 4]| {
            let part = a * slim.powf(b) * self.flatness(bend).powf(c);
            (oval.times * part.min(1.0)).max(1.0)
        };
        let arc = bend.angle.to_degrees();
        let mut before = (0.0, 1.0);
        for row in ARCS {
            let own = (row[0], left(row));
            if arc <= own.0 {
                let t = (arc - before.0) / (own.0 - before.0);
                return before.1 + t * (own.1 - before.1);
            }
            before = own;
        }
        before.1
    }

    /// The hoop stress of the pressure alone on the inner or the outer skin;
    /// `f`: from the axis of bending of a bend, the outside of the bend at 90°.
    fn hoop(&self, bend: Option<Bend>, f: f64, outside: bool) -> f64 {
        match bend {
            Some(b) => {
                let r = self.middle();
                let way = r * f.sin();
                self.pressure * r / self.wall() * (b.radius + 0.5 * way) / (b.radius + way)
            }
            None => {
                let x = if outside { self.outer } else { self.inner };
                let steel = self.outer.powi(2) - self.inner.powi(2);
                self.pressure * self.inner.powi(2) / steel * (1.0 + (self.outer / x).powi(2))
            }
        }
    }
}

/// A piece of pipe as its stress is worked out from the forces of its beam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PipeWall {
    pub pipe: Pipe,
    /// Where it is bent: the `up` of its beam is then the axis its line turns
    /// about, from the first end to the second.
    pub bend: Option<(Bend, Oval)>,
}

/// Along the pipe, around it, and the shear between them, MPa.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallStress {
    pub along: f64,
    pub hoop: f64,
    pub shear: f64,
}

impl WallStress {
    pub fn von_mises(&self) -> f64 {
        let [l, h, s] = [self.along, self.hoop, self.shear];
        (l * l - l * h + h * h + 3.0 * s * s).max(0.0).sqrt()
    }
}

impl PipeWall {
    /// At a part `t` of the length of a beam, on the inner or the outer skin at
    /// the angle `around` from the section's `y` to its `z`.
    pub fn stress(
        &self,
        section: &Section,
        forces: &BeamForces,
        t: f64,
        around: f64,
        outside: bool,
    ) -> WallStress {
        let p = &self.pipe;
        let [first, second] = forces.moment(t);
        let (s, c) = section.angle.sin_cos();
        // Positive where the side of `y`, of `z` is pulled.
        let moments = [c * first - s * second, s * first + c * second];
        let across = forces.across(t);
        let shear = forces.torque_at(t).abs() * p.outer / (2.0 * p.second())
            + (across[0] / section.shear_area[0]).hypot(across[1] / section.shear_area[1]);
        let pull = forces.tension / p.area();
        let Some((bend, oval)) = self.bend else {
            let x = if outside { p.outer } else { p.inner };
            let bent = (moments[0] * around.cos() + moments[1] * around.sin()) * x / p.second();
            return WallStress {
                along: pull + bent,
                hoop: p.hoop(None, 0.0, outside),
                shear,
            };
        };
        // `y` points to the middle of the bend, and `f` is 90° away from it.
        let f = around - FRAC_PI_2;
        let bows = [-moments[0], moments[1]].map(|m| oval.times * m / (p.young * p.second()));
        let r = p.middle();
        let [mut along, mut ring] = [0.0; 2];
        for (bow, [strain, round]) in bows.into_iter().zip(oval.at(f)) {
            along += p.young * bow * r * strain;
            ring += bow * bend.radius / r * round;
        }
        let skin = if outside { 0.5 } else { -0.5 };
        let turned = skin * p.young * p.wall() / (1.0 - p.poisson.powi(2)) * ring;
        WallStress {
            along: pull + along + p.poisson * turned,
            hoop: turned + p.hoop(Some(bend), f, outside),
            shear,
        }
    }

    /// The largest stress of von Mises around the pipe at a part `t` of a beam.
    pub fn von_mises(&self, section: &Section, forces: &BeamForces, t: f64) -> f64 {
        let all = (0..AROUND).flat_map(|k| {
            let around = TAU * k as f64 / AROUND as f64;
            [false, true]
                .map(|outside| self.stress(section, forces, t, around, outside).von_mises())
        });
        kangal_field::largest(all)
    }
}

/// How many times the stress of a straight pipe the largest one of a bend is,
/// under a moment in its plane.
pub fn bend_peak(oval: &Oval, flatness: f64, poisson: f64) -> f64 {
    let ring = oval.times * flatness / (2.0 * (1.0 - poisson * poisson));
    let all = (0..AROUND).flat_map(|k| {
        let [strain, round] = oval.at(TAU * k as f64 / AROUND as f64)[0];
        [1.0, -1.0].map(|skin| {
            let hoop = skin * ring * round;
            let along = oval.times * strain + poisson * hoop;
            let shear = 0.0;
            WallStress { along, hoop, shear }.von_mises()
        })
    });
    kangal_field::largest(all)
}

#[cfg(test)]
#[path = "pipe_tests.rs"]
mod tests;
