// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the balances leave over for any values in the cells, and a flow made of such values:
//! that of larger cells, looked at in smaller ones (docs/design/adjoint-flow.md, "Cells for
//! one number").

use super::back::Each;
use super::settled::{draws, Settled};
use crate::scheme::Cells;
use crate::solve::friction::slip;
use crate::solve::{
    hold, mean_flow, pressed, Edges, Medium, Meets, Reach, Slopes, State, ZoneShares,
};
use crate::Case;
use glam::DVec3;

/// How easily a cell moves hangs on what flows through its faces, and that a little on how
/// easily it moves: gone round so often.
const ROUNDS: usize = 3;

impl<'a> Settled<'a> {
    /// A laminar flow with these velocities and pressures in the cells. What flows through
    /// the faces and the openings follows from them as in a settled one.
    pub fn of_values(
        parts: (&'a Cells<'a>, &'a Edges, &'a ZoneShares, &'a Slopes),
        case: &Case,
        straight: Option<f64>,
        (u, p): (Vec<DVec3>, Vec<f64>),
    ) -> Settled<'a> {
        let (cells, edges, _, slopes) = parts;
        let density = case.fluid.density;
        let medium = Medium::even(cells, &case.fluid);
        let mut s = State::at_rest(cells, edges, &medium);
        (s.u, s.p) = (u, p);
        for (i, c, _) in cells.outer() {
            if edges.meets[i].is_free() {
                s.flux_out[i] = density * s.u[c].dot(cells.bounds[i].area);
            }
        }
        s.follow_velocity(cells, edges, &medium);
        let turn = slopes.velocity(cells, &s);
        s.flux = mean_flow(cells, &s.u, &turn);
        s.flux.iter_mut().for_each(|f| *f *= density);
        let round = |mut s: State| {
            let drawn = draws(cells, edges, &s);
            for (i, _, shape) in cells.outer() {
                if let Meets::Pressure(p) | Meets::Open(p) = edges.meets[i] {
                    let into = (-s.flux_out[i]).max(0.0) / (density * shape.size);
                    let less = if drawn[i] {
                        0.5 * density * into * into
                    } else {
                        0.0
                    };
                    s.p_at[i] = p - less;
                }
            }
            s.follow_velocity(cells, edges, &medium);
            let mut slope = slopes.pressure(cells, &s.p, &s.p_at);
            let rises = pressed(cells, edges, &s.p, &slope, Reach::LAMINAR);
            hold(&mut slope, &rises);
            for (i, c, _) in cells.outer() {
                if !edges.meets[i].is_free() {
                    s.p_at[i] = s.p[c] + slope[c].dot(cells.bounds[i].offset);
                }
            }
            let mut of = Settled::new(parts, case.fluid, straight, s, case.drive, rises, None);
            of.let_flow();
            of
        };
        let mut of = round(s);
        for _ in 1..ROUNDS {
            of = round(of.state);
        }
        of
    }

    fn felt(&self, cell: usize, way: DVec3) -> f64 {
        self.force.get(cell).map_or(0.0, |f| f.dot(way))
    }

    /// Lets through the faces and the openings what velocities and pressures drive there.
    fn let_flow(&mut self) {
        let (cells, density) = (self.cells, self.fluid.density);
        let flux: Vec<f64> = (cells.inner())
            .map(|(i, a, b, s)| {
                let f = &cells.faces[i];
                let rise = self.felt(a, f.start) - self.felt(b, f.end);
                let along = s.mean(self.push[a], self.push[b]).dot(f.step()) + rise;
                let more = self.state.p[b] - self.state.p[a] - along;
                density * (self.carried(i).0.dot(f.area) - self.tie(i) * more)
            })
            .collect();
        let mut out = self.state.flux_out.clone();
        for (i, c, s) in cells.outer() {
            if self.edges.meets[i].is_free() {
                let b = &cells.bounds[i];
                let along = self.push[c].dot(b.offset) + self.felt(c, b.offset);
                let jump = self.state.p_at[i] - self.state.p[c] - along;
                let tie = self.ease[c] * s.size / s.apart;
                out[i] = density * (self.state.u[c].dot(b.area) - tie * jump);
            }
        }
        (self.state.flux, self.state.flux_out) = (flux, out);
    }

    /// The pull of the fluid along each piece of a wall, Pa.
    pub fn shear(&self) -> Vec<DVec3> {
        (self.cells.outer())
            .map(|(i, c, s)| match self.edges.meets[i] {
                Meets::Wall(v) => {
                    slip(s, self.state.u[c], &self.turn[c], v, false)
                        * (self.viscosity_at[i] / s.apart)
                }
                _ => DVec3::ZERO,
            })
            .collect()
    }

    /// What the balances of forces and of mass of a laminar flow leave over in each cell;
    /// nothing at the openings, where [`Settled::let_flow`] keeps them.
    pub fn rest(&self) -> Each {
        let (cells, u) = (self.cells, &self.state.u);
        let mut out = Each::none(cells.count(), cells.bounds.len());
        for (i, a, b, s) in cells.inner() {
            let flux = self.state.flux[i];
            out.p[a] += flux;
            out.p[b] -= flux;
            let near = self.turn[a] * s.shift_from - self.turn[b] * s.shift_to;
            let pull = (u[a] - u[b] + near) * (self.viscosity[i] * s.size / s.apart);
            let [first, second] = self.carried(i).1;
            out.u[a] += pull + (first.value - u[a]) * first.seen;
            out.u[b] -= pull + (second.value - u[b]) * second.seen;
        }
        for (i, c, s) in cells.outer() {
            let rub = self.viscosity_at[i] * s.size / s.apart;
            out.p[c] += self.state.flux_out[i];
            out.u[c] += (u[c] - self.state.u_at[i]) * self.enters(i);
            out.u[c] += match self.edges.meets[i] {
                Meets::Wall(v) => slip(s, u[c], &self.turn[c], v, false) * rub,
                Meets::Slip => s.unit * (2.0 * rub * u[c].dot(s.unit)),
                Meets::Velocity(v) => (u[c] + self.turn[c] * s.shift - v) * rub,
                Meets::Pressure(_) | Meets::Open(_) => DVec3::ZERO,
            };
        }
        for (c, push) in self.push.iter().enumerate() {
            out.u[c] += *push * cells.volume[c];
        }
        out
    }
}
