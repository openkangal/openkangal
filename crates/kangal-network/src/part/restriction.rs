// SPDX-License-Identifier: AGPL-3.0-or-later
//! A hole, a valve or a nozzle: a short narrow place whose jet loses its
//! speed behind it. A liquid follows Bernoulli, a gas expands without heat
//! up to the speed of sound.

use super::{below_zero, soft_root, wet, Acting, Ends, Through};
use crate::curve::Curve;
use crate::substance::Substance;

#[derive(Clone, Debug, PartialEq)]
pub struct Restriction {
    /// Area of the hole times its discharge coefficient, fully open, m².
    pub area: f64,
    /// How far it is open over time, 0 to 1.
    pub opening: Curve,
    /// What else closes it.
    pub control: Option<usize>,
    pub relief: Relief,
    /// Speed of the jet over the one without losses, for its force.
    pub jet: f64,
    /// The edge of a spool that opens it.
    pub edge: Option<Edge>,
    /// A liquid close to boiling is through it before it finds time to boil.
    pub quick: bool,
}

/// One of the edges of a valve with a spool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// The spool, by its place among the movers.
    pub spool: usize,
    /// 1 where it opens as the spool goes forward, -1 as it goes back.
    pub side: f64,
    /// The part of its way the spool goes before it opens; below zero it is open in the
    /// middle.
    pub lap: f64,
}

/// Pressures that open a valve: that before it, behind it and at a third node, each times a
/// number, Pa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pilot {
    pub weights: [f64; 3],
    pub third: Option<usize>,
    /// Their sum when it begins to open, and how much more opens it all the way.
    pub set: f64,
    pub band: f64,
}

/// What the pressure itself opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relief {
    None,
    /// Closed against flow from the second end to the first.
    OneWay,
    /// Opens from the first to the second difference of pressure, Pa.
    Between(f64, f64),
    By(Pilot),
}

/// Differences of pressure below which the flow grows straight, Pa: for a
/// liquid and, over the pressure, for a gas.
const STILL: [f64; 2] = [10.0, 1e-7];
/// What a closed valve still lets through, of its area. Without it no
/// pressure would settle behind one.
const LEAK: f64 = 1e-7;

impl Restriction {
    pub fn hole(area: f64) -> Restriction {
        Restriction {
            area,
            opening: Curve::constant(1.0),
            control: None,
            relief: Relief::None,
            jet: 0.97,
            edge: None,
            quick: false,
        }
    }

    /// The area of a valve by its flow coefficient Kv: m³/h of water of
    /// 1000 kg/m³ at a difference of 1 bar.
    pub fn area_of_kv(kv: f64) -> f64 {
        kv / 3600.0 * (1000.0f64 / 2e5).sqrt()
    }

    pub(super) fn wrong(&self) -> Option<&'static str> {
        let open = self.opening.values().all(|v| (0.0..=1.0).contains(&v));
        let spring = match self.relief {
            Relief::Between(a, b) => a.is_finite() && a >= 0.0 && b > a,
            Relief::By(p) => p.set.is_finite() && p.band.is_finite() && p.band > 0.0,
            _ => true,
        };
        let lap = self.edge.is_none_or(|e| e.lap.is_finite() && e.lap < 1.0);
        below_zero(&[("the area", self.area), ("the speed of the jet", self.jet)])
            .or_else(|| (!lap).then_some("the lap of its edge"))
            .or_else(|| (!open).then_some("the opening"))
            .or_else(|| (!spring).then_some("the pressure it opens at"))
    }

    /// The open area now, m².
    pub(crate) fn open(&self, at: &Ends, act: &Acting) -> f64 {
        let across = at.p[0] - at.p[1];
        let by_pressure = match self.relief {
            Relief::None => 1.0,
            // Rising over the last pascals, so that it does not chatter.
            Relief::OneWay => ((across + 50.0) / 50.0).clamp(0.0, 1.0),
            Relief::Between(from, to) => ((across - from) / (to - from)).clamp(0.0, 1.0),
            Relief::By(p) => {
                let [a, b, c] = p.weights;
                let sum = a * at.p[0] + b * at.p[1] + c * act.pilot;
                ((sum - p.set) / p.band).clamp(0.0, 1.0)
            }
        };
        let by_spool = self.edge.map_or(1.0, |e| {
            ((e.side * act.spool - e.lap) / (1.0 - e.lap)).clamp(0.0, 1.0)
        });
        let open = self.opening.at(act.time) * act.signal * by_pressure * by_spool;
        self.area * open.clamp(LEAK, 1.0)
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        Through {
            balance: self.open(at, act) * self.per_area(at) - flow,
            ..plain
        }
    }

    fn per_area(&self, at: &Ends) -> f64 {
        match at.of[0].real() {
            Some(_) => wet::per_area(at, self.quick),
            None => per_area(at),
        }
    }
}

/// kg/s through a square metre between the two ends, with its sign.
pub(crate) fn per_area(at: &Ends) -> f64 {
    let (high, low) = at.downhill();
    let (p, t, of) = (at.p[high], at.t[high], &at.of[high]);
    let size = match of {
        Substance::Liquid(_) => {
            (2.0 * of.density(p, t)).sqrt() * soft_root(p - at.p[low], STILL[0])
        }
        Substance::Gas(g) => {
            let gamma = of.gamma(t);
            let ratio = (at.p[low] / p).max(critical(gamma));
            let part = ratio.powf(2.0 / gamma) - ratio.powf((gamma + 1.0) / gamma);
            let square = gamma / (gamma - 1.0) * part.max(0.0);
            p * (2.0 / (g.r * t)).sqrt() * soft_root(square, STILL[1])
        }
        Substance::Real(_) => return wet::per_area(at, false),
    };
    if high == 0 {
        size
    } else {
        -size
    }
}

/// The pressure ratio at which a jet reaches the speed of sound.
pub(crate) fn critical(gamma: f64) -> f64 {
    (2.0 / (gamma + 1.0)).powf(gamma / (gamma - 1.0))
}

/// The push of the jet of `flow` into what lies behind, N, and whether it is
/// choked: its momentum, and when choked its pressure on the hole.
pub(crate) fn jet_force(at: &Ends, flow: f64, kept: f64) -> (f64, bool) {
    let (from, to) = if flow >= 0.0 { (0, 1) } else { (1, 0) };
    let (p, t, behind) = (at.p[from], at.t[from], at.p[to]);
    let of = &at.of[from];
    match of {
        Substance::Real(r) => {
            let jet = wet::jet(&r.at, behind.min(p));
            let speed = kept * jet.speed;
            let mut force = speed * flow.abs();
            if jet.choked && speed > 0.0 {
                force += (jet.pressure - behind) * flow.abs() / jet.flux;
            }
            (force, jet.choked)
        }
        Substance::Liquid(_) => {
            let speed = (2.0 * (p - behind).max(0.0) / of.density(p, t)).sqrt();
            (kept * speed * flow.abs(), false)
        }
        Substance::Gas(g) => {
            let gamma = of.gamma(t);
            let limit = critical(gamma);
            let ratio = (behind / p).min(1.0);
            let choked = ratio < limit;
            let end = ratio.max(limit);
            let cp = of.cp(t);
            let cold = end.powf((gamma - 1.0) / gamma);
            let speed = kept * (2.0 * cp * t * (1.0 - cold)).max(0.0).sqrt();
            let mut force = speed * flow.abs();
            if choked && speed > 0.0 {
                // The jet leaves with more than the pressure behind.
                let area = flow.abs() * g.r * t * cold / (end * p * speed);
                force += (end * p - behind) * area;
            }
            (force, choked)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::{Gas, Heat};
    use crate::substance::Liquid;

    #[test]
    fn a_valve_passes_its_kv() {
        let water = Substance::Liquid(Liquid {
            density: 1000.0,
            ..Liquid::WATER
        });
        let at = Ends {
            of: [water; 2],
            p: [2e5, 1e5],
            t: [293.15; 2],
        };
        let flow = Restriction::area_of_kv(10.0) * per_area(&at);
        assert!((flow - 1000.0 * 10.0 / 3600.0).abs() < 1e-3);
    }

    /// 40.42 kg/s through a square metre for every bar at 1 K^-½: the usual
    /// figure 0.0404 √K kg/(s m² Pa) of choked air.
    #[test]
    fn a_gas_chokes() {
        let air = Substance::Gas(Gas {
            heat: Heat::Constant(1004.7),
            ..Gas::AIR
        });
        let at = |low: f64| Ends {
            of: [air; 2],
            p: [5e5, low],
            t: [300.0; 2],
        };
        let choked = per_area(&at(1e5));
        assert!((choked * 300f64.sqrt() / 5e5 - 0.04042).abs() < 1e-4);
        assert_eq!(choked, per_area(&at(2e5)));
        assert!(per_area(&at(4e5)) < choked);
        let back = Ends {
            p: [1e5, 5e5],
            ..at(1e5)
        };
        assert_eq!(per_area(&back), -choked);
    }

    #[test]
    fn valves_open_by_themselves() {
        let water = Substance::Liquid(Liquid::WATER);
        let act = Acting {
            signal: 1.0,
            ..Acting::QUIET
        };
        let open = |relief, p: [f64; 2]| {
            let r = Restriction {
                relief,
                ..Restriction::hole(1.0)
            };
            let at = Ends {
                of: [water; 2],
                p,
                t: [293.15; 2],
            };
            r.open(&at, &act)
        };
        assert_eq!(open(Relief::OneWay, [2e5, 1e5]), 1.0);
        assert_eq!(open(Relief::OneWay, [1e5, 2e5]), LEAK);
        let spring = Relief::Between(1e5, 2e5);
        assert_eq!(open(spring, [1.5e5, 1e5]), LEAK);
        assert!((open(spring, [2.5e5, 1e5]) - 0.5).abs() < 1e-12);
        // It closes as the pressure behind it comes up to 2 bar.
        let reduces = Relief::By(Pilot {
            weights: [0.0, -1.0, 0.0],
            third: None,
            set: -2e5,
            band: 1e4,
        });
        assert_eq!(open(reduces, [9e5, 1.5e5]), 1.0);
        assert!((open(reduces, [9e5, 1.95e5]) - 0.5).abs() < 1e-9);
        assert_eq!(open(reduces, [9e5, 2.1e5]), LEAK);
    }

    #[test]
    fn a_spool_opens_its_edges() {
        let water = Substance::Liquid(Liquid::WATER);
        let at = Ends {
            of: [water; 2],
            p: [2e5, 1e5],
            t: [293.15; 2],
        };
        let open = |side: f64, spool: f64| {
            let r = Restriction {
                edge: Some(Edge {
                    spool: 0,
                    side,
                    lap: 0.2,
                }),
                ..Restriction::hole(1.0)
            };
            r.open(
                &at,
                &Acting {
                    spool,
                    ..Acting::QUIET
                },
            )
        };
        assert_eq!(open(1.0, 1.0), 1.0);
        assert!((open(1.0, 0.6) - 0.5).abs() < 1e-12);
        assert_eq!(open(1.0, 0.1), LEAK);
        assert_eq!(open(-1.0, 1.0), LEAK);
        assert_eq!(open(-1.0, -1.0), 1.0);
    }
}
