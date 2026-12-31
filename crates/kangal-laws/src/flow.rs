// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress at which a metal yields, over the plastic strain it has seen.

/// `first + gain (1 - exp(-speed p))`, or points with straight lines between
/// them, whose last stress holds beyond the end.
#[derive(Clone, Debug, PartialEq)]
pub enum Flow {
    Levelling { first: f64, gain: f64, speed: f64 },
    Points(Vec<[f64; 2]>),
}

impl Flow {
    /// The stress and its slope after the plastic strain `p`.
    pub fn at(&self, p: f64) -> [f64; 2] {
        match self {
            Flow::Levelling { first, gain, speed } => {
                let left = (-speed * p).exp();
                [first + gain * (1.0 - left), gain * speed * left]
            }
            Flow::Points(points) => {
                let next = points.partition_point(|q| q[0] <= p);
                match (next.checked_sub(1).map(|k| points[k]), points.get(next)) {
                    (Some(a), Some(b)) => {
                        let slope = (b[1] - a[1]) / (b[0] - a[0]);
                        [a[1] + slope * (p - a[0]), slope]
                    }
                    (Some(a), None) => [a[1], 0.0],
                    (None, Some(b)) => [b[1], 0.0],
                    (None, None) => [0.0; 2],
                }
            }
        }
    }

    pub(crate) fn is_usable(&self) -> bool {
        match self {
            Flow::Levelling { first, gain, speed } => {
                crate::positive(&[*first]) && crate::not_negative(&[*gain, *speed])
            }
            Flow::Points(points) => {
                let first = points.first();
                let rises = |w: &[[f64; 2]]| w[1][0] > w[0][0] && w[1][1] >= w[0][1];
                points.iter().flatten().all(|v| v.is_finite())
                    && first.is_some_and(|p| p[0] == 0.0 && p[1] > 0.0)
                    && points.windows(2).all(rises)
            }
        }
    }
}
