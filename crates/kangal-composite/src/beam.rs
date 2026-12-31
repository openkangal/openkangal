// SPDX-License-Identifier: AGPL-3.0-or-later
//! A closed thin section of laminates as a beam (docs/design/composites.md, "A
//! closed section as a beam").
//!
//! Each wall is pulled and sheared along the beam and free the other way.
//! Sections stay plane and may warp. Walls that bend on their own, buckling and
//! warping that is held at an end are not in it.

use crate::error::CompositeError;
use crate::laminate::Laminate;
use crate::matrix::{inverse, times};

/// A wall may be this thick against the smaller side of its section.
const THIN: f64 = 0.1;

/// A straight piece of the middle line, in mm across the beam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamWall {
    /// `y, z` of its two ends; the next wall begins where it ends.
    pub ends: [[f64; 2]; 2],
    /// Strain per force and width: pull by pull, pull by shear, shear by shear.
    pub soft: [f64; 3],
}

/// What a beam of the section carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamConstants {
    /// Force, moment about y (strain growing along z), moment about z (strain
    /// growing along y) and torque, over the strain in the middle, the two
    /// curvatures and the twist per length. N, N·mm, N·mm².
    pub stiffness: [[f64; 4]; 4],
    /// Shear stiffness against a force along y and along z, N.
    pub shear: [f64; 2],
}

impl BeamConstants {
    /// Force over strain when the ends may bend and twist as they like, and
    /// torque over twist in the same way.
    pub fn free(&self) -> Option<[f64; 2]> {
        let soft = inverse(&self.stiffness)?;
        Some([1.0 / soft[0][0], 1.0 / soft[3][3]])
    }
}

/// Integrals along a wall of the products of `1, z, y`, which run straight
/// from one end to the other.
fn moments(length: f64, ends: [[f64; 2]; 2]) -> [[f64; 3]; 3] {
    let [a, b] = ends.map(|p| [1.0, p[1], p[0]]);
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            length / 6.0 * (2.0 * a[i] * a[j] + a[i] * b[j] + b[i] * a[j] + 2.0 * b[i] * b[j])
        })
    })
}

fn length(w: &BeamWall) -> f64 {
    let [[y1, z1], [y2, z2]] = w.ends;
    (y2 - y1).hypot(z2 - z1)
}

/// The constants of walls that close to one cell, in their order around.
pub fn closed(walls: &[BeamWall]) -> Result<BeamConstants, CompositeError> {
    let next = |n: usize| walls[(n + 1) % walls.len()].ends[0];
    let meets = |n: usize| {
        let end = walls[n].ends[1];
        (end[0] - next(n)[0]).hypot(end[1] - next(n)[1]) <= 1e-6 * length(&walls[n])
    };
    let good = |w: &BeamWall| length(w) > 0.0 && w.soft[0] > 0.0 && w.soft[2] > 0.0;
    if walls.len() < 3 || !walls.iter().all(good) || !(0..walls.len()).all(meets) {
        return Err(CompositeError::Setting(
            "the walls of a section have to close",
        ));
    }
    // Force and moments per strain and curvatures, what a flow of shear round
    // the section does to them, and its own softness.
    let (mut held, mut mixed, mut round, mut twice) = ([[0.0; 3]; 3], [0.0; 3], 0.0, 0.0);
    for w in walls {
        let [pull, both, shear] = w.soft;
        let own = moments(length(w), w.ends);
        for i in 0..3 {
            for j in 0..3 {
                held[i][j] += own[i][j] / pull;
            }
            mixed[i] += own[0][i] * both / pull;
        }
        round += length(w) * (shear - both * both / pull);
        let [[y1, z1], [y2, z2]] = w.ends;
        twice += y1 * z2 - y2 * z1;
    }
    if twice == 0.0 {
        return Err(CompositeError::Setting("the section encloses nothing"));
    }
    let mut stiffness = [[0.0; 4]; 4];
    for i in 0..3 {
        for j in 0..3 {
            stiffness[i][j] = held[i][j] + mixed[i] * mixed[j] / round;
        }
        stiffness[i][3] = -twice * mixed[i] / round;
        stiffness[3][i] = stiffness[i][3];
    }
    stiffness[3][3] = twice * twice / round;
    let bent = inverse(&held).ok_or(CompositeError::NoStiffness)?;
    Ok(BeamConstants {
        stiffness,
        // Along y the moment is the third one, along z the second.
        shear: [2, 1].map(|along| shear_stiffness(walls, &bent, along)),
    })
}

/// Of the work of the flow of shear that a force of 1 along one direction
/// makes, without the twist that the walls add to it when their pull shears
/// them.
fn shear_stiffness(walls: &[BeamWall], bent: &[[f64; 3]; 3], along: usize) -> f64 {
    let mut unit = [0.0; 3];
    unit[along] = 1.0;
    // How the strain along the beam changes from one section to the next.
    let grows = times(bent, &unit);
    let strain = |[y, z]: [f64; 2]| grows[0] + grows[1] * z + grows[2] * y;
    // Three places in each wall: the square of the flow is of the fourth power.
    const PLACES: [(f64, f64); 3] = [
        (0.112_701_665_379_258_3, 5.0 / 18.0),
        (0.5, 8.0 / 18.0),
        (0.887_298_334_620_741_7, 5.0 / 18.0),
    ];
    let mut rows: Vec<(f64, f64)> = Vec::with_capacity(3 * walls.len());
    let mut start = 0.0;
    for w in walls {
        let (from, to) = (strain(w.ends[0]), strain(w.ends[1]));
        let own = length(w);
        let flow = |x: f64| start - own / w.soft[0] * (from * x + 0.5 * (to - from) * x * x);
        for (x, part) in PLACES {
            rows.push((flow(x), part * own * w.soft[2]));
        }
        start = flow(1.0);
    }
    // No twist: the flow all round that closes the section.
    let whole: f64 = rows.iter().map(|r| r.1).sum();
    let mean = rows.iter().map(|(q, by)| q * by).sum::<f64>() / whole;
    let work = rows.iter().map(|(q, by)| (q - mean).powi(2) * by);
    1.0 / work.sum::<f64>()
}

impl Laminate {
    /// The softness of a wall of this laminate whose 0 degrees run along the
    /// beam.
    pub fn wall(&self) -> Result<[f64; 3], CompositeError> {
        let soft = inverse(&self.stiffness().a).ok_or(CompositeError::NoStiffness)?;
        Ok([soft[0][0], soft[0][2], soft[2][2]])
    }

    /// A box of this laminate all round, `wide` along y and `high` along z in
    /// the middle of its walls.
    pub fn boxed(&self, wide: f64, high: f64) -> Result<BeamConstants, CompositeError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        if !good(wide) || !good(high) {
            return Err(CompositeError::Setting("a box needs a width and a height"));
        }
        if self.thickness() > THIN * wide.min(high) {
            return Err(CompositeError::Setting(
                "the walls are too thick for the formulas of a thin section: over a tenth of \
                 the smaller side",
            ));
        }
        let (y, z) = (0.5 * wide, 0.5 * high);
        let corners = [[-y, -z], [y, -z], [y, z], [-y, z]];
        let soft = self.wall()?;
        let walls: [BeamWall; 4] = std::array::from_fn(|n| BeamWall {
            ends: [corners[n], corners[(n + 1) % 4]],
            soft,
        });
        closed(&walls)
    }
}
