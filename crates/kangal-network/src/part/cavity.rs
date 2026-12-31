// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room between a turning disc and a wall that stands still. Its fluid
//! is dragged round, which presses it outwards: the pressure rises with the
//! radius, the disc is braked, and the pressure pushes on it along the axis.
//!
//! Turning core between two boundary layers: how fast it turns follows from
//! the moments of the disc and the wall on it and from the swirl the flow
//! through the room carries. The friction laws are set so that a closed room
//! gives what J. W. Daily and R. E. Nece (Trans. ASME, J. Basic Eng. 82,
//! 1960) measured in turbulent flow with separate layers: a core at 0.43 of
//! the disc's speed and the moment 0.102 (s/a)^0.1 / Re^0.2.
//!
//! Between two discs of one rotor both walls turn: the same laws, with the
//! second one driving too.
//!
//! What the layer on the disc throws outwards comes back along the wall
//! opposite, as far as no flow from outside feeds it. So a room that is
//! closed at one edge gives its heat to the other one. A free disc throws out
//! six times its moment over ω a² (T. von Kármán, ZAMM 1, 1921: 0.219 ρ ω a³
//! / Re^0.2 at a moment of 0.0365 ρ ω² a⁵ / Re^0.2 on one side).
//!
//! What a layer drags it also cools: its heat transfer follows from its
//! friction (T. H. Chilton, A. P. Colburn, Ind. Eng. Chem. 26, 1934).

use super::{not_above_zero, Acting, Ends, Through, Turn, BAR};
use crate::substance::Substance;
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub struct Cavity {
    /// Of the room beside the disc, m; its first node stands at the inner
    /// edge.
    pub inner: f64,
    pub outer: f64,
    /// Between disc and wall, m.
    pub gap: f64,
    /// How fast the flow that enters turns, over the speed of the disc.
    pub entering: f64,
    pub turn: Turn,
    /// Which way the pressure pushes the disc: 1 along the axis, -1 against
    /// it.
    pub side: f64,
    /// Turns the wall opposite the disc with it?
    pub both: bool,
}

/// The core of a closed room over the speed of the disc.
const CORE: f64 = 0.43;
const STEPS: usize = 40;
/// What the layer of a disc throws outwards, over its moment by ω a².
const THROWN: f64 = 6.0;

/// How the fluid turns and what follows from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swirl {
    /// Radius, m, speed of the core over that of the disc, and pressure
    /// against that at the inner edge, Pa.
    pub places: Vec<[f64; 3]>,
    /// The disc is braked with, N·m.
    pub moment: f64,
    /// Heat transfer coefficient times area of the disc and of the wall
    /// opposite, W/K.
    pub films: [f64; 2],
}

/// The drag of a layer by how fast it is passed, with its sign.
fn dragged(x: f64) -> f64 {
    x.abs().powf(0.75) * x
}

impl Cavity {
    pub(super) fn wrong(&self) -> Option<&'static str> {
        not_above_zero(&[
            ("the outer radius", self.outer - self.inner),
            ("the gap", self.gap),
        ])
        .or_else(|| (!(self.inner >= 0.0)).then_some("the inner radius"))
        .or_else(|| (!self.entering.is_finite()).then_some("the swirl"))
    }

    pub(crate) fn swirl(&self, at: &Ends, flow: f64, speed: f64) -> Swirl {
        let t = 0.5 * (at.t[0] + at.t[1]);
        let of = at.stream(flow);
        let rho = of.density(0.5 * (at.p[0] + at.p[1]), t);
        let turning = speed.abs().max(1e-6);
        let reynolds = (rho * turning * self.outer.powi(2) / of.viscosity(t)).max(1.0);
        let disc = 0.0499 * (self.gap / self.outer).powf(0.1) * reynolds.powf(-0.2);
        let wall = disc * ((1.0 - CORE) / CORE).powf(1.75);
        // The drag on the core of the wall opposite.
        let holds = |x: f64| match self.both {
            true => -disc * dragged(1.0 - x),
            false => wall * dragged(x),
        };
        let outwards = flow >= 0.0;
        let width = (self.outer - self.inner) / STEPS as f64;
        let radius = |k: usize| {
            let from_start = if outwards { k } else { STEPS - k };
            self.inner + width * from_start as f64
        };
        let mut core = self.entering;
        let mut turns = vec![[radius(0), core]];
        let (mut moment, mut films) = (0.0, [0.0; 2]);
        for k in 1..=STEPS {
            let (a, b) = (radius(k - 1), radius(k));
            // Of a ring of the width of one metre, for a drag of 1.
            let ring = 2.0 * PI * rho * turning.powi(2) * b.powi(4) * (b / self.outer).powf(-0.4);
            // The moment the flow gains is what the disc gives and the wall
            // does not take.
            let missing = |x: f64| {
                let gained = flow.abs() * turning * (x * b * b - core * a * a) / width;
                gained - ring * (disc * dragged(1.0 - x) - holds(x))
            };
            let most = 1.5 * core.abs().max(1.0) * (a / b.max(1e-9)).powi(2).clamp(1.0, 100.0);
            let (mut low, mut high) = (-most, most);
            for _ in 0..45 {
                let mid = 0.5 * (low + high);
                if missing(mid) > 0.0 {
                    high = mid;
                } else {
                    low = mid;
                }
            }
            core = 0.5 * (low + high);
            let turned = if self.both { 2.0 } else { 1.0 };
            moment += turned * width * ring * disc * dragged(1.0 - core);
            // Drag over the speed it is passed with, kg/s: with the heat
            // capacity a film.
            let grips = |law: f64, slip: f64| {
                width * ring * law * slip.abs().powf(0.75) / (turning * b * b)
            };
            films[0] += grips(disc, 1.0 - core);
            films[1] += match self.both {
                true => grips(disc, 1.0 - core),
                false => grips(wall, core),
            };
            turns.push([b, core]);
        }
        if !outwards {
            turns.reverse();
        }
        // Outwards the pressure grows by the turning.
        let mut p = at.p[0];
        let mut places = vec![[turns[0][0], turns[0][1], 0.0]];
        for w in turns.windows(2) {
            let r = 0.5 * (w[0][0] + w[1][0]);
            // As it turns behind the ring: at no flow at all it does not
            // matter then which edge the flow would come from.
            let round = w[usize::from(outwards)][1] * turning;
            let grows = round * round * r * (w[1][0] - w[0][0]);
            p = match of {
                Substance::Gas(g) => p * (grows / (g.r * t)).exp(),
                Substance::Liquid(_) | Substance::Real(_) => p + rho * grows,
            };
            places.push([w[1][0], w[1][1], p - at.p[0]]);
        }
        // In fluid at rest heat is only led across half of the gap.
        let area = PI * (self.outer.powi(2) - self.inner.powi(2));
        let still = of.conductivity(t) * area / (0.5 * self.gap);
        let by_drag = of.cp(t) * of.prandtl(t).powf(-2.0 / 3.0);
        Swirl {
            places,
            moment: moment * speed.signum(),
            films: films.map(|f| still + by_drag * f),
        }
    }

    /// How fast the fluid turns at the inner and the outer edge, rad/s.
    pub(crate) fn round(&self, at: &Ends, flow: f64, speed: f64) -> [f64; 2] {
        let places = self.swirl(at, flow, speed).places;
        [places.first(), places.last()].map(|p| p.map_or(0.0, |p| p[1] * speed))
    }

    /// The push on the disc against a pressure `ambient` on its other side,
    /// N, with its sign.
    pub(crate) fn thrust(&self, at: &Ends, swirl: &Swirl, ambient: f64) -> f64 {
        let ring = |w: &[[f64; 3]]| {
            let ([a, _, p], [b, _, q]) = (w[0], w[1]);
            (at.p[0] + 0.5 * (p + q) - ambient) * PI * (b * b - a * a)
        };
        self.side * swirl.places.windows(2).map(ring).sum::<f64>()
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        let swirl = self.swirl(at, flow, act.speed);
        let risen = swirl.places.last().map_or(0.0, |p| p[2]);
        // The flow itself loses what a jet into the room does; it is little,
        // and keeps the flow from being free when nothing else holds it.
        let area = 2.0 * PI * self.outer * self.gap;
        let (p, t) = at.from(flow);
        let of = at.stream(flow);
        let rho = of.density(p, t);
        let lost = 1.5 * flow * flow.abs() / (2.0 * rho * area * area);
        let slow = of.viscosity(t) * flow / (rho * self.gap.powi(3));
        let turning = act.speed.abs().max(1e-6);
        let thrown = THROWN * swirl.moment.abs() / (turning * self.outer.powi(2));
        Through {
            stirred: (thrown - flow.abs()).max(0.0),
            balance: (at.p[0] + risen - at.p[1] - lost - slow) / BAR,
            heat: swirl.moment * act.speed,
            torque: swirl.moment,
            ..plain
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Curve;
    use crate::substance::Liquid;

    fn room() -> Cavity {
        Cavity {
            inner: 0.0,
            outer: 0.1,
            gap: 0.005,
            entering: CORE,
            turn: Turn::At(Curve::constant(300.0)),
            side: 1.0,
            both: false,
        }
    }

    /// A closed room: the core turns at 0.43, the moment is that of Daily
    /// and Nece, and pressure and push follow from a core that turns evenly.
    #[test]
    fn a_closed_room() {
        let water = Substance::Liquid(Liquid::WATER);
        let at = Ends {
            of: [water; 2],
            p: [2e5, 2e5],
            t: [293.15; 2],
        };
        let c = room();
        let s = c.swirl(&at, 0.0, 300.0);
        assert!(s.places[1..].iter().all(|p| (p[1] - CORE).abs() < 1e-6));
        let rho = water.density(2e5, 293.15);
        let re = rho * 300.0 * 0.01 / water.viscosity(293.15);
        let known = 0.102 * 0.05f64.powf(0.1) * re.powf(-0.2) / 4.0 * rho * 9e4 * 1e-5;
        println!("{} {known}", s.moment);
        assert!((s.moment / known - 1.0).abs() < 0.08);
        let round = (CORE * 300.0).powi(2);
        let rise = 0.5 * rho * round * 0.01;
        assert!((s.places.last().unwrap()[2] / rise - 1.0).abs() < 1e-3);
        // ∫ ρ ω² r²/2 · 2πr dr = π ρ ω² a⁴ / 4.
        let push = PI * rho * round * 1e-4 / 4.0;
        assert!((c.thrust(&at, &s, 2e5) / push - 1.0).abs() < 5e-3);
    }

    /// Between two discs the core of a closed room turns with them and
    /// nothing is braked; flow from the axis out is still sped up by them.
    #[test]
    fn a_room_that_turns() {
        let water = Substance::Liquid(Liquid::WATER);
        let at = Ends {
            of: [water; 2],
            p: [2e5, 2e5],
            t: [293.15; 2],
        };
        let mut c = room();
        (c.both, c.entering, c.inner) = (true, 1.0, 0.02);
        let closed = c.swirl(&at, 1e-9, 300.0);
        assert!(closed.places.iter().all(|p| (p[1] - 1.0).abs() < 1e-3));
        assert!(closed.moment.abs() < 1e-4);
        c.entering = 0.0;
        let fed = c.swirl(&at, 1.0, 300.0);
        assert!(fed.places.last().unwrap()[1] < 1.0 && fed.moment > 0.0);
        // What the discs give is what the flow takes along.
        let end = fed.places.last().unwrap();
        let taken = 1.0 * 300.0 * end[1] * 0.01;
        assert!(
            (fed.moment / taken - 1.0).abs() < 0.02,
            "{}",
            fed.moment / taken
        );
        assert!((fed.films[0] / fed.films[1] - 1.0).abs() < 1e-12);
    }

    /// The film of a closed room against the analogy by hand: all drag at
    /// 0.57 of the disc's speed, spread as r^4.6 over the radius, so that
    /// the grip is 4.6 / 2.6 of the moment over ω a² (1 - 0.43).
    #[test]
    fn a_disc_is_cooled_by_what_brakes_it() {
        let water = Substance::Liquid(Liquid::WATER);
        let at = Ends {
            of: [water; 2],
            p: [2e5, 2e5],
            t: [293.15; 2],
        };
        let s = room().swirl(&at, 0.0, 300.0);
        let grip = 4.6 / 2.6 * s.moment / (300.0 * 0.01 * (1.0 - CORE));
        let known = grip * water.cp(293.15) * water.prandtl(293.15).powf(-2.0 / 3.0);
        assert!(
            (s.films[0] / known - 1.0).abs() < 0.03,
            "{} {known}",
            s.films[0]
        );
    }

    /// Flow from the axis out slows the core, flow inwards speeds it up.
    #[test]
    fn flow_changes_the_core() {
        let water = Substance::Liquid(Liquid::WATER);
        let at = Ends {
            of: [water; 2],
            p: [2e5, 2e5],
            t: [293.15; 2],
        };
        let mut c = room();
        c.inner = 0.03;
        c.entering = 0.0;
        let rim = |s: &Swirl, k: usize| s.places[k][1];
        let still = c.swirl(&at, 1e-9, 300.0);
        let out = c.swirl(&at, 2.0, 300.0);
        assert!(rim(&out, 30) < 0.8 * rim(&still, 30));
        c.entering = 0.5;
        let inwards = c.swirl(&at, -2.0, 300.0);
        assert!(rim(&inwards, 2) > 0.6);
        assert!(out.moment > inwards.moment);
        assert!(inwards.places.last().unwrap()[2] > out.places.last().unwrap()[2]);
    }
}
