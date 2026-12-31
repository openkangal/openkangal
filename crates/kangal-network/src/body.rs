// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that holds heat: walls, rotors, housings. Each body has one
//! temperature; a thick one is made of several that lead heat to each other.
//! What stands against that is the Biot number (F. P. Incropera, D. P.
//! DeWitt, *Fundamentals of Heat and Mass Transfer*, chapter 5): below some
//! 0.1 one body is enough.

use crate::curve::Curve;

/// W/(m² K⁴).
const STEFAN: f64 = 5.670_374e-8;

#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub name: String,
    /// kg.
    pub mass: f64,
    /// Heat capacity over the temperature, J/(kg K) over K.
    pub heat: Curve,
    /// K at the start.
    pub start: f64,
    /// What friction, windage or a current makes in it, W over time.
    pub made: Curve,
}

/// A way for heat between a body and something else.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    pub name: String,
    pub body: usize,
    pub with: With,
}

#[derive(Clone, Debug, PartialEq)]
pub enum With {
    /// The stream through a link, on so many m² of the body.
    Stream { link: usize, area: f64, film: Film },
    /// The fluid at a node, W/K: it need not flow.
    Room { node: usize, conductance: f64 },
    /// Another body: W/K, and what the two radiate, m²: area times the
    /// exchange factor of the two surfaces.
    Body {
        other: usize,
        conductance: f64,
        shines: f64,
    },
    /// Surroundings of this temperature, K over time.
    Outside {
        temperature: Curve,
        conductance: f64,
        shines: f64,
    },
}

/// Heat from a stream to a wall, W/(m² K).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Film {
    Even(f64),
    /// Known at a flow, kg/s; it grows with this power of the flow, 0.8 for
    /// a turbulent one.
    WithFlow {
        transfer: f64,
        flow: f64,
        power: f64,
    },
    /// Found for the passage: V. Gnielinski, *Int. Chem. Eng.* 16 (1976),
    /// and the even laminar flow of tubes and slits.
    Channel,
    /// Of the disc of a room beside one, from the drag on it. The area is
    /// that of the room, not the one given.
    Disc,
    /// Of the wall opposite the disc.
    Wall,
}

/// Heat by radiation from `a` to `b`, K, over `shines` m².
pub(crate) fn shone(shines: f64, a: f64, b: f64) -> f64 {
    STEFAN * shines * (a * a + b * b) * (a + b) * (a - b)
}

/// W from a wall of `wall` K to a stream that comes with `t` K, by the
/// conductance of its film and the heat a kelvin of the stream carries.
pub(crate) fn into_stream(conductance: f64, carried: f64, wall: f64, t: f64) -> f64 {
    if carried <= 1e-12 {
        return 0.0;
    }
    carried * (wall - t) * -(-conductance / carried).exp_m1()
}

/// Nusselt's number of a channel by its Reynolds and Prandtl numbers and its
/// friction factor.
pub(crate) fn nusselt(reynolds: f64, prandtl: f64, friction: f64, slit: bool) -> f64 {
    const FROM: f64 = 2300.0;
    const TO: f64 = 4000.0;
    let slow = if slit { 7.54 } else { 3.66 };
    if reynolds <= FROM {
        return slow;
    }
    let f = friction / 8.0;
    let re = reynolds.max(TO);
    let grown =
        f * (re - 1000.0) * prandtl / (1.0 + 12.7 * f.sqrt() * (prandtl.powf(2.0 / 3.0) - 1.0));
    // Between the two neither law holds.
    let part = ((reynolds - FROM) / (TO - FROM)).min(1.0);
    slow + (grown - slow) * part
}

impl Body {
    /// J it holds at `t` K.
    pub(crate) fn holds(&self, t: f64) -> f64 {
        self.mass * self.heat.area(t)
    }

    pub(crate) fn wrong(&self) -> Option<&'static str> {
        crate::part::not_above_zero(&[
            ("the mass", self.mass),
            ("the temperature at the start", self.start),
        ])
        .or_else(|| {
            let sound = self.heat.values().all(|v| v > 0.0) && self.heat.values().count() > 0;
            (!sound).then_some("the heat capacity")
        })
    }
}

impl With {
    pub(crate) fn wrong(&self) -> Option<&'static str> {
        let conductance = |v: f64| ("the heat that passes", v);
        let shining = |v: f64| ("the radiating area", v);
        match self {
            With::Stream { area, film, .. } => {
                let own = match film {
                    Film::Even(h) => [*h, 1.0, 0.0],
                    Film::WithFlow {
                        transfer,
                        flow,
                        power,
                    } => [*transfer, *flow, *power],
                    _ => [0.0, 1.0, 0.0],
                };
                crate::part::not_above_zero(&[("the flow it is known at", own[1])]).or_else(|| {
                    crate::part::below_zero(&[
                        ("the area", *area),
                        ("the heat transfer", own[0]),
                        ("the power of the flow", own[2]),
                    ])
                })
            }
            With::Room { conductance: c, .. } => crate::part::below_zero(&[conductance(*c)]),
            With::Body {
                conductance: c,
                shines,
                ..
            } => crate::part::below_zero(&[conductance(*c), shining(*shines)]),
            With::Outside {
                conductance: c,
                shines,
                temperature,
            } => crate::part::below_zero(&[conductance(*c), shining(*shines)]).or_else(|| {
                let warm = temperature.values().all(|t| t > 0.0);
                (!warm).then_some("the temperature around it")
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Water in a tube at Re 1e5, Pr 6, smooth: by hand from the formula
    /// with f = 0.0180: 0.00225 · 99 000 · 6 / (1 + 12.7 · 0.04743 · 2.3019)
    /// = 560.
    #[test]
    fn a_turbulent_tube() {
        let nu = nusselt(1e5, 6.0, 0.0180, false);
        assert!((nu / 560.0 - 1.0).abs() < 0.01, "{nu}");
        assert_eq!(nusselt(1000.0, 0.7, 0.064, false), 3.66);
        let step = nusselt(2301.0, 0.7, 0.05, false) - nusselt(2299.0, 0.7, 0.05, false);
        assert!(step.abs() < 0.02);
    }

    #[test]
    fn a_body_holds_the_area_under_its_heat() {
        let b = Body {
            name: String::new(),
            mass: 2.0,
            heat: Curve::new(vec![[300.0, 400.0], [900.0, 600.0]]).unwrap(),
            start: 300.0,
            made: Curve::constant(0.0),
        };
        // 2 · 600 · 500, then 2 · 100 · 600.
        assert!((b.holds(900.0) - b.holds(300.0) - 600_000.0).abs() < 1e-6);
        assert!((b.holds(1000.0) - b.holds(900.0) - 120_000.0).abs() < 1e-6);
        assert!((b.holds(300.0) - b.holds(290.0) - 8000.0).abs() < 1e-6);
    }

    /// A black square metre of 600 K towards 300 K: 6890 W.
    #[test]
    fn radiation() {
        assert!((shone(1.0, 600.0, 300.0) - 6889.5).abs() < 1.0);
    }
}
