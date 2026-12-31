// SPDX-License-Identifier: AGPL-3.0-or-later
//! Means of a value over a surface that something flows through: by area, and
//! by what passes. A temperature by flow is that of the mixed fluid; by area
//! the slow edges count too much.

/// Flow that goes back and forth and leaves less than this part of itself has
/// no mean by flow.
const LEAST: f64 = 0.05;

/// Sums over triangles on which everything runs straight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Through {
    pub area: f64,
    /// Of the value over the area.
    pub integral: f64,
    /// Of the speed through the surface over the area.
    pub flow: f64,
    /// Of the size of that speed.
    either_way: f64,
    /// Of speed times value.
    carried: f64,
}

impl Through {
    /// Adds a triangle of `area` with the speed through it and the value at
    /// its corners.
    pub fn add(&mut self, area: f64, speed: [f64; 3], value: [f64; 3]) {
        let sum = |v: [f64; 3]| v.iter().sum::<f64>();
        self.area += area;
        self.integral += area * sum(value) / 3.0;
        self.flow += area * sum(speed) / 3.0;
        self.either_way += area * sum(speed.map(f64::abs)) / 3.0;
        // Two straight courses times each other, summed exactly.
        let same: f64 = speed.iter().zip(value).map(|(s, v)| s * v).sum();
        self.carried += area * (same + sum(speed) * sum(value)) / 12.0;
    }

    pub fn by_area(&self) -> Option<f64> {
        (self.area > 0.0).then(|| self.integral / self.area)
    }

    /// `None` where hardly more goes one way than the other.
    pub fn by_flow(&self) -> Option<f64> {
        let goes = self.either_way > 0.0 && self.flow.abs() >= LEAST * self.either_way;
        goes.then(|| self.carried / self.flow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_halves_mix_by_what_passes() {
        let mut t = Through::default();
        t.add(1.0, [1.0; 3], [400.0; 3]);
        t.add(1.0, [9.0; 3], [300.0; 3]);
        assert!((t.by_area().unwrap() - 350.0).abs() < 1e-12);
        assert!((t.by_flow().unwrap() - 310.0).abs() < 1e-12);
    }

    #[test]
    fn what_goes_back_as_much_has_no_mean_by_flow() {
        let mut t = Through::default();
        t.add(1.0, [1.0; 3], [400.0; 3]);
        t.add(1.0, [-1.0; 3], [300.0; 3]);
        assert_eq!(t.by_flow(), None);
        assert_eq!(Through::default().by_area(), None);
    }

    /// The dynamic pressure over that of the mean speed in a round bore with
    /// the speed `of` the part of the radius.
    fn bore(of: impl Fn(f64) -> f64) -> [f64; 2] {
        const RINGS: usize = 4000;
        let mut t = Through::default();
        // Each ring as two triangles of its area.
        for i in 0..RINGS {
            let r = |k: usize| k as f64 / RINGS as f64;
            let (a, b) = (r(i), r(i + 1));
            let half = std::f64::consts::PI * (b * b - a * a) / 2.0;
            let (u, w) = (of(a), of(b));
            t.add(half, [u, u, w], [u * u, u * u, w * w]);
            t.add(half, [u, w, w], [u * u, w * w, w * w]);
        }
        let mean = t.flow / t.area;
        [t.by_area(), t.by_flow()].map(|v| v.unwrap() / (mean * mean))
    }

    #[test]
    fn a_bore_has_its_known_means() {
        let [area, flow] = bore(|r| 1.0 - r * r);
        assert!((area - 4.0 / 3.0).abs() < 1e-3, "{area}");
        assert!((flow - 2.0).abs() < 1e-3, "{flow}");
        let [area, flow] = bore(|r| (1.0 - r).max(0.0).powf(1.0 / 7.0));
        assert!((area - 1.020_41).abs() < 1e-3, "{area}");
        assert!((flow - 1.058_38).abs() < 1e-3, "{flow}");
    }
}
