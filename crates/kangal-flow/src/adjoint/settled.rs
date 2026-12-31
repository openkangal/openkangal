// SPDX-License-Identifier: AGPL-3.0-or-later
//! A settled flow with all that its balances are made of: velocity and pressure in the
//! cells, and what follows from them.
//!
//! The balances are those of `solve/momentum.rs` and `solve/pressure.rs` when nothing
//! changes any more: no holding back, no corrections. Unknown are velocity, pressure, and
//! what leaves through each piece of the boundary where the pressure is known.

use super::eddies::Eddies;
use crate::scheme::{BoundShape, Cells};
use crate::solve::{
    hold, leads, mean_slope, pressed_leads, reaching, Edges, Lead, Medium, Meets, Push, Reach,
    Slopes, State, ZoneShares,
};
use crate::turbulence::Followed;
use crate::{Axis, Fluid};
use glam::{DMat3, DVec3};
use std::collections::BTreeMap;

pub(super) struct Settled<'a> {
    pub cells: &'a Cells<'a>,
    pub edges: &'a Edges,
    pub zones: &'a ZoneShares,
    pub slopes: &'a Slopes,
    pub fluid: Fluid,
    /// Weight of the straight mean in what the flow carries through a face; `None`: it
    /// takes the upstream value alone.
    pub straight: Option<f64>,
    /// The part of the gradient that counts in what each cell carries on: see
    /// `solve::reaching`. It is held as it is, but for a turbulent flow.
    pub counts: Vec<f64>,
    /// There, how it answers to the values around the cell; empty otherwise. The same for
    /// `rises`.
    pub leads: Vec<Option<Lead>>,
    pub pressed: Vec<Option<Lead>>,
    /// The gradient of the pressure before a part of it is taken.
    pub steep: Vec<DVec3>,
    /// Viscosity at the faces and on the boundary, with that of the eddies, Pa s.
    pub viscosity: Vec<f64>,
    pub viscosity_at: Vec<f64>,
    pub eddies: Option<Eddies>,
    pub state: State,
    /// The part of the gradient of the pressure that counts in each cell; held as well.
    pub rises: Vec<f64>,
    /// Gradients of velocity and pressure, this one as it counts.
    pub turn: Vec<DMat3>,
    pub slope: Vec<DVec3>,
    /// The mean gradient of the pressure that no force balances.
    pub push: Vec<DVec3>,
    /// The force on each cell that is not the pressure, N/m³; empty without any.
    pub force: Vec<DVec3>,
    /// The forces of zones, how they change with the velocity; empty without any.
    pub pulls: Vec<DMat3>,
    /// How easily a cell moves alone. Held: it ties the pressures of neighbours together
    /// and makes a difference of second order only.
    pub ease: Vec<f64>,
    /// By piece of the boundary: what enters does so from still surroundings, so its
    /// pressure follows the flow.
    pub draws: Vec<bool>,
    /// By piece of the boundary: how a wall moves along; told apart from the rest by
    /// `turning::goes`, empty: none does.
    pub goes: Vec<Option<Goes>>,
}

/// How the velocity of a wall that moves hangs on its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Goes {
    pub even: DVec3,
    pub turns: Option<Axis>,
    /// Only what lies along the piece counts.
    pub along: bool,
}

impl Goes {
    pub fn at(&self, place: DVec3) -> DVec3 {
        self.even + self.turns.map_or(DVec3::ZERO, |a| a.velocity(place))
    }
}

/// What the flow carries through a face, as the cell on one side sees it.
pub(super) struct Carries {
    /// kg/s, from the first cell to the second.
    pub seen: f64,
    /// Whether the value comes from the first cell.
    pub first: bool,
    pub value: DVec3,
}

impl<'a> Settled<'a> {
    /// `state`: settled, `body`: the forces in it that no zone makes, N/m³.
    pub fn new(
        (cells, edges, zones, slopes): (&'a Cells<'a>, &'a Edges, &'a ZoneShares, &'a Slopes),
        fluid: Fluid,
        straight: Option<f64>,
        state: State,
        body: DVec3,
        rises: Vec<f64>,
        stirs: Option<Followed>,
    ) -> Settled<'a> {
        let turn = slopes.velocity(cells, &state);
        let steep = slopes.pressure(cells, &state.p, &state.p_at);
        let mut slope = steep.clone();
        hold(&mut slope, &rises);
        let mut force = vec![body; cells.count()];
        let mut holds = vec![0.0; cells.count()];
        zones.act(
            &state.u,
            &Medium::even(cells, &fluid),
            &mut force,
            &mut holds,
        );
        let felt = Push::new(cells, &force);
        let mut push = mean_slope(cells, &state.p, &state.p_at, &slope);
        push.iter_mut().zip(&felt.cell).for_each(|(p, f)| *p -= *f);
        let draws = draws(cells, edges, &state);
        if force.iter().all(|f| *f == DVec3::ZERO) {
            force.clear();
        }
        let reach = match stirs {
            Some(_) => Reach::TURBULENT,
            None => Reach::LAMINAR,
        };
        let counts = reaching(cells, edges, &state, &turn, reach);
        let (mut carries_on, mut pressed) = (Vec::new(), Vec::new());
        if stirs.is_some() {
            carries_on = leads(cells, edges, &state, &turn, reach);
            pressed = pressed_leads(cells, edges, &state.p, &steep, reach);
        }
        let own = (fluid.density, fluid.viscosity);
        let flows = (&state.u[..], &state.u_at[..]);
        let eddies = stirs.map(|s| Eddies::new(s, cells, edges, flows, &turn, zones.frames(), own));
        let added = |cell: usize| eddies.as_ref().map_or(0.0, |e| e.added(cell));
        let viscosity = (cells.inner())
            .map(|(_, a, b, s)| fluid.viscosity + s.mean(added(a), added(b)))
            .collect();
        let viscosity_at = (cells.outer())
            .map(|(i, c, _)| {
                let rub = eddies.as_ref().and_then(|e| e.rubs[i].as_ref());
                rub.map_or(fluid.viscosity + added(c), |r| r.law.viscosity[0])
            })
            .collect();
        let mut out = Settled {
            counts,
            leads: carries_on,
            pressed,
            steep,
            viscosity,
            viscosity_at,
            eddies,
            rises,
            force,
            pulls: zones.pulls(&state.u, fluid),
            ease: Vec::new(),
            cells,
            edges,
            zones,
            slopes,
            fluid,
            straight,
            state,
            turn,
            slope,
            push,
            draws,
            goes: Vec::new(),
        };
        out.ease = out.eases();
        out
    }

    /// Volume over the diagonal of the balance of forces, without what holds back.
    fn eases(&self) -> Vec<f64> {
        let mut diag = vec![0.0; self.cells.count()];
        for (i, a, b, s) in self.cells.inner() {
            let rub = self.viscosity[i] * s.size / s.apart;
            let seen = self.seen(i);
            diag[a] += rub + (-seen[0]).max(0.0);
            diag[b] += rub + seen[1].max(0.0);
        }
        for (i, c, s) in self.cells.outer() {
            let rub = self.viscosity_at[i] * s.size / s.apart;
            diag[c] += self.enters(i)
                + match self.edges.meets[i] {
                    Meets::Wall(_) | Meets::Velocity(_) => rub,
                    // Only what goes square to a mirror is rubbed (`solve/momentum.rs`).
                    Meets::Slip | Meets::Pressure(_) | Meets::Open(_) => 0.0,
                };
        }
        (diag.iter().zip(self.cells.volume))
            .map(|(d, v)| v / d)
            .collect()
    }

    pub fn seen(&self, face: usize) -> [f64; 2] {
        self.zones
            .seen(face, self.state.flux[face], self.fluid.density)
    }

    /// kg/s into the cell through a piece of the boundary.
    pub fn enters(&self, bound: usize) -> f64 {
        let out = self
            .zones
            .seen_out(bound, self.state.flux_out[bound], self.fluid.density);
        (-out).max(0.0)
    }

    /// The same of what is carried with the fluid: nothing passes a wall.
    pub fn passes_in(&self, bound: usize) -> f64 {
        match self.edges.meets[bound].is_opening() {
            true => self.enters(bound),
            false => 0.0,
        }
    }

    /// The straight mean of the velocity at a face, and what each of its cells sees
    /// carried through it.
    pub fn carried(&self, face: usize) -> (DVec3, [Carries; 2]) {
        let (f, s) = (&self.cells.faces[face], &self.cells.face[face]);
        let (a, b) = (f.from as usize, f.to as usize);
        let (u, turn) = (&self.state.u, &self.turn);
        let straight = s.mean(u[a] + turn[a] * s.shift_from, u[b] + turn[b] * s.shift_to);
        let carries = self.seen(face).map(|seen| {
            let first = seen >= 0.0;
            let (up, on) = if first {
                (u[a], turn[a] * f.start * self.counts[a])
            } else {
                (u[b], turn[b] * f.end * self.counts[b])
            };
            let value = match self.straight {
                Some(w) => up + (straight - up) * w + on * (1.0 - w),
                None => up,
            };
            Carries { seen, first, value }
        });
        (straight, carries)
    }

    /// Of a piece of the boundary where the pressure is known: the flow that is drawn in,
    /// m/s.
    pub fn drawn(&self, bound: usize, s: &BoundShape) -> f64 {
        (-self.state.flux_out[bound]).max(0.0) / (self.fluid.density * s.size)
    }
}

/// Where the pressure on the boundary follows from how fast the fluid is drawn in: see
/// `State::follow_pressure`.
pub(super) fn draws(cells: &Cells, edges: &Edges, state: &State) -> Vec<bool> {
    let mut net: BTreeMap<crate::Place, f64> = BTreeMap::new();
    for (b, q) in cells.bounds.iter().zip(&state.flux_out) {
        *net.entry(b.place).or_default() += q;
    }
    (0..cells.bounds.len())
        .map(|i| {
            state.flux_out[i] < 0.0
                && match edges.meets[i] {
                    Meets::Open(_) => true,
                    Meets::Pressure(_) => net[&cells.bounds[i].place] > 0.0,
                    _ => false,
                }
        })
        .collect()
}
