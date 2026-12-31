// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the shape changes where something turns (docs/design/adjoint-flow.md, "Turning zones"):
//! a wall that moves is faster or slower at another place, and a cell of a zone that turns
//! sweeps more or less through its faces. The zones themselves stay where they are.

use super::back::{parabola, Between, Each, Seeds};
use super::settled::{Goes, Settled};
use super::shape::{ByShape, Flat};
use super::tape::Tape;
use super::warm::{WarmBack, Warmth};
use crate::scheme::Cells;
use crate::{Axis, Case, Condition, Motion, Rule};
use glam::DVec3;

/// By piece of the boundary how its wall moves, as `Edges` takes it.
pub(super) fn goes(case: &Case, cells: &Cells) -> Vec<Option<Goes>> {
    let one = |(b, place): (&crate::mesh::Bound, DVec3)| {
        let Some(Condition::Wall(w)) = case.condition(b.place) else {
            return None;
        };
        match w.motion {
            Motion::Still | Motion::Slip => None,
            Motion::Sliding(even) => Some(Goes {
                even,
                turns: None,
                along: true,
            }),
            Motion::Turning(axis) => {
                let mut own = case.zones.iter().filter(|z| z.shape.holds(place));
                let carried = own.any(|z| matches!(z.rule, Rule::Turning(a) if a == axis));
                Some(Goes {
                    even: DVec3::ZERO,
                    turns: Some(axis),
                    along: !carried,
                })
            }
        }
    };
    let at = |b: &crate::mesh::Bound| cells.centre[b.cell as usize] + b.offset;
    cells.bounds.iter().map(|b| one((b, at(b)))).collect()
}

/// How `area · (rate × (at - through))` changes with area and place.
fn swept(axis: &Axis, area: DVec3, at: DVec3) -> [DVec3; 2] {
    [axis.velocity(at), area.cross(axis.rate)]
}

impl Settled<'_> {
    /// Adds what the walls that move give, since their velocity follows their place.
    pub fn wall_ways(
        &self,
        by: &Each,
        seeds: &Seeds,
        given: &[DVec3],
        mid: &Between,
        out: &mut ByShape,
    ) {
        let tape = Tape::default();
        for (i, c, s) in self.cells.outer() {
            let Some(goes) = self.goes.get(i).copied().flatten() else {
                continue;
            };
            // How the sum changes with the velocity of the wall.
            let l = by.u[c] + given[i];
            let slides = l - s.unit * l.dot(s.unit);
            let (often, _) = parabola(s, self.eddies.is_some());
            let rub = self.viscosity_at[i] * s.size / s.apart;
            let mut with =
                mid.u_at[i] + mid.ends[i] - slides * (rub * often) - by.u[c] * self.enters(i);
            if let (Some(e), Some(stir)) = (&self.eddies, &mid.stir) {
                if let Some(rub) = &e.rubs[i] {
                    let more = seeds.past.get(i).copied().unwrap_or(0.0);
                    let speed = e.by_speed(rub, stir, i, c, s.size, 1) + more;
                    with -= rub.along * speed;
                    // What it sees who turns along hangs on the way to the wall.
                    if let Some(frame) = self.zones.frames().get(c).copied().flatten() {
                        out.bounds[i][1] += (rub.along * speed).cross(frame.rate);
                    }
                }
            }
            let b = &self.cells.bounds[i];
            let at = self.cells.centre[c] + b.offset;
            let rate = goes.turns.map_or(DVec3::ZERO, |a| a.rate);
            if !goes.along {
                out.places[i] += with.cross(rate);
                // It pushes the fluid away, and how much hangs on its area too.
                let mut through = by.p[c];
                if self.enters(i) > 0.0 {
                    through -= by.u[c].dot(self.state.u[c] - self.state.u_at[i]);
                }
                let axis = goes.turns.unwrap_or(Axis {
                    through: DVec3::ZERO,
                    rate: DVec3::ZERO,
                });
                let [area, place] = swept(&axis, b.area, at);
                out.bounds[i][0] += area * (self.fluid.density * through);
                out.places[i] += place * (self.fluid.density * through);
                continue;
            }
            out.places[i] += (with - s.unit * with.dot(s.unit)).cross(rate);
            // The piece turns: another part of the motion lies along it.
            tape.clear();
            let area = tape.way(b.area);
            let unit = Flat::new(area).unit;
            let back = tape.back(-(unit.along(goes.at(at)) * unit.along(with)));
            out.bounds[i][0] += area.of(&back);
        }
    }

    /// Adds what the cells of turning zones sweep through their faces. `warm`: the weights of
    /// the heat they carry.
    pub fn swept_ways(
        &self,
        by: &Each,
        warm: Option<(&Warmth, &[f64], &WarmBack)>,
        out: &mut ByShape,
    ) {
        let frames = self.zones.frames();
        if frames.is_empty() {
            return;
        }
        let density = self.fluid.density;
        for (i, a, b, s) in self.cells.inner() {
            if frames[a].is_none() && frames[b].is_none() {
                continue;
            }
            let f = &self.cells.faces[i];
            let (_, carries) = self.carried(i);
            let mut with = [
                by.u[a].dot(carries[0].value - self.state.u[a]),
                -by.u[b].dot(carries[1].value - self.state.u[b]),
            ];
            let seen = self.seen(i);
            if let Some(e) = &self.eddies {
                for which in 0..2 {
                    let straight = e.across(which, (a, b), s).straight;
                    if seen[0] < 0.0 {
                        with[0] += e.weight(&by.stirs, which, a) * straight;
                    }
                    if seen[1] > 0.0 {
                        with[1] += e.weight(&by.stirs, which, b) * straight;
                    }
                }
            }
            if let Some((w, _, back)) = warm {
                with[0] += w.capacity * back.faces[i][2];
                with[1] += w.capacity * back.faces[i][3];
            }
            let at = self.cells.centre[a] + f.start;
            for (cell, with) in [a, b].into_iter().zip(with) {
                if let Some(axis) = &frames[cell] {
                    let [area, place] = swept(axis, f.area, at).map(|v| v * (-density * with));
                    out.faces[i][0] += area;
                    out.faces[i][1] += place;
                    out.centre[a] += place;
                }
            }
        }
        for (i, c, _) in self.cells.outer() {
            let Some(axis) = &frames[c] else { continue };
            if self.enters(i) == 0.0 {
                continue;
            }
            let mut with = by.u[c].dot(self.state.u[c] - self.state.u_at[i]);
            if self.passes_in(i) > 0.0 {
                if let Some(e) = &self.eddies {
                    for which in 0..2 {
                        let off = e.values[which][c] - e.brings[i][which];
                        with += e.weight(&by.stirs, which, c) * off;
                    }
                }
                if let Some((w, z, _)) = warm {
                    with += w.capacity * z[c] * (w.t[c] - w.brings[i]);
                }
            }
            let b = &self.cells.bounds[i];
            let at = self.cells.centre[c] + b.offset;
            let [area, place] = swept(axis, b.area, at).map(|v| v * (density * with));
            out.bounds[i][0] += area;
            out.places[i] += place;
        }
    }
}
