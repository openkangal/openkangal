// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the picture changes from its middle to its edge: where the middle ray
//! lands, where the light comes together, and how much of it there is.

use super::beam::Sight;
use super::image::End;
use super::System;

/// Where a lens is meant to put the light that comes in under an angle, for
/// the focal length f.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rule {
    /// f·tan: straight lines stay straight.
    #[default]
    Tangent,
    /// f·angle: for scanners and views to all sides.
    Angle,
    /// 2·f·tan of half the angle: small circles stay circles.
    HalfAngle,
    /// f·sin: parts of the sky as large as they are bright.
    Sine,
}

impl Rule {
    pub fn height(self, angle: f64) -> f64 {
        match self {
            Rule::Tangent => angle.tan(),
            Rule::Angle => angle,
            Rule::HalfAngle => 2.0 * (0.5 * angle).tan(),
            Rule::Sine => angle.sin(),
        }
    }
}

/// How much light one part of the picture gets against its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brightness {
    /// By the size of the beam that comes through and its slant alone.
    pub open: f64,
    /// Also with what faces, coatings and glass take.
    pub light: f64,
}

/// The rays beside the middle one, in parts of the opening.
const BESIDE: f64 = 1e-3;
/// An angle as good as none, radians.
const SMALL: f64 = 1e-3;
/// Cells across the plane of the entrance pupil, which is this much wider
/// than the pupil: seen from the side a pupil moves and changes its shape.
const CELLS: usize = 160;
const WIDER: f64 = 1.5;
/// So often that plane is doubled when light still comes at its edge.
const DOUBLED: usize = 4;

impl Sight<'_> {
    /// The ray of a colour through a place of the stop, past every rim and
    /// what stands beside the lenses.
    pub(super) fn past(&self, angle: f64, pupil: [f64; 2], number: usize) -> Option<End> {
        let colour = self.colours.get(number)?;
        let ray = self.ray(angle, pupil, colour)?;
        let count = self.system.surfaces.len();
        let path = self.system.follow(&ray, colour, count, false).ok()?;
        Some(End {
            pupil,
            colour: number,
            at: *path.points.last()?,
            along: path.along,
            length: path.length,
            light: path.light * self.weights[number],
        })
    }

    /// Where the middle ray under `angle` lands in the plane at `z`, against
    /// that on the axis: a lens that leans throws its middle aside.
    pub fn height(&self, angle: f64, z: f64) -> Option<f64> {
        let y = |a: f64| Some(self.past(a, [0.0; 2], 0)?.on(z)[1]);
        Some(y(angle)? - y(0.0)?)
    }

    /// How far the middle ray under `angle` lands from where `rule` wants it,
    /// percent.
    pub fn distortion(&self, angle: f64, z: f64, rule: Rule) -> Option<f64> {
        if angle == 0.0 {
            return Some(0.0);
        }
        let small = SMALL.min(1e-3 * angle.abs());
        let scale = self.height(small, z)? / rule.height(small);
        let got = self.height(angle, z)? / (scale * rule.height(angle));
        Some(100.0 * (got - 1.0))
    }

    /// Where on the axis light close to the middle ray under `angle` comes
    /// together: across the plane of axis and object point (sagittal), and in
    /// it (tangential).
    pub fn foci(&self, angle: f64) -> Option<[f64; 2]> {
        let start = self.system.surfaces.last()?.place;
        let meet = |axis: usize| {
            let beside = |by: f64| {
                let mut pupil = [0.0; 2];
                pupil[axis] = by;
                self.past(angle, pupil, 0)
            };
            let (a, b) = (beside(BESIDE)?, beside(-BESIDE)?);
            let place = a.on(start)[axis] - b.on(start)[axis];
            let slope = |e: &End| e.along[axis] / e.along.z;
            let z = start - place / (slope(&a) - slope(&b));
            z.is_finite().then_some(z)
        };
        Some([meet(0)?, meet(1)?])
    }

    /// The light at the place in the picture `angle` belongs to, against that
    /// in its middle. For an even object: a piece of it sends light by the
    /// size of the beam and the cosine, and the picture spreads it over its
    /// own piece.
    pub fn brightness(&self, angles: &[f64], z: f64) -> Vec<Option<Brightness>> {
        // The beam may be narrower than the rim of the stop.
        let mut system = self.system.clone();
        let stop = &mut system.surfaces[self.system.stop];
        stop.clear = stop.clear.min(self.first.opening);
        let one = |angle: f64| {
            let angle = angle.abs().max(SMALL);
            let [open, light] = self.passed(&system, angle);
            let by = 1e-4;
            let (near, far) = (self.height(angle - by, z)?, self.height(angle + by, z)?);
            let ring = self.height(angle, z)? * (far - near) / (2.0 * by);
            let slant = angle.cos() * angle.sin() / ring;
            let sound = slant.is_finite() && slant > 0.0;
            sound.then_some([open * slant, light * slant])
        };
        let middle = one(0.0).filter(|m| m[0] > 0.0 && m[1] > 0.0);
        let against = |angle: &f64| {
            let (own, middle) = (one(*angle)?, middle?);
            Some(Brightness {
                open: own[0] / middle[0],
                light: own[1] / middle[1],
            })
        };
        angles.iter().map(against).collect()
    }

    /// The area of the beam under `angle` in the plane of the entrance pupil
    /// that comes through `system`, mm², and the same by the light left.
    fn passed(&self, system: &System, angle: f64) -> [f64; 2] {
        let colour = &self.colours[0];
        let mut wide = WIDER * self.first.pupil;
        for round in 0..=DOUBLED {
            let cell = 2.0 * wide / CELLS as f64;
            let at = |i: usize| (i as f64 + 0.5) * cell - wide;
            let (mut count, mut light, mut at_edge) = (0usize, 0.0, false);
            for i in 0..CELLS {
                for k in 0..CELLS {
                    let ray = self.towards(angle, at(i), at(k));
                    let Ok(path) = system.trace(&ray, colour) else {
                        continue;
                    };
                    count += 1;
                    light += path.light;
                    at_edge |= i.min(k) == 0 || i.max(k) == CELLS - 1;
                }
            }
            if !at_edge || round == DOUBLED {
                return [count as f64, light].map(|v| v * cell * cell);
            }
            wide *= 2.0;
        }
        [0.0; 2]
    }
}
