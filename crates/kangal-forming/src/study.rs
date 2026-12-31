// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is formed and how.

use crate::{FormingError, Metal};

/// The flat sheet: triangles anticlockwise seen from +z. The direction in
/// which it was rolled is x.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blank {
    pub points: Vec<[f64; 2]>,
    pub triangles: Vec<[u32; 3]>,
    pub thickness: f64,
    /// Lines the sheet goes on behind as its mirror image.
    pub mirrors: Vec<Mirror>,
}

/// A line in the plane of the blank.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirror {
    pub point: [f64; 2],
    /// Of length 1, either way.
    pub normal: [f64; 2],
}

impl Mirror {
    pub(crate) fn distance(&self, p: [f64; 2]) -> f64 {
        (p[0] - self.point[0]) * self.normal[0] + (p[1] - self.point[1]) * self.normal[1]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Moves by the stroke.
    Punch,
    /// Stands still.
    Die,
    /// Presses the edge of the blank against the die.
    Holder,
}

/// The working faces of a rigid tool, anticlockwise seen from the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub role: Role,
    pub points: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Coulomb, on this one; `None`: that of the plan.
    pub friction: Option<f64>,
}

/// How it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// mm, from the first touch.
    pub stroke: f64,
    /// N, on the piece of the blank that is given.
    pub holder_force: f64,
    /// Coulomb, on all tools.
    pub friction: f64,
    /// mm/s of the punch in the computation. Faster than a press, because
    /// every step is as short as a wave through an element; the kinetic
    /// energy tells whether it was too fast.
    pub speed: f64,
    /// Points through the thickness, 3 to 9.
    pub layers: usize,
    /// Shapes kept on the way.
    pub shapes: usize,
    /// Is it taken out of the tools?
    pub release: bool,
    /// What did not get this deep is cut off before that, mm.
    pub trim: Option<f64>,
    /// `None`: as many as there are.
    pub threads: Option<usize>,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan {
            stroke: 10.0,
            holder_force: 0.0,
            friction: 0.1,
            speed: 5000.0,
            layers: 5,
            shapes: 20,
            release: true,
            trim: None,
            threads: None,
        }
    }
}

impl Plan {
    pub(crate) fn check(&self) -> Result<(), FormingError> {
        let above = |v: f64| v.is_finite() && v > 0.0;
        if !above(self.stroke) || !above(self.speed) {
            return Err(FormingError::input(
                "the punch needs a stroke and a speed above zero",
            ));
        }
        rubs(self.friction)?;
        if !(self.holder_force >= 0.0 && self.holder_force.is_finite()) {
            return Err(FormingError::input(
                "the blank holder presses with a force, not below zero",
            ));
        }
        if !(3..=9).contains(&self.layers) {
            return Err(FormingError::input("3 to 9 points through the thickness"));
        }
        Ok(())
    }
}

/// Can this be a friction?
pub(crate) fn rubs(friction: f64) -> Result<(), FormingError> {
    match (0.0..1.0).contains(&friction) {
        true => Ok(()),
        false => Err(FormingError::input("the friction lies between 0 and 1")),
    }
}

impl Blank {
    pub(crate) fn check(&self, metal: &Metal) -> Result<(), FormingError> {
        if !(self.thickness > 0.0 && self.thickness.is_finite()) {
            return Err(FormingError::input("the blank has no thickness"));
        }
        let count = self.points.len() as u32;
        let outside = self.triangles.iter().flatten().any(|n| *n >= count);
        if self.triangles.is_empty() || outside {
            return Err(FormingError::input("the blank has no usable mesh"));
        }
        if !self.points.iter().flatten().all(|v| v.is_finite()) {
            return Err(FormingError::input("a point of the blank is nowhere"));
        }
        Ok(metal.check()?)
    }
}
