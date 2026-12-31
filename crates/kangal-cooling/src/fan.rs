// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fan by the points of its curve (docs/design/cooling-items.md, "Fans").

/// Pressure over flow, straight between the points.
#[derive(Clone, Debug, PartialEq)]
pub struct Fan {
    /// m³/s and Pa, by rising flow.
    points: Vec<[f64; 2]>,
}

impl Fan {
    /// `None`: fewer than two points, a flow that does not rise, or a value
    /// below 0.
    pub fn new(points: Vec<[f64; 2]>) -> Option<Fan> {
        let good = points.len() > 1
            && points.iter().flatten().all(|v| *v >= 0.0 && v.is_finite())
            && points.windows(2).all(|w| w[0][0] < w[1][0]);
        good.then_some(Fan { points })
    }

    /// The same fan at `turns` times its speed, in air `dense` times as dense
    /// as where it was measured.
    pub fn at_speed(&self, turns: f64, dense: f64) -> Fan {
        self.each(turns, turns * turns * dense)
    }

    /// `beside` such fans side by side, and `behind` of them one after the
    /// other.
    pub fn several(&self, beside: f64, behind: f64) -> Fan {
        self.each(beside, behind)
    }

    fn each(&self, flow: f64, pressure: f64) -> Fan {
        let points = self.points.iter();
        Fan {
            points: points.map(|p| [flow * p[0], pressure * p[1]]).collect(),
        }
    }

    /// The pressure at `flow`; beyond the ends of the curve that of the end.
    pub fn at(&self, flow: f64) -> f64 {
        let last = self.points.len() - 1;
        let next = self.points.partition_point(|p| p[0] <= flow);
        if next == 0 || next > last {
            return self.points[next.min(last)][1];
        }
        let [a, b] = [self.points[next - 1], self.points[next]];
        a[1] + (b[1] - a[1]) * (flow - a[0]) / (b[0] - a[0])
    }

    /// Where it blows against `loss`, Pa at a flow, which rises with the flow.
    /// `None`: they do not meet on the curve.
    pub fn meets(&self, loss: impl Fn(f64) -> f64) -> Option<f64> {
        let over = |flow: f64| self.at(flow) - loss(flow);
        let flows = || self.points.iter().map(|p| p[0]);
        // The last piece in which the loss grows over the pressure: right of
        // a hump, where the flow holds itself.
        let starts: Vec<f64> = flows().collect();
        let piece = |w: &&[f64]| over(w[0]) >= 0.0 && over(w[1]) <= 0.0;
        let piece = starts.windows(2).rfind(piece)?;
        let (mut low, mut high) = (piece[0], piece[1]);
        for _ in 0..100 {
            let middle = 0.5 * (low + high);
            match over(middle) > 0.0 {
                true => low = middle,
                false => high = middle,
            }
        }
        Some(0.5 * (low + high))
    }

    /// Does its pressure rise with the flow at `flow`? There the flow can jump
    /// to and fro.
    pub fn rises_at(&self, flow: f64) -> bool {
        let on = |w: &[[f64; 2]]| w[0][0] <= flow && flow <= w[1][0];
        self.points.windows(2).any(|w| on(w) && w[1][1] > w[0][1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::near;

    fn fan() -> Fan {
        Fan::new(vec![
            [0.0, 40.0],
            [0.004, 32.0],
            [0.008, 20.0],
            [0.012, 0.0],
        ])
        .unwrap()
    }

    #[test]
    fn it_follows_speed_and_air() {
        let slow = fan().at_speed(0.5, 0.9);
        near(slow.at(0.002), 0.25 * 0.9 * 32.0, 1e-12);
        near(slow.at(0.003), 0.25 * 0.9 * 26.0, 1e-12);
        assert_eq!(slow.at(1.0), 0.0);
        // Two beside each other at the same pressure, two behind each other at
        // the same flow.
        near(fan().several(2.0, 1.0).at(0.008), 32.0, 1e-12);
        near(fan().several(1.0, 2.0).at(0.004), 64.0, 1e-12);
    }

    /// Against a loss that grows with the square of the flow: 26 Pa at 6 l/s,
    /// where the fan has 26 Pa.
    #[test]
    fn it_meets_a_loss() {
        let loss = |flow: f64| 26.0 * (flow / 0.006).powi(2);
        near(fan().meets(loss).unwrap(), 0.006, 1e-9);
        assert!(fan().meets(|_| 50.0).is_none());
    }

    #[test]
    fn a_hump_is_seen() {
        let hump = Fan::new(vec![[0.0, 30.0], [1.0, 35.0], [2.0, 0.0]]).unwrap();
        assert!(hump.rises_at(0.5) && !hump.rises_at(1.5));
        assert!(Fan::new(vec![[0.0, 1.0]]).is_none());
        assert!(Fan::new(vec![[1.0, 1.0], [1.0, 0.0]]).is_none());
        assert!(Fan::new(vec![[0.0, f64::NAN], [1.0, 0.0]]).is_none());
    }
}
