// SPDX-License-Identifier: AGPL-3.0-or-later
//! What light is made of: its power over the wavelength.

use super::colour::{eye, Colouring, LUMENS};

/// The wavelengths that count as visible here, nm.
pub const VISIBLE: [f64; 2] = [380.0, 780.0];
/// Steps of 1 nm over them.
const STEPS: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub enum Spectrum {
    /// One wavelength, nm.
    Line(f64),
    /// A glowing body of this temperature, K (M. Planck 1900).
    Glow(f64),
    /// A white diode that looks like this temperature, K: a blue line at 450
    /// nm and a broad bell of its phosphor. A picture of such lamps, not a
    /// measured product.
    Diode(f64),
    /// The same power at every wavelength.
    Even,
    /// Measured: `(nm, power)`, by rising wavelength, straight in between.
    Table(Vec<[f64; 2]>),
}

/// The second radiation constant, µm·K (CODATA 2018).
const RADIATION: f64 = 14_387.77;
/// The blue line of a diode and how wide it is, nm.
const BLUE: [f64; 2] = [450.0, 9.0];
/// How wide the bell of a phosphor is.
const PHOSPHOR: f64 = 55.0;

fn bell(nm: f64, peak: f64, wide: f64) -> f64 {
    (-0.5 * ((nm - peak) / wide).powi(2)).exp()
}

fn glow(nm: f64, kelvin: f64) -> f64 {
    let um = nm * 1e-3;
    um.powi(-5) / ((RADIATION / (um * kelvin)).exp() - 1.0)
}

fn middle(i: usize) -> f64 {
    VISIBLE[0] + (i as f64 + 0.5) * (VISIBLE[1] - VISIBLE[0]) / STEPS as f64
}

fn seen(power: &dyn Fn(f64) -> f64) -> Colouring {
    let mut out = Colouring::default();
    for nm in (0..STEPS).map(middle) {
        out.add(eye(nm), power(nm));
    }
    out
}

/// The peak of the phosphor and the share of blue that look like `kelvin`.
fn mixed(kelvin: f64) -> [f64; 2] {
    let wanted = seen(&|nm| glow(nm, kelvin)).chart().unwrap_or([0.333; 2]);
    let blue = seen(&|nm| bell(nm, BLUE[0], BLUE[1]));
    let mut best = (f64::INFINITY, [580.0, 1.0]);
    for i in 0..=50 {
        let peak = 540.0 + 2.0 * f64::from(i);
        let phosphor = seen(&|nm| bell(nm, peak, PHOSPHOR));
        for k in 0..=700 {
            let share = 0.005 * f64::from(k);
            let mut both = phosphor;
            both.add(blue.xyz, share);
            let Some([x, y]) = both.chart() else { continue };
            let off = (x - wanted[0]).hypot(y - wanted[1]);
            if off < best.0 {
                best = (off, [peak, share]);
            }
        }
    }
    best.1
}

impl Spectrum {
    /// Its power in each step over the visible light, any scale.
    fn steps(&self) -> Vec<f64> {
        let all = (0..STEPS).map(middle);
        match self {
            Spectrum::Line(_) => Vec::new(),
            Spectrum::Glow(t) => all.map(|nm| glow(nm, *t)).collect(),
            Spectrum::Diode(t) => {
                let [peak, share] = mixed(*t);
                let of = |nm| bell(nm, peak, PHOSPHOR) + share * bell(nm, BLUE[0], BLUE[1]);
                all.map(of).collect()
            }
            Spectrum::Even => vec![1.0; STEPS],
            Spectrum::Table(points) => all.map(|nm| between(points, nm)).collect(),
        }
    }

    pub fn colouring(&self) -> Colouring {
        let mut out = Colouring::default();
        if let Spectrum::Line(nm) = self {
            out.add(eye(*nm), 1.0);
        }
        for (i, p) in self.steps().iter().enumerate() {
            out.add(eye(middle(i)), *p);
        }
        out
    }

    /// Ready to draw wavelengths from; `None` without power in visible light.
    pub(super) fn drawn(&self) -> Option<Drawn> {
        if let Spectrum::Line(nm) = self {
            let sound = (VISIBLE[0]..=VISIBLE[1]).contains(nm);
            return sound.then(|| Drawn {
                line: Some(*nm),
                sums: Vec::new(),
                lumens: LUMENS * eye(*nm)[1],
            });
        }
        let steps = self.steps();
        if steps.iter().any(|p| !p.is_finite() || *p < 0.0) {
            return None;
        }
        let whole: f64 = steps.iter().sum();
        let bright: f64 = (steps.iter().enumerate())
            .map(|(i, p)| p * eye(middle(i))[1])
            .sum();
        if whole <= 0.0 || bright <= 0.0 {
            return None;
        }
        let mut sum = 0.0;
        let sums = steps.iter().map(|p| {
            sum += p / whole;
            sum
        });
        Some(Drawn {
            line: None,
            sums: sums.collect(),
            lumens: LUMENS * bright / whole,
        })
    }
}

/// The value of `points` at `x`, straight between two; 0 outside.
pub(super) fn between(points: &[[f64; 2]], x: f64) -> f64 {
    let over = points.partition_point(|p| p[0] < x);
    match (over.checked_sub(1).map(|i| points[i]), points.get(over)) {
        (_, Some([at, v])) if *at == x => *v,
        (Some([a, va]), Some([b, vb])) => va + (vb - va) * (x - a) / (b - a),
        _ => 0.0,
    }
}

/// A spectrum to draw from.
#[derive(Clone, Debug)]
pub(super) struct Drawn {
    line: Option<f64>,
    /// The part of the power up to the end of each step.
    sums: Vec<f64>,
    /// Lumens in each watt of it.
    pub(super) lumens: f64,
}

impl Drawn {
    /// The wavelength below which the part `part` of the power lies.
    pub(super) fn nm(&self, part: f64) -> f64 {
        if let Some(nm) = self.line {
            return nm;
        }
        let i = self.sums.partition_point(|s| *s < part).min(STEPS - 1);
        let below = if i == 0 { 0.0 } else { self.sums[i - 1] };
        let own = self.sums[i] - below;
        let within = if own > 0.0 {
            ((part - below) / own).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let step = (VISIBLE[1] - VISIBLE[0]) / STEPS as f64;
        middle(i) + (within - 0.5) * step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_lights_have_their_known_colours() {
        // Even power is the white point of the chart; a glowing body of 2856
        // K is the standard light A (CIE 15): 0.4476, 0.4074.
        let known = [
            (Spectrum::Even, [1.0 / 3.0, 1.0 / 3.0]),
            (Spectrum::Glow(2856.0), [0.4476, 0.4074]),
            (Spectrum::Glow(6500.0), [0.3135, 0.3237]),
        ];
        for (light, want) in known {
            let [x, y] = light.colouring().chart().unwrap();
            assert!(
                (x - want[0]).hypot(y - want[1]) < 2.5e-3,
                "{light:?} {x} {y}"
            );
        }
        let t = Spectrum::Glow(4000.0).colouring().kelvin().unwrap();
        assert!((t - 4000.0).abs() < 1.0, "{t}");
        // Three lines, worked by a separate calculation.
        let at = |i: u32| 380.0 + 5.0 * f64::from(i);
        let one = |nm: f64| {
            bell(nm, 450.0, 10.0) + 1.6 * bell(nm, 540.0, 10.0) + 2.6 * bell(nm, 610.0, 10.0)
        };
        let three = Spectrum::Table((0..=80).map(|i| [at(i), one(at(i))]).collect());
        let [t, far] = three.colouring().like_glow().unwrap();
        assert!(
            (t - 2930.9).abs() < 8.0 && (far - 0.016124).abs() < 2e-4,
            "{t} {far}"
        );
        assert_eq!(Spectrum::Line(530.0).colouring().kelvin(), None);
    }

    #[test]
    fn a_white_diode_looks_like_its_temperature() {
        for want in [2700.0, 4000.0, 6500.0] {
            let light = Spectrum::Diode(want);
            let got = light.colouring().kelvin().unwrap();
            assert!((got / want - 1.0).abs() < 0.03, "{want} {got}");
            let lumens = light.drawn().unwrap().lumens;
            assert!((300.0..370.0).contains(&lumens), "{lumens}");
        }
    }

    #[test]
    fn wavelengths_are_drawn_by_their_power() {
        let d = Spectrum::Table(vec![[500.0, 1.0], [600.0, 1.0]])
            .drawn()
            .unwrap();
        assert!((d.nm(0.5) - 550.0).abs() < 1.0);
        assert!((d.nm(0.01) - 501.0).abs() < 1.0);
        let one = Spectrum::Line(555.0).drawn().unwrap();
        assert_eq!(one.nm(0.3), 555.0);
        assert!((one.lumens - 683.0).abs() < 7.0);
        assert!(Spectrum::Line(1000.0).drawn().is_none());
        assert!(Spectrum::Table(vec![[900.0, 1.0], [950.0, 1.0]])
            .drawn()
            .is_none());
    }

    #[test]
    fn a_warm_light_is_orange_on_the_screen() {
        let [r, g, b] = Spectrum::Glow(2000.0).colouring().on_screen();
        assert!(r == 255 && r > g && g > b, "{r} {g} {b}");
    }
}
