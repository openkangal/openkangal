// SPDX-License-Identifier: AGPL-3.0-or-later
//! The image of a point: what the wave behind the lens makes of it (M. Born,
//! E. Wolf, Principles of Optics, 8.8 and 9.1). The field in the picture is
//! the sum of the pupil's cells, each with the phase of its error and of its
//! way to the place looked at. Both sums, over x and over y, are taken one
//! after the other, so the net of the picture can be chosen freely.

use super::wave::Wave;
use crate::least::fit;
use std::f64::consts::TAU;

/// Light around the place where the middle ray of the main colour lands.
#[derive(Clone, Debug, PartialEq)]
pub struct PointImage {
    /// mm from one place to the next.
    pub step: f64,
    /// Places to each side of the middle.
    pub half: usize,
    /// Of the light that comes through the lens the part on each mm², by
    /// rising y and in each row by rising x.
    pub light: Vec<f64>,
}

/// Cells across the pupil.
const CELLS: usize = 96;
/// A cell the rim goes through is looked at in so many parts each way.
const FINE: usize = 8;
/// Places to each side of the middle, and how far they go: in parts of the
/// finest pattern the lens can show.
const HALF: usize = 50;
const REACH: f64 = 10.0;

fn centre(i: usize) -> f64 {
    (2.0 * i as f64 + 1.0) / CELLS as f64 - 1.0
}

/// How much of a cell of the pupil is open.
fn cover(wave: &Wave, x: f64, y: f64) -> f64 {
    let cell = 2.0 / CELLS as f64;
    let part = |k: usize| ((k as f64 + 0.5) / FINE as f64 - 0.5) * cell;
    let mut open = 0;
    for i in 0..FINE {
        for k in 0..FINE {
            open += usize::from(wave.is_open(x + part(i), y + part(k)));
        }
    }
    open as f64 / (FINE * FINE) as f64
}

/// The image of a point in several colours, each by its weight. `None` when
/// the wave is too rough for it: then the spots of the rays tell more.
pub fn image_of_point(waves: &[Wave]) -> Option<PointImage> {
    let all: f64 = waves.iter().map(|w| w.weight).sum();
    if waves.is_empty() || all <= 0.0 || waves.iter().any(Wave::is_coarse) {
        return None;
    }
    let finest = waves.iter().flat_map(|w| w.limits);
    let finest = finest.fold(f64::INFINITY, f64::min);
    if !(finest.is_finite() && finest > 0.0) {
        return None;
    }
    let step = REACH / finest / HALF as f64;
    let side = 2 * HALF + 1;
    let mut light = vec![0.0; side * side];
    for wave in waves.iter().filter(|w| w.weight > 0.0) {
        for (sum, own) in light.iter_mut().zip(of_one(wave, step)?) {
            *sum += wave.weight / all * own;
        }
    }
    Some(PointImage {
        step,
        half: HALF,
        light,
    })
}

/// Of one colour, for light of 1 through the lens.
fn of_one(wave: &Wave, step: f64) -> Option<Vec<f64>> {
    let side = 2 * HALF + 1;
    // Half the limits: turns of the phase for each mm in the picture at the
    // rim of the pupil. The limits are for y first, `turns` for x.
    let rate = [
        0.5 * wave.limits[1] * wave.turns[0],
        0.5 * wave.limits[0] * wave.turns[1],
    ];
    let away = |k: usize| (k as f64 - HALF as f64) * step;
    // Down each column of the pupil first: [column][row of the picture].
    let mut columns = vec![[0.0; 2]; CELLS * side];
    let mut open = 0.0;
    for i in 0..CELLS {
        let x = centre(i);
        for j in 0..CELLS {
            let y = centre(j);
            let share = cover(wave, x, y);
            if share == 0.0 {
                continue;
            }
            open += share;
            let phase = wave.at(x, y);
            for k in 0..side {
                let (sin, cos) = (TAU * (phase + rate[1] * y * away(k))).sin_cos();
                let own = &mut columns[i * side + k];
                own[0] += share * cos;
                own[1] += share * sin;
            }
        }
    }
    if open == 0.0 {
        return None;
    }
    let cell = (2.0 / CELLS as f64).powi(2);
    // The whole plane gets as much light as comes through the pupil.
    let scale = cell * (rate[0] * rate[1]).abs() / open;
    let mut out = Vec::with_capacity(side * side);
    for k in 0..side {
        for m in 0..side {
            let mut sum = [0.0; 2];
            for i in 0..CELLS {
                let (sin, cos) = (TAU * rate[0] * centre(i) * away(m)).sin_cos();
                let [re, im] = columns[i * side + k];
                sum[0] += re * cos - im * sin;
                sum[1] += re * sin + im * cos;
            }
            out.push(scale * (sum[0] * sum[0] + sum[1] * sum[1]));
        }
    }
    Some(out)
}

impl PointImage {
    /// The light at a place of the net, `[x, y]` from its middle.
    pub fn at(&self, [x, y]: [i32; 2]) -> f64 {
        let side = 2 * self.half + 1;
        let place = |v: i32| usize::try_from(v + self.half as i32).ok();
        let (Some(m), Some(k)) = (place(x), place(y)) else {
            return 0.0;
        };
        if m >= side || k >= side {
            return 0.0;
        }
        self.light[k * side + m]
    }

    /// Of all the light the part within each of `count` even circles about
    /// the middle of the light, `(radius, part)`.
    pub fn gathered(&self, count: usize) -> Vec<[f64; 2]> {
        /// Parts of a cell of the net each way.
        const PARTS: usize = 4;
        let half = self.half as i32;
        let cells = || (-half..=half).flat_map(|y| (-half..=half).map(move |x| [x, y]));
        let (mut sum, mut middle) = (0.0, [0.0; 2]);
        for [x, y] in cells() {
            let own = self.at([x, y]);
            sum += own;
            middle[0] += own * f64::from(x);
            middle[1] += own * f64::from(y);
        }
        if sum <= 0.0 {
            return Vec::new();
        }
        let middle = middle.map(|v| v / sum);
        let far = middle[0].abs().max(middle[1].abs());
        let reach = f64::from(half) - far;
        if reach <= 0.0 {
            return Vec::new();
        }
        let mut rings = vec![0.0; count + 1];
        let part = |k: usize| (k as f64 + 0.5) / PARTS as f64 - 0.5;
        for [x, y] in cells() {
            let own = self.at([x, y]) * (self.step / PARTS as f64).powi(2);
            for i in 0..PARTS {
                for k in 0..PARTS {
                    let r = (f64::from(x) + part(i) - middle[0])
                        .hypot(f64::from(y) + part(k) - middle[1]);
                    let ring = (r / reach * count as f64).ceil() as usize;
                    if ring <= count {
                        rings[ring] += own;
                    }
                }
            }
        }
        let mut within = 0.0;
        let circle = |(k, own): (usize, &f64)| {
            within += own;
            let r = self.step * reach * k as f64 / count as f64;
            [r, within.min(1.0)]
        };
        rings.iter().enumerate().map(circle).collect()
    }
}

impl Wave {
    /// How high the image of a point peaks over that of a lens without errors
    /// when the plane is `behind` mm farther along the light, 0 to 1.
    pub fn peak_at(&self, behind: f64) -> f64 {
        let cell = |k: usize| [centre(k / CELLS), centre(k % CELLS)];
        let cells = (0..CELLS * CELLS).map(cell);
        let open: Vec<[f64; 2]> = cells.filter(|[x, y]| self.is_open(*x, *y)).collect();
        // The sine to the light of a place, against the middle ray. The way to
        // a plane farther on is shorter for steep light: dz·(1 - u²/2).
        let sine = 0.5 * self.nm * 1e-6;
        let slope = self.limits.map(|l| l * sine);
        let error = |[x, y]: [f64; 2]| {
            let square = (slope[1] * x).powi(2) + (slope[0] * y).powi(2);
            self.at(x, y) - 0.5 * behind * square / (self.nm * 1e-6)
        };
        let errors: Vec<f64> = open.iter().map(|p| error(*p)).collect();
        // A tilt only moves the image.
        let rows: Vec<Vec<f64>> = open.iter().map(|p| vec![1.0, p[0], p[1]]).collect();
        let Some(flat) = fit(&rows, &errors) else {
            return f64::NAN;
        };
        let (mut cos, mut sin) = (0.0, 0.0);
        for ([x, y], e) in open.iter().zip(&errors) {
            let turn = TAU * (e - flat[1] * x - flat[2] * y);
            cos += turn.cos();
            sin += turn.sin();
        }
        let count = open.len() as f64;
        (cos * cos + sin * sin) / (count * count)
    }

    /// How far a plane may be moved, mm, until a lens without errors loses a
    /// fifth of its peak: a quarter wave at the rim, 2·λ·N².
    pub fn depth(&self) -> f64 {
        // One line of the finest pattern is λ·N wide.
        let finest = 0.5 * (self.limits[0] + self.limits[1]);
        2.0 / (finest * finest * self.nm * 1e-6)
    }
}
