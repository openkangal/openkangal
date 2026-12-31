// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests as they are written down, and as the fits take them: engineering
//! strain, engineering stress in MPa.

use crate::fit::CalibrationError;
use kangal_matdata::{Dimension, Unit};

/// How a specimen is strained.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Pulled, or pressed between smooth plates (strain below zero).
    #[default]
    Tension,
    /// Pulled alike in both directions of a sheet, or blown up.
    BothWays,
    /// A wide strip that keeps its width.
    WideStrip,
    /// Sheared between two plates.
    Shear,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Tension, Mode::BothWays, Mode::WideStrip, Mode::Shear];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Tension => "Tension or compression",
            Mode::BothWays => "Tension in both directions",
            Mode::WideStrip => "Tension of a wide strip",
            Mode::Shear => "Shear",
        }
    }

    /// The stretches along the axes for an engineering strain, the volume
    /// kept.
    pub(crate) fn stretches(self, strain: f64) -> [f64; 3] {
        let l = 1.0 + strain;
        match self {
            Mode::Tension => [l, l.powf(-0.5), l.powf(-0.5)],
            Mode::BothWays => [l, l, l.powi(-2)],
            Mode::WideStrip => [l, 1.0, 1.0 / l],
            // Strain is the shear angle's tangent: `l - 1 / l`.
            Mode::Shear => {
                let l = 0.5 * strain + (0.25 * strain * strain + 1.0).sqrt();
                [l, 1.0, 1.0 / l]
            }
        }
    }
}

/// What the first column holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrainAs {
    /// Change of length over the first length.
    #[default]
    Strain,
    Percent,
    /// Present length over the first length.
    Stretch,
    /// The logarithm of the stretch.
    Logarithmic,
}

/// What the second column holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StressAs {
    /// Force over the first area.
    #[default]
    Engineering,
    /// Force over the present area.
    True,
}

/// How a table is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub mode: Mode,
    pub strain: StrainAs,
    pub stress: StressAs,
    pub unit: Unit,
}

impl Default for Reading {
    fn default() -> Reading {
        Reading {
            mode: Mode::Tension,
            strain: StrainAs::Strain,
            stress: StressAs::Engineering,
            unit: Unit::MPa,
        }
    }
}

/// A test as the fits take it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Test {
    pub name: String,
    pub mode: Mode,
    /// `[engineering strain, engineering stress in MPa]`, the strain rising;
    /// in shear the tangent of the angle and the shear stress.
    pub points: Vec<[f64; 2]>,
}

impl Test {
    /// Reads a table. Points of one strain become their mean.
    pub fn read(name: &str, table: &[[f64; 2]], how: &Reading) -> Result<Test, CalibrationError> {
        if how.unit.dimension() != Dimension::Stress {
            return Err(CalibrationError::Input("the unit is none of a stress"));
        }
        if !table.iter().flatten().all(|v| v.is_finite()) {
            return Err(CalibrationError::Input("a value is not a number"));
        }
        let sheared = how.mode == Mode::Shear;
        let mut points = Vec::with_capacity(table.len());
        for [x, y] in table {
            let strain = match how.strain {
                StrainAs::Strain => *x,
                StrainAs::Percent => 0.01 * x,
                StrainAs::Stretch => x - 1.0,
                StrainAs::Logarithmic => x.exp_m1(),
            };
            if !sheared && strain <= -1.0 {
                return Err(CalibrationError::Input(
                    "a specimen cannot be pressed to less than nothing: look at the first column",
                ));
            }
            // The volume is kept: the area is that of the first over the
            // stretch. In shear the area stays.
            let area = match how.stress {
                StressAs::True if !sheared => 1.0 / (1.0 + strain),
                _ => 1.0,
            };
            points.push([strain, how.unit.to_interface(*y) * area]);
        }
        points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        Ok(Test {
            name: name.to_owned(),
            mode: how.mode,
            points: merged(&points),
        })
    }
}

/// One point for each first number.
pub(crate) fn merged(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    let mut same = 0.0;
    for p in points {
        match out.last_mut() {
            Some(last) if last[0] == p[0] => {
                same += 1.0;
                last[1] += (p[1] - last[1]) / same;
            }
            _ => {
                out.push(*p);
                same = 1.0;
            }
        }
    }
    out
}
