// SPDX-License-Identifier: AGPL-3.0-or-later
//! A stress split along a line through a wall into its mean (membrane), its
//! straight part (bending) and the rest (peak).

use glam::DVec3;
use kangal_field::FieldKind;
use serde::{Deserialize, Serialize};

use crate::axes::Axes;
use crate::error::PostError;
use crate::field::{Location, ResultField, Shear};
use crate::model::Model;
use crate::quadrature::line_points;
use crate::tensor::von_mises;

/// Equal parts of the line, with four points each.
const PARTS: usize = 50;

/// The parts per component of the field, in its unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Linearised {
    /// Length of the line: the wall thickness.
    pub thickness: f64,
    /// Mean over the thickness.
    pub membrane: Vec<f64>,
    /// Bending at the start; at the end it has the other sign. All components
    /// are split; rules that leave out the bending of some components can do
    /// so on these numbers.
    pub bending: Vec<f64>,
    /// The field itself at start and end.
    pub total: [Vec<f64>; 2],
    /// Total less membrane and bending, at start and end.
    pub peak: [Vec<f64>; 2],
    /// Von Mises stresses of the parts; none when the field is not a stress.
    pub von_mises: Option<Equivalents>,
}

/// Von Mises stresses of the parts, pairs at start and end.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Equivalents {
    pub membrane: f64,
    pub bending: f64,
    pub membrane_and_bending: [f64; 2],
    pub peak: [f64; 2],
    pub total: [f64; 2],
}

/// Splits a field along the straight line from `start` to `end`, in `axes` if
/// given. The whole line must be in the solid; its points may be off by up to
/// `reach`. Values per element are refused, since their jumps along the line
/// would blur the parts.
pub fn linearise(
    model: &Model,
    field: &ResultField,
    start: DVec3,
    end: DVec3,
    axes: Option<&Axes>,
    reach: f64,
) -> Result<Linearised, PostError> {
    let read = reader(model, field, [start, end], axes, reach)?;
    let shear = field.info().shear;
    let thickness = start.distance(end);
    let (mut membrane, mut bending) = ([0.0; 6], [0.0; 6]);
    let total = [read(0.0)?, read(1.0)?];
    for (t, w) in line_points(PARTS) {
        for (c, value) in read(t)?.into_iter().enumerate() {
            membrane[c] += w * value;
            bending[c] += 6.0 * w * value * (0.5 - t);
        }
    }
    let joined = [1.0, -1.0].map(|side| add(&membrane, &bending, side));
    let peak = [0, 1].map(|i| add(&total[i], &joined[i], -1.0));

    let stress = field.kind() == FieldKind::Tensor && shear == Shear::Tensor;
    let count = field.kind().components();
    let used = |v: [f64; 6]| v[..count].to_vec();
    Ok(Linearised {
        thickness,
        von_mises: stress.then(|| Equivalents {
            membrane: von_mises(&membrane),
            bending: von_mises(&bending),
            membrane_and_bending: joined.map(|s| von_mises(&s)),
            peak: peak.map(|s| von_mises(&s)),
            total: total.map(|s| von_mises(&s)),
        }),
        membrane: used(membrane),
        bending: used(bending),
        total: total.map(used),
        peak: peak.map(used),
    })
}

/// Reads a field at a part of the way along the line, 0 to 1.
fn reader<'a>(
    model: &'a Model,
    field: &'a ResultField,
    [start, end]: [DVec3; 2],
    axes: Option<&'a Axes>,
    reach: f64,
) -> Result<impl Fn(f64) -> Result<[f64; 6], PostError> + 'a, PostError> {
    field.check(model)?;
    if field.location() != Location::Node {
        return Err(PostError::Measure {
            field: field.name().into(),
            reason: "splitting along a line needs values at nodes; average them first",
        });
    }
    let thickness = start.distance(end);
    if !thickness.is_finite() || thickness <= 0.0 {
        return Err(PostError::Input("The line has no length"));
    }
    let shear = field.info().shear;
    Ok(move |t: f64| -> Result<[f64; 6], PostError> {
        let place = model
            .locate(start.lerp(end, t), reach)
            .ok_or(PostError::LeavesSolid {
                length: t * thickness,
            })?;
        let value = field.at(model, place.element, place.natural);
        Ok(match axes {
            Some(axes) => axes.turn(field.kind(), shear, place.point, &value),
            None => value,
        })
    })
}

/// A cut around the axis of a body of revolution gets wider away from the
/// axis: more force goes through its outer part than its stress alone says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widening {
    /// From the axis to the middle of the line.
    pub radius: f64,
    /// Of the angle between the line and the radius; below 0 when it runs
    /// towards the axis.
    pub cosine: f64,
}

/// Mean and bending of a stress square to a cut that gets wider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widened {
    pub membrane: [f64; 6],
    /// At start and end: they differ, for the line without bending is not in
    /// the middle.
    pub bending: [[f64; 6]; 2],
}

/// [`linearise`] for the stress along the axis of a body of revolution, on the
/// cut around the axis through the line.
pub fn linearise_widening(
    model: &Model,
    field: &ResultField,
    ends: [DVec3; 2],
    axes: Option<&Axes>,
    reach: f64,
    by: Widening,
) -> Result<Widened, PostError> {
    let read = reader(model, field, ends, axes, reach)?;
    widened(read, ends[0].distance(ends[1]), by)
}

fn widened(
    read: impl Fn(f64) -> Result<[f64; 6], PostError>,
    thickness: f64,
    by: Widening,
) -> Result<Widened, PostError> {
    let Widening { radius, cosine } = by;
    // Both ends off the axis and on the same side of it.
    if radius <= 0.5 * thickness * cosine.abs() || !radius.is_finite() {
        return Err(PostError::Input("The line meets the axis"));
    }
    let off = thickness * thickness * cosine / (12.0 * radius);
    let stiff = thickness * thickness / 12.0 - off * off;
    let (mut membrane, mut turned) = ([0.0; 6], [0.0; 6]);
    for (t, w) in line_points(PARTS) {
        let x = (t - 0.5) * thickness;
        let wide = w * (radius + x * cosine) / radius;
        for (c, value) in read(t)?.into_iter().enumerate() {
            membrane[c] += wide * value;
            turned[c] += wide * value * (x - off) / stiff;
        }
    }
    let bending = [-0.5, 0.5].map(|t| turned.map(|v| v * (t * thickness - off)));
    Ok(Widened { membrane, bending })
}

fn add(a: &[f64; 6], b: &[f64; 6], factor: f64) -> [f64; 6] {
    std::array::from_fn(|i| a[i] + factor * b[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 inside and 2 outside, straight between them, in a wall from radius
    /// 100 to 120.
    #[test]
    fn the_outer_part_of_a_widening_cut_counts_more() {
        let straight = |t: f64| Ok([0.0, 0.0, 1.0 + t, 0.0, 0.0, 0.0]);
        let by = |radius, cosine| Widening { radius, cosine };
        let w = widened(straight, 20.0, by(110.0, 1.0)).unwrap();
        assert!((w.membrane[2] - 1.515_152).abs() < 1e-6);
        let ends = w.bending.map(|b| w.membrane[2] + b[2]);
        assert!((ends[0] - 1.0).abs() < 1e-12 && (ends[1] - 2.0).abs() < 1e-12);
        // Far from the axis it is the usual split.
        let far = widened(straight, 20.0, by(1e9, 1.0)).unwrap();
        assert!((far.membrane[2] - 1.5).abs() < 1e-6);
        assert!((far.bending[0][2] + 0.5).abs() < 1e-6);
        assert!(widened(straight, 20.0, by(9.0, -1.0)).is_err());
    }
}
