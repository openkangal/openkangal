// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results whose change with the shape can be asked for, and how each follows from
//! what is known on the boundary.

use super::back::Seeds;
use super::settled::Settled;
use super::warm::{WarmSeeds, Warmth};
use super::warm_goal::Asks;
use crate::{FlowError, Place};
use glam::DVec3;

/// A single number read from a flow.
#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// The total pressure, a mean over what passes, at these openings together less that at
    /// the others, Pa.
    PressureLoss { from: Vec<Place>, to: Vec<Place> },
    /// The force of the fluid on these walls along a direction, N.
    Force { walls: Vec<Place>, along: DVec3 },
    /// How unevenly these openings together let the fluid through: the mean square of how
    /// far the speed through them is off its mean, as a root and a part of that mean.
    Unevenness(Vec<Place>),
    /// What enters at a place, m³/s.
    VolumeFlow(Place),
    /// The moment of the fluid on these walls about a line, N m: a point of it and its unit
    /// direction.
    Moment {
        walls: Vec<Place>,
        through: DVec3,
        axis: DVec3,
    },
    /// The mean speed of all the fluid along a unit direction, m/s: of a flow that a force
    /// drives past sides that repeat, which has no opening to ask at.
    MeanSpeed(DVec3),
    /// How strongly the flow turns that leaves these openings together: the moment of its
    /// momentum about the line square to them through their middle, over that momentum times
    /// the radius of a round opening of their size.
    Swirl(Vec<Place>),
    /// The mean temperature of what passes these openings together.
    Temperature(Vec<Place>),
    /// How far the temperature of what passes them is off that mean, K.
    UnevenTemperature(Vec<Place>),
    /// The hottest place of these walls, those left out whose temperature is given: a mean of
    /// how far they lie over the lowest that is given, of a power that is nearly the largest.
    HottestWall(Vec<Place>),
    /// The heat that enters the fluid by these walls, W.
    WallHeat(Vec<Place>),
}

/// The value of a goal and how it changes with the boundary.
pub(super) struct Aim {
    pub value: f64,
    pub seeds: Seeds,
    /// By piece: the direction along which its pull and pressure times its area count.
    pub given: Vec<DVec3>,
    /// By piece: how the result changes with its area while the flow stays.
    pub by_area: Vec<DVec3>,
    /// The same with its place.
    pub by_place: Vec<DVec3>,
    /// By cell: the same with its volume; empty: not at all.
    pub by_volume: Vec<f64>,
    /// Of a result that is read from the temperature.
    pub warm: Option<WarmSeeds>,
}

impl Goal {
    pub(super) fn asks_heat(&self) -> Option<Asks<'_>> {
        Some(match self {
            Goal::Temperature(p) => Asks::Mean(p),
            Goal::UnevenTemperature(p) => Asks::Uneven(p),
            Goal::HottestWall(p) => Asks::Hottest(p),
            Goal::WallHeat(p) => Asks::Heat(p),
            _ => return None,
        })
    }

    fn places(&self) -> Vec<Place> {
        match self {
            Goal::PressureLoss { from, to } => [&from[..], to].concat(),
            Goal::Force { walls, .. } | Goal::Moment { walls, .. } => walls.clone(),
            Goal::Unevenness(all)
            | Goal::Swirl(all)
            | Goal::Temperature(all)
            | Goal::UnevenTemperature(all)
            | Goal::HottestWall(all)
            | Goal::WallHeat(all) => all.clone(),
            Goal::VolumeFlow(p) => vec![*p],
            Goal::MeanSpeed(_) => Vec::new(),
        }
    }

    /// `shear`: the pull of the fluid along each piece of a wall, Pa; `warm`: there for a goal
    /// that asks for the temperature.
    pub(super) fn aim(
        &self,
        of: &Settled,
        shear: &[DVec3],
        warm: Option<&Warmth>,
    ) -> Result<Aim, FlowError> {
        let bounds = &of.cells.bounds;
        for p in self.places() {
            if !bounds.iter().any(|b| b.place == p) {
                return Err(FlowError::UnknownPlace(p));
            }
        }
        let m = bounds.len();
        let mut out = Aim {
            value: 0.0,
            seeds: Seeds {
                p_at: vec![0.0; m],
                q: vec![0.0; m],
                u_at: vec![DVec3::ZERO; m],
                shear: vec![DVec3::ZERO; m],
                ..Seeds::default()
            },
            given: vec![DVec3::ZERO; m],
            by_area: vec![DVec3::ZERO; m],
            by_place: vec![DVec3::ZERO; m],
            by_volume: Vec::new(),
            warm: None,
        };
        if let Some(asks) = self.asks_heat() {
            let warm = warm.ok_or(FlowError::BadInput("the heat of a flow without it"))?;
            out.of_heat(of, warm, asks)?;
            return Ok(out);
        }
        match self {
            Goal::PressureLoss { from, to } => {
                out.total_pressure(of, from, 1.0)?;
                out.total_pressure(of, to, -1.0)?;
            }
            Goal::Force { walls, along } => {
                for (i, b) in bounds.iter().enumerate() {
                    if walls.contains(&b.place) {
                        let size = b.area.length();
                        out.given[i] = *along;
                        out.seeds.p_at[i] = b.area.dot(*along);
                        out.seeds.shear[i] = *along * size;
                        out.value +=
                            out.seeds.p_at[i] * of.state.p_at[i] + size * shear[i].dot(*along);
                    }
                }
            }
            Goal::Moment {
                walls,
                through,
                axis,
            } => {
                for (i, b) in bounds.iter().enumerate() {
                    if walls.contains(&b.place) {
                        // Turned about the axis, a piece goes this way.
                        let way = axis.cross(at(of, i) - *through);
                        let size = b.area.length();
                        let force = b.area * of.state.p_at[i] + shear[i] * size;
                        out.given[i] = way;
                        out.seeds.p_at[i] = b.area.dot(way);
                        out.seeds.shear[i] = way * size;
                        out.value += force.dot(way);
                        out.by_place[i] = force.cross(*axis);
                    }
                }
            }
            Goal::Swirl(places) => out.swirl(of, places)?,
            Goal::MeanSpeed(along) => {
                let volume = of.cells.volume;
                let whole: f64 = volume.iter().sum();
                let speeds = || of.state.u.iter().map(|u| u.dot(*along));
                out.value = speeds().zip(volume).map(|(u, v)| u * v).sum::<f64>() / whole;
                out.seeds.u = volume.iter().map(|v| *along * (v / whole)).collect();
                out.by_volume = speeds().map(|u| (u - out.value) / whole).collect();
            }
            Goal::Unevenness(places) => out.unevenness(of, places)?,
            // Told above.
            Goal::Temperature(_)
            | Goal::UnevenTemperature(_)
            | Goal::HottestWall(_)
            | Goal::WallHeat(_) => {}
            Goal::VolumeFlow(place) => {
                for (i, b) in bounds.iter().enumerate() {
                    if b.place == *place {
                        out.seeds.q[i] = -1.0 / of.fluid.density;
                        out.value -= of.state.flux_out[i] / of.fluid.density;
                    }
                }
            }
        }
        Ok(out)
    }
}

/// The middle of a piece of the boundary.
fn at(of: &Settled, bound: usize) -> DVec3 {
    let b = &of.cells.bounds[bound];
    of.cells.centre[b.cell as usize] + b.offset
}

impl Aim {
    /// With what passes, `q`, the way `r` from the middle, the axis `a` and the radius `R`:
    /// `Σ q (r × u)·a / (R Σ q u·a)`.
    fn swirl(&mut self, of: &Settled, places: &[Place]) -> Result<(), FlowError> {
        let own: Vec<usize> = (of.cells.bounds.iter().enumerate())
            .filter(|(_, b)| places.contains(&b.place))
            .map(|(i, _)| i)
            .collect();
        let size = |i: usize| of.cells.bounds[i].area.length();
        let whole: f64 = own.iter().map(|i| size(*i)).sum();
        let all: DVec3 = own.iter().map(|i| of.cells.bounds[*i].area).sum();
        let axis = all.normalize_or_zero();
        let middle = own.iter().map(|i| at(of, *i) * size(*i)).sum::<DVec3>() / whole;
        let radius = (whole / std::f64::consts::PI).sqrt();
        let parts = |i: usize| (of.state.flux_out[i], of.state.u_at[i], at(of, i) - middle);
        let (mut turns, mut goes, mut most) = (0.0, 0.0, 0.0);
        for (q, u, r) in own.iter().map(|i| parts(*i)) {
            turns += q * r.cross(u).dot(axis);
            goes += q * u.dot(axis);
            most += (q * u.length()).abs();
        }
        if goes.is_nan() || goes.abs() <= 1e-9 * most {
            return Err(FlowError::BadInput("the swirl, where nothing passes"));
        }
        let (by_turns, value) = (1.0 / (radius * goes), turns / (radius * goes));
        self.value = value;
        // How the turning momentum changes when all pieces move alike.
        let pushed = |i: usize| {
            let (q, u, _) = parts(i);
            u.cross(axis) * q
        };
        let together: DVec3 = own.iter().map(|i| pushed(*i)).sum();
        for i in own {
            let (q, u, r) = parts(i);
            let way = axis.cross(r) * by_turns - axis * (value / goes);
            self.seeds.u_at[i] += way * q;
            self.seeds.q[i] += way.dot(u);
            let part = size(i) / whole;
            self.by_place[i] = (pushed(i) - together * part) * by_turns;
            let grown = -together.dot(r) * by_turns - 0.5 * value;
            self.by_area[i] = of.cells.bounds[i].area.normalize_or_zero() * (grown / whole);
        }
        Ok(())
    }

    /// With the areas `a` and what passes, `q`, it is `√(Σa Σ(q²/a) / (Σq)² - 1)`.
    fn unevenness(&mut self, of: &Settled, places: &[Place]) -> Result<(), FlowError> {
        let own: Vec<(usize, f64, f64)> = (of.cells.bounds.iter().enumerate())
            .filter(|(_, b)| places.contains(&b.place))
            .map(|(i, b)| (i, b.area.length(), of.state.flux_out[i]))
            .filter(|(_, area, _)| *area > 0.0)
            .collect();
        let whole: f64 = own.iter().map(|o| o.1).sum();
        let passes: f64 = own.iter().map(|o| o.2).sum();
        let all: f64 = own.iter().map(|o| o.2.abs()).sum();
        if all == 0.0 || passes.abs() <= 1e-9 * all {
            return Err(FlowError::BadInput("the evenness, where nothing passes"));
        }
        let squares: f64 = own.iter().map(|(_, area, q)| q * q / area).sum();
        let part = whole * squares / (passes * passes);
        let value = (part - 1.0).max(0.0).sqrt();
        if value < 1e-9 {
            return Err(FlowError::BadInput(
                "the evenness, which is complete already",
            ));
        }
        self.value = value;
        for (i, area, q) in own {
            self.seeds.q[i] += (whole * q / (area * passes * passes) - part / passes) / value;
            let grown = squares - whole * (q / area).powi(2);
            let normal = of.cells.bounds[i].area / area;
            self.by_area[i] = normal * (grown / (2.0 * value * passes * passes));
        }
        Ok(())
    }

    /// Adds the mean total pressure of what passes these openings, times `sign`.
    fn total_pressure(
        &mut self,
        of: &Settled,
        places: &[Place],
        sign: f64,
    ) -> Result<(), FlowError> {
        let density = of.fluid.density;
        let own = || {
            (of.cells.bounds.iter().enumerate())
                .filter(|(_, b)| places.contains(&b.place))
                .map(|(i, _)| i)
        };
        let total = |i: usize| of.state.p_at[i] + 0.5 * density * of.state.u_at[i].length_squared();
        let passes: f64 = own().map(|i| of.state.flux_out[i]).sum();
        let all: f64 = own().map(|i| of.state.flux_out[i].abs()).sum();
        if passes.abs() <= 1e-9 * all || all == 0.0 {
            return Err(FlowError::BadInput("the loss, where nothing passes"));
        }
        let mean = own().map(|i| of.state.flux_out[i] * total(i)).sum::<f64>() / passes;
        self.value += sign * mean;
        for i in own() {
            let part = sign * of.state.flux_out[i] / passes;
            self.seeds.p_at[i] += part;
            self.seeds.u_at[i] += of.state.u_at[i] * (density * part);
            self.seeds.q[i] += sign * (total(i) - mean) / passes;
        }
        Ok(())
    }
}
