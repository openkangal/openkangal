// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equation of a value the flow carries and that spreads: heat, a
//! substance, the quantities of turbulence.

use super::{room, Cells, Gradient};
use crate::linear::{gcr, sweep, Goal, Matrix, Multigrid, Pattern};
use crate::parallel;
use glam::DVec3;
use std::sync::Arc;

/// What is known of the value at a piece of the boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edge {
    /// The value itself.
    Value(f64),
    /// What enters per second and square metre.
    Enters(f64),
    /// Enters in proportion to the difference to a value outside.
    Film(f64, f64),
    /// Joined to the piece with this number: what leaves here enters there.
    Joined(u32),
}

/// How fast a round follows what it finds.
#[derive(Clone, Copy)]
pub(crate) struct Pace {
    /// The part of the new values that is taken.
    pub relax: f64,
    /// The part of a change in the corrections that is taken. They are computed
    /// from the values before the round and have limits; taken whole, the values
    /// may go round for ever where the flow turns in a dead corner.
    pub follow: f64,
    /// The flow stands: a remainder that no longer falls is the limits of the
    /// corrections going round, and they are held.
    pub stands: bool,
}

impl Pace {
    /// Within a step in time, which itself holds the values.
    pub const AT_ONCE: Pace = Pace {
        relax: 1.0,
        follow: 1.0,
        stands: false,
    };
    /// For a value the flow does not feel, once the flow stands.
    pub const ALONE: Pace = Pace {
        relax: 0.99,
        follow: 1.0 / 3.0,
        stands: true,
    };
}

/// How the equations of a round are solved.
#[derive(Clone, Copy)]
pub(crate) enum Means {
    /// Sweeps from cell to cell: enough where the values are held back or die away
    /// within a few cells.
    Sweeps(usize),
    /// Many levels of cells, for what spreads through the whole region.
    Grid(Goal),
}

/// What moves the value about, for one solution.
pub(crate) struct Transport<'a> {
    /// Per second through each face between cells, towards the second.
    pub flux: &'a [f64],
    /// The same as its first and its second cell see it, where zones turn; empty: as `flux`.
    pub seen: &'a [[f64; 2]],
    /// Per second out through each piece of the boundary.
    pub flux_out: &'a [f64],
    /// Spreading at each face and at each piece, per metre and unit.
    pub spread: &'a [f64],
    pub spread_out: &'a [f64],
    pub edges: &'a [Edge],
    /// What light brings to each joined piece, `[less, whole]`: `whole - less v` per second and
    /// square metre where the value there is `v`; empty: none.
    pub lit: &'a [[f64; 2]],
    /// The value of what flows in at each piece, where anything does.
    pub brings: &'a [f64],
    /// Made in each cell per second, and what is taken away in proportion to
    /// the value (never negative).
    pub made: &'a [f64],
    pub taken: &'a [f64],
    /// Cells whose value is given.
    pub fixed: Option<&'a [Option<f64>]>,
    pub pace: Pace,
    pub first_order: bool,
}

impl Transport<'_> {
    /// Of the two sides of a joint only the one beside the fluid is lit; both are told.
    fn lit(&self, i: usize) -> [f64; 2] {
        let of = |i: usize| self.lit.get(i).copied();
        let other = match self.edges[i] {
            Edge::Joined(k) => of(k as usize),
            _ => None,
        };
        let is_lit = |l: &[f64; 2]| *l != [0.0; 2];
        (of(i).filter(is_lit).or(other)).unwrap_or([0.0; 2])
    }

    fn sees(&self, face: usize) -> [f64; 2] {
        let own = || [self.flux[face]; 2];
        self.seen.get(face).copied().unwrap_or_else(own)
    }

    /// What both cells of a face see pass alike.
    fn passes(&self, face: usize) -> f64 {
        let [a, b] = self.sees(face);
        if a * b <= 0.0 {
            0.0
        } else if a.abs() < b.abs() {
            a
        } else {
            b
        }
    }
}

/// Watches the remainder once the flow stands. Where the flow turns with hardly any
/// spreading, the limits of the corrections can go round for ever, however little of a change
/// is taken; from then on they may only grow tighter, and so come to rest.
#[derive(Clone)]
struct Calm {
    /// The remainder that has to be halved, and the rounds since it was.
    mark: f64,
    waited: usize,
    /// The corrections at each face as parts of the difference across it, for centres
    /// beside the face and for what is carried: no more than these may be used. Empty:
    /// there is no need.
    most: Vec<[f64; 2]>,
}

impl Calm {
    /// Remainders that do not halve within so many rounds go round in circles.
    const PATIENCE: usize = 60;
    /// What is left of the limits when holding them was not enough.
    const TIGHTER: f64 = 0.7;

    /// After a round with this remainder, whose corrections were these parts.
    fn after(&mut self, off: f64, mut parts: Vec<[f64; 2]>) {
        self.waited += 1;
        let falls = off < 0.5 * self.mark;
        let stuck = !falls && self.waited >= Calm::PATIENCE;
        if falls || stuck {
            (self.mark, self.waited) = (off, 0);
        }
        if stuck && !self.most.is_empty() {
            let less = |p: &mut [f64; 2]| *p = p.map(|p| p * Calm::TIGHTER);
            parts.iter_mut().for_each(less);
        }
        if stuck || !self.most.is_empty() {
            self.most = parts;
        }
    }
}

/// The part of a new value that is taken in a cell of [`Carried::whole_from`]. Not all: a body
/// no heat leaves would have no temperature.
const WHOLE: f64 = 0.9999;

/// A carried value and the means to solve for it.
pub(crate) struct Carried {
    pub value: Vec<f64>,
    /// On each piece of the boundary.
    pub at: Vec<f64>,
    gradient: Gradient,
    pattern: Arc<Pattern>,
    grid: Option<Multigrid>,
    /// The faces between two kinds of matter, where the gradient of neither cell holds for
    /// the other; empty: there are none.
    pub unlike: Vec<bool>,
    /// Cells from this number on take their new values almost whole, as metal beside a flow:
    /// it conducts so much better than the film that brings its heat that holding it back a
    /// little from round to round holds its mean back for hundreds.
    pub whole_from: usize,
    /// The corrections in use: what passes each face beyond the simple scheme.
    corrections: Vec<f64>,
    calm: Calm,
}

/// A correction for centres that do not lie square to their face, no larger
/// than the difference it corrects: else heat would run from cold to warm
/// between cells of a thin layer.
fn within(aside: f64, direct: f64) -> f64 {
    aside.clamp(-direct.abs(), direct.abs())
}

fn put(cells: &Cells, passes: &[f64], load: &mut [f64]) {
    for (f, passes) in cells.faces.iter().zip(passes) {
        load[f.from as usize] -= passes;
        load[f.to as usize] += passes;
    }
}

/// What a round of a [`Carried`] begins from.
#[derive(Clone)]
pub(crate) struct KeptValue {
    value: Vec<f64>,
    at: Vec<f64>,
    corrections: Vec<f64>,
    calm: Calm,
}

impl Carried {
    pub fn keep(&self) -> KeptValue {
        KeptValue {
            value: self.value.clone(),
            at: self.at.clone(),
            corrections: self.corrections.clone(),
            calm: self.calm.clone(),
        }
    }

    /// As it was then.
    pub fn back(&mut self, kept: &KeptValue) {
        self.value.clone_from(&kept.value);
        self.at.clone_from(&kept.at);
        self.corrections.clone_from(&kept.corrections);
        self.calm.clone_from(&kept.calm);
        self.grid = None;
    }

    pub fn new(cells: &Cells, edges: &[Edge], value: Vec<f64>) -> Carried {
        let known = edges
            .iter()
            .map(|e| !matches!(e, Edge::Enters(_)))
            .collect();
        let joined = edges.iter().enumerate().filter_map(|(i, e)| match e {
            Edge::Joined(k) if (i as u32) < *k => Some((i, *k as usize)),
            _ => None,
        });
        let pairs = (cells.faces.iter().map(|f| (f.from, f.to)))
            .chain(joined.map(|(i, k)| (cells.bounds[i].cell, cells.bounds[k].cell)));
        let at = cells
            .bounds
            .iter()
            .map(|b| value[b.cell as usize])
            .collect();
        Carried {
            at,
            gradient: Gradient::new(cells, known),
            pattern: Pattern::with_columns(cells.count(), pairs, &cells.flat.columns),
            grid: None,
            unlike: Vec::new(),
            whole_from: usize::MAX,
            corrections: Vec::new(),
            calm: Calm {
                mark: f64::INFINITY,
                waited: 0,
                most: Vec::new(),
            },
            value,
        }
    }

    pub fn gradient(&self, cells: &Cells) -> Vec<DVec3> {
        self.gradient.of(cells, &self.value, &self.at)
    }

    /// One round: the equation is set up with the present values and solved
    /// for new ones. Gives how far the present values were off: the sum over
    /// all cells of what does not balance.
    pub fn round(&mut self, cells: &Cells, t: &Transport, by: Means) -> f64 {
        let gradient = self.gradient(cells);
        let mut m = Matrix::zero(&self.pattern);
        let mut load: Vec<f64> = t.made.to_vec();
        let (corrections, parts) = self.inner(cells, t, &gradient, &mut m);
        put(cells, &corrections, &mut load);
        self.outer(cells, t, &gradient, &mut m, &mut load);
        for (i, taken) in t.taken.iter().enumerate() {
            m.add_diag(i, *taken);
        }
        for (i, v) in t.fixed.into_iter().flatten().enumerate() {
            if let Some(v) = v {
                m.fix(i);
                load[i] = m.diag(i) * v;
            }
        }
        let mut left = vec![0.0; load.len()];
        m.residual(&load, &self.value, &mut left);
        let off = left.iter().map(|v| v.abs()).sum();
        if t.pace.stands {
            self.calm.after(off, parts);
        }
        put(cells, &self.follow(corrections, t.pace.follow), &mut load);
        for (i, load) in load.iter_mut().enumerate() {
            let relax = match i < self.whole_from {
                true => t.pace.relax,
                false => t.pace.relax.max(WHOLE),
            };
            let more = m.diag(i) * (1.0 / relax - 1.0);
            m.add_diag(i, more);
            *load += more * self.value[i];
        }
        match by {
            Means::Sweeps(count) => {
                (0..count).for_each(|_| sweep(&m, &load, &mut self.value));
            }
            Means::Grid(goal) => {
                match &mut self.grid {
                    Some(g) => g.refill(&m.values),
                    None => self.grid = Some(Multigrid::new(m)),
                }
                if let Some(g) = &self.grid {
                    gcr(g, &load, &mut self.value, goal);
                }
            }
        }
        self.settle_edges(cells, t, &gradient);
        off
    }

    /// Takes a part of the way to the new corrections; gives how far what is
    /// taken lies from them.
    fn follow(&mut self, new: Vec<f64>, part: f64) -> Vec<f64> {
        if self.corrections.len() != new.len() {
            self.corrections.clone_from(&new);
        }
        let short: Vec<f64> = (self.corrections.iter().zip(&new))
            .map(|(old, new)| (old - new) * (1.0 - part))
            .collect();
        self.corrections = new.iter().zip(&short).map(|(n, s)| n + s).collect();
        short
    }

    /// Fills the matrix; gives what passes each face beyond it, and that as parts of the
    /// difference across the face: see [`Calm`].
    fn inner(
        &self,
        cells: &Cells,
        t: &Transport,
        gradient: &[DVec3],
        m: &mut Matrix,
    ) -> (Vec<f64>, Vec<[f64; 2]>) {
        let v = &self.value;
        let room = room(cells, v, |i| {
            let known = t.flux_out[i] < 0.0 || !matches!(t.edges[i], Edge::Enters(_));
            known.then_some(self.at[i])
        });
        for (i, a, b, s) in cells.inner() {
            let ([first, second], spread) = (t.sees(i), t.spread[i] * s.size / s.apart);
            let (ab, ba) = ((-first).max(0.0), second.max(0.0));
            m.add_pair(i, a as u32, b as u32, spread + ab, spread + ba);
        }
        let both = parallel::collect(cells.faces.len(), 100, |i| {
            let (f, s) = (&cells.faces[i], &cells.face[i]);
            let (a, b) = (f.from as usize, f.to as usize);
            let (flux, spread) = (t.passes(i), t.spread[i] * s.size / s.apart);
            let far = cells.to_first(i, gradient[b]);
            let aside = match self.unlike.get(i) {
                Some(true) => 0.0,
                _ => far.dot(s.shift_to) - gradient[a].dot(s.shift_from),
            };
            let across = v[b] - v[a];
            let [most_aside, most] = self.calm.most.get(i).copied().unwrap_or([1.0; 2]);
            let aside = within(aside, most_aside * across);
            let passes = -spread * aside;
            let part = |v: f64| {
                if across == 0.0 {
                    0.0
                } else {
                    (v / across).abs()
                }
            };
            if t.first_order {
                return (passes, [part(aside), 0.0]);
            }
            let step = f.step();
            let more = if flux >= 0.0 {
                carried([v[a], v[b]], gradient[a].dot(step), s.second, room[a])
            } else {
                let along = -far.dot(step);
                carried([v[b], v[a]], along, 1.0 - s.second, room[b])
            };
            let more = within(more, most * across);
            (passes + flux * more, [part(aside), part(more)])
        });
        both.into_iter().unzip()
    }

    fn outer(
        &self,
        cells: &Cells,
        t: &Transport,
        gradient: &[DVec3],
        m: &mut Matrix,
        load: &mut [f64],
    ) {
        let mut joined = cells.faces.len();
        for (i, c, s) in cells.outer() {
            let enters = (-t.flux_out[i]).max(0.0);
            m.add_diag(c, enters);
            load[c] += enters * t.brings[i];
            let shifted = gradient[c].dot(s.shift);
            let lets = t.spread_out[i] / s.apart;
            match t.edges[i] {
                Edge::Value(v) => {
                    m.add_diag(c, lets * s.size);
                    load[c] += lets * s.size * (v - within(shifted, v - self.value[c]));
                }
                Edge::Enters(q) => load[c] += q * s.size,
                Edge::Film(h, outside) => {
                    let both = lets * h / (lets + h) * s.size;
                    m.add_diag(c, both);
                    load[c] += both * (outside - within(shifted, outside - self.value[c]));
                }
                Edge::Joined(k) => {
                    let k = k as usize;
                    if i < k {
                        let (other, o) = (cells.bounds[k].cell as usize, &cells.bound[k]);
                        let far = t.spread_out[k] / o.apart;
                        let [less, whole] = t.lit(i);
                        let all = lets + far + less;
                        let both = lets * far / all * s.size;
                        m.add_pair(joined, c as u32, other as u32, both, both);
                        let aside = shifted - gradient[other].dot(o.shift);
                        let direct = self.value[other] - self.value[c];
                        let passes = both * within(aside, direct);
                        load[c] -= passes;
                        load[other] += passes;
                        if less > 0.0 || whole != 0.0 {
                            for (i, c, own) in [(i, c, lets), (k, other, far)] {
                                let part = own / all * s.size;
                                let beside = self.near(cells, t, gradient, i).0 - self.value[c];
                                m.add_diag(c, part * less);
                                load[c] += part * (whole - less * beside);
                            }
                        }
                        joined += 1;
                    }
                }
            }
        }
    }

    /// The value level with the cell on the line square to a piece of the
    /// boundary, and the difference that drives anything across.
    fn near(&self, cells: &Cells, t: &Transport, gradient: &[DVec3], i: usize) -> (f64, f64) {
        let own = |i: usize| self.value[cells.bounds[i].cell as usize];
        let aside = gradient[cells.bounds[i].cell as usize].dot(cells.bound[i].shift);
        let direct = match t.edges[i] {
            Edge::Enters(_) => return (own(i) + aside, 0.0),
            Edge::Value(v) | Edge::Film(_, v) => v - own(i),
            Edge::Joined(k) => own(k as usize) - own(i),
        };
        (own(i) + within(aside, direct), direct)
    }

    /// The values on the boundary that follow from those in the cells.
    fn settle_edges(&mut self, cells: &Cells, t: &Transport, gradient: &[DVec3]) {
        let lets = |i: usize| t.spread_out[i] / cells.bound[i].apart;
        // Where nothing is known at the wall the gradient alone tells the value there. In a
        // sliver it may be anything: no more than the neighbours have is believed.
        let room = room(cells, &self.value, |i| {
            let known = t.flux_out[i] < 0.0 || !matches!(t.edges[i], Edge::Enters(_));
            known.then_some(self.at[i])
        });
        let at: Vec<f64> = (t.edges.iter().enumerate())
            .map(|(i, e)| {
                let (near, direct) = self.near(cells, t, gradient, i);
                let near = match e {
                    Edge::Enters(_) => {
                        let (low, high) = room[cells.bounds[i].cell as usize];
                        near.clamp(low, high)
                    }
                    _ => near,
                };
                match *e {
                    Edge::Value(v) => v,
                    Edge::Enters(_) if t.flux_out[i] < 0.0 => t.brings[i],
                    Edge::Enters(_) if t.spread_out[i] <= 0.0 => near,
                    Edge::Enters(q) => near + q / lets(i),
                    Edge::Film(h, outside) => (lets(i) * near + h * outside) / (lets(i) + h),
                    Edge::Joined(k) => {
                        let k = k as usize;
                        let aside = |i: usize| {
                            gradient[cells.bounds[i].cell as usize].dot(cells.bound[i].shift)
                        };
                        let passes = direct - within(aside(i) - aside(k), direct);
                        let [less, whole] = t.lit(i);
                        near + (passes * lets(k) + whole - less * near) / (lets(i) + lets(k) + less)
                    }
                }
            })
            .collect();
        self.at = at;
    }

    /// Enters the cell through a piece of the boundary by spreading, per
    /// second and square metre.
    pub fn enters(&self, cells: &Cells, t: &Transport, gradient: &[DVec3], i: usize) -> f64 {
        match t.edges[i] {
            Edge::Enters(q) => q,
            _ => {
                let near = self.near(cells, t, gradient, i).0;
                t.spread_out[i] / cells.bound[i].apart * (self.at[i] - near)
            }
        }
    }
}

/// By how much the value at a face differs from that of the cell `up` the flow
/// comes from. `along`: the change over the step to the next cell `down` by the
/// gradient; `part`: how far the face is on that step; `room`: the least and the
/// largest value beside `up`.
///
/// Van Leer's limiter, and never beyond `down`, nor more than a neighbour of `up`
/// differs the other way: else a cell gives away what never entered it.
fn carried([up, down]: [f64; 2], along: f64, part: f64, room: (f64, f64)) -> f64 {
    let change = down - up;
    // The change in the cell upstream of `up`, from its gradient.
    let before = 2.0 * along - change;
    if change * before <= 0.0 {
        return 0.0;
    }
    let more = part * 2.0 * before * change / (before + change);
    if change > 0.0 {
        more.min(change).min(up - room.0)
    } else {
        more.max(change).max(up - room.1)
    }
}
