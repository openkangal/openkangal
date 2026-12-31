// SPDX-License-Identifier: AGPL-3.0-or-later
//! The largest response when the supports of a structure do not shake as one
//! and only the spectrum of the shaking is known (A. Der Kiureghian and
//! A. Neuenhofer, report UCB/EERC-91/08, 1991).
//!
//! Each support strains the structure by its way at rest and shakes its modes.
//! How much these come at one time follows from a random shaking with the same
//! likeness; their sizes from the spectrum and the largest way of the ground.
//! With all supports alike the ways at rest strain nothing and what is left is
//! the complete quadratic combination.

use crate::grid::smooth_pieces;
use crate::patterns::{fits, root_mean_square, Form};
use crate::random::GAUSS;
use crate::spectrum::{check, largest, missing};
use crate::{Complex, Layout, Likeness, Modes, Quantity, ResponseError, Shaken, Symmetric};
use std::f64::consts::TAU;

/// What is known of supports that shake unlike each other.
#[derive(Clone, Debug)]
pub enum Unlike {
    Alike(Likeness),
    /// Nothing: the sizes of what each support does by itself add up. Never
    /// too low.
    Worst,
}

/// The ground under them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// The largest way it goes, in the unit of the displacements.
    pub moves: f64,
    /// The shaking has the same strength at all frequencies between these, Hz,
    /// as far as its likeness goes.
    pub range: [f64; 2],
}

impl Ground {
    /// Without a density of the shaking: even from 0.5 to 33 Hz, or to the
    /// `end` of the spectrum when that is faster.
    pub fn of(moves: f64, end: f64) -> Ground {
        Ground {
            moves,
            range: [0.5, end.max(33.0)],
        }
    }
}

/// The largest value of every node, seen from outside; one of `shaken` for each
/// support, all along the way it moves. Otherwise as [`crate::spectrum()`].
pub fn spectrum_unlike(
    modes: &Modes,
    shaken: &[Shaken],
    (unlike, ground): (&Unlike, Ground),
    patterns: &[&[f64]],
    (form, quantity): (Form, Quantity),
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<f64>, ResponseError> {
    if quantity == Quantity::Velocity {
        return Err(ResponseError::BadValue("a velocity by a spectrum"));
    }
    let layout = Layout {
        modes: modes.len(),
        excitations: shaken.len(),
    };
    fits(patterns.len(), layout.count())?;
    shaken.iter().try_for_each(|s| check(s, modes.len()))?;
    if (0..modes.len()).any(|k| modes.omega(k) == 0.0) {
        return Err(ResponseError::BadValue(
            "a spectrum of a base for a structure that nothing holds",
        ));
    }
    let [from, to] = ground.range;
    if !(ground.moves > 0.0 && ground.moves.is_finite() && from > 0.0 && to > from) {
        return Err(ResponseError::BadValue("how far the ground moves"));
    }
    let work = Work {
        modes,
        shaken,
        layout,
        ground,
        quantity,
        stopped,
    };
    match unlike {
        Unlike::Alike(likeness) => {
            likeness.check(shaken.len())?;
            let all: Vec<usize> = (0..shaken.len()).collect();
            work.values(&all, likeness, patterns, form)
        }
        Unlike::Worst => {
            let mut out: Vec<f64> = Vec::new();
            for k in 0..shaken.len() {
                let own = work.values(&[k], &Likeness::Even(0.0), patterns, form)?;
                out.resize(own.len(), 0.0);
                out.iter_mut().zip(own).for_each(|(o, v)| *o += v);
            }
            Ok(out)
        }
    }
}

struct Work<'a> {
    modes: &'a Modes,
    shaken: &'a [Shaken],
    layout: Layout,
    ground: Ground,
    quantity: Quantity,
    stopped: &'a dyn Fn() -> bool,
}

impl Work<'_> {
    /// Of the supports `which` alone.
    fn values(
        &self,
        which: &[usize],
        likeness: &Likeness,
        patterns: &[&[f64]],
        form: Form,
    ) -> Result<Vec<f64>, ResponseError> {
        let [swung, stiff] = self.together(which, likeness)?;
        let swung = root_mean_square(patterns, &swung, form)?;
        let stiff = root_mean_square(patterns, &stiff, form)?;
        Ok(swung.iter().zip(stiff).map(|(a, b)| a.hypot(b)).collect())
    }

    /// Calls `at` with the frequencies and widths of the integral.
    fn over(&self, at: &mut dyn FnMut(f64, f64)) -> Result<(), ResponseError> {
        for piece in smooth_pieces(self.modes, self.ground.range, &[]).windows(2) {
            if (self.stopped)() {
                return Err(ResponseError::Stopped);
            }
            let width = piece[1] - piece[0];
            for [place, part] in GAUSS {
                at(TAU * (piece[0] + place * width), part * width);
            }
        }
        Ok(())
    }

    /// How the weights go together: of the modes and the ways at rest, and of
    /// the modes that are not there, which go with the ground.
    fn together(
        &self,
        which: &[usize],
        likeness: &Likeness,
    ) -> Result<[Symmetric; 2], ResponseError> {
        let (modes, layout) = (self.modes, self.layout);
        let count = modes.len();
        let transfer = |k, omega| {
            let found = modes.transfer(k, omega);
            found.ok_or(ResponseError::Undamped(k))
        };
        // The mean squares of the ground and of the modes under a density of 1.
        let (mut moved, mut felt, mut swung) = (0.0, 0.0, vec![0.0; count]);
        let mut failed = None;
        self.over(&mut |omega, width| {
            moved += width / omega.powi(4);
            felt += width;
            for (k, s) in swung.iter_mut().enumerate() {
                match transfer(k, omega) {
                    Ok(h) => *s += width * h.along(h),
                    Err(e) => failed = Some(e),
                }
            }
        })?;
        if let Some(e) = failed {
            return Err(e);
        }
        // What stands at each weight when its own mean square is 1.
        let sizes: Vec<Vec<f64>> = (self.shaken.iter())
            .map(|s| {
                (0..count)
                    .map(|k| largest(modes, s, k, self.quantity))
                    .collect()
            })
            .collect();
        let rest: Vec<Vec<f64>> = (self.shaken.iter().enumerate())
            .map(|(e, s)| missing(s, layout, e, self.quantity))
            .collect();
        // The way at rest strains; what it is felt as is in the stiff part.
        let way = match self.quantity {
            Quantity::Displacement => self.ground.moves,
            _ => 0.0,
        };
        let size = layout.count();
        let (mut slow, mut stiff) = (Symmetric::zero(size), Symmetric::zero(size));
        let mut failed = None;
        self.over(&mut |omega, width| {
            let columns = match likeness.columns(self.shaken.len(), omega) {
                Ok(columns) => columns,
                Err(e) => return failed = Some(e),
            };
            let h: Vec<Complex> = (0..count)
                .map(|k| transfer(k, omega).unwrap_or_default() * (1.0 / swung[k].sqrt()))
                .collect();
            for c in &columns {
                let mut all = vec![Complex::ZERO; size];
                let mut ground = vec![Complex::ZERO; size];
                for &e in which {
                    for k in 0..count {
                        all[k] += c[e] * h[k] * sizes[e][k];
                    }
                    all[layout.carried(e)] = c[e] * (-way / (omega * omega * moved.sqrt()));
                    for (g, r) in ground.iter_mut().zip(&rest[e]) {
                        *g += c[e] * (r / felt.sqrt());
                    }
                }
                gather(&mut slow, &all, width);
                gather(&mut stiff, &ground, width);
            }
        })?;
        if let Some(e) = failed {
            return Err(e);
        }
        slow.mirror();
        stiff.mirror();
        Ok([slow, stiff])
    }
}

fn gather(to: &mut Symmetric, h: &[Complex], width: f64) {
    for (i, a) in h.iter().enumerate().filter(|h| *h.1 != Complex::ZERO) {
        for (j, b) in h[..=i].iter().enumerate() {
            to.add(i, j, width * a.along(*b));
        }
    }
}
