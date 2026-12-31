// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas so dense that it no longer follows p = ρ R T: the cubic law of D.-Y. Peng and
//! D. B. Robinson, *Ind. Eng. Chem. Fundam.* 15 (1976), with what it adds to the energy, the
//! entropy and the heat capacity of the thin gas (docs/design/flow-gas.md). SI units.

use std::f64::consts::SQRT_2;

/// Rounds that look for a density, and how near is near enough.
const LOOKED: usize = 60;
const NEAR: f64 = 1e-14;

/// The law for one gas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cubic {
    /// J/(kg K).
    r: f64,
    /// Above this temperature, K, no pressure makes it a liquid.
    warm: f64,
    /// m⁵/(kg s²) at that temperature, m³/kg, and how the first one falls when it gets warmer.
    a: f64,
    b: f64,
    k: f64,
}

/// What pulls the molecules together, and how it changes with the temperature, twice.
type Pull = [f64; 3];

impl Cubic {
    /// `r`: gas constant, J/(kg K); `warm`, `pressed`: the critical temperature, K, and
    /// pressure, Pa; `acentric`: how far its molecules are from balls. `None` where no such gas
    /// can be.
    pub fn new(r: f64, warm: f64, pressed: f64, acentric: f64) -> Option<Cubic> {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let good = above(r) && above(warm) && above(pressed) && (-0.5..=1.0).contains(&acentric);
        good.then(|| Cubic {
            r,
            warm,
            a: 0.457_24 * (r * warm).powi(2) / pressed,
            b: 0.077_80 * r * warm / pressed,
            k: 0.374_64 + (1.542_26 - 0.269_92 * acentric) * acentric,
        })
    }

    fn pull(&self, t: f64) -> Pull {
        let root = (t / self.warm).sqrt();
        let q = 1.0 + self.k * (1.0 - root);
        [
            self.a * q * q,
            -self.a * self.k * q / (self.warm * root),
            0.5 * self.a * self.k * (1.0 + self.k) / (t * self.warm * root),
        ]
    }

    /// The pull and the size of the molecules as bare numbers at this pressure.
    fn bare(&self, p: f64, t: f64) -> [f64; 2] {
        let rt = self.r * t;
        [self.pull(t)[0] * p / (rt * rt), self.b * p / rt]
    }

    /// Pressure times volume over `r` times temperature of the gas: the largest of the three.
    fn thinness(&self, p: f64, t: f64) -> f64 {
        let [a, b] = self.bare(p, t);
        let [c2, c1, c0] = numbers(a, b);
        // The cubic is positive there and bends upwards, so that Newton's way only falls.
        let mut z = 1.0 + b;
        for _ in 0..LOOKED {
            let step = (((z + c2) * z + c1) * z + c0) / ((3.0 * z + 2.0 * c2) * z + c1);
            z -= step;
            if !(step.abs() > NEAR * z) {
                break;
            }
        }
        z
    }

    /// kg/m³, as a gas also where it would rather be a liquid.
    pub fn density(&self, p: f64, t: f64) -> f64 {
        p / (self.thinness(p, t) * self.r * t)
    }

    /// Pa.
    pub fn pressure(&self, t: f64, density: f64) -> f64 {
        let v = 1.0 / density;
        self.r * t / (v - self.b) - self.pull(t)[0] / self.square(v)
    }

    fn square(&self, v: f64) -> f64 {
        v * v + (2.0 * v - self.b) * self.b
    }

    /// How the pressure grows with the density, m²/s², and with the temperature, Pa/K, while
    /// the other stays.
    pub fn slopes(&self, t: f64, density: f64) -> [f64; 2] {
        let v = 1.0 / density;
        let (free, square) = (v - self.b, self.square(v));
        let [a, falls, _] = self.pull(t);
        let by_volume = -self.r * t / (free * free) + 2.0 * a * (v + self.b) / (square * square);
        [-by_volume * v * v, self.r / free - falls / square]
    }

    /// What the pull has done from the thinnest gas on, over the pull, kg/m³.
    fn felt(&self, density: f64) -> f64 {
        let v = 1.0 / density;
        let over = (v + (1.0 + SQRT_2) * self.b) / (v + (1.0 - SQRT_2) * self.b);
        over.ln() / (2.0 * SQRT_2 * self.b)
    }

    /// Inner energy beside that of the thin gas of this temperature, J/kg.
    pub fn energy(&self, t: f64, density: f64) -> f64 {
        let [a, falls, _] = self.pull(t);
        (t * falls - a) * self.felt(density)
    }

    /// Entropy beside that of the thin gas of this temperature and pressure, J/(kg K).
    pub fn entropy(&self, t: f64, density: f64) -> f64 {
        let z = self.pressure(t, density) / (density * self.r * t);
        self.r * ((1.0 - self.b * density) * z).ln() + self.pull(t)[1] * self.felt(density)
    }

    /// Heat capacity at constant volume beside that of the thin gas, J/(kg K).
    pub fn capacity(&self, t: f64, density: f64) -> f64 {
        t * self.pull(t)[2] * self.felt(density)
    }

    /// Would it rather be a liquid at this pressure? It then has two states, and the denser one
    /// holds less free energy.
    pub fn condenses(&self, p: f64, t: f64) -> bool {
        if t >= self.warm {
            return false;
        }
        let gas = self.thinness(p, t);
        let [a, b] = self.bare(p, t);
        let [c2, c1, _] = numbers(a, b);
        // The other two are the roots of what is left of the cubic.
        let (half, last) = (0.5 * (c2 + gas), c1 + (c2 + gas) * gas);
        let root = half * half - last;
        if root <= 0.0 {
            return false;
        }
        let liquid = -half - root.sqrt();
        let free = |z: f64| {
            let over = (z + (1.0 + SQRT_2) * b) / (z + (1.0 - SQRT_2) * b);
            z - (z - b).ln() - a / (2.0 * SQRT_2 * b) * over.ln()
        };
        liquid > b && free(liquid) < free(gas)
    }
}

/// The numbers of the cubic, that of the third power being one.
fn numbers(a: f64, b: f64) -> [f64; 3] {
    [b - 1.0, a - (3.0 * b + 2.0) * b, (b + b * b - a) * b]
}

/// The critical temperature, K, and pressure, Pa, the acentric factor and the gas constant of
/// carbon dioxide (R. Span, W. Wagner, *J. Phys. Chem. Ref. Data* 25, 1996).
pub const CARBON_DIOXIDE: [f64; 4] = [304.128_2, 7.377_3e6, 0.223_94, 8.314_51 / 0.044_009_8];

/// The same three of air as if it were one gas, by the equation of E. W. Lemmon, R. T Jacobsen,
/// S. G. Penoncello, D. G. Friend, *J. Phys. Chem. Ref. Data* 29 (2000) 331. Read from an open
/// file of fluid data made after that paper, not from the paper itself; the acentric factor of a
/// mixture is a rough number.
pub const AIR: [f64; 3] = [132.530_6, 3.786e6, 0.0335];

#[cfg(test)]
mod tests {
    use super::*;

    fn carbon() -> Cubic {
        let [t, p, w, r] = CARBON_DIOXIDE;
        Cubic::new(r, t, p, w).unwrap()
    }

    /// Against the same law solved apart.
    #[test]
    fn dense_carbon_dioxide() {
        let gas = carbon();
        for (t, p, density) in [
            (300.0, 1e5, 1.773_91),
            (300.0, 5e6, 131.497_88),
            (350.0, 1e7, 232.226_10),
            (500.0, 2e7, 233.147_42),
        ] {
            let found = gas.density(p, t);
            assert!((found / density - 1.0).abs() < 1e-5, "{t} {p}: {found}");
            assert!((gas.pressure(t, found) / p - 1.0).abs() < 1e-11);
        }
    }

    /// The energy and the entropy have to fit the pressure, or heat comes from nowhere.
    #[test]
    fn its_energy_fits_its_pressure() {
        let gas = carbon();
        let (t, density) = (350.0, 230.0);
        let r = CARBON_DIOXIDE[3];
        let (dt, dd) = (1e-3, 1e-3);
        let by = |of: &dyn Fn(f64) -> f64, at: f64, d: f64| (of(at + d) - of(at - d)) / (2.0 * d);
        let [by_density, by_warmth] = gas.slopes(t, density);
        let p = gas.pressure(t, density);
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-6, "{a} {b}");
        near(by(&|d| gas.pressure(t, d), density, dd), by_density);
        near(by(&|t| gas.pressure(t, density), t, dt), by_warmth);
        near(
            by(&|d| gas.energy(t, d), density, dd),
            (p - t * by_warmth) / (density * density),
        );
        near(
            by(&|t| gas.energy(t, density), t, dt),
            gas.capacity(t, density),
        );
        // With that of the thin gas, at the same pressure.
        let whole = |d: f64| gas.entropy(t, d) - r * gas.pressure(t, d).ln();
        near(by(&whole, density, dd), -by_warmth / (density * density));
    }

    /// At 280 K carbon dioxide boils at 4.16 MPa.
    #[test]
    fn it_condenses_where_it_boils() {
        let gas = carbon();
        assert!(!gas.condenses(4.0e6, 280.0));
        assert!(gas.condenses(4.35e6, 280.0));
        assert!(!gas.condenses(2e7, 310.0));
        assert!(Cubic::new(0.0, 300.0, 1e6, 0.0).is_none());
    }
}
