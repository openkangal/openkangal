// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the light divides where two media meet (A. Fresnel; M. Born, E. Wolf,
//! Principles of Optics, 1.5 and 1.6.4; E. Hecht, Optics, 4.6 and 9.7), and
//! what a coating changes.

use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// What is on a surface light can pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Coating {
    /// Nothing: the light divides by the two indices alone.
    #[default]
    Bare,
    /// The part reflected and the part lost in the coating, measured or
    /// from its maker; the rest passes. Beyond the critical angle all but
    /// the lost part is reflected.
    Given { reflects: f64, absorbs: f64 },
    /// One layer of an index and a thickness in nm. A quarter of the
    /// wavelength is λ/(4·index).
    Layer { index: f64, thick: f64 },
    /// Two layers, the outer one first, laid on one another so many times.
    /// The outer side is that of the medium with the smaller index.
    Pairs { layers: [Film; 2], times: u16 },
}

/// A thin layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Film {
    pub index: f64,
    /// The imaginary part of its index: how strongly it swallows light.
    pub loss: f64,
    /// nm; 0: not there.
    pub thick: f64,
}

impl Film {
    /// A quarter of the wavelength `nm` thick within it.
    pub fn quarter(index: f64, nm: f64) -> Film {
        Film {
            index,
            loss: 0.0,
            thick: 0.25 * nm / index,
        }
    }
}

/// The parts of the light; what they lack to 1 stays in the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shares {
    pub reflected: f64,
    pub passed: f64,
}

/// A number with an imaginary part: re, im.
type Complex = [f64; 2];

fn times(a: Complex, b: Complex) -> Complex {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

fn plus(a: Complex, b: Complex) -> Complex {
    [a[0] + b[0], a[1] + b[1]]
}

fn square(a: Complex) -> f64 {
    a[0] * a[0] + a[1] * a[1]
}

fn over(a: Complex, b: Complex) -> Complex {
    let s = square(b);
    let t = times(a, [b[0], -b[1]]);
    [t[0] / s, t[1] / s]
}

/// The root with a positive imaginary part, or a positive number.
fn root(a: Complex) -> Complex {
    let size = square(a).sqrt();
    let re = (0.5 * (size + a[0])).max(0.0).sqrt();
    let im = (0.5 * (size - a[0])).max(0.0).sqrt();
    [if a[1] < 0.0 { -re } else { re }, im]
}

/// n·cos of the angle in a medium of index `n`, when n·sin is `s`.
fn leaning(n: Complex, s: f64) -> Complex {
    root(plus(times(n, n), [-s * s, 0.0]))
}

/// What of the wave is thrown back where the medium `a` meets `b`, for the two
/// polarisations; `s` is n·sin of the angle, the same on both sides.
fn thrown_back(a: Complex, b: Complex, s: f64) -> [Complex; 2] {
    let (ca, cb) = (leaning(a, s), leaning(b, s));
    let minus = |v: Complex| [-v[0], -v[1]];
    // Square to the plane of incidence, then in it.
    let across = over(plus(ca, minus(cb)), plus(ca, cb));
    let (pa, pb) = (
        times(times(b, b), ca), //
        times(times(a, a), cb),
    );
    let within = over(plus(pa, minus(pb)), plus(pa, pb));
    [across, within]
}

/// The part a metal of index `n` + i·`k` reflects of light without
/// polarisation that comes through a medium `from` under the cosine `cos`.
pub fn metal(from: f64, [n, k]: [f64; 2], cos: f64) -> f64 {
    let s = from * (1.0 - cos * cos).max(0.0).sqrt();
    let [a, b] = thrown_back([from, 0.0], [n, k], s);
    0.5 * (square(a) + square(b))
}

/// How light divides at layers, the first one met first, between `n1` and
/// `n2`: what is reflected and what passes, the mean of both polarisations.
/// Each layer is a matrix for the fields along the surface at its two sides
/// (F. Abelès; Born and Wolf, 1.6); `s` is n·sin of the angle.
pub fn stack(layers: impl Iterator<Item = Film>, [n1, n2]: [f64; 2], s: f64, nm: f64) -> Shares {
    // n·cos across the plane of incidence, n/cos within it.
    let admits = |n: Complex| {
        let lean = leaning(n, s);
        [lean, over(times(n, n), lean)]
    };
    let one = [1.0, 0.0];
    let nothing = [0.0, 0.0];
    let mut all = [[[one, nothing], [nothing, one]]; 2];
    for film in layers.filter(|f| f.thick > 0.0) {
        let n = [film.index, film.loss];
        let lean = leaning(n, s);
        let turn = TAU * film.thick / nm;
        let (re, im) = (turn * lean[0], turn * lean[1]);
        let cos = [re.cos() * im.cosh(), -re.sin() * im.sinh()];
        let sin = [re.sin() * im.cosh(), re.cos() * im.sinh()];
        // -i·sin.
        let sin = [sin[1], -sin[0]];
        for (own, e) in all.iter_mut().zip(admits(n)) {
            let layer = [[cos, over(sin, e)], [times(sin, e), cos]];
            let entry = |i: usize, k: usize| {
                let [a, b] = [0, 1].map(|j| times(own[i][j], layer[j][k]));
                plus(a, b)
            };
            *own = [[entry(0, 0), entry(0, 1)], [entry(1, 0), entry(1, 1)]];
        }
    }
    let (before, behind) = (admits([n1, 0.0]), admits([n2, 0.0]));
    let (mut reflected, mut passed) = (0.0, 0.0);
    for ((m, a), e) in all.iter().zip(before).zip(behind) {
        let b = plus(m[0][0], times(m[0][1], e));
        let c = plus(m[1][0], times(m[1][1], e));
        let ab = times(a, b);
        let sum = plus(ab, c);
        reflected += 0.5 * square(over(plus(ab, [-c[0], -c[1]]), sum));
        passed += 0.5 * 4.0 * a[0] * e[0] / square(sum);
    }
    Shares { reflected, passed }
}

impl Coating {
    /// How light of the wavelength `nm`, half of it in each polarisation,
    /// divides on the way from index `n1` to `n2` under the cosine `cos`.
    pub fn shares(&self, n1: f64, n2: f64, cos: f64, nm: f64) -> Shares {
        let cos = cos.abs().min(1.0);
        let s = n1 * (1.0 - cos * cos).sqrt();
        let total = s >= n2;
        let rest = |reflected: f64| Shares {
            reflected,
            passed: 1.0 - reflected,
        };
        match *self {
            Coating::Given { reflects, absorbs } => {
                let absorbs = absorbs.clamp(0.0, 1.0);
                let reflected = if total { 1.0 } else { reflects };
                let reflected = reflected.clamp(0.0, 1.0 - absorbs);
                Shares {
                    reflected,
                    passed: 1.0 - absorbs - reflected,
                }
            }
            // Light that nears the angle of the whole reflection from far
            // along the face, where the fields within it have no limit.
            _ if cos < 1e-9 => rest(1.0),
            Coating::Pairs { layers, times } => {
                let all = std::iter::repeat_n(layers, usize::from(times)).flatten();
                match n1 <= n2 {
                    true => stack(all, [n1, n2], s, nm),
                    false => {
                        let [outer, inner] = layers;
                        let all = std::iter::repeat_n([inner, outer], usize::from(times));
                        stack(all.flatten(), [n1, n2], s, nm)
                    }
                }
            }
            _ if total => rest(1.0),
            Coating::Bare => {
                let [a, b] = thrown_back([n1, 0.0], [n2, 0.0], s);
                rest(0.5 * (square(a) + square(b)))
            }
            Coating::Layer { index, thick } => {
                let layer = [index, 0.0];
                let above = thrown_back([n1, 0.0], layer, s);
                let below = thrown_back(layer, [n2, 0.0], s);
                // Once down and up through the layer.
                let lean = leaning(layer, s);
                let turn = 2.0 * TAU * thick / nm;
                let fade = (-turn * lean[1]).exp();
                let (sin, cosine) = (turn * lean[0]).sin_cos();
                let phase = [fade * cosine, fade * sin];
                let whole = |a: Complex, b: Complex| {
                    let far = times(b, phase);
                    square(over(plus(a, far), plus([1.0, 0.0], times(a, far))))
                };
                rest(0.5 * (whole(above[0], below[0]) + whole(above[1], below[1])))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reflected(c: Coating, n1: f64, n2: f64, degrees: f64) -> f64 {
        let cos = degrees.to_radians().cos();
        c.shares(n1, n2, cos, 550.0).reflected
    }

    #[test]
    fn bare_glass_reflects_four_percent() {
        assert!((reflected(Coating::Bare, 1.0, 1.5, 0.0) - 0.04).abs() < 1e-12);
        // Brewster: only one polarisation is left, ((n² - 1)/(n² + 1))².
        let at = 1.5f64.atan().to_degrees();
        let one: f64 = (2.25 - 1.0) / (2.25 + 1.0);
        assert!((reflected(Coating::Bare, 1.0, 1.5, at) - 0.5 * one * one).abs() < 1e-12);
        // Almost along the surface everything is reflected.
        assert!(reflected(Coating::Bare, 1.0, 1.5, 89.999) > 0.999);
        assert_eq!(reflected(Coating::Bare, 1.5, 1.0, 45.0), 1.0);
    }

    #[test]
    fn a_quarter_wave_layer_reflects_little() {
        // ((n0·ns - n1²)/(n0·ns + n1²))² (Hecht, 9.7.2).
        let layer = Coating::Layer {
            index: 1.38,
            thick: 550.0 / (4.0 * 1.38),
        };
        let want: f64 = (1.52 - 1.38 * 1.38) / (1.52 + 1.38 * 1.38);
        assert!((reflected(layer, 1.0, 1.52, 0.0) - want * want).abs() < 1e-12);
        // Of half a wave nothing is seen.
        let half = Coating::Layer {
            index: 1.38,
            thick: 550.0 / (2.0 * 1.38),
        };
        let bare = reflected(Coating::Bare, 1.0, 1.52, 0.0);
        assert!((reflected(half, 1.0, 1.52, 0.0) - bare).abs() < 1e-12);
        // Without thickness it is not there, at any angle.
        let none = Coating::Layer {
            index: 1.38,
            thick: 0.0,
        };
        let bare = reflected(Coating::Bare, 1.0, 1.52, 50.0);
        assert!((reflected(none, 1.0, 1.52, 50.0) - bare).abs() < 1e-12);
    }

    fn pairs(times: u16) -> Coating {
        Coating::Pairs {
            layers: [Film::quarter(2.35, 550.0), Film::quarter(1.46, 550.0)],
            times,
        }
    }

    /// Quarter waves one on the other: ((1 - y)/(1 + y))² with
    /// y = 1.52·(2.35/1.46)^(2·p) (J. Wyant, Multilayer Films).
    #[test]
    fn pairs_of_layers_make_a_mirror() {
        for (times, want) in [(1, 0.353_996_62), (4, 0.943_258_05), (8, 0.998_704_33)] {
            let c = pairs(times);
            assert!((reflected(c, 1.0, 1.52, 0.0) - want).abs() < 1e-7);
            // Light from the glass meets them the other way round.
            assert!((reflected(c, 1.52, 1.0, 0.0) - want).abs() < 1e-7);
        }
        // The mean of 0.968242 and 0.816735.
        let slanted = reflected(pairs(4), 1.0, 1.52, 45.0);
        assert!((slanted - 0.892_488_5).abs() < 1e-5, "{slanted}");
        // Beyond the critical angle nothing passes, whatever lies between.
        let s = pairs(4).shares(1.52, 1.0, 0.5, 550.0);
        assert!((s.reflected - 1.0).abs() < 1e-9 && s.passed.abs() < 1e-12);
    }

    #[test]
    fn a_layer_of_the_stack_is_the_single_layer() {
        let film = Film {
            index: 1.38,
            loss: 0.0,
            thick: 120.0,
        };
        let two = Coating::Pairs {
            layers: [film, Film::default()],
            times: 1,
        };
        let one = Coating::Layer {
            index: 1.38,
            thick: 120.0,
        };
        for degrees in [0.0, 30.0, 70.0] {
            let [a, b] = [one, two].map(|c| reflected(c, 1.0, 1.52, degrees));
            assert!((a - b).abs() < 1e-12, "{degrees}: {a} {b}");
        }
    }

    #[test]
    fn a_layer_swallows_light() {
        let film = Film {
            index: 3.0,
            loss: 0.1,
            thick: 100.0,
        };
        let s = stack(std::iter::once(film), [1.0, 1.52], 0.0, 550.0);
        assert!((s.reflected - 0.125_932).abs() < 1e-6, "{s:?}");
        assert!((s.passed - 0.659_676).abs() < 1e-6, "{s:?}");
    }

    #[test]
    fn given_numbers_are_kept() {
        let c = Coating::Given {
            reflects: 0.3,
            absorbs: 0.1,
        };
        let s = c.shares(1.0, 1.5, 0.7, 500.0);
        assert!((s.reflected - 0.3).abs() < 1e-15 && (s.passed - 0.6).abs() < 1e-15);
        let beyond = c.shares(1.5, 1.0, 0.1, 500.0);
        assert!((beyond.reflected - 0.9).abs() < 1e-15 && beyond.passed.abs() < 1e-15);
    }

    /// Aluminium at 550 nm, n = 0.789, k = 5.85 (K. McPeak and others, ACS
    /// Photonics 2, 326, 2015): ((n - 1)² + k²)/((n + 1)² + k²).
    #[test]
    fn a_metal_reflects_by_both_its_numbers() {
        let (n, k): (f64, f64) = (0.789, 5.85);
        let want = ((n - 1.0).powi(2) + k * k) / ((n + 1.0).powi(2) + k * k);
        assert!((metal(1.0, [n, k], 1.0) - want).abs() < 1e-12);
        assert!(want > 0.91 && want < 0.92);
    }
}
