// SPDX-License-Identifier: AGPL-3.0-or-later
//! The response to random vibration, given by its spectral density: the mean
//! squares of everything, by integration over the frequency.
//!
//! What is kept is how the weights of the patterns go together on average,
//! `integral of S(f) w^(2 m) Re(h_i conj(h_j)) df`, for the displacement
//! (`m = 0`) and its derivatives. The mean square of any value follows from
//! it, at any node, without another integration.

use crate::grid::smooth_pieces;
use crate::harmonic::as_acceleration;
use crate::patterns::{fits, root_mean_square, Form};
use crate::{
    Complex, Curve, Drive, Excitation, Frame, Layout, Likeness, Modes, Quantity, ResponseError,
    Symmetric,
};
use std::f64::consts::TAU;

/// Displacement, velocity, acceleration and the change of it.
const ORDERS: usize = 4;

/// Gauss-Legendre with four points on `[0, 1]`: place and weight.
pub(crate) const GAUSS: [[f64; 2]; 4] = [
    [0.069_431_844_202_973_71, 0.173_927_422_568_726_93],
    [0.330_009_478_207_571_87, 0.326_072_577_431_273_07],
    [0.669_990_521_792_428_1, 0.326_072_577_431_273_07],
    [0.930_568_155_797_026_2, 0.173_927_422_568_726_93],
];

/// The averages of a random vibration.
#[derive(Clone, Debug)]
pub struct Random {
    layout: Layout,
    together: [Symmetric; ORDERS],
    /// The same with one `w`: between the displacement and the velocity.
    between: Symmetric,
    modes: Modes,
    excitations: Vec<Excitation>,
    likeness: Likeness,
}

/// The weights of the displacement per 1 of the curve at `omega`: the modes,
/// the rest of `e` and what it carries.
fn weights(modes: &Modes, e: &Excitation, omega: f64) -> Result<Vec<Complex>, ResponseError> {
    let drive = as_acceleration(e.drive, omega);
    let mut out = Vec::with_capacity(modes.len() + 2);
    for (k, f) in e.forces.iter().enumerate() {
        out.push(if *f == 0.0 {
            Complex::ZERO
        } else {
            let transfer = modes.transfer(k, omega);
            drive * transfer.ok_or(ResponseError::Undamped(k))? * *f
        });
    }
    out.push(drive / modes.loss());
    out.push(match e.drive {
        Drive::Base(_) => drive * (-1.0 / (omega * omega)),
        Drive::Force => Complex::ZERO,
    });
    Ok(out)
}

/// The response to `excitations` that know nothing of each other; their
/// curves are spectral densities, such as (mm/s²)²/Hz, from the first to the
/// last point of the table.
pub fn random(
    modes: &Modes,
    excitations: &[Excitation],
    stopped: &dyn Fn() -> bool,
) -> Result<Random, ResponseError> {
    random_linked(modes, excitations, 0.0, stopped)
}

/// [`random`] with excitations that know of each other: between every two of
/// them the cross density is `link` times the root of the product of their
/// densities, in phase. 0: they know nothing of each other; 1: they are one
/// shaking with several sizes. So each has a part of its own and a part they
/// all share.
pub fn random_linked(
    modes: &Modes,
    excitations: &[Excitation],
    link: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Random, ResponseError> {
    random_alike(modes, excitations, &Likeness::Even(link), stopped)
}

/// [`random`] with excitations that know of each other as `likeness` says.
pub fn random_alike(
    modes: &Modes,
    excitations: &[Excitation],
    likeness: &Likeness,
    stopped: &dyn Fn() -> bool,
) -> Result<Random, ResponseError> {
    likeness.check(excitations.len())?;
    let layout = Layout {
        modes: modes.len(),
        excitations: excitations.len(),
    };
    let mut sums = Sums::zero(layout.count());
    // The part each has of its own; a wave has all of it in its columns.
    let apart = match likeness {
        Likeness::Even(link) => 1.0 - link,
        Likeness::Wave(_) => 0.0,
    };
    for (number, e) in excitations.iter().enumerate() {
        e.check(modes.len())?;
        check(&e.curve)?;
        if apart == 0.0 {
            continue;
        }
        // Where the weights of this excitation stand.
        let more = [layout.rest(number), layout.carried(number)];
        let place: Vec<usize> = (0..modes.len()).chain(more).collect();
        over(modes, std::slice::from_ref(e), stopped, &mut |f, width| {
            let h = weights(modes, e, TAU * f)?;
            sums.add(&place, &h, apart * width * e.curve.at(f), f);
            Ok(())
        })?;
    }
    let place: Vec<usize> = (0..layout.count()).collect();
    match likeness {
        Likeness::Even(link) if *link > 0.0 => {
            over(modes, excitations, stopped, &mut |f, width| {
                let h = shared(modes, excitations, layout, f, &|_| Complex::ONE)?;
                sums.add(&place, &h, link * width, f);
                Ok(())
            })?
        }
        Likeness::Even(_) => {}
        Likeness::Wave(_) => over(modes, excitations, stopped, &mut |f, width| {
            for part in likeness.columns(excitations.len(), TAU * f)? {
                let h = shared(modes, excitations, layout, f, &|k| part[k])?;
                sums.add(&place, &h, width, f);
            }
            Ok(())
        })?,
    }
    sums.orders.iter_mut().for_each(Symmetric::mirror);
    sums.between.mirror();
    Ok(Random {
        layout,
        together: sums.orders,
        between: sums.between,
        modes: modes.clone(),
        excitations: excitations.to_vec(),
        likeness: likeness.clone(),
    })
}

/// Calls `at` with the frequencies and widths whose sum is the integral over
/// all that `excitations` have.
fn over(
    modes: &Modes,
    excitations: &[Excitation],
    stopped: &dyn Fn() -> bool,
    at: &mut dyn FnMut(f64, f64) -> Result<(), ResponseError>,
) -> Result<(), ResponseError> {
    let ranges = excitations.iter().map(|e| e.curve.range());
    let whole = ranges.fold([f64::INFINITY, 0.0], |w, r| {
        [f64::min(w[0], r[0]), f64::max(w[1], r[1])]
    });
    let points = excitations.iter().flat_map(|e| e.curve.points());
    let breaks: Vec<f64> = points.map(|p| p[0]).collect();
    for piece in smooth_pieces(modes, whole, &breaks).windows(2) {
        if stopped() {
            return Err(ResponseError::Stopped);
        }
        let width = piece[1] - piece[0];
        for [place, part] in GAUSS {
            at(piece[0] + place * width, part * width)?;
        }
    }
    Ok(())
}

/// The density of `e` at `f`, Hz: none beyond the ends of its table.
fn density_of(e: &Excitation, f: f64) -> f64 {
    let [from, to] = e.curve.range();
    if (from..=to).contains(&f) {
        e.curve.at(f)
    } else {
        0.0
    }
}

/// The weights of all patterns when every excitation swings with the root of
/// its density times its `part`.
fn shared(
    modes: &Modes,
    excitations: &[Excitation],
    layout: Layout,
    f: f64,
    part: &dyn Fn(usize) -> Complex,
) -> Result<Vec<Complex>, ResponseError> {
    let mut out = vec![Complex::ZERO; layout.count()];
    for (number, e) in excitations.iter().enumerate() {
        let size = part(number) * density_of(e, f).sqrt();
        if size == Complex::ZERO {
            continue;
        }
        let own = weights(modes, e, TAU * f)?;
        let more = [layout.rest(number), layout.carried(number)];
        for (at, h) in (0..layout.modes).chain(more).zip(own) {
            out[at] += h * size;
        }
    }
    Ok(out)
}

/// The integrals while they grow, in the lower triangles.
struct Sums {
    orders: [Symmetric; ORDERS],
    between: Symmetric,
}

impl Sums {
    fn zero(size: usize) -> Sums {
        Sums {
            orders: [(); ORDERS].map(|()| Symmetric::zero(size)),
            between: Symmetric::zero(size),
        }
    }

    /// Adds `density` times the products of `h` at the frequency `f`.
    fn add(&mut self, place: &[usize], h: &[Complex], density: f64, f: f64) {
        let omega = TAU * f;
        for (i, a) in h.iter().enumerate() {
            for (j, b) in h[..=i].iter().enumerate() {
                let mut v = density * a.along(*b);
                self.between.add(place[i], place[j], v * omega);
                for t in &mut self.orders {
                    t.add(place[i], place[j], v);
                    v *= omega * omega;
                }
            }
        }
    }
}

fn check(density: &Curve) -> Result<(), ResponseError> {
    let [from, to] = density.range();
    if from > 0.0 && to > from && density.is_never_negative() {
        Ok(())
    } else {
        Err(ResponseError::BadValue(
            "a spectral density without a range of frequencies above zero",
        ))
    }
}

impl Random {
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// How the weights of the patterns go together.
    pub fn together(&self, quantity: Quantity, frame: Frame) -> Symmetric {
        self.of_order(quantity.order(), frame)
    }

    fn of_order(&self, order: usize, frame: Frame) -> Symmetric {
        self.seen(&self.together[order], frame)
    }

    fn seen(&self, all: &Symmetric, frame: Frame) -> Symmetric {
        let seen = match frame {
            Frame::Absolute => self.layout.count(),
            Frame::Relative => self.layout.carried(0),
        };
        Symmetric::from_fn(
            all.size(),
            |i, j| {
                if i.max(j) < seen {
                    all.at(i, j)
                } else {
                    0.0
                }
            },
        )
    }

    /// The root of the mean square of every node: for a normal distribution
    /// a value stays within it 68 % of the time, within three times of it
    /// 99.7 %.
    pub fn rms(
        &self,
        patterns: &[&[f64]],
        form: Form,
        quantity: Quantity,
        frame: Frame,
    ) -> Result<Vec<f64>, ResponseError> {
        root_mean_square(patterns, &self.together(quantity, frame), form)
    }

    /// The root of the first moment of the displacement, `integral of w S df`:
    /// with those of the mean squares it says how its cycles are spread.
    pub fn middle(
        &self,
        patterns: &[&[f64]],
        form: Form,
        frame: Frame,
    ) -> Result<Vec<f64>, ResponseError> {
        root_mean_square(patterns, &self.seen(&self.between, frame), form)
    }

    /// How often per second every node goes up through zero: what counts the
    /// cycles for fatigue. Zero where nothing moves.
    pub fn crossings(
        &self,
        patterns: &[&[f64]],
        form: Form,
        quantity: Quantity,
        frame: Frame,
    ) -> Result<Vec<f64>, ResponseError> {
        let own = self.rms(patterns, form, quantity, frame)?;
        let change = self.of_order(quantity.order() + 1, frame);
        let change = root_mean_square(patterns, &change, form)?;
        let rate = |(c, v): (&f64, &f64)| if *v > 0.0 { c / v / TAU } else { 0.0 };
        Ok(change.iter().zip(&own).map(rate).collect())
    }

    /// The spectral density of one value at `frequencies`, Hz: `patterns` has
    /// its number in each pattern.
    pub fn density(
        &self,
        patterns: &[f64],
        quantity: Quantity,
        frame: Frame,
        frequencies: &[f64],
    ) -> Result<Vec<f64>, ResponseError> {
        fits(patterns.len(), self.layout.count())?;
        let seen = f64::from(u8::from(frame == Frame::Absolute));
        let own = |number: usize, f: f64, h: Vec<Complex>| {
            let more = [
                patterns[self.layout.rest(number)],
                seen * patterns[self.layout.carried(number)],
            ];
            let own = patterns[..self.layout.modes].iter().chain(&more);
            let mut value = Complex::ZERO;
            for (h, p) in h.iter().zip(own) {
                value += *h * *p;
            }
            value * density_of(&self.excitations[number], f).sqrt()
        };
        let at = |f: &f64| {
            let mut values = vec![Complex::ZERO; self.excitations.len()];
            for (number, e) in self.excitations.iter().enumerate() {
                if density_of(e, *f) > 0.0 {
                    values[number] = own(number, *f, weights(&self.modes, e, TAU * f)?);
                }
            }
            let square = match &self.likeness {
                Likeness::Even(link) => {
                    let apart: f64 = values.iter().map(|v| v.along(*v)).sum();
                    let all = values.iter().fold(Complex::ZERO, |a, v| a + *v);
                    (1.0 - link) * apart + link * all.along(all)
                }
                Likeness::Wave(_) => {
                    let parts = self.likeness.columns(values.len(), TAU * f)?;
                    let of = |c: &Vec<Complex>| {
                        let all = c.iter().zip(&values);
                        let all = all.fold(Complex::ZERO, |a, (c, v)| a + *c * *v);
                        all.along(all)
                    };
                    parts.iter().map(of).sum()
                }
            };
            Ok(square * (TAU * f).powi(2 * quantity.order() as i32))
        };
        frequencies.iter().map(at).collect()
    }
}
