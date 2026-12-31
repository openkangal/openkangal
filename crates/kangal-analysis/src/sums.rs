// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sums and means of a nodal value over a plane through a body and over its
//! volume (docs/design/looking-inside.md). A node may have no value: how much
//! of the area or the volume that concerns is told, and a mean over too much
//! of it is refused.

use crate::Meshed;
use glam::DVec3;
use kangal_field::FieldKind;
use kangal_post::{
    integral, over_volume, FieldInfo, Location, Model, Plane, PostError, Quantity, Region,
    ResultField, Section,
};

/// A mean needs a value on all but this part.
const MOST_MISSING: f64 = 0.01;

/// A sum of a value over an area (mm²) or a volume (mm³).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summed {
    /// The area or the volume.
    pub size: f64,
    /// Of that the part where the value is known.
    pub known: f64,
    pub integral: f64,
    /// The smallest and the largest value; the first is larger than the second
    /// when there is none.
    pub range: [f64; 2],
}

impl Default for Summed {
    fn default() -> Summed {
        Summed {
            size: 0.0,
            known: 0.0,
            integral: 0.0,
            range: [f64::INFINITY, f64::NEG_INFINITY],
        }
    }
}

impl Summed {
    pub fn add(&mut self, o: &Summed) {
        self.size += o.size;
        self.known += o.known;
        self.integral += o.integral;
        self.range = [self.range[0].min(o.range[0]), self.range[1].max(o.range[1])];
    }

    /// `None` where more than a hundredth has no value.
    pub fn mean(&self) -> Option<f64> {
        let enough = self.known > 0.0 && self.known >= (1.0 - MOST_MISSING) * self.size;
        enough.then(|| self.integral / self.known)
    }

    /// The part without a value.
    pub fn missing(&self) -> f64 {
        match self.size > 0.0 {
            true => (1.0 - self.known / self.size).max(0.0),
            false => 0.0,
        }
    }
}

/// The values with 0 where there is none, and 1 or 0 for whether there is one.
fn parted(of: &[f64]) -> [Vec<f64>; 2] {
    let known = |v: &f64| v.is_finite();
    [
        of.iter().map(|v| if known(v) { *v } else { 0.0 }).collect(),
        of.iter().map(|v| f64::from(u8::from(known(v)))).collect(),
    ]
}

/// Over the plane through `point` square to `normal`; `of` has a value for
/// each node. `None` when the plane misses the body.
pub fn over_section(
    meshed: &Meshed,
    point: DVec3,
    normal: DVec3,
    of: &[f64],
) -> Result<Option<Summed>, PostError> {
    let model = Model::new(meshed.mesh.clone())?;
    let section = Section::new(&model, Plane::new(point, normal)?);
    if section.sheet().is_empty() {
        return Ok(None);
    }
    let [values, known] = parted(of).map(|data| {
        let info = FieldInfo::default();
        ResultField::new(&model, info, Location::Node, FieldKind::Scalar, data)
    });
    let (values, known) = (values?, known?);
    let first = Quantity::Component(0);
    let sum = integral(&model, Region::Section(&section), &values, first)?;
    let share = integral(&model, Region::Section(&section), &known, first)?;
    let at = section.sheet().paint(&model, &values, first)?.values;
    let sure = section.sheet().paint(&model, &known, first)?.values;
    let mut out = Summed {
        size: sum.area,
        known: share.integral,
        integral: sum.integral,
        ..Summed::default()
    };
    for (v, _) in at.iter().zip(&sure).filter(|(_, s)| **s > 0.999) {
        out.range = [out.range[0].min(*v), out.range[1].max(*v)];
    }
    Ok(Some(out))
}

/// Over the volume of the body; with `beyond` a limit and whether what lies
/// above it counts, else what lies below.
pub fn over_body(
    meshed: &Meshed,
    of: &[f64],
    beyond: Option<(f64, bool)>,
) -> Result<Summed, PostError> {
    let model = Model::new(meshed.mesh.clone())?;
    let [values, known] = parted(of);
    let level: Option<Vec<f64>> = beyond.map(|(limit, above)| {
        // A node without a value lies on no side of a limit: it does not count.
        let off = |(v, k): (&f64, &f64)| match (*k > 0.0, above) {
            (false, _) => 1.0,
            (_, true) => limit - v,
            (_, false) => v - limit,
        };
        values.iter().zip(&known).map(off).collect()
    });
    let sum = over_volume(&model, &values, level.as_deref())?;
    let share = over_volume(&model, &known, level.as_deref())?;
    let inside = |i: usize| level.as_ref().is_none_or(|l| l[i] <= 0.0);
    let counted = (0..values.len()).filter(|i| known[*i] > 0.0 && inside(*i));
    let range = counted.fold(Summed::default().range, |[lo, hi], i| {
        [lo.min(values[i]), hi.max(values[i])]
    });
    Ok(Summed {
        size: sum.volume,
        known: share.integral,
        integral: sum.integral,
        range,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mean_over_too_much_without_a_value_is_refused() {
        let mut s = Summed {
            size: 100.0,
            known: 99.5,
            integral: 199.0,
            range: [1.0, 3.0],
        };
        assert!((s.mean().unwrap() - 2.0).abs() < 1e-12);
        assert!((s.missing() - 0.005).abs() < 1e-12);
        s.known = 98.0;
        assert_eq!(s.mean(), None);
        assert_eq!(Summed::default().mean(), None);
        s.add(&Summed::default());
        assert_eq!(s.range, [1.0, 3.0]);
    }

    #[test]
    fn nodes_without_a_value_are_told_apart() {
        let [values, known] = parted(&[1.0, f64::NAN, -2.0]);
        assert_eq!(values, [1.0, 0.0, -2.0]);
        assert_eq!(known, [1.0, 0.0, 1.0]);
    }
}
