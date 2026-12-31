// SPDX-License-Identifier: AGPL-3.0-or-later
//! Across the wall: layers from the middle to the mould, their temperatures,
//! how fast each flows, what the wall lets through (docs/design/moulding.md,
//! "Across the wall"). Both sides are cooled alike.

use crate::melt::{Flowing, Melt};
use std::sync::OnceLock;

/// How many layers there are from the middle to the wall.
pub const LAYERS: usize = 12;
/// Each layer is this much thinner than the one before: the skin that freezes
/// is thin at first.
const GETS_THINNER: f64 = 0.85;
/// Two places in each layer for what flows there.
const PLACES: usize = 2 * LAYERS;
/// The places of Gauss from the middle of a layer, in halves of it.
const GAUSS: f64 = 0.577_350_269_189_625_8;

/// Where the layers are, from 0 in the middle to 1 at the wall.
#[derive(Clone, Debug)]
pub(crate) struct Layers {
    pub faces: [f64; LAYERS + 1],
    pub middles: [f64; LAYERS],
    /// Of the places: how far out, and which temperatures count with what
    /// share.
    out: [f64; PLACES],
    ln_out: [f64; PLACES],
    between: [(usize, f64); PLACES],
}

/// The temperatures of the layers, from the middle outwards, and that of the
/// skin, K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap(pub [f64; LAYERS + 1]);

impl Layers {
    pub fn new() -> Layers {
        let whole: f64 = (0..LAYERS as i32).map(|i| GETS_THINNER.powi(i)).sum();
        let mut faces = [0.0; LAYERS + 1];
        for i in 0..LAYERS {
            faces[i + 1] = faces[i] + GETS_THINNER.powi(i as i32) / whole;
        }
        faces[LAYERS] = 1.0;
        let middles: [f64; LAYERS] = std::array::from_fn(|i| 0.5 * (faces[i] + faces[i + 1]));
        let out: [f64; PLACES] = std::array::from_fn(|k| {
            let side = if k % 2 == 0 { -GAUSS } else { GAUSS };
            middles[k / 2] + 0.5 * side * (faces[k / 2 + 1] - faces[k / 2])
        });
        let at = |i: usize| if i < LAYERS { middles[i] } else { 1.0 };
        let between = out.map(|z| {
            let next = middles.partition_point(|m| *m < z);
            match next {
                // Even in the middle: both sides are alike.
                0 => (0, 0.0),
                n => (n - 1, (z - at(n - 1)) / (at(n) - at(n - 1))),
            }
        });
        Layers {
            faces,
            middles,
            ln_out: out.map(f64::ln),
            out,
            between,
        }
    }

    /// The same everywhere and always.
    pub fn all() -> &'static Layers {
        static ALL: OnceLock<Layers> = OnceLock::new();
        ALL.get_or_init(Layers::new)
    }

    pub fn width(&self, i: usize) -> f64 {
        self.faces[i + 1] - self.faces[i]
    }
}

impl Gap {
    pub fn even(kelvin: f64) -> Gap {
        Gap([kelvin; LAYERS + 1])
    }

    /// The mean over the wall.
    pub(crate) fn mean(&self, l: &Layers) -> f64 {
        (0..LAYERS).map(|i| l.width(i) * self.0[i]).sum()
    }

    /// How much of the wall is colder than `freezes`, 0 to 1.
    pub(crate) fn frozen(&self, l: &Layers, freezes: f64) -> f64 {
        let at = |i: usize| if i < LAYERS { l.middles[i] } else { 1.0 };
        if self.0[0] <= freezes {
            return 1.0;
        }
        match (1..=LAYERS).find(|i| self.0[*i] <= freezes) {
            None => 0.0,
            Some(i) => {
                let part = (self.0[i - 1] - freezes) / (self.0[i - 1] - self.0[i]);
                1.0 - at(i - 1) - part * (at(i) - at(i - 1))
            }
        }
    }
}

/// What a wall lets through at one state of its layers.
pub(crate) struct Through<'a> {
    flowing: &'a Flowing<'a>,
    layers: &'a Layers,
    /// `rate = scale x(slope lever)`, in each place.
    scale: [f64; PLACES],
    /// `ln(half z / limit)`.
    lever: [f64; PLACES],
    half: f64,
}

impl<'a> Through<'a> {
    /// `thick`: the whole wall, mm.
    pub fn new(
        flowing: &'a Flowing<'a>,
        layers: &'a Layers,
        warm: &Gap,
        pressure: f64,
        thick: f64,
    ) -> Through<'a> {
        let half = 0.5 * thick;
        let ln_half = (half / flowing.limit()).ln();
        let scale = layers.between.map(|(i, part)| {
            let kelvin = warm.0[i] + part * (warm.0[i + 1] - warm.0[i]);
            flowing.scale(kelvin, pressure)
        });
        Through {
            flowing,
            layers,
            scale,
            lever: layers.ln_out.map(|z| ln_half + z),
            half,
        }
    }

    pub fn is_shut(&self) -> bool {
        self.scale.iter().all(|s| *s == 0.0)
    }

    /// 1/s in place `k` at the pressure slope `exp(ln_slope)`, MPa/mm.
    fn rate(&self, k: usize, ln_slope: f64) -> f64 {
        match self.scale[k] {
            0.0 => 0.0,
            s => s * self.flowing.rate(ln_slope + self.lever[k]),
        }
    }

    /// The mean speed over the wall, mm/s.
    pub fn speed(&self, ln_slope: f64) -> f64 {
        // `2 / h` times the integral of `z rate` over one half.
        let l = self.layers;
        let of = |k: usize| 0.5 * l.width(k / 2) * l.out[k] * self.rate(k, ln_slope);
        self.half * (0..PLACES).map(of).sum::<f64>()
    }

    /// The logarithm of the slope that gives the mean `speed`; starts from
    /// the guess `ln_slope`. `None` when it is shut.
    pub fn slope(&self, speed: f64, ln_slope: f64) -> Option<f64> {
        /// Of the speed.
        const CLOSE: f64 = 3e-4;
        const FAR: f64 = 60.0;
        if self.is_shut() || !(speed > 0.0) {
            return None;
        }
        let goal = speed.ln();
        let off = |g: f64| self.speed(g).max(f64::MIN_POSITIVE).ln() - goal;
        let (mut lo, mut hi) = (-FAR, FAR);
        let mut at = ln_slope.clamp(-FAR, FAR);
        let mut miss = off(at);
        // Of a melt that thins fully; the next steps know better.
        let mut steep = self.flowing.steepest();
        for _ in 0..80 {
            if miss.abs() < CLOSE {
                return Some(at);
            }
            match miss < 0.0 {
                true => lo = at,
                false => hi = at,
            }
            let mut next = at - miss / steep;
            if !(next > lo && next < hi) {
                next = 0.5 * (lo + hi);
            }
            let now = off(next);
            if (next - at).abs() > 1e-12 {
                steep = ((now - miss) / (next - at)).max(1.0);
            }
            (at, miss) = (next, now);
        }
        Some(at)
    }

    /// The speed of each layer over the mean one, and the heat its shearing
    /// makes, mW/mm³.
    pub fn profile(&self, ln_slope: f64) -> ([f64; LAYERS], [f64; LAYERS]) {
        let l = self.layers;
        let slope = ln_slope.exp();
        let (mut speeds, mut heats) = ([0.0; LAYERS], [0.0; LAYERS]);
        // From the wall inwards, where nothing moves.
        let mut face = 0.0;
        for i in (0..LAYERS).rev() {
            let rates = [self.rate(2 * i, ln_slope), self.rate(2 * i + 1, ln_slope)];
            let half = 0.5 * l.width(i) * self.half;
            // The mean of the speed over the layer, exact for a straight rate.
            let lever = |k: usize| l.out[2 * i + k] - l.faces[i];
            speeds[i] = face + half / l.width(i) * (rates[0] * lever(0) + rates[1] * lever(1));
            face += half * (rates[0] + rates[1]);
            let stress = |k: usize| slope * self.half * l.out[2 * i + k];
            heats[i] = 0.5 * (stress(0) * rates[0] + stress(1) * rates[1]);
        }
        let mean: f64 = (0..LAYERS).map(|i| l.width(i) * speeds[i]).sum();
        if mean > 0.0 {
            speeds.iter_mut().for_each(|s| *s /= mean);
        }
        (speeds, heats)
    }
}

/// What goes on in the layers during a step.
pub(crate) struct Changes {
    /// How often a second the melt of each layer is renewed, and by what, K.
    pub renewed: [f64; LAYERS],
    pub by: Gap,
    /// mW/mm³.
    pub heat: [f64; LAYERS],
}

impl Changes {
    pub fn none() -> Changes {
        Changes {
            renewed: [0.0; LAYERS],
            by: Gap::even(0.0),
            heat: [0.0; LAYERS],
        }
    }
}

/// The mould beside the wall: its temperature, K, and what heat passes the
/// contact, mW/(mm²·K); infinite: the skin is as cold as the mould.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mould {
    pub kelvin: f64,
    pub film: f64,
}

/// The layers `seconds` later: conduction to the mould, new melt and the heat
/// of shearing, all taken at the end of the step.
pub(crate) fn cooled(
    warm: &Gap,
    melt: &Melt,
    l: &Layers,
    thick: f64,
    mould: Mould,
    changes: &Changes,
    seconds: f64,
) -> Gap {
    let half = 0.5 * thick;
    let k = melt.conductivity;
    // W/(m²·K) between the middles of two layers, per area.
    let to_next = |i: usize| match i + 1 < LAYERS {
        true => k / (half * (l.middles[i + 1] - l.middles[i])),
        false => {
            let own = half * (1.0 - l.middles[i]) / k;
            1.0 / (own + 1.0 / mould.film)
        }
    };
    let holds = |i: usize| melt.capacity * half * l.width(i);
    // Three diagonals, solved from the middle outwards and back.
    let mut above = [0.0; LAYERS];
    let mut right = [0.0; LAYERS];
    let mut before = 0.0;
    for i in 0..LAYERS {
        let next = to_next(i);
        let keeps = holds(i) / seconds;
        let renewed = holds(i) * changes.renewed[i];
        let mut diagonal = keeps + renewed + before + next;
        let mut rhs =
            keeps * warm.0[i] + renewed * changes.by.0[i] + half * l.width(i) * changes.heat[i];
        if i + 1 == LAYERS {
            rhs += next * mould.kelvin;
        }
        if i > 0 {
            diagonal -= before * above[i - 1];
            rhs += before * right[i - 1];
        }
        above[i] = next / diagonal;
        right[i] = rhs / diagonal;
        before = next;
    }
    let mut out = Gap::even(mould.kelvin);
    out.0[LAYERS - 1] = right[LAYERS - 1];
    for i in (0..LAYERS - 1).rev() {
        out.0[i] = right[i] + above[i] * out.0[i + 1];
    }
    // The skin: what comes through the last half layer passes the contact.
    if mould.film.is_finite() {
        let own = k / (half * (1.0 - l.middles[LAYERS - 1]));
        out.0[LAYERS] = (own * out.0[LAYERS - 1] + mould.film * mould.kelvin) / (own + mould.film);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::melt::{Shear, Thickness};
    use std::f64::consts::PI;

    fn melt(shear: Shear) -> Melt {
        Melt {
            shear,
            still: Thickness::Even(1e-3),
            conductivity: 0.2,
            capacity: 2.0,
            freezes: 0.0,
        }
    }

    /// `h² G / 12 η` of a thick liquid, and the power law
    /// `n h / (2 (2n + 1)) (G h / 2 K)^(1/n)`.
    #[test]
    fn the_speed_between_two_walls_is_that_of_the_closed_form() {
        let l = Layers::new();
        for n in [1.0, 0.5, 0.25] {
            let consistency = 2e-3;
            let m = melt(Shear::Power {
                exponent: n,
                consistency,
            });
            let f = m.flowing();
            let t = Through::new(&f, &l, &Gap::even(500.0), 0.0, 2.0);
            let slope: f64 = 0.1;
            let exact = n * 2.0 / (2.0 * (2.0 * n + 1.0)) * (slope / consistency).powf(1.0 / n);
            let found = t.speed(slope.ln());
            assert!((found / exact - 1.0).abs() < 2e-3, "{n}: {found} {exact}");
            let back = t.slope(exact, 0.0).unwrap();
            assert!((back - slope.ln()).abs() < 2e-3, "{n}: {back}");
            // The middle is faster than the mean by (2n + 1) / (n + 1).
            let (speeds, heats) = t.profile(slope.ln());
            let out: f64 = 1.0 / n + 1.0;
            // Of the first layer the mean, not the middle itself.
            let mean = 1.0 - l.width(0).powf(out) / (out + 1.0);
            let most = (2.0 * n + 1.0) / (n + 1.0) * mean;
            assert!((speeds[0] / most - 1.0).abs() < 2e-3, "{n}: {}", speeds[0]);
            // What the pressure does becomes heat.
            let all: f64 = (0..LAYERS).map(|i| l.width(i) * heats[i]).sum();
            assert!((all / (slope * found) - 1.0).abs() < 1e-3, "{n}: {all}");
        }
    }

    /// A slab that is suddenly cold on both sides: the series of Fourier.
    #[test]
    fn a_slab_cools_as_the_closed_form_says() {
        let l = Layers::new();
        let m = melt(Shear::Power {
            exponent: 1.0,
            consistency: 1e-3,
        });
        let (thick, hot, cold) = (2.0, 500.0, 300.0);
        let mould = Mould {
            kelvin: cold,
            film: f64::INFINITY,
        };
        let spreads = m.conductivity / m.capacity;
        let mut warm = Gap::even(hot);
        let (dt, mut time) = (0.01, 0.0);
        for step in 1..=600 {
            warm = cooled(&warm, &m, &l, thick, mould, &Changes::none(), dt);
            time += dt;
            if ![50, 200, 600].contains(&step) {
                continue;
            }
            let term = |k: i32, z: f64| {
                let a = (2.0 * f64::from(k) + 1.0) * PI;
                let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                4.0 / a * sign * (0.5 * a * z).cos() * (-(a / thick).powi(2) * spreads * time).exp()
            };
            for i in 0..LAYERS {
                let exact = (0..60).map(|k| term(k, l.middles[i])).sum::<f64>();
                let found = (warm.0[i] - cold) / (hot - cold);
                assert!((found - exact).abs() < 0.012, "{step} {i}: {found} {exact}");
            }
        }
    }

    /// The layer that is colder than a temperature grows with the root of the
    /// time as long as the middle does not feel the wall.
    #[test]
    fn the_frozen_skin_grows_with_the_root_of_the_time() {
        let l = Layers::new();
        let m = melt(Shear::Power {
            exponent: 1.0,
            consistency: 1e-3,
        });
        let mould = Mould {
            kelvin: 300.0,
            film: f64::INFINITY,
        };
        let mut warm = Gap::even(500.0);
        let thick = 4.0;
        for _ in 0..500 {
            warm = cooled(&warm, &m, &l, thick, mould, &Changes::none(), 0.002);
        }
        // 400 K is half way: erf(x / 2 sqrt(a t)) = 0.5 at 0.476936.
        let exact = 2.0 * 0.476_936 * (0.1f64 * 1.0).sqrt();
        let found = warm.frozen(&l, 400.0) * 0.5 * thick;
        assert!((found / exact - 1.0).abs() < 0.02, "{found} {exact}");
    }

    #[test]
    fn a_contact_that_passes_little_keeps_the_skin_warm() {
        let l = Layers::new();
        let m = melt(Shear::Power {
            exponent: 1.0,
            consistency: 1e-3,
        });
        let mould = |film| Mould {
            kelvin: 300.0,
            film,
        };
        let after = |film| {
            let start = Gap::even(500.0);
            cooled(&start, &m, &l, 2.0, mould(film), &Changes::none(), 0.05)
        };
        assert_eq!(after(f64::INFINITY).0[LAYERS], 300.0);
        assert!(after(1.0).0[LAYERS] > 320.0);
        assert!(after(1.0).mean(&l) > after(f64::INFINITY).mean(&l));
    }
}
