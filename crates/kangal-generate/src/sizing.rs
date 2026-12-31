// SPDX-License-Identifier: AGPL-3.0-or-later
//! From a field to a size.

use kangal_voxel::blur::Cone;
use kangal_voxel::Dense;
use std::fmt;

/// How a wall, a strut, a texture depth or a cell follows a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizing {
    /// The field from which and to which the size changes.
    pub field: [f64; 2],
    /// The sizes at these two, mm; the size stays the same beyond them. The
    /// second may be the smaller one: small cells where the stress is high.
    pub size: [f64; 2],
    /// How the size goes between them: 1 straight, 0.5 as the root (the
    /// thickness of a plate over its bending stress), 2 as the square.
    pub power: f64,
    /// The radius over which the size is averaged, mm.
    pub smooth: f64,
    /// The most the size changes per mm of way; thick wins over thin.
    pub growth: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SizingError {
    Value(&'static str),
    /// The field has no value anywhere.
    NoField,
}

impl fmt::Display for SizingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SizingError::Value(what) => write!(f, "{what} is out of range"),
            SizingError::NoField => write!(f, "the field has no value in this region"),
        }
    }
}

impl std::error::Error for SizingError {}

impl Sizing {
    /// From the smaller to the larger size between the 5th and the 95th
    /// hundredth of the field, so that a single peak does not set the
    /// range.
    pub fn over(field: &Dense<f32>, size: [f64; 2]) -> Result<Sizing, SizingError> {
        let mut own: Vec<f32> = field
            .values()
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect();
        if own.is_empty() {
            return Err(SizingError::NoField);
        }
        own.sort_by(f32::total_cmp);
        let at = |part: f64| f64::from(own[((own.len() - 1) as f64 * part).round() as usize]);
        let (low, high) = (at(0.05), at(0.95));
        Ok(Sizing {
            // An even field gives the middle size.
            field: if high > low {
                [low, high]
            } else {
                [low - 1.0, low + 1.0]
            },
            size,
            power: 1.0,
            smooth: 2.0 * field.frame().cell,
            growth: 0.25,
        })
    }

    fn check(&self) -> Result<(), SizingError> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        for (sound, what) in [
            (self.size.iter().all(|s| good(*s)), "a size"),
            (
                self.field.iter().all(|f| f.is_finite()) && self.field[0] != self.field[1],
                "the range of the field",
            ),
            (good(self.power), "the power"),
            (
                self.smooth.is_finite() && self.smooth >= 0.0,
                "the smoothing radius",
            ),
            (good(self.growth), "the growth"),
        ] {
            if !sound {
                return Err(SizingError::Value(what));
            }
        }
        Ok(())
    }

    /// The size for one value of the field.
    pub fn of(&self, field: f64) -> f64 {
        let t = (field - self.field[0]) / (self.field[1] - self.field[0]);
        self.size[0] + t.clamp(0.0, 1.0).powf(self.power) * (self.size[1] - self.size[0])
    }

    /// The size in every voxel. Where the field has no value (not a number:
    /// outside the body) the size goes on from the nearest that has one.
    pub fn apply(&self, field: &Dense<f32>) -> Result<Dense<f32>, SizingError> {
        self.check()?;
        let frame = *field.frame();
        let there: Vec<f32> = field
            .values()
            .iter()
            .map(|v| f32::from(u8::from(v.is_finite())))
            .collect();
        if !there.contains(&1.0) {
            return Err(SizingError::NoField);
        }
        let sizes: Vec<f32> = field
            .values()
            .iter()
            .map(|v| {
                if v.is_finite() {
                    self.of(f64::from(*v)) as f32
                } else {
                    0.0
                }
            })
            .collect();
        // The mean over what has a value.
        let cone = Cone::new(frame.dims, self.smooth / frame.cell);
        let (sum, part) = (cone.sum(&sizes), cone.sum(&there));
        let least = self.size[0].min(self.size[1]) as f32;
        let mut own: Vec<f32> = sum
            .iter()
            .zip(&part)
            .map(|(s, p)| if *p > 0.0 { s / p } else { least })
            .collect();
        limit_growth(frame.dims, &mut own, (self.growth * frame.cell) as f32);
        Ok(Dense::new(frame, own))
    }
}

/// Raises values until none is lower than a neighbour's less `most`.
/// Two sweeps to and fro along each axis, in turn, until nothing changes.
fn limit_growth(dims: [usize; 3], values: &mut [f32], most: f32) {
    let [nx, ny, nz] = dims;
    let step = [1, nx, nx * ny];
    loop {
        let mut raised = false;
        for (axis, &step) in step.iter().enumerate() {
            let mut hand_on = |from: usize, to: usize| {
                let least = values[from] - most;
                if values[to] < least {
                    values[to] = least;
                    raised = true;
                }
            };
            let count = nx * ny * nz;
            let place = |e: usize| [e % nx, e / nx % ny, e / (nx * ny)][axis];
            for e in (0..count).filter(|e| place(*e) > 0) {
                hand_on(e - step, e);
            }
            for e in (0..count).rev().filter(|e| place(*e) + 1 < dims[axis]) {
                hand_on(e + step, e);
            }
        }
        if !raised {
            return;
        }
    }
}
