// SPDX-License-Identifier: AGPL-3.0-or-later
//! The largest response to a shaking of the base that is given by its
//! response spectrum: the largest acceleration of a single mass, by its
//! natural frequency and damping.
//!
//! Mode `k` moves by at most `f_k S(f_k, z_k) / w_k²`. The modes that are not
//! there are stiffer than the shaking is fast: they go along with the peak of
//! the ground itself (**missing mass**), at another time than the others.

use crate::excitation::check_forces;
use crate::patterns::{combined, fits, sum, Form};
use crate::{Combination, Curve, Directions, Layout, Modes, Quantity, ResponseError};

/// A response spectrum: accelerations over the frequency (Hz) for one or
/// several damping ratios.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignSpectrum {
    /// By rising damping ratio.
    curves: Vec<(f64, Curve)>,
}

impl DesignSpectrum {
    /// The same curve whatever the damping.
    pub fn new(curve: Curve) -> Result<DesignSpectrum, ResponseError> {
        DesignSpectrum::by_damping(vec![(0.05, curve)])
    }

    /// Curves for several damping ratios; between them it is read along the
    /// logarithm of the ratio, beyond them the nearest one counts.
    pub fn by_damping(mut curves: Vec<(f64, Curve)>) -> Result<DesignSpectrum, ResponseError> {
        curves.sort_by(|a, b| a.0.total_cmp(&b.0));
        let sound = |(z, c): &(f64, Curve)| *z > 0.0 && z.is_finite() && c.is_never_negative();
        let apart = curves.windows(2).all(|w| w[1].0 > w[0].0);
        if curves.is_empty() || !apart || !curves.iter().all(sound) {
            return Err(ResponseError::BadValue("the response spectrum"));
        }
        Ok(DesignSpectrum { curves })
    }

    /// The acceleration of a mass with this frequency and damping ratio.
    pub fn at(&self, frequency: f64, ratio: f64) -> f64 {
        let next = self.curves.partition_point(|c| c.0 <= ratio);
        let value = |i: usize| self.curves[i].1.at(frequency);
        if next == 0 || next == self.curves.len() {
            return value(next.max(1) - 1);
        }
        let (low, high) = (self.curves[next - 1].0, self.curves[next].0);
        let part = (ratio / low).ln() / (high / low).ln();
        value(next - 1) * (1.0 - part) + value(next) * part
    }

    /// The acceleration of the ground: that of very stiff parts, at the
    /// highest frequency of the table.
    pub fn of_ground(&self) -> f64 {
        let (ratio, curve) = &self.curves[0];
        self.at(curve.range()[1], *ratio)
    }

    /// The frequencies its curves have points at.
    fn known(&self) -> impl Iterator<Item = f64> + '_ {
        let all = self.curves.iter().flat_map(|c| c.1.points());
        all.map(|p| p[0]).filter(|f| *f > 0.0)
    }

    /// From this frequency on a mass with this damping goes with the ground:
    /// the curve stays within 1 % of its end.
    fn stiff_from(&self, ratio: f64) -> f64 {
        const SAME: f64 = 0.01;
        let ground = self.of_ground();
        let away = |f: &f64| (self.at(*f, ratio) - ground).abs() > SAME * ground;
        let last = self.known().filter(away).fold(0.0, kangal_field::larger);
        let after = self.known().filter(|f| *f > last);
        after.fold(f64::INFINITY, f64::min)
    }
}

/// How the parts of a motion that is much stiffer than the shaking is fast
/// add up with the others: it goes along with the ground, and so do all like
/// it, at one time and with their signs. R. Morante and Y. Wang,
/// BNL-NUREG-66410.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stiff {
    /// As if they came by chance too: too low where stiff motions count.
    #[default]
    ByChance,
    /// The part in step grows from 0 to 1 between two frequencies that the
    /// spectrum has (A. K. Gupta).
    ByFrequency,
    /// It is the ground's acceleration over that of the motion (D. W. Lindley
    /// and J. R. Yow).
    ByGround,
}

impl Stiff {
    /// The part of each motion that goes in step with the ground.
    fn in_step(self, modes: &Modes, s: &DesignSpectrum) -> Vec<f64> {
        let ground = s.of_ground();
        let of = |k: usize| {
            let (f, ratio) = (modes.frequency(k), modes.ratio(k));
            let points = || s.known().map(|x| (x, s.at(x, ratio)));
            match self {
                Stiff::ByChance => 0.0,
                Stiff::ByFrequency => {
                    let most = points().map(|p| p.1).fold(0.0, kangal_field::larger);
                    // Both without their factor of a turn.
                    let fastest = points().map(|p| p.1 / p.0).fold(0.0, kangal_field::larger);
                    // Without a hill it does not say where the ground begins.
                    match most > HILL * ground {
                        true => grown(f, most / fastest, s.stiff_from(ratio)),
                        false => 0.0,
                    }
                }
                Stiff::ByGround => {
                    let top = points().max_by(|a, b| a.1.total_cmp(&b.1));
                    let own = s.at(f, ratio);
                    match top {
                        Some(top) if f > top.0 && own > 0.0 => (ground / own).min(1.0),
                        _ => 0.0,
                    }
                }
            }
        };
        (0..modes.len()).map(of).collect()
    }
}

/// So many times the ground a spectrum rises to at least.
const HILL: f64 = 1.05;

/// The part in step at `f`: none up to `from`, all of it from two thirds of
/// the way to `stiff` on.
fn grown(f: f64, from: f64, stiff: f64) -> f64 {
    let all = (from + 2.0 * stiff) / 3.0;
    if f >= all {
        1.0
    } else if f <= from {
        0.0
    } else {
        (f / from).ln() / (all / from).ln()
    }
}

/// A shaking along one direction.
#[derive(Clone, Debug)]
pub struct Shaken {
    /// As in [`crate::Excitation::forces`], for a base.
    pub forces: Vec<f64>,
    pub spectrum: DesignSpectrum,
    /// Times the spectrum.
    pub scale: f64,
}

/// The rules of a study by spectrum.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpectrumCase {
    pub combination: Combination,
    pub directions: Directions,
    /// Leaves out the part of the modes that are not there.
    pub without_missing_mass: bool,
    pub stiff: Stiff,
}

/// The largest value of every node, or of the single numbers. `patterns` in
/// the order of [`Layout`], an excitation for each of `shaken`; `quantity` is
/// the displacement (also for stresses) or the acceleration seen from
/// outside.
pub fn spectrum(
    modes: &Modes,
    shaken: &[Shaken],
    case: &SpectrumCase,
    patterns: &[&[f64]],
    (form, quantity): (Form, Quantity),
) -> Result<Vec<f64>, ResponseError> {
    if quantity == Quantity::Velocity {
        return Err(ResponseError::BadValue("a velocity by a spectrum"));
    }
    let layout = Layout {
        modes: modes.len(),
        excitations: shaken.len(),
    };
    fits(patterns.len(), layout.count())?;
    if (0..modes.len()).any(|k| modes.omega(k) == 0.0) {
        return Err(ResponseError::BadValue(
            "a spectrum of a base for a structure that nothing holds",
        ));
    }
    let together = case.combination.matrix(modes);
    let mut of_directions = Vec::with_capacity(shaken.len());
    for (e, s) in shaken.iter().enumerate() {
        check(s, modes.len())?;
        let mut parts = Vec::with_capacity(modes.len());
        let in_step = case.stiff.in_step(modes, &s.spectrum);
        // What goes with the ground, all of it at one time.
        let mut stiff = match case.without_missing_mass {
            true => vec![0.0; layout.count()],
            false => missing(s, layout, e, quantity),
        };
        for k in 0..modes.len() {
            let mut weights = vec![0.0; layout.count()];
            let own = largest(modes, s, k, quantity);
            stiff[k] += in_step[k] * own;
            weights[k] = own * (1.0 - in_step[k] * in_step[k]).max(0.0).sqrt();
            parts.push(sum(patterns, &weights)?);
        }
        let mut values = combined(&parts, case.combination, form, &together);
        if stiff.iter().any(|w| *w != 0.0) {
            let stiff = sum(patterns, &stiff)?;
            for (v, m) in values.iter_mut().zip(stiff.chunks_exact(form.width())) {
                *v = kangal_field::largest([*v * *v + form.product(m, m)]).sqrt();
            }
        }
        of_directions.push(values);
    }
    let count = of_directions.first().map_or(0, Vec::len);
    let node = |n: usize| {
        let each: Vec<f64> = of_directions.iter().map(|v| v[n]).collect();
        case.directions.together(&each)
    };
    Ok((0..count).map(node).collect())
}

pub(crate) fn check(s: &Shaken, modes: usize) -> Result<(), ResponseError> {
    if !(s.scale >= 0.0 && s.scale.is_finite()) {
        return Err(ResponseError::BadValue("the scale of a spectrum"));
    }
    check_forces(&s.forces, modes)
}

/// The largest weight of mode `k`, with the sign it has beside the others.
pub(crate) fn largest(modes: &Modes, s: &Shaken, k: usize, quantity: Quantity) -> f64 {
    let force = s.forces[k] * s.scale * s.spectrum.at(modes.frequency(k), modes.ratio(k));
    match quantity {
        Quantity::Displacement => force / modes.omega(k).powi(2),
        // The spring pulls back.
        _ => -force,
    }
}

/// The weights of the stiff part of excitation `e`, which moves with the
/// ground.
pub(crate) fn missing(s: &Shaken, layout: Layout, e: usize, quantity: Quantity) -> Vec<f64> {
    let ground = s.scale * s.spectrum.of_ground();
    let mut out = vec![0.0; layout.count()];
    if quantity == Quantity::Displacement {
        out[layout.rest(e)] = ground;
    } else {
        // The ground, less the part of it that moves in the modes.
        out[layout.carried(e)] = ground;
        out.iter_mut()
            .zip(&s.forces)
            .for_each(|(o, f)| *o = f * ground);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three motions of 2, 8 and 20 Hz with 40, 30 and 20, and 5 that is not
    /// there: 48.7074 by chance, 37.5231 in step.
    #[test]
    fn stiff_motions_go_with_the_ground() {
        let from = 0.9 * 9.80665 / (std::f64::consts::TAU * 0.441_299);
        let f = [2.0, 8.0, 20.0];
        let q = f.map(|f| grown(f, from, 33.0));
        assert!(q[0] == 0.0 && (q[1] - 0.465_380).abs() < 1e-5, "{q:?}");
        assert!((q[2] - 0.928_085).abs() < 1e-5, "{q:?}");
        let r = [40.0, 30.0, 20.0];
        let step: f64 = 5.0 + r.iter().zip(&q).map(|(r, q)| r * q).sum::<f64>();
        assert!((step - 37.5231).abs() < 1e-3, "{step}");
        let left: Vec<f64> = (r.iter().zip(&q))
            .map(|(r, q)| r * (1.0 - q * q).sqrt())
            .collect();
        let mut square = step * step;
        for i in 0..3 {
            for j in 0..3 {
                square += crate::correlation([f[i], 0.05], [f[j], 0.05]) * left[i] * left[j];
            }
        }
        assert!((square.sqrt() - 61.4849).abs() < 1e-3, "{}", square.sqrt());
    }

    /// 0.3 g of the ground under a hill of 0.9 g.
    #[test]
    fn a_spectrum_says_what_is_stiff() {
        let points = vec![
            [1.0, 0.45],
            [3.0, 0.9],
            [8.0, 0.9],
            [33.0, 0.3],
            [100.0, 0.3],
        ];
        let curve = Curve::new(points, crate::Interpolation::Log).unwrap();
        let s = DesignSpectrum::new(curve).unwrap();
        assert_eq!(s.stiff_from(0.05), 33.0);
        let modes = Modes::new(&[2.0, 8.5, 60.0], &crate::Damping::of_ratio(0.05)).unwrap();
        let q = Stiff::ByFrequency.in_step(&modes, &s);
        assert!(
            q[0] == 0.0 && q[1] > 0.0 && q[1] < 1.0 && q[2] == 1.0,
            "{q:?}"
        );
        let q = Stiff::ByGround.in_step(&modes, &s);
        assert!(q[0] == 0.0 && q[2] == 1.0, "{q:?}");
        assert_eq!(Stiff::ByChance.in_step(&modes, &s), [0.0; 3]);
        let even = DesignSpectrum::new(Curve::constant(1.0)).unwrap();
        assert_eq!(Stiff::ByFrequency.in_step(&modes, &even), [0.0; 3]);
    }
}
