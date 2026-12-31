// SPDX-License-Identifier: AGPL-3.0-or-later
//! A labyrinth: a row of narrow places with rooms between them, in which the
//! jet loses its speed, all of it or nearly.
//!
//! H. M. Martin, *Labyrinth packings*, Engineering 85 (1908), and A.
//! Stodola, *Steam and Gas Turbines* (1927), for a gas; for a liquid each
//! tooth takes its share of the pressure. What a straight labyrinth carries
//! over from tooth to tooth: B. Hodkinson, *Estimation of the leakage
//! through a labyrinth gland*, Proc. IMechE 141 (1939).

use super::{not_above_zero, soft_root, Acting, Ends, Through};
use crate::substance::Substance;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Labyrinth {
    pub teeth: u32,
    /// Between the teeth and the part they stand against, m.
    pub clearance: f64,
    /// At the teeth, m.
    pub diameter: f64,
    /// From tooth to tooth, m.
    pub pitch: f64,
    /// Discharge coefficient of one tooth: 0.6 for sharp ones to 0.8.
    pub discharge: f64,
    /// Steps between the teeth: nothing is carried over.
    pub stepped: bool,
    pub law: Leak,
    pub follows: Option<Follow>,
}

/// How the clearance follows the running state: the rotor grows with its
/// heat and its speed, the housing with its heat. `clearance` is then that
/// of the parts at rest and at `cold`. Straight growth without contact:
/// what comes out of the bodies themselves is for a study of the parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follow {
    /// Bodies whose temperatures they have, by their places.
    pub rotor: Option<usize>,
    pub housing: Option<usize>,
    /// Growth of their radii for a kelvin, m/K: expansion times radius.
    pub grows: [f64; 2],
    /// K.
    pub cold: f64,
    pub shaft: Option<usize>,
    /// Growth of the rotor for the square of its speed, m s²: see
    /// [`stretch_of_disc`].
    pub stretch: f64,
    /// What wear leaves at least, m.
    pub least: f64,
}

/// How much the rim of an even disc without a bore grows for the square of
/// its speed, m s²: ρ R³ (1 - ν) / (4 E) (S. Timoshenko, J. N. Goodier,
/// *Theory of Elasticity*, section 32).
pub fn stretch_of_disc(density: f64, young: f64, poisson: f64, radius: f64) -> f64 {
    density * radius.powi(3) * (1.0 - poisson) / (4.0 * young)
}

impl Follow {
    /// The clearance with rotor and housing at `t` K and the rotor at
    /// `speed`, before wear, m.
    pub(crate) fn gap(&self, clearance: f64, t: [f64; 2], speed: f64) -> f64 {
        let [rotor, housing] = [0, 1].map(|i| self.grows[i] * (t[i] - self.cold));
        clearance + housing - rotor - self.stretch * speed * speed
    }

    /// The same, never below what wear leaves, without a bend there.
    pub(crate) fn open(&self, gap: f64) -> f64 {
        let over = gap - self.least;
        self.least + 0.5 * (over + over.hypot(0.1 * self.least))
    }
}

/// Whose formula for a gas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leak {
    Martin,
    Stodola,
}

impl Labyrinth {
    pub(super) fn wrong(&self) -> Option<&'static str> {
        not_above_zero(&[
            ("the number of teeth", f64::from(self.teeth)),
            ("the clearance", self.clearance),
            ("the diameter", self.diameter),
            ("the pitch", self.pitch),
            ("the discharge coefficient", self.discharge),
        ])
        .or_else(|| {
            let f = self.follows?;
            let sound = (f.grows.iter())
                .chain([&f.cold, &f.stretch])
                .all(|v| v.is_finite());
            (!(sound && f.least > 0.0)).then_some("the growth of its clearance")
        })
    }

    /// This seal with another clearance.
    pub(crate) fn at(&self, gap: Option<f64>) -> Labyrinth {
        Labyrinth {
            clearance: gap.unwrap_or(self.clearance),
            ..*self
        }
    }

    /// How much more a straight labyrinth passes than one whose rooms take
    /// all the speed.
    pub fn carried_over(&self) -> f64 {
        if self.stepped {
            return 1.0;
        }
        let n = f64::from(self.teeth);
        let open = self.clearance / self.pitch;
        (1.0 - (n - 1.0) / n * open / (open + 0.02)).sqrt().recip()
    }

    /// The flow through a square metre, kg/s, over p₁ / √(R T₁); choked at
    /// the last tooth when nothing more passes.
    fn passed(&self, ratio: f64) -> (f64, bool) {
        let n = f64::from(self.teeth);
        match self.law {
            Leak::Martin => {
                // The flow is greatest where (1 - r²) / r² = 2 (n - ln r).
                let mut limit = 0.5f64;
                for _ in 0..30 {
                    limit = (1.0 + 2.0 * (n - limit.ln())).sqrt().recip();
                }
                let r = ratio.max(limit);
                let square = (1.0 - r * r) / (n - r.ln());
                (soft_root(square, 1e-7), ratio < limit)
            }
            Leak::Stodola => {
                let limit = 0.85 / (n + 1.5).sqrt();
                if ratio < limit {
                    return ((n + 1.5).sqrt().recip(), true);
                }
                let most = (n + 1.5).sqrt().recip();
                let flow = soft_root((1.0 - ratio * ratio) / n, 1e-7);
                // The two of his formulas do not quite meet.
                (flow.min(most), false)
            }
        }
    }

    /// kg/s, with its sign, and whether it is choked.
    pub(crate) fn leak(&self, at: &Ends) -> (f64, bool) {
        let (high, low) = at.downhill();
        let of = &at.of[high];
        let (p, t) = (at.p[high], at.t[high]);
        let area = PI * self.diameter * self.clearance * self.discharge * self.carried_over();
        let (size, choked) = match of {
            Substance::Gas(g) => {
                let (part, choked) = self.passed(at.p[low] / p);
                (part * p / (g.r * t).sqrt(), choked)
            }
            Substance::Liquid(_) | Substance::Real(_) => {
                let each = (p - at.p[low]) / f64::from(self.teeth);
                let rho = of.density(p, t);
                ((2.0 * rho).sqrt() * soft_root(each, 10.0), false)
            }
        };
        (if high == 0 { area * size } else { -area * size }, choked)
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        Through {
            balance: self.at(act.gap).leak(at).0 - flow,
            ..plain
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::Gas;
    use crate::substance::Liquid;

    const SEAL: Labyrinth = Labyrinth {
        teeth: 5,
        clearance: 0.00025,
        diameter: 0.05,
        pitch: 0.003,
        discharge: 1.0,
        stepped: true,
        law: Leak::Martin,
        follows: None,
    };

    /// A steel disc of 100 mm at 50 000 1/min grows by 22.4 µm: 7850 · 0.05³
    /// · 0.7 / (4 · 2.1e11) · 5236².
    #[test]
    fn the_gap_follows_heat_and_speed() {
        let stretch = stretch_of_disc(7850.0, 2.1e11, 0.3, 0.05);
        let speed = 5e4 * PI / 30.0;
        assert!((stretch * speed * speed - 22.42e-6).abs() < 1e-8);
        let f = Follow {
            rotor: Some(0),
            housing: Some(1),
            grows: [12e-6 * 0.05; 2],
            cold: 293.15,
            shaft: None,
            stretch,
            least: 1e-5,
        };
        // The rotor 100 K hotter than the housing: 60 µm less.
        let gap = f.gap(2.5e-4, [693.15, 593.15], speed);
        assert!((gap - (2.5e-4 - 6e-5 - 22.42e-6)).abs() < 1e-8);
        assert!((f.open(gap) - gap).abs() < 1e-7);
        let shut = f.open(-1e-4);
        assert!(shut > 1e-5 && shut < 1.1e-5);
    }

    fn leak(s: Labyrinth, of: &Substance, p: [f64; 2]) -> f64 {
        let t = [400.0; 2];
        s.leak(&Ends { of: [*of; 2], p, t }).0
    }

    /// Martin's formula by hand: p₁ = 3 bar, p₂ = 1.5 bar, five teeth:
    /// √((1 - 0.25) / (5 + 0.6931)) = 0.36297.
    #[test]
    fn martin_by_hand() {
        let air = Substance::Gas(Gas::AIR);
        let area = PI * 0.05 * 0.00025;
        let known = area * 3e5 / (287.05f64 * 400.0).sqrt() * 0.36297;
        assert!((leak(SEAL, &air, [3e5, 1.5e5]) / known - 1.0).abs() < 1e-4);
        assert!((leak(SEAL, &air, [1.5e5, 3e5]) / known + 1.0).abs() < 1e-4);
        // Many teeth: both formulas become one.
        let many = |law| Labyrinth {
            teeth: 60,
            law,
            ..SEAL
        };
        let [m, s] = [Leak::Martin, Leak::Stodola].map(|l| leak(many(l), &air, [3e5, 2e5]));
        assert!((m / s - 1.0).abs() < 0.01);
    }

    #[test]
    fn it_chokes_and_never_falls() {
        let air = Substance::Gas(Gas::AIR);
        for law in [Leak::Martin, Leak::Stodola] {
            let s = Labyrinth { law, ..SEAL };
            let flows: Vec<f64> = (0..30)
                .map(|k| leak(s, &air, [3e5, 3e5 - 1e4 * f64::from(k)]))
                .collect();
            assert!(flows.windows(2).all(|w| w[1] >= w[0] * (1.0 - 1e-12)));
            assert_eq!(flows[28], flows[29]);
        }
    }

    #[test]
    fn a_straight_one_leaks_more_and_a_liquid_shares_the_pressure() {
        let straight = Labyrinth {
            stepped: false,
            ..SEAL
        };
        // 1 / √(1 - 0.8 · 0.0833 / 0.1033) = 1.677.
        assert!((straight.carried_over() - 1.677).abs() < 0.002);
        let water = Substance::Liquid(Liquid::WATER);
        let one = Labyrinth { teeth: 1, ..SEAL };
        let four = Labyrinth { teeth: 4, ..SEAL };
        let p = [9e5, 1e5];
        let ratio = leak(one, &water, p) / leak(four, &water, p);
        assert!((ratio - 2.0).abs() < 1e-6);
    }
}
