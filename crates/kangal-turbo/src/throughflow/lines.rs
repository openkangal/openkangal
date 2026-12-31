// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the lines of the flow run through the stations.

use super::Slope;
use glam::DVec2;

/// A line at a station: its unit direction in `(r, z)`, how it bends to the left of it
/// seen with z to the right and r up, 1/m, and how the speed along it grows, 1/s.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Run {
    pub along: DVec2,
    pub bend: f64,
    pub grows: f64,
}

/// First and second slope at the middle of three points.
fn parabola([a, b, c]: [f64; 3], [before, after]: [f64; 2]) -> [f64; 2] {
    let (d, e) = ((b - a) / before, (c - b) / after);
    let whole = before + after;
    [(d * after + e * before) / whole, 2.0 * (e - d) / whole]
}

/// `points` and `speeds` of one line by station.
pub(super) fn runs(points: &[DVec2], speeds: &[f64], ends: Option<Slope>) -> Vec<Run> {
    let n = points.len();
    let way: Vec<f64> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
    let mut out: Vec<Run> = (0..n)
        .map(|i| {
            if i == 0 || i + 1 == n {
                let k = if i == 0 { 0 } else { n - 2 };
                let along = (points[k + 1] - points[k]).normalize_or_zero();
                return Run {
                    along,
                    ..Run::default()
                };
            }
            let ways = [way[i - 1], way[i]];
            let of = |v: [f64; 3]| parabola(v, ways);
            let near = [points[i - 1], points[i], points[i + 1]];
            let ([r, rr], [z, zz]) = (of(near.map(|p| p.x)), of(near.map(|p| p.y)));
            let size = r.hypot(z);
            Run {
                along: DVec2::new(r, z) / size,
                bend: (z * rr - r * zz) / size.powi(3),
                grows: of([speeds[i - 1], speeds[i], speeds[i + 1]])[0],
            }
        })
        .collect();
    if let Some(slope) = ends {
        for i in [0, n - 1] {
            let [angle, bend] = slope(points[i]);
            let (s, c) = angle.sin_cos();
            let (a, b) = if i == 0 { (0, 1) } else { (n - 2, n - 1) };
            // The parabola through the neighbour whose slope there is known.
            let inner = if i == 0 { 1 } else { n - 2 };
            let grows = 2.0 * (speeds[b] - speeds[a]) / way[a] - out[inner].grows;
            out[i] = Run {
                along: DVec2::new(s, c),
                bend,
                grows,
            };
        }
    }
    out
}

/// The part of a new place that is taken. Without it lines swing where stations stand closer
/// than a fraction of the height: the bend follows a line's place with the square of one over
/// the other.
pub(super) fn eased(height: f64, step: f64) -> f64 {
    1.0 / (1.0 + (height / step).powi(2) / 8.0)
}
