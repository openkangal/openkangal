// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the conditions bring to the bodies: their part of the equations,
//! and the heat through each of them. Design: `docs/design/heat.md`.

use crate::curve::Moment;
use crate::element::FACE_NODES;
use crate::model::FaceAction;
use crate::stream::Marched;
use crate::surface::{FacePoint, SurfaceFace};
use crate::system::{Assembled, System};
use crate::STEFAN_BOLTZMANN;

/// Heat into a face near a temperature: `at_zero - slope · t`.
struct Line {
    at_zero: f64,
    slope: f64,
}

impl System<'_> {
    /// The heat (mW/mm²) condition `c` brings to a surface near the
    /// temperature `t`, exact there. A given temperature brings none by
    /// itself. `along`: of a stream, as it goes past the walls now.
    fn line(
        &self,
        c: usize,
        moment: Moment,
        p: &FacePoint,
        t: f64,
        along: Option<&Marched>,
    ) -> Line {
        let whole = self.whole_line(c, moment, p, t, along);
        let part = self.switches.of_condition(c);
        Line {
            at_zero: part * whole.at_zero,
            slope: part * whole.slope,
        }
    }

    /// The same without what switches it.
    fn whole_line(
        &self,
        c: usize,
        moment: Moment,
        p: &FacePoint,
        t: f64,
        along: Option<&Marched>,
    ) -> Line {
        let even = |q| Line {
            at_zero: q,
            slope: 0.0,
        };
        match &self.model.conditions[c].action {
            FaceAction::Temperature(_) | FaceAction::TemperatureBy(..) => even(0.0),
            FaceAction::FluxBy(_, times) => {
                let own = self.films[c].as_ref().map_or(0.0, |f| f.at(moment, p)[1]);
                even(own * times.at(moment))
            }
            FaceAction::Flux(q) => even(q.at(moment)),
            FaceAction::Flow(q) => even(q.at(moment) / self.surfaces[c].1),
            FaceAction::Convection { film, around } => {
                let h = film.at(moment, t);
                Line {
                    at_zero: h * around.at(moment),
                    slope: h,
                }
            }
            FaceAction::ConvectionBy(_) | FaceAction::ConvectionOver(_) => {
                let film = self.films[c].as_ref().map(|f| f.at(moment, p));
                let [slope, at_zero] = film.unwrap_or_default();
                Line { at_zero, slope }
            }
            FaceAction::NaturalConvection {
                surface,
                fluid,
                around,
            } => {
                let around = around.at(moment);
                let slope = surface.film(fluid, t, around);
                Line {
                    at_zero: slope * around,
                    slope,
                }
            }
            FaceAction::Spot(s) => even(s.flux(moment, p.place)),
            FaceAction::Stream(s) => {
                let slope = s.film.at(moment);
                let beside = self.streams[c].as_ref().zip(along);
                let beside = beside.map(|(part, m)| m.beside[part.piece_of(p.number)]);
                Line {
                    at_zero: slope * beside.unwrap_or_else(|| s.enters.at(moment)),
                    slope,
                }
            }
            FaceAction::Radiation { emissivity, around } => {
                let s = emissivity.at(moment, t) * STEFAN_BOLTZMANN;
                // Rising also below zero, where no solution ends but one
                // may pass.
                let slope = 4.0 * s * t.abs().powi(3);
                Line {
                    at_zero: s * (around.at(moment).powi(4) - t * t.abs().powi(3)) + slope * t,
                    slope,
                }
            }
        }
    }

    /// The heat (mW/mm²) condition `c` brings to a surface at `t`.
    pub(crate) fn heat_at(
        &self,
        c: usize,
        moment: Moment,
        p: &FacePoint,
        t: f64,
        along: Option<&Marched>,
    ) -> f64 {
        let line = self.line(c, moment, p, t, along);
        line.at_zero - line.slope * t
    }

    /// The fluid of condition `c` on its way past walls at `t`, if it is a
    /// stream. What it takes is counted whole or not at all: a switched stream
    /// stands still while it is off.
    fn marched(&self, c: usize, moment: Moment, t: &[f64]) -> Option<Marched> {
        let part = self.streams[c].as_ref()?;
        let FaceAction::Stream(s) = &self.model.conditions[c].action else {
            return None;
        };
        Some(part.march(s, moment, &self.surfaces[c].0, t))
    }

    /// The temperature each stream leaves with.
    pub(crate) fn leaves(&self, moment: Moment, t: &[f64]) -> Vec<Option<f64>> {
        let all = 0..self.streams.len();
        all.map(|c| self.marched(c, moment, t).map(|m| m.leaves))
            .collect()
    }

    /// Adds condition `c` to the equations at the temperatures `t`.
    pub(crate) fn act(&self, c: usize, moment: Moment, t: &[f64], out: &mut Assembled) {
        let action = &self.model.conditions[c].action;
        if action.holds() {
            return;
        }
        let films = action.has_film();
        let along = self.marched(c, moment, t);
        for f in &self.surfaces[c].0 {
            let warm = f.pick(t);
            let n = f.nodes().len();
            let mut local = [0.0; FACE_NODES * FACE_NODES];
            for p in &f.points {
                let line = self.line(c, moment, p, p.value(&warm), along.as_ref());
                for (i, node) in f.nodes().iter().enumerate() {
                    let own = p.area * p.n[i];
                    out.load[*node as usize] += own * line.at_zero;
                    for j in 0..n {
                        local[i * n + j] += own * line.slope * p.n[j];
                    }
                }
            }
            if films {
                self.clusters
                    .put(f.cluster, &local[..n * n], &mut out.matrix);
            }
        }
    }

    /// The heat through condition `c`, mW; zero for a given temperature.
    pub(crate) fn brought(&self, c: usize, moment: Moment, t: &[f64]) -> f64 {
        let along = self.marched(c, moment, t);
        let of = |(f, p): (&SurfaceFace, &FacePoint)| {
            let warm = p.value(&f.pick(t));
            p.area * self.heat_at(c, moment, p, warm, along.as_ref())
        };
        let faces = self.surfaces[c].0.iter();
        faces
            .flat_map(|f| f.points.iter().map(move |p| (f, p)))
            .map(of)
            .sum()
    }

    /// The temperature that holds freedom `i`, if one does.
    pub(crate) fn held(&self, i: usize, moment: Moment) -> Option<f64> {
        let c = self.holds[i]?;
        match &self.model.conditions[c as usize].action {
            FaceAction::Temperature(t) => Some(t.at(moment)),
            FaceAction::TemperatureBy(_, more) => Some(self.grounds[i] + more.at(moment)),
            _ => None,
        }
    }

    /// Does condition `c` tie its face `face` to a temperature?
    pub(crate) fn sets_level(&self, c: usize, moment: Moment, face: &SurfaceFace) -> bool {
        // What may be off holds nothing.
        if self.switches.drives(c) {
            return false;
        }
        match &self.model.conditions[c].action {
            FaceAction::Temperature(_) | FaceAction::TemperatureBy(..) => true,
            FaceAction::Stream(s) => s.film.at(moment) > 0.0,
            FaceAction::Flow(_)
            | FaceAction::Flux(_)
            | FaceAction::FluxBy(..)
            | FaceAction::Spot(_) => false,
            FaceAction::ConvectionBy(_) | FaceAction::ConvectionOver(_) => {
                let film = |p| self.films[c].as_ref().map_or(0.0, |f| f.at(moment, p)[0]);
                face.points.iter().any(|p| film(p) > 0.0)
            }
            FaceAction::NaturalConvection { .. } => true,
            FaceAction::Convection { film: by, around }
            | FaceAction::Radiation {
                emissivity: by,
                around,
            } => by.at(moment, around.at(moment)) > 0.0,
        }
    }
}
