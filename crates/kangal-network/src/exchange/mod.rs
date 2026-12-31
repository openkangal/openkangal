// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat from one stream to another, by effectiveness and number of transfer
//! units (W. M. Kays, A. L. London, *Compact Heat Exchangers*; F. P.
//! Incropera, D. P. DeWitt, *Fundamentals of Heat and Mass Transfer*,
//! chapter 11), and how it follows the flows. With a stream that boils: `boiling.rs`.

mod boiling;

pub(crate) use boiling::{along, Side};

#[derive(Clone, Debug, PartialEq)]
pub struct Exchanger {
    pub name: String,
    /// The links the two streams run through.
    pub links: [usize; 2],
    /// Heat transfer coefficient times area, W/K, whatever the flows; not
    /// read with `films`.
    pub conductance: f64,
    pub films: Option<Films>,
    pub arrangement: Arrangement,
    /// The metal between the streams, by its place among the bodies; none:
    /// what it holds does not count.
    pub body: Option<usize>,
}

/// The two films of an exchanger, each growing with its own flow, and what
/// lies between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Films {
    /// Film coefficient times area at the flows below, W/K.
    pub conductance: [f64; 2],
    /// kg/s.
    pub flows: [f64; 2],
    /// The film grows with the flow to this power: 0.8 in a turbulent one.
    pub powers: [f64; 2],
    /// Of the wall and the dirt on it, K/W.
    pub between: f64,
}

impl Films {
    /// Film coefficient times area at `flows`, W/K.
    fn at(&self, flows: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|i| {
            let part = flows[i].abs() / self.flows[i];
            self.conductance[i] * part.powf(self.powers[i])
        })
    }

    /// Of both films and what lies between them, W/K.
    fn whole(&self, flows: [f64; 2]) -> f64 {
        let [a, b] = self.at(flows);
        match a > 0.0 && b > 0.0 {
            true => 1.0 / (1.0 / a + self.between + 1.0 / b),
            false => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement {
    Counter,
    Parallel,
    /// Across each other, neither mixed.
    Cross,
    /// Across each other, this stream (0 or 1) mixed over the way of the
    /// other, which runs in channels.
    CrossMixed(usize),
    /// Through a shell and there and back in its tubes.
    Shell,
}

impl Arrangement {
    /// The part of the largest possible heat that is exchanged; `least`: the
    /// stream (0 or 1) that carries less heat for a kelvin.
    pub fn effectiveness(self, units: f64, ratio: f64, least: usize) -> f64 {
        let (n, c) = (units.max(0.0), ratio.clamp(0.0, 1.0));
        match self {
            // One stream that keeps its temperature makes them all alike.
            _ if c < 1e-6 => -(-n).exp_m1(),
            Arrangement::Counter if c > 1.0 - 1e-6 => n / (1.0 + n),
            Arrangement::Counter => {
                let e = (-n * (1.0 - c)).exp();
                (1.0 - e) / (1.0 - c * e)
            }
            Arrangement::Parallel => -(-n * (1.0 + c)).exp_m1() / (1.0 + c),
            Arrangement::Cross => neither_mixed(n, c),
            Arrangement::CrossMixed(mixed) if mixed == least => -((-c * n).exp_m1() / c).exp_m1(),
            Arrangement::CrossMixed(_) => -(c * (-n).exp_m1()).exp_m1() / c,
            Arrangement::Shell => {
                let root = (1.0 + c * c).sqrt();
                // (1 + e) / (1 - e) with e = exp(-n root).
                let e = (-n * root).exp();
                match e < 1.0 {
                    true => 2.0 / (1.0 + c + root * (1.0 + e) / (1.0 - e)),
                    false => 0.0,
                }
            }
        }
    }
}

/// Two streams across each other, both in channels: the exact solution of
/// W. Nusselt (1911) as `Σ P(X > k) P(Y > k) / (c n)` over all k from 0 on,
/// X and Y being counts after Poisson with the means `n` and `c n`.
fn neither_mixed(n: f64, c: f64) -> f64 {
    /// From here on what is missing to 1 falls as the root of `n`, as it does
    /// for equal streams; for others next to nothing is missing.
    const MANY: f64 = 200.0;
    if n > MANY {
        return 1.0 - (1.0 - neither_mixed(MANY, c)) * (MANY / n).sqrt();
    }
    let means = [n, c * n];
    if means[1] <= 0.0 {
        return -(-n).exp_m1();
    }
    let mut exactly = means.map(|m| (-m).exp());
    let mut above = means.map(|m| -(-m).exp_m1());
    let mut sum = 0.0;
    for k in 1..2000 {
        let term = above[0] * above[1];
        sum += term;
        let k = f64::from(k);
        if k > means[1] && term <= 1e-14 * sum {
            break;
        }
        for i in 0..2 {
            exactly[i] *= means[i] / k;
            above[i] = (above[i] - exactly[i]).max(0.0);
        }
    }
    sum / means[1]
}

impl Exchanger {
    /// Heat transfer coefficient times area when so many kg/s run through its
    /// sides, W/K.
    pub fn conductance_at(&self, flows: [f64; 2]) -> f64 {
        let own = self.films.as_ref();
        own.map_or(self.conductance, |f| f.whole(flows))
    }

    /// From each stream to the middle of the wall, W/K.
    fn sides(&self, flows: [f64; 2]) -> [f64; 2] {
        let Some(films) = &self.films else {
            return [2.0 * self.conductance; 2];
        };
        films.at(flows).map(|film| match film > 0.0 {
            true => 1.0 / (1.0 / film + 0.5 * films.between),
            false => 0.0,
        })
    }

    /// W from the first stream to the second, from the temperatures they
    /// come in with, the heat a kelvin carries, W/K, and their flows, kg/s.
    pub(crate) fn heat(&self, t: [f64; 2], carried: [f64; 2], flows: [f64; 2]) -> f64 {
        let least = carried[0].min(carried[1]);
        let most = carried[0].max(carried[1]);
        if least <= 1e-9 {
            return 0.0;
        }
        let units = self.conductance_at(flows) / least;
        let which = usize::from(carried[1] < carried[0]);
        let part = (self.arrangement).effectiveness(units, least / most, which);
        part * least * (t[0] - t[1])
    }

    /// W out of the first stream and into the second, with the metal between
    /// them at `metal` K, in the middle of what resists between the films; of an
    /// exchanger without films half of all lies on either side.
    /// Settled the two are what they are without metal; until then it takes
    /// up what it is colder than the temperature it settles at.
    pub(crate) fn heat_past(
        &self,
        t: [f64; 2],
        carried: [f64; 2],
        flows: [f64; 2],
        metal: f64,
    ) -> [f64; 2] {
        let across = self.heat(t, carried, flows);
        let sides = self.sides(flows);
        let film = [0, 1].map(|i| match carried[i] > 1e-9 {
            true => carried[i] * -(-sides[i] / carried[i]).exp_m1(),
            false => 0.0,
        });
        let both = film[0] + film[1];
        if both <= 0.0 {
            return [0.0; 2];
        }
        // Each stream has in the mean lost half of what it loses.
        let mean = |i: usize, sign: f64| match carried[i] > 1e-9 {
            true => t[i] - sign * across / (2.0 * carried[i]),
            false => t[i],
        };
        let settles = (film[0] * mean(0, 1.0) + film[1] * mean(1, -1.0)) / both;
        let colder = settles - metal;
        [across + film[0] * colder, across - film[1] * colder]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The metal takes up what the streams do not pass on, and nothing when
    /// it has settled; with one stream at rest it goes to the other's
    /// temperature.
    #[test]
    fn metal_between_the_streams() {
        let e = Exchanger {
            name: String::new(),
            links: [0, 1],
            conductance: 300.0,
            films: None,
            arrangement: Arrangement::Counter,
            body: Some(0),
        };
        let (t, c) = ([400.0, 300.0], [200.0, 200.0]);
        let m = [0.2; 2];
        let [a, b] = e.heat_past(t, c, m, 350.0);
        assert!((a - b).abs() < 1e-9 && (a - e.heat(t, c, m)).abs() < 1e-9);
        let [a, b] = e.heat_past(t, c, m, 320.0);
        assert!(a > b && a > e.heat(t, c, m));
        let [a, b] = e.heat_past(t, [200.0, 0.0], [0.2, 0.0], 400.0);
        assert_eq!([a, b], [0.0, 0.0]);
    }

    /// Values of the charts and formulas of the book.
    #[test]
    fn known_effectiveness() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.005, "{a} {b}");
        near(Arrangement::Counter.effectiveness(1.0, 1.0, 0), 0.5);
        near(Arrangement::Counter.effectiveness(2.0, 0.5, 0), 0.7746);
        near(Arrangement::Parallel.effectiveness(2.0, 0.5, 0), 0.6335);
        // By stepping along both streams over a fine grid.
        let across = |n, c| Arrangement::Cross.effectiveness(n, c, 0);
        for (n, c, known) in [
            (1.0, 1.0, 0.476_222),
            (2.0, 0.5, 0.732_409),
            (3.0, 0.75, 0.749_406),
        ] {
            assert!((across(n, c) - known).abs() < 1e-6, "{}", across(n, c));
        }
        // No step where the sum ends, and equal streams near 1 - 1 / √(π n).
        assert!((across(200.0, 1.0) - across(200.001, 1.0)).abs() < 1e-6);
        assert!((across(800.0, 1.0) - 0.980_05).abs() < 1e-4);
        for a in [
            Arrangement::Counter,
            Arrangement::Parallel,
            Arrangement::Cross,
            Arrangement::CrossMixed(0),
            Arrangement::CrossMixed(1),
            Arrangement::Shell,
        ] {
            near(a.effectiveness(1.5, 0.0, 0), 1.0 - (-1.5f64).exp());
            assert_eq!(a.effectiveness(0.0, 0.5, 0), 0.0);
        }
    }

    /// One stream mixed, and tubes there and back in a shell; each with less
    /// than against each other and more than the same way.
    #[test]
    fn mixed_streams_and_shells() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 5e-4, "{a} {b}");
        let [first, second] = [0, 1].map(Arrangement::CrossMixed);
        // 1 - exp(-(1 - exp(-0.5 · 2)) / 0.5) and (1 - exp(-0.5 (1 - exp(-2)))) / 0.5.
        near(first.effectiveness(2.0, 0.5, 0), 0.7176);
        near(first.effectiveness(2.0, 0.5, 1), 0.7020);
        near(second.effectiveness(2.0, 0.5, 1), 0.7176);
        near(
            first.effectiveness(2.0, 1.0, 0),
            first.effectiveness(2.0, 1.0, 1),
        );
        near(Arrangement::Shell.effectiveness(2.0, 0.5, 0), 0.6931);
        for a in [first, second, Arrangement::Shell, Arrangement::Cross] {
            for (n, c) in [(0.5, 0.3), (2.0, 0.7), (4.0, 1.0)] {
                let own = a.effectiveness(n, c, 0);
                assert!(own < Arrangement::Counter.effectiveness(n, c, 0));
                assert!(own > Arrangement::Parallel.effectiveness(n, c, 0));
            }
        }
    }

    /// Both films turbulent and nothing between them: twice the flow gives
    /// 2^0.8 times the conductance; a wall that resists takes its part away.
    #[test]
    fn films_grow_with_their_flows() {
        let films = Films {
            conductance: [600.0, 1200.0],
            flows: [0.1, 0.2],
            powers: [0.8; 2],
            between: 0.0,
        };
        let mut e = Exchanger {
            name: String::new(),
            links: [0, 1],
            conductance: 0.0,
            films: Some(films),
            arrangement: Arrangement::Counter,
            body: None,
        };
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-12, "{a} {b}");
        near(e.conductance_at([0.1, 0.2]), 400.0);
        near(e.conductance_at([0.2, 0.4]), 400.0 * 2f64.powf(0.8));
        near(e.conductance_at([-0.2, 0.4]), 400.0 * 2f64.powf(0.8));
        // One flow alone changes its own film only.
        let one = 600.0 * 2f64.powf(0.8);
        near(
            e.conductance_at([0.2, 0.2]),
            1.0 / (1.0 / one + 1.0 / 1200.0),
        );
        assert_eq!(e.conductance_at([0.0, 0.2]), 0.0);
        e.films = Some(Films {
            between: 1.0 / 400.0,
            ..films
        });
        near(e.conductance_at([0.1, 0.2]), 200.0);
        // The same numbers as without films at the flows they are given for.
        let plain = Exchanger {
            conductance: 200.0,
            films: None,
            ..e.clone()
        };
        let (t, c, m) = ([400.0, 300.0], [420.0, 840.0], [0.1, 0.2]);
        near(e.heat(t, c, m), plain.heat(t, c, m));
        // Settled metal passes on what goes across.
        let [a, b] = e.heat_past(t, c, m, 340.0);
        let off = (a - b).abs();
        let colder = e.heat_past(t, c, m, 339.0);
        assert!((colder[0] - colder[1]) - (a - b) > 0.0 && off.is_finite());
    }
}
