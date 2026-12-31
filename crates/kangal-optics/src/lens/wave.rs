// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wavefront behind a lens and what it makes of a fine pattern: how much
//! of its contrast is left (M. Born, E. Wolf, Principles of Optics, 9.1 and
//! 9.5; J. Goodman, Introduction to Fourier Optics, 7.4).

use super::beam::{even_places, Sight};
use super::image::{Bundle, End};
use super::zernike::zernike;
use crate::error::OpticsError;
use crate::least::fit;
use crate::polynomial::Bend;
use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, TAU};

/// The error of the wavefront of one point of the object, one colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub nm: f64,
    /// `(x, y, error)`: the place in the stop in parts of its opening, and
    /// how much longer the path is there than along the middle ray, in
    /// wavelengths.
    pub places: Vec<[f64; 3]>,
    /// The mean square error in wavelengths once its mean and its tilt are
    /// taken away: they move the image and do not spoil it.
    pub error: f64,
    /// The largest less the smallest error, likewise.
    pub range: f64,
    /// The height of the peak of the image of a point over that of a lens
    /// without errors (K. Strehl), 0 to 1.
    pub peak: f64,
    /// From how many lines per mm on nothing is seen: for lines square to
    /// the plane of axis and point (upright), and in it (level).
    pub limits: [f64; 2],
    /// How much its colour counts among others.
    pub weight: f64,
    /// Does light from the side of the pupil where x (first) or y is larger
    /// run to larger x or y behind it? 1 or -1; -1 when an image is made.
    pub turns: [f64; 2],
    /// The error as a smooth function, in wavelengths.
    smooth: Bend,
    /// Where light comes through the pupil, by cells of [`OPEN`] by
    /// [`OPEN`]; none: everywhere.
    open: Option<Vec<bool>>,
}

/// The highest power of the smooth function.
const DEGREE: usize = 8;
/// Rings of places for the means of the smooth function: with these the rings
/// themselves put a mean of spherical aberration off by 0.1 %.
const RINGS: usize = 48;
/// Cells across the pupil for the contrast.
const CELLS: usize = 96;
/// Cells across the pupil where rims cut it.
const OPEN: usize = 48;
/// A pupil this many mm away is as good as endlessly far.
const FAR: f64 = 1e5;
/// Two errors held against each other may differ by so much from cell to
/// cell, wavelengths.
const STEEPEST: f64 = 0.25;

impl Sight<'_> {
    /// The wavefront under `angle` for the colour `colour`, against a sphere
    /// about the point where the middle ray of the main colour meets the
    /// plane at `z`.
    pub fn wave(
        &self,
        angle: f64,
        colour: usize,
        z: f64,
        places: &[[f64; 2]],
    ) -> Result<Wave, OpticsError> {
        let own = self.colours.get(colour);
        let own = own.ok_or(OpticsError::Value("the colour"))?;
        let ray = |p: [f64; 2]| self.end(angle, p, colour, own);
        // A mirror may stand in the way of the middle: it says where the sphere
        // is all the same.
        let middle = self.past(angle, [0.0; 2], colour);
        let middle = middle.ok_or(OpticsError::NoRays)?;
        let main = self.past(angle, [0.0; 2], 0);
        let [x, y] = main.ok_or(OpticsError::NoRays)?.on(z);
        let about = DVec3::new(x, y, z);
        let radius = (z - self.first.exit).abs();
        let radius = if radius.is_finite() {
            radius.clamp(1e-3, FAR)
        } else {
            FAR
        };
        let index = own.indices[own.indices.len() - 1];
        // The path up to the sphere, on the side the light comes from.
        let path = |e: &End| {
            let away = e.at - about;
            let half = away.dot(e.along);
            let left = half * half - (away.length_squared() - radius * radius);
            (left >= 0.0).then(|| e.length + index * (-half - left.sqrt()))
        };
        let base = path(&middle).ok_or(OpticsError::NoRays)?;
        let one = |p: &[f64; 2]| {
            let longer = path(&ray(*p)?)? - base;
            Some([p[0], p[1], longer / (own.nm * 1e-6)])
        };
        let found: Vec<[f64; 3]> = places.iter().filter_map(one).collect();
        // The sines of the light at both ends of the pupil give the limit.
        let limit = |ends: [[f64; 2]; 2], axis: usize| {
            let [a, b] = ends.map(ray);
            let wide = (a?.along[axis] - b?.along[axis]).abs();
            Some(index * wide / (own.nm * 1e-6))
        };
        let inner = 0.999;
        let limits = [
            limit([[0.0, inner], [0.0, -inner]], 1),
            limit([[inner, 0.0], [-inner, 0.0]], 0),
        ];
        let around = 2.0 * self.first.image_aperture / (own.nm * 1e-6);
        let limits = limits.map(|l| l.map_or(around, |l| l / inner));
        let whole = found.len() == places.len();
        let mut wave = Wave::over(own.nm, found, limits, whole)?;
        wave.weight = self.weights[colour];
        // Well within the pupil: at its rim the light may be cut off.
        let sense = |a: [f64; 2], axis: usize| {
            let ends = [ray(a), ray(a.map(|v| -v))];
            match ends {
                [Some(p), Some(q)] if p.along[axis] > q.along[axis] => 1.0,
                _ => -1.0,
            }
        };
        wave.turns = [sense([0.3, 0.0], 0), sense([0.0, 0.3], 1)];
        if !whole {
            let at = |i: usize| (2.0 * i as f64 + 1.0) / OPEN as f64 - 1.0;
            let cells = (0..OPEN).flat_map(|i| (0..OPEN).map(move |k| [at(i), at(k)]));
            let comes = |p: [f64; 2]| p[0].hypot(p[1]) <= 1.0 && ray(p).is_some();
            wave.open = Some(cells.map(comes).collect());
        }
        Ok(wave)
    }
}

impl Wave {
    /// From errors in wavelengths at places spread evenly over the whole
    /// pupil ([`even_places`]).
    pub fn of(nm: f64, places: Vec<[f64; 3]>, limits: [f64; 2]) -> Result<Wave, OpticsError> {
        Wave::over(nm, places, limits, true)
    }

    /// `whole`: no place was left out because its light does not come through.
    fn over(
        nm: f64,
        places: Vec<[f64; 3]>,
        limits: [f64; 2],
        whole: bool,
    ) -> Result<Wave, OpticsError> {
        let smooth = Bend::through(1.0, DEGREE, &places).ok_or(OpticsError::NoRays)?;
        let rows: Vec<_> = places.iter().map(|p| vec![1.0, p[0], p[1]]).collect();
        let errors: Vec<_> = places.iter().map(|p| p[2]).collect();
        let flat = fit(&rows, &errors).ok_or(OpticsError::NoRays)?;
        let rest = |p: &[f64; 3]| p[2] - flat[0] - flat[1] * p[0] - flat[2] * p[1];
        // The error changes most at the rim, half a ring beyond the last
        // places: their mean alone comes out too small (by 2 % with 12 rings,
        // 15 % with 4). What the smooth function has more on many rings than
        // on these is added.
        let smoothed = |x: f64, y: f64| rest(&[x, y, smooth.at(x, y)]);
        let here: Vec<f64> = places.iter().map(|p| smoothed(p[0], p[1])).collect();
        let fine: Vec<f64> = match whole {
            true => (even_places(RINGS).iter())
                .map(|p| smoothed(p[0], p[1]))
                .collect(),
            false => here.clone(),
        };
        let rest: Vec<f64> = places.iter().map(rest).collect();
        let mean = |of: &dyn Fn(f64) -> f64| {
            let over = |all: &[f64]| all.iter().map(|w| of(*w)).sum::<f64>() / all.len() as f64;
            over(&rest) + over(&fine) - over(&here)
        };
        let square = mean(&|w| w * w) - mean(&|w| w).powi(2);
        let cos = mean(&|w| (TAU * w).cos());
        let sin = mean(&|w| (TAU * w).sin());
        let high = rest.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let low = rest.iter().copied().fold(f64::INFINITY, f64::min);
        Ok(Wave {
            nm,
            places,
            error: square.max(0.0).sqrt(),
            range: high - low,
            peak: (cos * cos + sin * sin).min(1.0),
            limits,
            weight: 1.0,
            turns: [-1.0; 2],
            smooth,
            open: None,
        })
    }

    /// Does light come through the pupil at this place?
    pub(super) fn is_open(&self, x: f64, y: f64) -> bool {
        if x * x + y * y > 1.0 {
            return false;
        }
        let cell = |v: f64| ((0.5 * (v + 1.0) * OPEN as f64) as usize).min(OPEN - 1);
        let own = |open: &Vec<bool>| open[cell(x) * OPEN + cell(y)];
        self.open.as_ref().is_none_or(own)
    }

    /// The smooth error at a place of the pupil, wavelengths.
    pub(super) fn at(&self, x: f64, y: f64) -> f64 {
        self.smooth.at(x, y)
    }

    /// Its parts after Zernike, in wavelengths ([`super::ZERNIKE_NAMES`]).
    pub fn parts(&self) -> Option<Vec<f64>> {
        let count = super::ZERNIKE_NAMES.len();
        let row = |p: &[f64; 3]| (1..=count).map(|j| zernike(j, [p[0], p[1]])).collect();
        let rows: Vec<Vec<f64>> = self.places.iter().map(row).collect();
        let errors: Vec<f64> = self.places.iter().map(|p| p[2]).collect();
        fit(&rows, &errors)
    }

    /// Is the error so large that the contrast comes from the rays and not
    /// from the wave?
    pub fn is_coarse(&self) -> bool {
        let steep = |i: usize| {
            let a = TAU * i as f64 / 24.0;
            let (_, [x, y]) = self.smooth.value_and_slope(0.9 * a.cos(), 0.9 * a.sin());
            x.hypot(y)
        };
        let most = (0..24).map(steep).fold(0.0, kangal_field::larger);
        let cell = 2.0 / CELLS as f64;
        2.0 * most * cell > STEEPEST
    }

    /// The part of the contrast left of a pattern of `lines` lines per mm in
    /// the image, `axis` 0: the pattern goes on along y (upright), 1: along
    /// x (level).
    pub fn contrast(&self, lines: f64, axis: usize) -> f64 {
        let [cos, sin] = self.transfer(lines, axis);
        cos.hypot(sin)
    }

    /// The same with how far the pattern is moved, as the cosine and the sine
    /// part: what the pupil and the pupil moved by the pattern have in
    /// common.
    fn transfer(&self, lines: f64, axis: usize) -> [f64; 2] {
        // At its limit the pupil is moved by its whole width, 2: half of it
        // to each side.
        let half = lines / self.limits[axis.min(1)];
        if !(0.0..1.0).contains(&half) {
            return [0.0; 2];
        }
        let (dx, dy) = if axis == 0 { (0.0, half) } else { (half, 0.0) };
        let (mut cos, mut sin, mut all) = (0.0, 0.0, 0usize);
        let at = |i: usize| (2.0 * i as f64 + 1.0) / CELLS as f64 - 1.0;
        let inside = |x: f64, y: f64| self.is_open(x, y);
        for i in 0..CELLS {
            for k in 0..CELLS {
                let (x, y) = (at(i), at(k));
                if inside(x, y) {
                    all += 1;
                }
                let (a, b) = ([x + dx, y + dy], [x - dx, y - dy]);
                if inside(a[0], a[1]) && inside(b[0], b[1]) {
                    let turn = TAU * (self.smooth.at(a[0], a[1]) - self.smooth.at(b[0], b[1]));
                    cos += turn.cos();
                    sin += turn.sin();
                }
            }
        }
        if all == 0 {
            return [0.0; 2];
        }
        [cos, sin].map(|v| v / all as f64)
    }
}

/// The contrast a lens without errors and with a round pupil leaves of a
/// pattern at the part `part` of its limit.
pub fn best_contrast(part: f64) -> f64 {
    if !(0.0..1.0).contains(&part) {
        return if part < 0.0 { 1.0 } else { 0.0 };
    }
    (part.acos() - part * (1.0 - part * part).sqrt()) / FRAC_PI_2
}

impl Bundle {
    /// The contrast the rays alone leave of a pattern of `lines` lines per
    /// mm in the plane at `z`, `axis` as in [`Wave::contrast`].
    pub fn contrast(&self, z: f64, lines: f64, axis: usize) -> f64 {
        let along = if axis == 0 { 1 } else { 0 };
        let (mut cos, mut sin, mut light) = (0.0, 0.0, 0.0);
        for e in &self.ends {
            let turn = TAU * lines * e.on(z)[along];
            cos += e.light * turn.cos();
            sin += e.light * turn.sin();
            light += e.light;
        }
        if light > 0.0 {
            cos.hypot(sin) / light
        } else {
            0.0
        }
    }
}

/// The contrast for several colours together, each by its weight: from their
/// waves while these are smooth enough, else from the rays times what the
/// pupil itself leaves.
pub fn contrast(waves: &[Wave], rays: &Bundle, z: f64, lines: f64, axis: usize) -> f64 {
    let all: f64 = waves.iter().map(|w| w.weight).sum();
    if all <= 0.0 {
        return 0.0;
    }
    if waves.iter().any(Wave::is_coarse) {
        let one = |w: &Wave| w.weight * best_contrast(lines / w.limits[axis.min(1)]);
        let pupil: f64 = waves.iter().map(one).sum();
        return rays.contrast(z, lines, axis) * pupil / all;
    }
    // Colours that are moved against each other blur the pattern.
    let (mut cos, mut sin) = (0.0, 0.0);
    for w in waves {
        let [c, s] = w.transfer(lines, axis);
        cos += w.weight * c;
        sin += w.weight * s;
    }
    (cos.hypot(sin) / all).min(1.0)
}
