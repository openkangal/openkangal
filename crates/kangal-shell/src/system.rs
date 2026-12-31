// SPDX-License-Identifier: AGPL-3.0-or-later
//! The unknowns of a model that are left when what is held and what follows
//! others is taken out, and matrices over them.

use crate::beam::Warp;
use crate::model::{Link, Model, Place, ShellError};
use crate::rails::{solved, Followed};
use glam::{DMat3, DVec3};
use kangal_linsolve::{Coo, Csr};
use std::collections::BTreeMap;

/// One of the unknowns of the whole model as a sum of the free ones.
#[derive(Clone, Debug, Default)]
struct Sum {
    terms: Vec<(u32, f64)>,
    /// Unknowns of the model that are held: what follows them passes its
    /// forces on to their supports.
    held: Vec<(u32, f64)>,
    fixed: f64,
}

/// How the unknowns of the whole model follow from the free ones.
#[derive(Clone, Debug)]
pub(crate) struct Unknowns {
    /// Where the nodes of each solid begin.
    starts: Vec<usize>,
    points: usize,
    /// The first rate of twist, and the points at both ends of each beam.
    rates: usize,
    ends: Vec<[u32; 2]>,
    sums: Vec<Sum>,
    pub free: usize,
}

enum State {
    Free,
    Held(f64),
    Tied(Vec<(usize, f64)>),
    /// Follows from the others of its three; the first of these.
    Railed(usize, Followed),
    /// Being worked out: met again, it runs in a circle.
    Open,
    Done,
}

impl Unknowns {
    pub fn new(model: &Model) -> Result<Unknowns, ShellError> {
        let points = 6 * model.points.len();
        let mut starts = vec![points];
        for s in &model.solids {
            starts.push(starts[starts.len() - 1] + 3 * s.mesh.nodes.len());
        }
        let count = model.unknowns();
        let mut own = Unknowns {
            starts,
            points,
            rates: model.first_rate(),
            ends: model.beams.iter().map(|b| b.ends).collect(),
            sums: vec![Sum::default(); count],
            free: 0,
        };
        let mut states: Vec<State> = (0..count).map(|_| State::Free).collect();
        for link in &model.links {
            for (unknown, sum) in own.tied(model, link)? {
                own.set(&mut states, unknown, State::Tied(sum))?;
            }
        }
        for hinge in &model.hinges {
            if !hinge.is_sound() {
                return Err(ShellError::Reference("way of a hinge"));
            }
            let [point, on, ways] = [hinge.point, hinge.on, hinge.own].map(Place::Point);
            let first = own.first(point)?;
            let sums = hinge.sums(own.first(on)?, own.first(ways)?);
            for (n, sum) in sums.into_iter().enumerate() {
                own.set(&mut states, first + n, State::Tied(sum))?;
            }
        }
        own.warps(model, &mut states)?;
        let mut rails = own.rails(model)?;
        for hold in &model.holds {
            let first = own.first(hold.place)?;
            if hold.unknown >= own.width(hold.place) {
                return Err(ShellError::Reference("unknown"));
            }
            let unknown = first + hold.unknown;
            if let Some(rows) = rails.get_mut(&(unknown - hold.unknown % 3)) {
                rows.push((DVec3::AXES[hold.unknown % 3].to_array(), hold.value));
                continue;
            }
            // Edges that meet hold their corner twice.
            if !matches!(states[unknown], State::Held(v) if v == hold.value) {
                own.set(&mut states, unknown, State::Held(hold.value))?;
            }
        }
        for (first, rows) in rails {
            let all = solved(&rows).ok_or_else(|| ShellError::TiedTwice(own.place(first)))?;
            for f in all {
                own.set(&mut states, first + f.unknown, State::Railed(first, f))?;
            }
        }
        for unknown in 0..count {
            own.resolve(&mut states, unknown)?;
        }
        Ok(own)
    }

    /// Holds the rates of twist where the section does not warp or an end keeps it
    /// flat, and lets beams that go on in each other share theirs.
    fn warps(&self, model: &Model, states: &mut [State]) -> Result<(), ShellError> {
        let mut shared: BTreeMap<u32, usize> = BTreeMap::new();
        for (n, beam) in model.beams.iter().enumerate() {
            let bar = model.bars.get(beam.bar);
            let bar = bar.ok_or(ShellError::Reference("bar"))?;
            for (end, warp) in beam.warp.into_iter().enumerate() {
                let own = self.rates + 2 * n + end;
                if bar.section.warping == 0.0 || warp == Warp::Flat {
                    states[own] = State::Held(0.0);
                } else if warp == Warp::On {
                    let first = *shared.entry(beam.ends[end]).or_insert(own);
                    if first != own {
                        states[own] = State::Tied(vec![(first, 1.0)]);
                    }
                }
            }
        }
        Ok(())
    }

    /// The unknowns of a beam in the order of its element.
    pub fn of_beam(&self, n: usize) -> Result<Vec<usize>, ShellError> {
        let mut out = Vec::with_capacity(14);
        for end in self.ends[n] {
            let first = self.first(Place::Point(end))?;
            out.extend(first..first + 6);
        }
        out.extend([0, 1].map(|end| self.rates + 2 * n + end));
        Ok(out)
    }

    /// The directions held, by the first of the three unknowns they are over.
    fn rails(&self, model: &Model) -> Result<BTreeMap<usize, Vec<Row>>, ShellError> {
        let mut out: BTreeMap<usize, Vec<Row>> = BTreeMap::new();
        for rail in &model.rails {
            let first = self.first(rail.place)?;
            let direction = rail.direction.try_normalize();
            let direction = direction.ok_or(ShellError::Reference("direction"))?;
            if rail.turn && self.width(rail.place) == 3 {
                return Err(ShellError::Reference("unknown"));
            }
            let rows = out.entry(first + 3 * usize::from(rail.turn)).or_default();
            rows.push((direction.to_array(), rail.value));
        }
        Ok(out)
    }

    fn set(&self, states: &mut [State], unknown: usize, s: State) -> Result<(), ShellError> {
        if !matches!(states[unknown], State::Free) {
            return Err(ShellError::TiedTwice(self.place(unknown)));
        }
        states[unknown] = s;
        Ok(())
    }

    /// Follows the ties down to free unknowns.
    fn resolve(&mut self, states: &mut [State], unknown: usize) -> Result<(), ShellError> {
        match std::mem::replace(&mut states[unknown], State::Open) {
            State::Done => {}
            State::Open => return Err(ShellError::TiedTwice(self.place(unknown))),
            State::Free => {
                self.sums[unknown].terms = vec![(self.free as u32, 1.0)];
                self.free += 1;
            }
            State::Held(value) => {
                self.sums[unknown].fixed = value;
                self.sums[unknown].held = vec![(unknown as u32, 1.0)];
            }
            State::Tied(to) => self.sums[unknown] = self.sum(states, &to)?,
            State::Railed(first, f) => {
                let to: Vec<(usize, f64)> = f.of.iter().map(|(n, v)| (first + n, *v)).collect();
                let mut sum = self.sum(states, &to)?;
                sum.fixed += f.value;
                // The force of the support is along what is held.
                sum.held.push((unknown as u32, 1.0));
                sum.held.extend(to.iter().map(|(n, v)| (*n as u32, -v)));
                self.sums[unknown] = sum;
            }
        }
        states[unknown] = State::Done;
        Ok(())
    }

    /// Some unknowns with their shares, over the free ones.
    fn sum(&mut self, states: &mut [State], of: &[(usize, f64)]) -> Result<Sum, ShellError> {
        let mut sum = Sum::default();
        for (other, by) in of {
            self.resolve(states, *other)?;
            let own = &self.sums[*other];
            sum.fixed += by * own.fixed;
            sum.terms
                .extend(own.terms.iter().map(|(n, v)| (*n, by * v)));
            sum.held.extend(own.held.iter().map(|(n, v)| (*n, by * v)));
        }
        merge(&mut sum.terms);
        Ok(sum)
    }

    /// The unknowns a link takes out, each as a sum of others.
    fn tied(&self, model: &Model, link: &Link) -> Result<Vec<Tied>, ShellError> {
        match link {
            Link::Follow { place, of } => {
                let middle = |sum: DVec3, (p, w): &(u32, f64)| -> Result<DVec3, ShellError> {
                    Ok(sum + model.at(Place::Point(*p))? * *w)
                };
                let arm = model.at(*place)? - of.iter().try_fold(DVec3::ZERO, middle)?;
                let first = self.first(*place)?;
                let mut out: Vec<Tied> = (0..self.width(*place))
                    .map(|n| (first + n, Vec::new()))
                    .collect();
                for (point, share) in of {
                    let master = self.first(Place::Point(*point))?;
                    for n in 0..3 {
                        out[n].1.push((master + n, *share));
                        // `(θ × arm)` along axis `n`.
                        let turn = arm.cross(DVec3::AXES[n]);
                        for (m, v) in turn.to_array().into_iter().enumerate() {
                            if v != 0.0 {
                                out[n].1.push((master + 3 + m, share * v));
                            }
                        }
                        if out.len() == 6 {
                            out[3 + n].1.push((master + 3 + n, *share));
                        }
                    }
                }
                Ok(out)
            }
            Link::Mean { point, of } => self.mean(model, *point, of),
        }
    }

    fn mean(
        &self,
        model: &Model,
        point: u32,
        of: &[(Place, f64)],
    ) -> Result<Vec<Tied>, ShellError> {
        let whole: f64 = of.iter().map(|o| o.1).sum();
        let mut middle = DVec3::ZERO;
        for (place, w) in of {
            middle += model.at(*place)? * (w / whole);
        }
        // `θ = J⁻¹ Σ w r × u` is the turn that fits the displacements best.
        let mut spread = DMat3::ZERO;
        for (place, w) in of {
            let r = model.at(*place)? - middle;
            let outer = DMat3::from_cols(r * r.x, r * r.y, r * r.z);
            spread += (DMat3::from_diagonal(DVec3::splat(r.length_squared())) - outer) * *w;
        }
        let size = spread.x_axis.x + spread.y_axis.y + spread.z_axis.z;
        if spread.determinant() < 1e-9 * size.powi(3) || size.is_nan() || size <= 0.0 {
            return Err(ShellError::MeanTurn(point));
        }
        let back = spread.inverse();
        let arm = model.at(Place::Point(point))? - middle;
        let first = self.first(Place::Point(point))?;
        let mut out: Vec<Tied> = (0..6).map(|n| (first + n, Vec::new())).collect();
        for (place, w) in of {
            let r = model.at(*place)? - middle;
            let master = self.first(*place)?;
            for (m, axis) in DVec3::AXES.into_iter().enumerate() {
                let turn = back * r.cross(axis) * *w;
                let moved = axis * (w / whole) + turn.cross(arm);
                for n in 0..3 {
                    out[n].1.push((master + m, moved[n]));
                    out[3 + n].1.push((master + m, turn[n]));
                }
            }
        }
        Ok(out)
    }

    /// The first unknown of a place.
    pub fn first(&self, place: Place) -> Result<usize, ShellError> {
        let (from, width, n, end) = match place {
            Place::Point(p) => (0, 6, p as usize, self.points),
            Place::Solid { body, node } => {
                let body = body as usize;
                if body + 1 >= self.starts.len() {
                    return Err(ShellError::Reference("solid"));
                }
                (self.starts[body], 3, node as usize, self.starts[body + 1])
            }
        };
        let first = from + width * n;
        if first >= end {
            return Err(ShellError::Reference("place"));
        }
        Ok(first)
    }

    pub fn width(&self, place: Place) -> usize {
        match place {
            Place::Point(_) => 6,
            Place::Solid { .. } => 3,
        }
    }

    pub fn place(&self, unknown: usize) -> Place {
        if unknown < self.points {
            return Place::Point((unknown / 6) as u32);
        }
        if unknown >= self.rates {
            let own = unknown - self.rates;
            return Place::Point(self.ends[own / 2][own % 2]);
        }
        let body = self.starts.iter().rposition(|s| *s <= unknown).unwrap_or(0);
        Place::Solid {
            body: body as u32,
            node: ((unknown - self.starts[body]) / 3) as u32,
        }
    }

    /// Along or about which axis.
    pub fn axis(&self, unknown: usize) -> usize {
        unknown.saturating_sub(self.points * usize::from(unknown >= self.points)) % 3
    }

    pub fn is_displacement(&self, unknown: usize) -> bool {
        unknown < self.rates && (unknown >= self.points || unknown % 6 < 3)
    }

    /// Where the unknowns of the nodes of the solids end.
    pub fn of_places(&self) -> usize {
        self.rates
    }

    /// How many of the unknowns belong to points: the first ones.
    pub fn of_points(&self) -> usize {
        self.points
    }

    /// The unknowns of the whole model.
    pub fn count(&self) -> usize {
        self.sums.len()
    }

    /// Whether a free unknown is at the bottom of one of the model.
    pub fn owner(&self, free: usize) -> Place {
        let own = |s: &Sum| s.terms.iter().any(|t| t.0 as usize == free);
        self.place(self.sums.iter().position(own).unwrap_or(0))
    }

    /// Values of the whole model from the free ones; `held`: with the values
    /// that are prescribed, which a mode of vibration does not have.
    pub fn spread(&self, free: &[f64], held: bool) -> Vec<f64> {
        self.sums
            .iter()
            .map(|s| {
                let own: f64 = s.terms.iter().map(|(n, v)| v * free[*n as usize]).sum();
                own + if held { s.fixed } else { 0.0 }
            })
            .collect()
    }

    /// Forces on the whole model as those on the free unknowns.
    pub fn gather(&self, whole: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.free];
        for (s, f) in self.sums.iter().zip(whole) {
            for (n, v) in &s.terms {
                out[*n as usize] += v * f;
            }
        }
        out
    }

    /// Forces on the whole model as those on what holds it: a value for each
    /// unknown, zero where it is not held.
    pub fn on_supports(&self, whole: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; whole.len()];
        for (s, f) in self.sums.iter().zip(whole) {
            for (n, v) in &s.held {
                out[*n as usize] += v * f;
            }
        }
        out
    }

    /// Whether a value is prescribed that is not zero.
    pub fn is_driven(&self) -> bool {
        self.sums.iter().any(|s| s.fixed != 0.0)
    }
}

/// Adds up what belongs to the same unknown.
fn merge(terms: &mut Vec<(u32, f64)>) {
    terms.sort_by_key(|t| t.0);
    terms.dedup_by(|later, first| {
        let same = later.0 == first.0;
        if same {
            first.1 += later.1;
        }
        same
    });
}

/// A unit direction over three unknowns, and the value along it.
type Row = ([f64; 3], f64);

type Tied = (usize, Vec<(usize, f64)>);

/// Collects element matrices over the free unknowns.
pub(crate) struct Assembly<'a> {
    unknowns: &'a Unknowns,
    coo: Coo,
}

impl<'a> Assembly<'a> {
    pub fn new(unknowns: &'a Unknowns) -> Assembly<'a> {
        Assembly {
            unknowns,
            coo: Coo::new(unknowns.free, unknowns.free),
        }
    }

    pub fn add(&mut self, places: &[usize], matrix: &[f64]) {
        let n = places.len();
        for (r, row) in places.iter().zip(matrix.chunks_exact(n)) {
            for (i, a) in &self.unknowns.sums[*r].terms {
                for (c, v) in places.iter().zip(row) {
                    if *v != 0.0 {
                        for (j, b) in &self.unknowns.sums[*c].terms {
                            self.coo.push(*i as usize, *j as usize, a * b * v);
                        }
                    }
                }
            }
        }
    }

    /// Makes sure that an unknown has its place on the diagonal.
    pub fn touch(&mut self, free: usize) {
        self.coo.push(free, free, 0.0);
    }

    pub fn finish(self) -> Csr {
        self.coo.to_csr()
    }
}
