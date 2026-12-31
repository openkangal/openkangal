// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a stream meets of bodies: the area in its way and how wide that is.

use glam::DVec2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Shadow {
    /// m².
    pub area: f64,
    /// How wide it is where it is narrow, m: the diameter of a ball and nearly that of a rod
    /// across the stream, however long it is.
    pub width: f64,
}

impl Shadow {
    /// Of squares of this size with their middles there.
    pub fn of(places: impl Iterator<Item = DVec2>, square: f64) -> Shadow {
        let (mut n, mut sum) = (0.0, DVec2::ZERO);
        let mut squares = [0.0; 3];
        for p in places {
            n += 1.0;
            sum += p;
            for (s, v) in squares.iter_mut().zip([p.x * p.x, p.y * p.y, p.x * p.y]) {
                *s += v;
            }
        }
        if n == 0.0 {
            return Shadow::default();
        }
        let mean = sum / n;
        let own = square * square / 12.0;
        let [x, y, both] = squares.map(|s| s / n);
        let (x, y) = (x - mean.x * mean.x + own, y - mean.y * mean.y + own);
        let both = both - mean.x * mean.y;
        // The spread along the short axis of the shadow; that of a disc is a quarter of its
        // diameter.
        let least = 0.5 * (x + y) - (0.25 * (x - y).powi(2) + both * both).sqrt();
        let area = n * square * square;
        let round = (4.0 * area / std::f64::consts::PI).sqrt();
        Shadow {
            area,
            width: round.min(4.0 * least.max(0.0).sqrt()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shadow_is_as_wide_as_it_is_narrow() {
        let of = |wide: f64, high: f64, disc: bool| {
            let n = 200;
            let square = wide.max(high) / f64::from(n);
            let all = (0..n * n).map(|i| DVec2::new(f64::from(i % n), f64::from(i / n)) * square);
            let inside = move |p: &DVec2| match disc {
                true => p.distance(DVec2::splat(0.5 * wide)) < 0.5 * wide,
                false => p.x < wide && p.y < high,
            };
            Shadow::of(all.filter(inside), square)
        };
        let ball = of(0.02, 0.02, true);
        assert!((ball.width / 0.02 - 1.0).abs() < 0.02, "{ball:?}");
        let rod = of(0.1, 0.01, false);
        assert!((rod.area / 1e-3 - 1.0).abs() < 0.02, "{rod:?}");
        assert!((rod.width / 0.01 - 1.15).abs() < 0.03, "{rod:?}");
        assert_eq!(Shadow::of([].into_iter(), 1.0), Shadow::default());
    }
}
