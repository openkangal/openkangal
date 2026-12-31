// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear buckling: by which factor a load must grow until the structure has
//! a second shape in balance beside the one it stands in.
//!
//! With the stiffness `K`, that of the standing stress `Kd` and that of the
//! growing one `Kg`: `(K + Kd + factor Kg) x = 0`. A negative factor belongs
//! to the load turned round.
//!
//! What a load gains when the structure moves counts too: a pressure turns
//! with its face, and a mass that moves out from the axis it turns about is
//! pulled further out. `Kg` and `Kd` hold both beside the stress.

use super::assembled::Assembled;
use super::following::{Following, Turning};
use super::parts::{Added, PerPair, Softening, EVEN};
use super::signed::{ends, SignedPencil, Wanted};
use super::{LoadedError, Subject};
use crate::geometric::{largest_carrying, Prestress};
use crate::system::SolveOptions;
use crate::FeError;
use kangal_linsolve::SolveError;

/// What is asked for. The states are of the linear static solutions, one for
/// each body.
#[derive(Clone, Copy, Debug, Default)]
pub struct BucklingRequest<'a> {
    /// The state under the load that grows, at factor 1.
    pub growing: &'a [Prestress],
    /// The state under what stays as it is: weight, bolts, a dead load.
    pub standing: Option<&'a [Prestress]>,
    /// The pressures among each of both that turn with their faces.
    pub growing_pressures: &'a [Following<'a>],
    pub standing_pressures: &'a [Following<'a>],
    /// Of each body, for a state that turns ([`Prestress::pull`]); else they
    /// may be left out.
    pub densities: &'a [f64],
    /// How many factors above zero, from the smallest on.
    pub positive: usize,
    /// How many below zero, from the smallest size on.
    pub negative: usize,
}

/// A way the structure gives way.
#[derive(Clone, Debug)]
pub struct BucklingMode {
    pub factor: f64,
    /// Three values per node, body after body, the largest 1.
    pub shape: Vec<f64>,
    /// What is left of the equations over their parts: how good the solution
    /// is, about 1e-6 or below. It does not judge the mesh.
    pub remainder: f64,
    /// What the half of the turning pressures that is left out would add at this
    /// shape, over the other parts of its equations. A shape far from 0 is in
    /// balance only because that half is missing.
    pub unbalanced: f64,
}

/// What a buckling study gives.
#[derive(Clone, Debug)]
pub struct Buckling {
    /// Factors above zero by rising size, then those below zero.
    pub modes: Vec<BucklingMode>,
    /// At this factor the growing load would strain the material by 100 %.
    /// Factors beyond it mean nothing and are not listed: such a structure
    /// does not buckle.
    pub beyond: f64,
    /// `false`: fewer were found than asked for, though more may exist.
    pub complete: bool,
    /// The part of what the turning of the faces adds that has no potential,
    /// and was left out: above rounding when the rim of a pressed face can
    /// move ([`Following`]).
    pub one_sided: f64,
    /// The pressures were taken to keep their direction ([`lower_buckling`]).
    pub keeps: bool,
}

impl Buckling {
    /// The smallest factor above zero.
    pub fn first(&self) -> Option<f64> {
        self.modes.iter().map(|m| m.factor).find(|f| *f > 0.0)
    }
}

struct Pressed<'a> {
    assembled: &'a Assembled,
    /// The stiffness of the growing stress.
    growing: &'a PerPair,
    turning: Option<&'a Turning>,
    softening: &'a Softening,
    mass: Option<&'a PerPair>,
    stopped: &'a dyn Fn() -> bool,
}

impl SignedPencil for Pressed<'_> {
    fn size(&self) -> usize {
        self.assembled.size()
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.assembled.solve_all(b, self.stopped)
    }

    fn metric(&self, x: &[f64], y: &mut [f64]) {
        self.assembled.apply(x, y);
    }

    fn load(&self, x: &[f64], y: &mut [f64]) {
        let u = self.assembled.expand(x);
        let mut f = vec![0.0; u.len()];
        self.growing.apply(&u, &mut f);
        if let Some(turning) = self.turning {
            turning.add(&u, &mut f);
        }
        self.softening.add(self.mass, &u, &mut f);
        for (y, f) in y.iter_mut().zip(self.assembled.gather(&f)) {
            *y = -f;
        }
    }
}

/// Above rounding: a rim of a pressed face can move.
const OPEN: f64 = 1e-6;
/// A shape whose equations are off by more than this part with the whole of the
/// turning pressures is none of the structure. A limit of our own: an error of the
/// other half, a tenth, moves a factor by about as much.
const FALSE_SHAPE: f64 = 0.1;

/// The smallest load factors of `subject`, on both sides of zero. An empty
/// list: this load does not make it buckle, however large it is.
pub fn buckling(
    subject: Subject,
    request: &BucklingRequest,
    options: &SolveOptions,
) -> Result<Buckling, LoadedError> {
    let made = Made::new(subject, request, options)?;
    made.solve(&made.assembled(true)?, true)
}

/// The same on the safe side where the rim of a pressed face can move. The
/// symmetric half alone would then make a column pressed on its free end
/// stand far beyond the load it takes, so the pressure is taken once to turn
/// with the face and once to keep its direction, and the answer with the lower
/// first factor is given ([`Buckling::keeps`]). Pressures that keep their direction
/// may find no factor at all, as where they pull: then only those shapes count that
/// are in balance with the whole of the turning too.
pub fn lower_buckling(
    subject: Subject,
    request: &BucklingRequest,
    options: &SolveOptions,
) -> Result<Buckling, LoadedError> {
    let made = Made::new(subject, request, options)?;
    let held = made.assembled(true)?;
    let turned = made.solve(&held, true)?;
    if turned.one_sided <= OPEN {
        return Ok(turned);
    }
    let other = match made.standing_turning {
        Some(_) => Some(made.assembled(false)?),
        None => None,
    };
    let kept = made.solve(other.as_ref().unwrap_or(&held), false)?;
    let lowest = |b: &Buckling| {
        let asked = |f: &f64| request.positive == 0 || *f > 0.0;
        let own = b.modes.iter().map(|m| m.factor).filter(asked);
        own.map(f64::abs).fold(f64::INFINITY, f64::min)
    };
    // The symmetric half alone makes a plate buckle that is pulled at its free rim.
    // The answer that keeps the directions has no such shapes.
    if lowest(&kept).is_infinite() && lowest(&turned).is_finite() {
        let all = turned.modes.len();
        let mut real = turned;
        real.modes.retain(|m| m.unbalanced <= FALSE_SHAPE);
        if lowest(&real).is_finite() {
            real.complete &= real.modes.len() == all;
            return Ok(real);
        }
        return Ok(Buckling {
            one_sided: real.one_sided,
            keeps: true,
            ..kept
        });
    }
    Ok(match lowest(&kept) < lowest(&turned) {
        true => Buckling {
            one_sided: turned.one_sided,
            keeps: true,
            ..kept
        },
        false => turned,
    })
}

/// Everything beside the stiffness.
struct Made<'a> {
    subject: Subject<'a>,
    request: &'a BucklingRequest<'a>,
    options: &'a SolveOptions<'a>,
    growing: PerPair,
    standing: Option<PerPair>,
    /// The masses, when something turns about a line.
    mass: Option<PerPair>,
    growing_softening: Softening,
    standing_softening: Softening,
    growing_turning: Option<Turning>,
    standing_turning: Option<Turning>,
    /// The largest strain of the growing load.
    strain: f64,
    nodes: usize,
}

impl<'a> Made<'a> {
    fn new(
        subject: Subject<'a>,
        request: &'a BucklingRequest<'a>,
        options: &'a SolveOptions<'a>,
    ) -> Result<Made<'a>, LoadedError> {
        subject.check()?;
        if request.positive + request.negative == 0 {
            return Err(LoadedError::BadInput("the number of factors"));
        }
        let stopped = options.stopped;
        let (meshes, laws) = (subject.meshes(), subject.laws()?);
        let growing = PerPair::stress(&meshes, &laws, request.growing, stopped)?;
        let standing = (request.standing)
            .map(|s| PerPair::stress(&meshes, &laws, s, stopped))
            .transpose()?;
        let mut strain = 0.0f64;
        for ((mesh, laws), state) in meshes.iter().zip(&laws).zip(request.growing) {
            strain = strain.max(largest_carrying(mesh, laws, state)?);
        }
        if !strain.is_finite() {
            return Err(LoadedError::BadInput("the state under the load"));
        }
        let soft = |s: &[Prestress]| Softening::of(&subject, request.densities, s, stopped);
        let growing_softening = soft(request.growing)?;
        let standing_softening = soft(request.standing.unwrap_or_default())?;
        let even = |s: &Softening| matches!(s, Softening::Even(_));
        let mass = (even(&growing_softening) || even(&standing_softening))
            .then(|| PerPair::mass_of(&subject, request.densities, stopped))
            .transpose()?;
        if request.standing.is_none() && !request.standing_pressures.is_empty() {
            return Err(LoadedError::BadInput("the state under what stays"));
        }
        let turning = |all: &[Following]| match (all.is_empty(), subject) {
            (true, _) => Ok(None),
            (_, Subject::Wave { sector, h }) => {
                Turning::of(sector.mesh, sector.copies(h), all).map(Some)
            }
            _ => Turning::of_bodies(&meshes, all).map(Some),
        };
        Ok(Made {
            growing_turning: turning(request.growing_pressures)?,
            standing_turning: turning(request.standing_pressures)?,
            nodes: meshes.iter().map(|m| m.nodes.len()).sum(),
            subject,
            request,
            options,
            growing,
            standing,
            mass,
            growing_softening,
            standing_softening,
            strain,
        })
    }

    /// The stiffness with what stays; `turned`: its pressures turn with their
    /// faces.
    fn assembled(&self, turned: bool) -> Result<Assembled, LoadedError> {
        let mut added = Added::default();
        if let Some(standing) = &self.standing {
            added.push(standing, EVEN);
        }
        added.soften(&self.standing_softening, self.mass.as_ref());
        if let Some(turning) = self.standing_turning.as_ref().filter(|_| turned) {
            added.press(turning);
        }
        Assembled::new(&self.subject, &added, self.options)
            .map_err(|e| not_positive(e, self.standing.is_some()))
    }

    fn solve(&self, assembled: &Assembled, turned: bool) -> Result<Buckling, LoadedError> {
        let mut out = Buckling {
            modes: Vec::new(),
            beyond: f64::INFINITY,
            complete: true,
            one_sided: 0.0,
            keeps: false,
        };
        if self.strain == 0.0 {
            return Ok(out);
        }
        let turning = self.growing_turning.as_ref().filter(|_| turned);
        let off = |t: &Turning| {
            t.one_sided(
                assembled.size(),
                |q| assembled.expand(q),
                |f| assembled.gather(f),
            )
        };
        let both = [&self.growing_turning, &self.standing_turning];
        for t in both.into_iter().flatten().filter(|_| turned) {
            out.one_sided = kangal_field::larger(out.one_sided, off(t));
        }
        let pressed = Pressed {
            assembled,
            growing: &self.growing,
            turning,
            softening: &self.growing_softening,
            mass: self.mass.as_ref(),
            stopped: self.options.stopped,
        };
        let wanted = Wanted {
            positive: self.request.positive,
            negative: self.request.negative,
            ignored: self.strain,
        };
        let found = ends(&pressed, wanted, self.options.stopped)?;
        let mode = |pair: &super::signed::SignedPair| BucklingMode {
            factor: 1.0 / pair.theta,
            shape: scaled(assembled.expand(&pair.vector), 3 * self.nodes),
            remainder: remainder(&pressed, pair),
            unbalanced: match turned && out.one_sided > OPEN {
                true => self.unbalanced(assembled, pair),
                false => 0.0,
            },
        };
        let modes = found.pairs.iter().map(mode).collect();
        out.modes = modes;
        out.beyond = 1.0 / self.strain;
        out.complete = found.complete;
        Ok(out)
    }

    /// See [`BucklingMode::unbalanced`]: `(theta Sd + Sg) x` over `theta A x`, with
    /// the halves `S` that are left out of what stands and of what grows.
    fn unbalanced(&self, assembled: &Assembled, pair: &super::signed::SignedPair) -> f64 {
        let u = assembled.expand(&pair.vector);
        let mut off = vec![0.0; u.len()];
        let both = [
            (&self.standing_turning, pair.theta),
            (&self.growing_turning, 1.0),
        ];
        for (turning, factor) in both {
            if let Some(t) = turning {
                t.add_left_out(&u, factor, &mut off);
            }
        }
        let mut whole = vec![0.0; pair.vector.len()];
        assembled.apply(&pair.vector, &mut whole);
        let length = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
        length(&assembled.gather(&off)) / (pair.theta.abs() * length(&whole))
    }
}

/// A matrix that is not positive: with a state the state is to blame.
pub(super) fn not_positive(e: LoadedError, has_state: bool) -> LoadedError {
    match e {
        LoadedError::Fe(FeError::Solve(
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal,
        )) => {
            if has_state {
                LoadedError::Unstable
            } else {
                LoadedError::NotHeld
            }
        }
        e => e,
    }
}

/// `|theta A x - G x| / |theta A x|`.
fn remainder(p: &Pressed, pair: &super::signed::SignedPair) -> f64 {
    let (mut a, mut g) = (vec![0.0; p.size()], vec![0.0; p.size()]);
    p.metric(&pair.vector, &mut a);
    p.load(&pair.vector, &mut g);
    a.iter_mut().for_each(|a| *a *= pair.theta);
    over(&a, &g)
}

/// The length of the difference of two vectors over that of the first.
pub(super) fn over(a: &[f64], b: &[f64]) -> f64 {
    let own: f64 = a.iter().map(|a| a * a).sum();
    let off: f64 = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum();
    (off / own).sqrt()
}

/// The first `count` values with the longest vector of three set to 1.
fn scaled(mut shape: Vec<f64>, count: usize) -> Vec<f64> {
    shape.truncate(count);
    let length = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let largest = shape.chunks_exact(3).map(length).fold(0.0, f64::max);
    shape.iter_mut().for_each(|x| *x /= largest);
    shape
}
