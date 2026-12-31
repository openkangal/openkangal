// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a grain eats off a wall it strikes: Y. I. Oka, K. Okamura, T. Yoshida, Practical
//! estimation of erosion damage caused by solid particle impact, Wear 259 (2005), as
//! A. Yadav and others, arXiv 2609.09997, give it with its numbers.

/// The speed and the size the law was fitted at, m/s and m.
const SPEED: f64 = 104.0;
const SIZE: f64 = 326e-6;

/// A metal struck by hard mineral grains.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wear {
    /// Of the wall, after Vickers, GPa.
    pub hardness: f64,
    /// Of the pair of materials; 1 gives the wear for each unit of it.
    pub constant: f64,
}

impl Wear {
    /// mm³ for each kg of grains of `diameter` m that hit square at `speed` m/s.
    pub fn head_on(&self, speed: f64, diameter: f64) -> f64 {
        let faster = 2.3 * self.hardness.powf(0.038);
        self.constant
            * self.hardness.powf(-0.12)
            * (speed / SPEED).powf(faster)
            * (diameter / SIZE).powf(0.19)
    }

    /// Times that head on, by the sine of the angle between the way of the grain and the wall.
    pub fn by_angle(&self, sine: f64) -> f64 {
        let sine = sine.clamp(0.0, 1.0);
        let cuts = 0.71 * self.hardness.powf(0.14);
        let bends = 2.4 * self.hardness.powf(-0.94);
        sine.powf(cuts) * (1.0 + self.hardness * (1.0 - sine)).powf(bends)
    }

    /// mm³ for each kg of grains that hit at `sine`.
    pub fn eats(&self, speed: f64, diameter: f64, sine: f64) -> f64 {
        self.head_on(speed, diameter) * self.by_angle(sine)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEEL: Wear = Wear {
        hardness: 1.53,
        constant: 65.0,
    };

    /// The worst angle is not head on: a test that only strikes square misses it.
    #[test]
    fn the_worst_angle_is_flat() {
        let at = |degrees: f64| STEEL.by_angle(degrees.to_radians().sin());
        let worst = (0..90_000)
            .map(|i| f64::from(i) * 1e-3)
            .max_by(|a, b| at(*a).total_cmp(&at(*b)))
            .unwrap();
        // With the exponents by their formulas; as the table rounds them it is 1.4673 at 32.1.
        assert!((worst - 31.83).abs() < 0.02, "{worst}");
        assert!((at(worst) / 1.482079 - 1.0).abs() < 1e-5, "{}", at(worst));
        assert!((at(90.0) - 1.0).abs() < 1e-12 && at(0.0) == 0.0);
    }

    #[test]
    fn head_on_by_speed_and_size() {
        assert!((STEEL.head_on(104.0, 326e-6) / 61.76613 - 1.0).abs() < 1e-6);
        assert!((STEEL.head_on(30.0, 200e-6) / 3.07695 - 1.0).abs() < 1e-3);
    }
}
