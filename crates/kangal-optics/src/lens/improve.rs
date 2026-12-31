// SPDX-License-Identifier: AGPL-3.0-or-later
//! A better lens from one there is: first a wide search over its radii and
//! distances (`kangal_optimize`), then steps down to the smallest spots by damped
//! least squares (K. Levenberg 1944; for lenses W. Smith, Modern Optical
//! Engineering, chapter on automatic design). The last bent surface always
//! takes the radius that keeps the focal length.

use super::beam::{even_places, Beam, Sight};
use super::image::best_focus;
use super::rows::LensRow;
use crate::error::OpticsError;
use crate::least::fit;
use kangal_optimize::{search, Answer, Goal, Sense, Settings, Study, Variable};

/// What is wanted of the lens.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub focal: f64,
    pub beam: Beam,
    /// The largest angle of the field.
    pub angle: f64,
    /// Wavelengths, the main one first.
    pub nm: Vec<f64>,
    /// May radii, distances and conics change?
    pub radii: bool,
    pub distances: bool,
    pub conics: bool,
    /// May a piece get another glass of the list?
    pub glasses: bool,
    /// The least thickness of glass in the middle and at the rim, and the
    /// least air between two lenses, mm.
    pub least_glass: f64,
    pub least_air: f64,
    /// Lenses tried in the wide search; 0: only the steps down.
    pub tries: usize,
    pub seed: u64,
}

/// What came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Improved {
    pub row: LensRow,
    /// The mean radius of the spots before and after, mm.
    pub before: f64,
    pub after: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Knob {
    /// Turned as 1/radius: a plane is nothing special.
    Curve(usize),
    Distance(usize),
    Conic(usize),
}

/// Rings of rays while looking.
const RINGS: usize = 3;
/// The field angles looked at, in parts of the largest.
const PARTS: [f64; 3] = [0.0, 0.7, 1.0];
/// mm: a ray that does not come through counts as this far off.
const LOST: f64 = 2.0;
/// Steps down at most, and tries for each.
const STEPS: usize = 60;
const TRIES: usize = 8;

impl Wish {
    fn knobs(&self, row: &LensRow, last: usize) -> Vec<Knob> {
        let mut out = Vec::new();
        for (i, r) in row.rows.iter().enumerate() {
            let after = r.has_glass();
            let before = i > 0 && row.rows[i - 1].has_glass();
            if after || before {
                if self.radii && i != last {
                    out.push(Knob::Curve(i));
                }
                if self.conics {
                    out.push(Knob::Conic(i));
                }
            }
            if self.distances && i + 1 < row.rows.len() {
                out.push(Knob::Distance(i));
            }
        }
        out
    }

    fn range(&self, row: &LensRow, knob: Knob) -> [f64; 2] {
        let now = read(row, knob);
        match knob {
            Knob::Curve(_) => [now - 0.6 / self.focal.abs(), now + 0.6 / self.focal.abs()],
            Knob::Distance(i) => {
                let least = self.least(row, i);
                [(0.5 * now).max(least), (2.0 * now).max(2.0 * least)]
            }
            Knob::Conic(_) => [now - 1.5, now + 1.5],
        }
    }

    fn least(&self, row: &LensRow, i: usize) -> f64 {
        if row.rows[i].has_glass() {
            self.least_glass
        } else {
            self.least_air
        }
    }

    /// Gives surface `last` the radius with which the lens has the focal
    /// length wanted.
    fn focused(&self, row: &mut LensRow, last: usize) -> Result<(), OpticsError> {
        row.rows[last].radius = 0.0;
        let flat = open(row).system()?;
        let colour = flat.colour(self.nm[0])?;
        let n = &colour.indices;
        // A ray parallel to the axis: what the last surface has to add.
        let start = super::first_order::Near { y: 1.0, w: 0.0 };
        let there = flat.near(start, n)[last];
        // Behind it are only planes with air or glass in between; they bend
        // nothing.
        let power = (1.0 / self.focal + there.w) / there.y;
        let curve = power / (n[last + 1] - n[last]);
        if !curve.is_finite() {
            return Err(OpticsError::NoPower);
        }
        row.rows[last].radius = if curve == 0.0 { 0.0 } else { 1.0 / curve };
        Ok(())
    }

    /// How far every ray is from where it should be, then by how much each
    /// thickness is too small; always as many numbers for one row.
    fn errors(&self, row: &LensRow) -> Result<Vec<f64>, OpticsError> {
        let system = open(row).system()?;
        let sight = Sight::new(&system, self.beam, &self.nm)?;
        let places = even_places(RINGS);
        let angles = PARTS.map(|p| p * self.angle);
        let angles = if self.angle == 0.0 {
            &angles[..1]
        } else {
            &angles[..]
        };
        let bundles: Vec<_> = angles.iter().map(|a| sight.bundle(*a, &places)).collect();
        let z = best_focus(&bundles)?;
        let rays = places.len() * self.nm.len();
        let mut out = Vec::with_capacity(2 * rays * angles.len());
        let share = 1.0 / ((rays * angles.len()) as f64).sqrt();
        for b in &bundles {
            let middle = b.spot(z)?.middle;
            for e in &b.ends {
                let [x, y] = e.on(z);
                out.push(share * (x - middle[0]));
                out.push(share * (y - middle[1]));
            }
            for _ in b.ends.len()..b.sent {
                out.extend([share * LOST; 2]);
            }
        }
        let far = |i: usize| {
            // The height the light needs there, seen from the axis.
            let ends = angles[angles.len() - 1];
            let up = |p: f64| {
                let ray = sight.ray(ends, [0.0, p], &sight.colours[0])?;
                let path = sight.system.trace(&ray, &sight.colours[0]).ok()?;
                Some(path.points[i].y.abs())
            };
            up(1.0).unwrap_or(0.0).max(up(-1.0).unwrap_or(0.0))
        };
        for (i, pair) in row.rows.windows(2).enumerate() {
            let least = self.least(row, i);
            let h = far(i).max(far(i + 1));
            let [a, b] = [&pair[0], &pair[1]].map(|r| r.shape().height(h));
            let rim = match (a, b) {
                (Some(a), Some(b)) => pair[0].distance + b - a,
                _ => -LOST,
            };
            let short = |v: f64| (least - v).max(0.0);
            out.extend([short(pair[0].distance), short(rim)]);
        }
        Ok(out)
    }

    /// The lens with the knobs at `values`.
    fn with(
        &self,
        row: &LensRow,
        last: usize,
        knobs: &[Knob],
        values: &[f64],
    ) -> Result<LensRow, OpticsError> {
        let mut out = row.clone();
        for (knob, v) in knobs.iter().zip(values) {
            match *knob {
                Knob::Curve(i) => out.rows[i].radius = if *v == 0.0 { 0.0 } else { 1.0 / v },
                Knob::Distance(i) => out.rows[i].distance = v.max(0.0),
                Knob::Conic(i) => out.rows[i].conic = *v,
            }
        }
        self.focused(&mut out, last)?;
        Ok(out)
    }

    /// `steps` steps down from `row`: the radius of the spots, and the lens.
    pub(super) fn descend(
        &self,
        row: &LensRow,
        steps: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(f64, LensRow), OpticsError> {
        let last = last_bent(row).ok_or(OpticsError::Empty)?;
        let knobs = self.knobs(row, last);
        let start: Vec<f64> = knobs.iter().map(|k| read(row, *k)).collect();
        let rate = |values: &[f64]| self.errors(&self.with(row, last, &knobs, values)?);
        let (radius, at) = down(&start, &knobs, self.focal, &rate, (steps, stopped))?;
        Ok((radius, self.with(row, last, &knobs, &at)?))
    }

    /// A better lens than `row`, which keeps its order, and its glasses unless
    /// they may change.
    /// `told` gets the part of the work done and the best radius so far.
    pub fn improve(
        &self,
        row: &LensRow,
        told: &mut dyn FnMut(f64, f64),
        stopped: &dyn Fn() -> bool,
    ) -> Result<Improved, OpticsError> {
        if !(self.focal.is_finite() && self.focal != 0.0) || self.nm.is_empty() {
            return Err(OpticsError::Value("the focal length"));
        }
        let last = last_bent(row).ok_or(OpticsError::Empty)?;
        let knobs = self.knobs(row, last);
        if knobs.is_empty() {
            return Err(OpticsError::Search("nothing may change".into()));
        }
        let start: Vec<f64> = knobs.iter().map(|k| read(row, *k)).collect();
        let rate = |values: &[f64]| -> Result<Vec<f64>, OpticsError> {
            self.errors(&self.with(row, last, &knobs, values)?)
        };
        let before = size(&rate(&start)?);
        let mut best = (before, start.clone());
        if self.tries > 0 {
            let study = Study {
                variables: knobs
                    .iter()
                    .enumerate()
                    .map(|(i, k)| {
                        let [low, high] = self.range(row, *k);
                        Variable::new(format!("{i}"), low, high)
                    })
                    .collect(),
                goals: vec![Goal {
                    name: "spot".into(),
                    sense: Sense::Least,
                }],
                limits: Vec::new(),
            };
            let settings = Settings {
                points: self.tries.max(3 * knobs.len() + 6),
                first: None,
                start: Some(start.clone()),
                seed: self.seed,
                slopes: false,
                steps: false,
            };
            let whole = settings.points as f64;
            let mut compute = |at: &[f64]| match rate(at) {
                // Small differences between good lenses count as much as
                // large ones between bad ones.
                Ok(r) => Answer::of(&[size(&r).max(1e-12).ln()], &[]),
                Err(e) => Answer::Refused(e.to_string()),
            };
            let mut report = |s: &kangal_optimize::Search| {
                let now = s.best().and_then(|p| p.values().map(|v| v.goals[0].exp()));
                told(0.5 * s.points().len() as f64 / whole, now.unwrap_or(before));
            };
            let done = search(study, settings, &mut compute, &mut report, stopped)
                .map_err(|e| OpticsError::Search(e.to_string()))?;
            let found = done.best().and_then(|p| Some((p.values()?, &p.at)));
            if let Some((v, at)) = found {
                let v = v.goals[0].exp();
                if v < best.0 {
                    best = (v, at.clone());
                }
            }
        }
        // From the wide search and from the lens itself: either can end
        // lower.
        let from_start = down(&start, &knobs, self.focal, &rate, (STEPS, stopped))?;
        told(0.75, best.0.min(from_start.0));
        let from_best = if best.1 == start {
            from_start.clone()
        } else {
            down(&best.1, &knobs, self.focal, &rate, (STEPS, stopped))?
        };
        let end = if from_best.0 < from_start.0 {
            from_best
        } else {
            from_start
        };
        if stopped() {
            return Err(OpticsError::Stopped);
        }
        let (mut made, mut after) = (self.with(row, last, &knobs, &end.1)?, end.0);
        if self.glasses {
            let mut found = |radius: f64| told(0.9, radius);
            (made, after) = self.exchanged(made, after, &mut found, stopped)?;
        }
        told(1.0, after);
        self.fit_diameters(&mut made)?;
        Ok(Improved {
            row: made,
            before,
            after,
        })
    }

    /// Makes every face as wide as the light needs it, and a little more; the
    /// stop just as wide as the beam.
    pub fn fit_diameters(&self, row: &mut LensRow) -> Result<(), OpticsError> {
        let system = open(row).system()?;
        let sight = Sight::new(&system, self.beam, &self.nm)?;
        let mut wide = vec![0.0f64; row.rows.len()];
        for angle in PARTS.map(|p| p * self.angle) {
            for k in 0..16 {
                let (s, c) = (std::f64::consts::TAU * f64::from(k) / 16.0).sin_cos();
                let colour = &sight.colours[0];
                let ray = sight.ray(angle, [s, c], colour);
                let path = ray.and_then(|r| system.trace(&r, colour).ok());
                for (w, p) in wide.iter_mut().zip(path.iter().flat_map(|p| &p.points)) {
                    *w = w.max(p.x.hypot(p.y));
                }
            }
        }
        for (i, (r, w)) in row.rows.iter_mut().zip(&wide).enumerate() {
            let rim = if i == row.stop { 0.0 } else { 0.05 * w + 0.25 };
            // Up to hundredths; a face never ends before the light does.
            r.diameter = (200.0 * (w + rim)).ceil() / 100.0;
        }
        Ok(())
    }
}

/// The last surface where glass and air or another glass meet.
fn last_bent(row: &LensRow) -> Option<usize> {
    let name = |i: usize| row.rows[i].glass.trim();
    (0..row.rows.len()).rev().find(|&i| {
        let before = if i == 0 { "" } else { name(i - 1) };
        before != name(i)
    })
}

/// The lens without rims: while its shape changes they mean nothing.
fn open(row: &LensRow) -> LensRow {
    let mut out = row.clone();
    out.rows.iter_mut().for_each(|r| r.diameter = 0.0);
    out
}

fn read(row: &LensRow, knob: Knob) -> f64 {
    match knob {
        Knob::Curve(i) if row.rows[i].radius == 0.0 => 0.0,
        Knob::Curve(i) => 1.0 / row.rows[i].radius,
        Knob::Distance(i) => row.rows[i].distance,
        Knob::Conic(i) => row.rows[i].conic,
    }
}

fn size(errors: &[f64]) -> f64 {
    errors.iter().map(|e| e * e).sum::<f64>().sqrt()
}

/// Steps down from `start`: the least of the size of `rate` near it.
fn down(
    start: &[f64],
    knobs: &[Knob],
    focal: f64,
    rate: &dyn Fn(&[f64]) -> Result<Vec<f64>, OpticsError>,
    (steps, stopped): (usize, &dyn Fn() -> bool),
) -> Result<(f64, Vec<f64>), OpticsError> {
    // What counts as a small turn of each knob.
    let unit = |k: &Knob| match k {
        Knob::Curve(_) => 1e-2 / focal.abs(),
        Knob::Distance(_) => 1e-2 * focal.abs(),
        Knob::Conic(_) => 0.1,
    };
    let units: Vec<f64> = knobs.iter().map(unit).collect();
    let mut at = start.to_vec();
    let mut errors = rate(&at)?;
    let mut damping = 1e-3;
    for _ in 0..steps {
        if stopped() {
            break;
        }
        // How the errors change for a unit of every knob.
        let mut slopes = Vec::with_capacity(knobs.len());
        for (k, u) in units.iter().enumerate() {
            let small = 1e-4 * u;
            let mut near = at.clone();
            near[k] += small;
            slopes.push(match rate(&near) {
                Ok(r) if r.len() == errors.len() => {
                    let both = r.iter().zip(&errors);
                    both.map(|(a, b)| (a - b) * 1e-4f64.recip()).collect()
                }
                _ => vec![0.0; errors.len()],
            });
        }
        let now = size(&errors);
        let steep = |s: &Vec<f64>| size(s).max(1e-9);
        let steeps: Vec<f64> = slopes.iter().map(steep).collect();
        let mut better = false;
        for _ in 0..TRIES {
            let mut rows: Vec<Vec<f64>> = (0..errors.len())
                .map(|i| slopes.iter().map(|s| s[i]).collect())
                .collect();
            let mut wanted: Vec<f64> = errors.iter().map(|e| -e).collect();
            for (k, s) in steeps.iter().enumerate() {
                let mut hold = vec![0.0; knobs.len()];
                hold[k] = damping * s;
                rows.push(hold);
                wanted.push(0.0);
            }
            let Some(step) = fit(&rows, &wanted) else {
                damping *= 10.0;
                continue;
            };
            let moved = at.iter().zip(&step).zip(&units);
            let next: Vec<f64> = moved.map(|((a, s), u)| a + s * u).collect();
            match rate(&next) {
                Ok(r) if size(&r) < now => {
                    better = size(&r) < now * (1.0 - 1e-6);
                    (at, errors) = (next, r);
                    damping = (0.3 * damping).max(1e-7);
                    break;
                }
                _ => damping *= 5.0,
            }
        }
        if !better {
            break;
        }
    }
    Ok((size(&errors), at))
}
