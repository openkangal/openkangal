// SPDX-License-Identifier: AGPL-3.0-or-later
//! The balances gone through backwards: how a sum of them, each with a weight, changes
//! with velocity and pressure in every cell. That is the transposed matrix of the settled
//! flow times the weights, without ever writing the matrix down.

use super::eddies::Stir;
use super::settled::Settled;
use crate::scheme::BoundShape;
use crate::solve::friction::slip;
use crate::solve::{hold, Lead, Meets, Near};
use glam::{DMat3, DVec3};

/// One number for each unknown, or for each balance: of forces and of mass in the cells,
/// and of what leaves at the pieces of the boundary (zero where that is known).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Each {
    pub u: Vec<DVec3>,
    pub p: Vec<f64>,
    pub q: Vec<f64>,
    /// Of `k` and `omega` of a turbulent flow, by cell; empty of a laminar one.
    pub stirs: [Vec<f64>; 2],
}

impl Each {
    pub fn none(cells: usize, bounds: usize) -> Each {
        Each {
            u: vec![DVec3::ZERO; cells],
            p: vec![0.0; cells],
            q: vec![0.0; bounds],
            stirs: Default::default(),
        }
    }

    /// The same of a turbulent flow.
    pub fn stirred(cells: usize, bounds: usize) -> Each {
        Each {
            stirs: [vec![0.0; cells], vec![0.0; cells]],
            ..Each::none(cells, bounds)
        }
    }

    /// The sum of the products, those of velocity, pressure and flow each times its own
    /// number: their units differ. What belongs to `k` and `omega` has none.
    pub fn dot(&self, o: &Each, by: [f64; 3]) -> f64 {
        let u: f64 = self.u.iter().zip(&o.u).map(|(a, b)| a.dot(*b)).sum();
        let p: f64 = self.p.iter().zip(&o.p).map(|(a, b)| a * b).sum();
        let q: f64 = self.q.iter().zip(&o.q).map(|(a, b)| a * b).sum();
        let pairs = self.stirs.iter().zip(&o.stirs);
        let stirs: f64 = pairs
            .map(|(a, b)| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>())
            .sum();
        u * by[0] + p * by[1] + q * by[2] + stirs
    }

    /// Adds `f` times the other.
    pub fn add(&mut self, f: f64, o: &Each) {
        self.u.iter_mut().zip(&o.u).for_each(|(a, b)| *a += *b * f);
        self.p.iter_mut().zip(&o.p).for_each(|(a, b)| *a += b * f);
        self.q.iter_mut().zip(&o.q).for_each(|(a, b)| *a += b * f);
        for (own, o) in self.stirs.iter_mut().zip(&o.stirs) {
            own.iter_mut().zip(o).for_each(|(a, b)| *a += b * f);
        }
    }
}

/// How the result that is looked at changes with what is known on the boundary, piece by
/// piece, and in the cells.
#[derive(Clone, Debug, Default)]
pub(super) struct Seeds {
    /// With the pressure.
    pub p_at: Vec<f64>,
    /// With what leaves, kg/s.
    pub q: Vec<f64>,
    /// With the velocity at an opening.
    pub u_at: Vec<DVec3>,
    /// With the pull of the fluid along a wall, Pa.
    pub shear: Vec<DVec3>,
    /// With the velocity in the cells; empty: not at all.
    pub u: Vec<DVec3>,
    /// With the flow through each face, kg/s, the viscosity the eddies add in each cell, and
    /// the speed past each piece of a wall, as heat hangs on them; empty: not at all.
    pub flux: Vec<f64>,
    pub added: Vec<f64>,
    pub past: Vec<f64>,
}

/// What lies between the unknowns and the balances: how the sum changes with it.
pub(super) struct Between {
    /// With the gradients, that of the pressure before a part of it is taken.
    pub turn: Vec<DMat3>,
    pub slope: Vec<DVec3>,
    /// With the push of the pressure on the skin of a cell, N, and with its mean gradient
    /// that no force balances, where it moves the flow through the faces.
    pub skin: Vec<DVec3>,
    pub push: Vec<DVec3>,
    /// With the pressure on the boundary, and with the velocity there as the gradients
    /// take it.
    pub p_at: Vec<f64>,
    pub u_at: Vec<DVec3>,
    /// With the velocity there as all else takes it.
    pub ends: Vec<DVec3>,
    /// With what the turbulence of a turbulent flow is made of.
    pub stir: Option<Stir>,
    /// With the part of the gradient of the velocity that counts, and of the pressure.
    pub counts: Vec<f64>,
    pub rises: Vec<f64>,
}

/// `a` times `b`, as a matrix takes a way to the change of a vector.
pub(super) fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// How often the difference to the wall and the slope square to it count in the friction:
/// `solve::friction::slip`; `law`: the viscosity follows a law of the wall.
pub(super) fn parabola(s: &BoundShape, law: bool) -> (f64, f64) {
    if s.square && !law {
        (2.0, s.apart)
    } else {
        (1.0, 0.0)
    }
}

impl Settled<'_> {
    /// How the sum of the balances, weighted by `by`, and of the result behind `seeds`
    /// changes with the unknowns.
    pub fn back(&self, by: &Each, seeds: Option<&Seeds>) -> (Each, Between) {
        let cells = self.cells;
        let (n, m) = (cells.count(), cells.bounds.len());
        let mut out = match self.eddies {
            Some(_) => Each::stirred(n, m),
            None => Each::none(n, m),
        };
        let mut mid = Between {
            turn: vec![DMat3::ZERO; n],
            slope: vec![DVec3::ZERO; n],
            skin: vec![DVec3::ZERO; n],
            push: vec![DVec3::ZERO; n],
            p_at: vec![0.0; m],
            u_at: Vec::new(),
            ends: Vec::new(),
            stir: self.eddies.as_ref().map(|e| e.carry(&by.stirs, self)),
            counts: vec![0.0; n],
            rises: Vec::new(),
        };
        // With the forces of the zones; with the velocity on the boundary.
        let mut force = vec![DVec3::ZERO; n];
        let mut u_at = vec![DVec3::ZERO; m];
        let carries = seeds.map_or(&[][..], |s| &s.flux);
        self.back_faces((by, carries), &mut out, &mut mid, &mut force);
        self.back_bounds(by, &mut out, &mut mid, &mut force, &mut u_at);
        if let Some(s) = seeds {
            self.back_seeds(s, &mut out, &mut mid, &mut u_at);
        }
        self.back_leads(&mut out, &mut mid, &mut u_at);
        if let (Some(e), Some(stir)) = (&self.eddies, &mut mid.stir) {
            out.stirs = e.close(&by.stirs, self, stir, (&mut mid.turn, &mut out.u));
            u_at.iter_mut().zip(&stir.u_at).for_each(|(a, b)| *a += *b);
            for (i, m) in self.edges.meets.iter().enumerate() {
                if m.is_free() {
                    out.q[i] += stir.q[i];
                }
            }
        }

        // The balance takes the push on the skin less the forces of the zones.
        for i in 0..n {
            mid.skin[i] = by.u[i] + mid.push[i] / cells.volume[i];
        }
        if !self.pulls.is_empty() {
            let less: Vec<DVec3> = mid.skin.iter().map(|s| -*s).collect();
            self.back_zones(&less, &mut force);
            for (i, f) in force.iter().enumerate() {
                out.u[i] += self.pulls[i].transpose() * *f;
            }
        }
        // The pressure at the faces and on the boundary.
        for (i, a, b, s) in cells.inner() {
            let c = cells.faces[i].area.dot(mid.skin[a] - mid.skin[b]);
            let (ca, cb) = (c * (1.0 - s.second), c * s.second);
            out.p[a] += ca;
            out.p[b] += cb;
            mid.slope[a] += s.shift_from * ca;
            mid.slope[b] += s.shift_to * cb;
        }
        for (i, b) in cells.bounds.iter().enumerate() {
            let c = b.cell as usize;
            mid.p_at[i] += b.area.dot(mid.skin[c]);
            if !self.edges.meets[i].is_free() {
                out.p[c] += mid.p_at[i];
                mid.slope[c] += b.offset * mid.p_at[i];
            }
        }
        // The gradients.
        mid.rises = (mid.slope.iter().zip(&self.steep))
            .map(|(by, slope)| by.dot(*slope))
            .collect();
        hold(&mut mid.slope, &self.rises);
        for (i, lead) in self.pressed.iter().enumerate() {
            let Some(lead) = lead else { continue };
            mid.slope[i] += self.way(lead) * (lead.on.x * mid.rises[i]);
            for (near, by) in lead.with {
                if let Near::Cell(c) = near {
                    out.p[c as usize] += by.x * mid.rises[i];
                }
            }
        }
        let mut free_at = vec![0.0; m];
        self.slopes
            .back_pressure(cells, &mid.slope, &mut out.p, &mut free_at);
        let mut known_at = vec![DVec3::ZERO; m];
        self.slopes
            .back_velocity(cells, &mid.turn, &mut out.u, &mut known_at);
        for (i, c, s) in cells.outer() {
            match self.edges.meets[i] {
                Meets::Slip => {
                    let v = known_at[i] + u_at[i];
                    out.u[c] += v - s.unit * v.dot(s.unit);
                }
                Meets::Pressure(_) | Meets::Open(_) => {
                    if self.state.flux_out[i] >= 0.0 {
                        out.u[c] += u_at[i];
                    } else {
                        out.q[i] += u_at[i].dot(s.unit) / (self.fluid.density * s.size);
                    }
                    mid.p_at[i] += free_at[i];
                    if self.draws[i] {
                        out.q[i] += mid.p_at[i] * self.drawn(i, s) / s.size;
                    }
                }
                Meets::Wall(_) | Meets::Velocity(_) => out.q[i] = 0.0,
            }
        }
        mid.u_at = known_at;
        mid.ends = u_at;
        (out, mid)
    }

    fn back_faces(
        &self,
        (by, more): (&Each, &[f64]),
        out: &mut Each,
        mid: &mut Between,
        force: &mut [DVec3],
    ) {
        let density = self.fluid.density;
        for (i, a, b, s) in self.cells.inner() {
            let f = &self.cells.faces[i];
            let (la, lb) = (by.u[a], by.u[b]);
            // Friction.
            let wide = s.size / s.apart;
            let rub = (la - lb) * (self.viscosity[i] * wide);
            out.u[a] += rub;
            out.u[b] -= rub;
            mid.turn[a] += outer(rub, s.shift_from);
            mid.turn[b] -= outer(rub, s.shift_to);
            let mut passes = more.get(i).copied().unwrap_or(0.0);
            if let Some(stir) = &mut mid.stir {
                // Where the viscosity is uneven the other half of the shear counts as well.
                let l = la - lb;
                let turned = outer(f.area, l) * self.viscosity[i];
                mid.turn[a] -= turned * (1.0 - s.second);
                mid.turn[b] -= turned * s.second;
                let slides = self.state.u[a] - self.state.u[b] + self.turn[a] * s.shift_from
                    - self.turn[b] * s.shift_to;
                let mean = self.turn[a] * (1.0 - s.second) + self.turn[b] * s.second;
                let pulls = l.dot(slides) * wide - f.area.dot(mean * l);
                stir.added[a] += pulls * (1.0 - s.second);
                stir.added[b] += pulls * s.second;
                passes += stir.flux[i];
            }
            // What is carried.
            let (_, carries) = self.carried(i);
            let (ua, ub) = (self.state.u[a], self.state.u[b]);
            let mut straight = DVec3::ZERO;
            for (c, l) in carries.iter().zip([la, -lb]) {
                let v = l * c.seen;
                let (up, way) = if c.first { (a, f.start) } else { (b, f.end) };
                match self.straight {
                    Some(w) => {
                        out.u[up] += v * (1.0 - w);
                        mid.turn[up] += outer(v * ((1.0 - w) * self.counts[up]), way);
                        mid.counts[up] += v.dot(self.turn[up] * way) * (1.0 - w);
                        straight += v * w;
                    }
                    None => out.u[up] += v,
                }
            }
            out.u[a] -= la * carries[0].seen;
            out.u[b] += lb * carries[1].seen;
            // The flow through the face itself.
            let flux = la.dot(carries[0].value - ua) - lb.dot(carries[1].value - ub) + by.p[a]
                - by.p[b]
                + passes;
            straight += f.area * (density * flux);
            let tie = density * flux * self.tie(i);
            out.p[b] -= tie;
            out.p[a] += tie;
            let step = f.step() * tie;
            mid.push[a] += step * (1.0 - s.second);
            mid.push[b] += step * s.second;
            if !self.pulls.is_empty() {
                force[a] += f.start * tie;
                force[b] -= f.end * tie;
            }
            let (sa, sb) = (straight * (1.0 - s.second), straight * s.second);
            out.u[a] += sa;
            out.u[b] += sb;
            mid.turn[a] += outer(sa, s.shift_from);
            mid.turn[b] += outer(sb, s.shift_to);
        }
    }

    /// How much flows through a face for each Pa between its cells, m³/s.
    pub fn tie(&self, face: usize) -> f64 {
        let (f, s) = (&self.cells.faces[face], &self.cells.face[face]);
        s.mean(self.ease[f.from as usize], self.ease[f.to as usize]) * s.size / s.apart
    }

    fn back_bounds(
        &self,
        by: &Each,
        out: &mut Each,
        mid: &mut Between,
        force: &mut [DVec3],
        u_at: &mut [DVec3],
    ) {
        let density = self.fluid.density;
        for (i, c, s) in self.cells.outer() {
            let b = &self.cells.bounds[i];
            let l = by.u[c];
            let rub = self.viscosity_at[i] * s.size / s.apart;
            if let Some(stir) = &mut mid.stir {
                let (pulls, wide) = (l.dot(self.past(i, c, s)), s.size / s.apart);
                match self.edges.meets[i] {
                    Meets::Wall(_) => stir.at_walls[i] += pulls * wide,
                    _ => stir.added[c] += pulls * wide,
                }
            }
            match self.edges.meets[i] {
                Meets::Wall(_) => {
                    self.back_slip(s, c, l * rub, out, mid);
                }
                Meets::Slip => out.u[c] += s.unit * (2.0 * rub * l.dot(s.unit)),
                Meets::Velocity(_) => {
                    out.u[c] += l * rub;
                    mid.turn[c] += outer(l * rub, s.shift);
                }
                Meets::Pressure(_) | Meets::Open(_) => {
                    let q = by.q[i];
                    out.q[i] += q + by.p[c];
                    out.u[c] -= b.area * (density * q);
                    let tie = density * q * self.ease[c] * s.size / s.apart;
                    mid.p_at[i] += tie;
                    out.p[c] -= tie;
                    mid.push[c] -= b.offset * tie;
                    if !self.pulls.is_empty() {
                        force[c] -= b.offset * tie;
                    }
                }
            }
            let enters = self.enters(i);
            if enters > 0.0 {
                out.u[c] += l * enters;
                // Through a side it glides along only where the frame of the cell turns.
                let free = self.edges.meets[i].is_free();
                if free || matches!(self.edges.meets[i], Meets::Slip) {
                    u_at[i] -= l * enters;
                }
                if free {
                    out.q[i] -= l.dot(self.state.u[c] - self.state.u_at[i]);
                }
            }
        }
    }

    /// `by`: what counts of how much faster than the wall the fluid passes.
    fn back_slip(&self, s: &BoundShape, c: usize, by: DVec3, out: &mut Each, mid: &mut Between) {
        let along = by - s.unit * by.dot(s.unit);
        let (past, bent) = parabola(s, self.eddies.is_some());
        out.u[c] += along * past;
        mid.turn[c] += outer(along, s.shift * past + s.unit * bent);
    }

    /// The velocity whose friction counts at a piece of the boundary, where the viscosity
    /// follows the eddies: what the viscosity there is multiplied with, over the distance.
    pub fn past(&self, bound: usize, c: usize, s: &BoundShape) -> DVec3 {
        let (u, turn) = (self.state.u[c], &self.turn[c]);
        match self.edges.meets[bound] {
            Meets::Wall(v) => slip(s, u, turn, v, true),
            Meets::Slip => s.unit * (2.0 * u.dot(s.unit)),
            Meets::Velocity(v) => u + *turn * s.shift - v,
            Meets::Pressure(_) | Meets::Open(_) => DVec3::ZERO,
        }
    }

    /// The way from the middle of a cell to the face that decides over its gradient.
    pub fn way(&self, lead: &Lead) -> DVec3 {
        let f = &self.cells.faces[lead.face as usize];
        if lead.second {
            f.end
        } else {
            f.start
        }
    }

    /// The part of the gradient of the velocity that counts follows the values around.
    fn back_leads(&self, out: &mut Each, mid: &mut Between, u_at: &mut [DVec3]) {
        for (i, lead) in self.leads.iter().enumerate() {
            let Some(lead) = lead else { continue };
            let by = mid.counts[i];
            mid.turn[i] += outer(lead.on * by, self.way(lead));
            for (near, with) in lead.with {
                match near {
                    Near::Cell(c) => out.u[c as usize] += with * by,
                    Near::Bound(b) => u_at[b as usize] += with * by,
                }
            }
        }
    }

    fn back_seeds(&self, seeds: &Seeds, out: &mut Each, mid: &mut Between, u_at: &mut [DVec3]) {
        out.u.iter_mut().zip(&seeds.u).for_each(|(a, b)| *a += *b);
        for (i, c, s) in self.cells.outer() {
            mid.p_at[i] += seeds.p_at[i];
            out.q[i] += seeds.q[i];
            u_at[i] += seeds.u_at[i];
            if self.edges.meets[i].is_wall() {
                let by = seeds.shear[i] * (self.viscosity_at[i] / s.apart);
                self.back_slip(s, c, by, out, mid);
                if let Some(stir) = &mut mid.stir {
                    stir.at_walls[i] += seeds.shear[i].dot(self.past(i, c, s)) / s.apart;
                }
            }
        }
        if let (Some(e), Some(stir)) = (&self.eddies, &mut mid.stir) {
            let added = stir.added.iter_mut().zip(&seeds.added);
            added.for_each(|(a, b)| *a += b);
            for (i, by) in seeds.past.iter().enumerate() {
                if let Some(rub) = &e.rubs[i] {
                    out.u[self.cells.bounds[i].cell as usize] += rub.along * *by;
                }
            }
        }
    }

    /// `Push::new` backwards: `by` is how the sum changes with the force on each cell as its
    /// faces feel it, N.
    fn back_zones(&self, by: &[DVec3], force: &mut [DVec3]) {
        for (i, a, b, s) in self.cells.inner() {
            let f = &self.cells.faces[i];
            let (x, y) = (f.area.dot(by[a]), f.area.dot(by[b]));
            let side = x - y;
            let whole = y + s.second * side;
            force[a] += s.shift_from * ((1.0 - s.second) * side) + f.start * whole;
            force[b] += s.shift_to * (s.second * side) - f.end * whole;
        }
        for b in &self.cells.bounds {
            let c = b.cell as usize;
            force[c] += b.offset * b.area.dot(by[c]);
        }
    }
}
