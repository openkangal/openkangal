// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fan by its curve: how much it raises the pressure hangs on how much
//! passes it (docs/design/flow-case.md, "Zones").

use glam::DVec3;

/// `rise (1 - (Q / most)²)`: the parabola through the pressure against a
/// closed end and the flow without any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanCurve {
    pub direction: DVec3,
    /// m, along the direction.
    pub thickness: f64,
    /// Pa, when nothing passes.
    pub rise: f64,
    /// m³/s, when nothing holds the flow back.
    pub most: f64,
}

impl FanCurve {
    /// The same fan at `share` of its turns.
    pub fn turned(self, share: f64) -> FanCurve {
        FanCurve {
            rise: self.rise * share * share,
            most: self.most * share,
            ..self
        }
    }

    /// The pressure it adds when `flow` m³/s pass, Pa, and how much less with
    /// each m³/s more. Beyond the ends of the curve its last slope goes on.
    pub fn at(&self, flow: f64) -> (f64, f64) {
        let slope = 2.0 * self.rise / self.most;
        let part = flow / self.most;
        if part <= 0.0 {
            (self.rise, 0.0)
        } else if part <= 1.0 {
            (self.rise * (1.0 - part * part), slope * part)
        } else {
            (-slope * (flow - self.most), slope)
        }
    }
}

/// The cells of such a fan: each with the m³ of it inside.
pub(crate) struct Blower {
    pub curve: FanCurve,
    pub cells: Vec<(usize, f64)>,
}

impl Blower {
    /// The volume per second through its middle.
    fn flow(&self, u: &[DVec3], along: DVec3) -> f64 {
        let through: f64 = self.cells.iter().map(|(i, v)| v * u[*i].dot(along)).sum();
        through / self.curve.thickness
    }

    /// Adds its push, N/m³, and how strongly it holds the velocity: a fan that
    /// is passed by more pushes less. `volume`: that of each cell.
    pub fn act(&self, u: &[DVec3], volume: &[f64], force: &mut [DVec3], holds: &mut [f64]) {
        let along = self.curve.direction.normalize_or_zero();
        let (rise, less) = self.curve.at(self.flow(u, along));
        let whole: f64 = self.cells.iter().map(|c| c.1).sum();
        let area = whole / self.curve.thickness;
        for (i, inside) in &self.cells {
            let share = inside / volume[*i];
            force[*i] += along * (rise / self.curve.thickness * share);
            holds[*i] += less * area / self.curve.thickness * share;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 200 Pa and 0.05 m³/s against a hole of 0.004 m² that takes 2.5 times
    /// the dynamic pressure of air of 1.2 kg/m³.
    #[test]
    fn a_fan_and_a_hole_meet_where_both_agree() {
        let fan = FanCurve {
            direction: DVec3::X,
            thickness: 0.05,
            rise: 200.0,
            most: 0.05,
        };
        let hole = |q: f64| 0.5 * 1.2 * 2.5 * (q / 0.004).powi(2);
        for (own, flow, pressure) in [
            (fan, 0.033_928, 107.914),
            (fan.turned(0.8), 0.027_142, 69.065),
        ] {
            let (mut low, mut high) = (0.0, 0.05);
            for _ in 0..60 {
                let q = 0.5 * (low + high);
                match own.at(q).0 > hole(q) {
                    true => low = q,
                    false => high = q,
                }
            }
            assert!((low / flow - 1.0).abs() < 1e-4, "{low}");
            assert!((own.at(low).0 / pressure - 1.0).abs() < 1e-4);
        }
        let (above, below) = (fan.at(0.050_001).0, fan.at(0.049_999).0);
        assert!(above < 0.0 && below > 0.0 && (above + below).abs() < 1e-3);
        assert_eq!(fan.at(-1.0), (200.0, 0.0));
    }
}
