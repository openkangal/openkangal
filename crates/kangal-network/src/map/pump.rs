// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve of a pump or a fan at one speed. At another one flows go with
//! the speed, pressures with its square, powers with its third power.

use super::MapError;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    /// m³/s.
    flow: f64,
    /// Pressure gained over density, J/kg.
    gained: f64,
    /// Shaft power over density, W m³/kg.
    power: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PumpCurve {
    speed: f64,
    points: Vec<Point>,
    /// How the pressure falls behind the last point and rises against a
    /// flow that is pushed back: by the square of the flow.
    beyond: f64,
}

/// What it does, for a density of one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Done {
    pub gained: f64,
    pub torque: f64,
}

impl PumpCurve {
    /// From rows of volume flow (m³/s), pressure over density (J/kg, for a
    /// head times gravity) and efficiency at `speed`, rad/s. An efficiency
    /// of 0, as at no flow, is not used: the power there follows from the
    /// next two points.
    pub fn new(rows: &[[f64; 3]], speed: f64) -> Result<PumpCurve, MapError> {
        if rows.len() < 2 {
            return Err(MapError::TooFew);
        }
        let sound = |r: &[f64; 3]| {
            r.iter().all(|v| v.is_finite()) && r[0] >= 0.0 && (0.0..=1.0).contains(&r[2])
        };
        if !(rows.iter().all(sound) && speed.is_finite() && speed > 0.0) {
            return Err(MapError::Value);
        }
        let mut rows = rows.to_vec();
        rows.sort_by(|a, b| a[0].total_cmp(&b[0]));
        if rows.windows(2).any(|w| w[1][0] <= w[0][0]) {
            return Err(MapError::Twice);
        }
        let known: Vec<[f64; 2]> = rows
            .iter()
            .filter(|r| r[0] > 0.0 && r[2] > 0.0 && r[1] > 0.0)
            .map(|r| [r[0], r[0] * r[1] / r[2]])
            .collect();
        let power = |flow: f64| match known[..] {
            [] => 0.0,
            [one] => one[1],
            _ => {
                let i = known.partition_point(|k| k[0] < flow);
                let i = i.clamp(1, known.len() - 1);
                let (a, b) = (known[i - 1], known[i]);
                let line = a[1] + (b[1] - a[1]) * (flow - a[0]) / (b[0] - a[0]);
                line.max(0.3 * a[1].min(b[1]))
            }
        };
        if known.is_empty() {
            return Err(MapError::Value);
        }
        let points: Vec<Point> = rows
            .iter()
            .map(|r| Point {
                flow: r[0],
                gained: r[1],
                power: power(r[0]),
            })
            .collect();
        let (last, before) = (points[points.len() - 1], points[points.len() - 2]);
        let slope = (before.gained - last.gained) / (last.flow - before.flow);
        let most = points
            .iter()
            .map(|p| p.gained)
            .fold(0.0, kangal_field::larger);
        let beyond = (slope / (2.0 * last.flow)).max(most / (3.0 * last.flow * last.flow));
        Ok(PumpCurve {
            speed,
            points,
            beyond,
        })
    }

    /// From one point alone: 4/3 of its pressure at no flow, a parabola
    /// through it to no pressure at twice its flow, as the network program
    /// EPANET of the U.S. Environmental Protection Agency assumes, and an
    /// efficiency that rises and falls as a parabola around it.
    pub fn rated(
        flow: f64,
        gained: f64,
        efficiency: f64,
        speed: f64,
    ) -> Result<PumpCurve, MapError> {
        if !(flow > 0.0 && gained > 0.0 && efficiency > 0.0 && efficiency <= 1.0) {
            return Err(MapError::Value);
        }
        let row = |k: u32| {
            let q = f64::from(k) / 10.0;
            [
                q * flow,
                gained * (4.0 - q * q) / 3.0,
                efficiency * q * (2.0 - q),
            ]
        };
        let rows: Vec<[f64; 3]> = (0..=20).map(row).collect();
        PumpCurve::new(&rows, speed)
    }

    /// At the volume flow `flow`, m³/s, and `speed`, rad/s.
    pub fn at(&self, flow: f64, speed: f64) -> Done {
        let n = speed / self.speed;
        let (first, last) = (self.points[0], self.points[self.points.len() - 1]);
        let turning = |power: f64| power * n * n / self.speed;
        if flow <= first.flow * n {
            let back = first.flow * n - flow;
            return Done {
                gained: first.gained * n * n + self.beyond * back * back,
                torque: turning(first.power),
            };
        }
        if flow >= last.flow * n {
            let square = flow * flow - (last.flow * n).powi(2);
            return Done {
                gained: last.gained * n * n - self.beyond * square,
                torque: turning(last.power),
            };
        }
        // The speed is above zero here: the flow is between two that grow
        // with it.
        let q = flow / n;
        let i = self.points.partition_point(|p| p.flow < q);
        let i = i.clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let part = (q - a.flow) / (b.flow - a.flow);
        Done {
            gained: (a.gained + (b.gained - a.gained) * part) * n * n,
            torque: turning(a.power + (b.power - a.power) * part),
        }
    }

    /// Its area where the fluid goes in, m², at some 5 m/s for the largest
    /// flow of the curve.
    pub(crate) fn throat(&self) -> f64 {
        self.points[self.points.len() - 1].flow / 5.0
    }

    /// The largest flow of the curve at `speed`, m³/s.
    pub fn widest(&self, speed: f64) -> f64 {
        self.points[self.points.len() - 1].flow * speed / self.speed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rated_pump_runs_through_its_point_and_follows_the_speed() {
        let c = PumpCurve::rated(0.01, 200.0, 0.7, 150.0).unwrap();
        let d = c.at(0.01, 150.0);
        assert!((d.gained - 200.0).abs() < 1e-9);
        assert!((d.torque * 150.0 - 0.01 * 200.0 / 0.7).abs() < 1e-9);
        assert!((c.at(0.0, 150.0).gained - 800.0 / 3.0).abs() < 1e-9);
        let half = c.at(0.005, 75.0);
        assert!((half.gained - 50.0).abs() < 1e-9);
        assert!((half.torque / d.torque - 0.25).abs() < 1e-9);
        // At rest it is a resistance, and it takes no power.
        let still = c.at(0.01, 0.0);
        assert!(still.gained < 0.0 && still.torque == 0.0);
        assert!((c.at(0.02, 0.0).gained / still.gained - 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_measured_curve_needs_no_efficiency_at_no_flow() {
        let rows = [[0.0, 100.0, 0.0], [1.0, 90.0, 0.5], [2.0, 60.0, 0.6]];
        let c = PumpCurve::new(&rows, 10.0).unwrap();
        // Powers 180 and 200: 160 at no flow.
        assert!((c.at(0.0, 10.0).torque - 16.0).abs() < 1e-9);
        assert_eq!(c.at(1.0, 10.0).gained, 90.0);
        // No jump at the ends of the curve.
        for f in [0.0, 2.0] {
            let [a, b] = [f - 1e-6, f + 1e-6].map(|f| c.at(f, 10.0).gained);
            assert!((a - b).abs() < 1e-3);
        }
        assert_eq!(PumpCurve::new(&rows[..1], 10.0), Err(MapError::TooFew));
    }
}
