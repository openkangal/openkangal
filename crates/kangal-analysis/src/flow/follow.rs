// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells that follow the solution: a steady flow is computed again with smaller cells where its
//! values bend and jump, until the numbers stand (docs/design/flow-following.md).

use super::begins::{in_terms, numbers, short};
use super::case::{FlowCase, FluidPlace, Stirred, Until};
use super::compute::FlowRoom;
use super::outcome::{named, watched};
use super::section::Cut;
use super::PER_MM;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_field::WallState;
use kangal_flow::{
    build, extrapolate, jumps, to_halve, Budget, Fineness, Flow, For, Marks, Measures, Watched,
};

/// How cells follow the solution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follows {
    /// Times the cells are made smaller, at most.
    pub rounds: u32,
    /// It ends sooner when no number moves by more than this part, twice running.
    pub within: f64,
    /// Forces and losses count, not the picture alone.
    pub numbers: bool,
    /// Cells are halved so many times at most.
    pub deep: u32,
}

impl Default for Follows {
    fn default() -> Self {
        Follows {
            rounds: 4,
            within: 0.01,
            numbers: true,
            deep: 4,
        }
    }
}

/// Between the rounds the numbers have to be known to this part.
const ROUGHLY: f64 = 0.01;
/// Forces below this part of the largest are not compared.
const COUNTS: f64 = 0.05;

/// Refuses what cells do not follow.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let Some(f) = &case.cells.follows else {
        return Ok(());
    };
    if !(f.within > 0.0 && f.within.is_finite() && f.rounds > 0) {
        return Err(AnalysisError::BadInput("when the cells are small enough"));
    }
    let why = if case.time.is_some() {
        "cells follow a steady flow only: over time all would have to be made anew in every step"
    } else if case.fire.is_some() {
        "a flame is always begun from rest and takes long: cells do not follow it"
    } else {
        return Ok(());
    };
    Err(AnalysisError::Condition(why.into()))
}

/// The rule by which the first flows end; the last one ends as the case says.
pub(super) fn meanwhile(case: &FlowCase) -> Until {
    match case.runs.until {
        Until::Known(part) => Until::Known(part.max(ROUGHLY)),
        _ => Until::Known(ROUGHLY),
    }
}

/// The flow in cells that followed it, and what is to be told of them.
pub(super) fn followed<'a>(
    case: &'a FlowCase<'a>,
    follows: &Follows,
    (mut room, mut flow): (FlowRoom<'a>, Flow),
    walls: Option<&WallState>,
    watch: &mut Watch,
) -> Result<(FlowRoom<'a>, Flow, Vec<String>), AnalysisError> {
    let mut marks: Vec<(DVec3, f64)> = Vec::new();
    let mut sizes = vec![room.region.mesh.fluid];
    let mut seen = vec![numbers(&room, &flow)];
    let least = room.fine.near / f64::from(1u32 << (follows.deep + case.cells.at_walls).min(16));
    let (mut stood, mut full, mut jumped) = (0, false, None);
    let mut notes = Vec::new();
    for _ in 0..follows.rounds {
        let mesh = &room.region.mesh;
        let by = measures(&room, &flow);
        let own = jumps(&flow, mesh, &by);
        let pieces = match room.cut {
            Some(_) => Cut::PIECES,
            None => 8,
        };
        let more = case.cells.most.saturating_sub(mesh.cells());
        let what = match follows.numbers {
            true => For::Numbers,
            false => For::Picture,
        };
        let budget = Budget {
            share: Budget::SHARE,
            // What neighbours need for it comes on top.
            more: (0.8 * more as f64) as usize,
            pieces,
            least,
        };
        let which = to_halve(
            &flow,
            mesh,
            (&own, &room.region.cubes),
            (what, by.speed),
            &budget,
        );
        if which.is_empty() {
            break;
        }
        full = which.len() >= budget.more / (pieces - 1);
        jumped = own
            .iter()
            .enumerate()
            .filter(|(_, j)| **j > 0.5)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(c, _)| mesh.centre[c] / PER_MM)
            .or(jumped);
        marks.extend(
            which
                .iter()
                .map(|c| (mesh.centre[*c], 0.5 * room.region.cubes[*c])),
        );
        let wanted = Marks::new(marks.clone());
        let new = FlowRoom::with(case, watch, |w, r, f, stopped| {
            let fine = Fineness {
                marks: wanted.clone(),
                ..f.clone()
            };
            build(w, r, &fine, stopped)
        });
        let new = match new {
            Ok(new) => new,
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            Err(e) => {
                notes.push(format!(
                    "The cells could not be made smaller once more, so the flow is that of the \
                     cells before: {e}"
                ));
                break;
            }
        };
        let start = flow.carried_over(mesh, &new.region.mesh, &*new.walls);
        let start = in_terms(&new, start);
        let next = new.solve_until(walls, Some(start), meanwhile(case), watch)?;
        let now = numbers(&new, &next);
        let off = apart(&room, &seen[seen.len() - 1], &now);
        stood = if off < follows.within { stood + 1 } else { 0 };
        sizes.push(new.region.mesh.fluid);
        seen.push(now);
        (room, flow) = (new, next);
        if stood > 1 || full {
            break;
        }
    }
    if meanwhile(case) != case.runs.until {
        // The numbers of the last cells as well as they were asked for.
        let start = in_terms(&room, flow.as_start());
        flow = room.solve(walls, Some(start), watch)?;
        if let Some(last) = seen.last_mut() {
            *last = numbers(&room, &flow);
        }
    }
    notes.extend(told(&room, &sizes, &seen));
    if full {
        notes.push(format!(
            "No more than {} cells may be made, so not all places that wanted smaller ones got \
             them",
            case.cells.most
        ));
    }
    if let (Some(at), true) = (jumped, stood < 2) {
        notes.push(format!(
            "The values jump from cell to cell near ({:.1}, {:.1}, {:.1}) mm: a shock, or an edge \
             at which the speed has no end. There cells were made smaller up to {} times and no \
             further",
            at.x, at.y, at.z, follows.deep
        ));
    }
    Ok((room, flow, notes))
}

/// By what the values of the flow are measured.
fn measures(room: &FlowRoom, flow: &Flow) -> Measures {
    let mesh = &room.region.mesh;
    let whole: f64 = mesh.volume[..mesh.fluid].iter().sum();
    let all = flow.velocity.iter().zip(&mesh.volume);
    let mean = (all.map(|(u, v)| u.length_squared() * v).sum::<f64>() / whole).sqrt();
    let speed = match room.case.place {
        FluidPlace::Around(s) if s.velocity.length() > 0.0 => s.velocity.length(),
        _ => mean.max(f64::MIN_POSITIVE),
    };
    let start = [f64::INFINITY, f64::NEG_INFINITY];
    let of = flow.temperature.iter().take(mesh.fluid);
    let [cold, warm] = of.fold(start, |[l, h], t| [l.min(*t), h.max(*t)]);
    Measures {
        speed,
        pressure: room.case.fluid.density * speed * speed,
        temperature: match warm > cold {
            true => warm - cold,
            false => 0.0,
        },
    }
}

/// The largest part by which a number has moved.
fn apart(room: &FlowRoom, before: &[f64], now: &[f64]) -> f64 {
    let wanted = watched(room);
    if before.len() != now.len() || now.len() != wanted.len() {
        return f64::INFINITY;
    }
    let force = largest_force(&wanted, now);
    let all = wanted.iter().zip(before.iter().zip(now));
    let one = |(w, (a, b)): (&Watched, (&f64, &f64))| {
        let size = match w {
            Watched::Force { .. } => force,
            _ => b.abs(),
        };
        (a - b).abs() / size.max(f64::MIN_POSITIVE)
    };
    all.map(one).fold(0.0, kangal_field::larger)
}

fn largest_force(wanted: &[Watched], values: &[f64]) -> f64 {
    let all = wanted.iter().zip(values);
    all.filter(|(w, _)| matches!(w, Watched::Force { .. }))
        .map(|(_, v)| v.abs())
        .fold(0.0, kangal_field::larger)
}

/// What the numbers did while the cells got smaller.
fn told(room: &FlowRoom, sizes: &[usize], seen: &[Vec<f64>]) -> Vec<String> {
    let [.., before, last] = sizes else {
        return vec!["The cells did not have to follow the flow: it goes straight in all".into()];
    };
    let list = |all: Vec<String>| all.join(", ");
    let count = list(sizes.iter().map(usize::to_string).collect());
    let mut out = vec![format!(
        "The cells followed the flow: {count} of them. What happens far from where it is seen, as \
         in a thin layer that comes off an edge, may still want smaller ones: compare with the \
         next size of cells before trusting 1 %"
    )];
    let wanted = watched(room);
    let Some(now) = seen.last().filter(|n| n.len() == wanted.len()) else {
        return out;
    };
    let ways = if room.cut.is_some() { 2.0 } else { 3.0 };
    let ratio = (*last as f64 / *before as f64).powf(1.0 / ways);
    let force = largest_force(&wanted, now);
    for (k, w) in wanted.iter().enumerate() {
        let is_force = matches!(w, Watched::Force { .. });
        if now[k] == 0.0 || (is_force && now[k].abs() < COUNTS * force) {
            continue;
        }
        let (name, unit) = named(w, k);
        let all: Vec<f64> = seen.iter().filter_map(|s| s.get(k).copied()).collect();
        let newest: Vec<f64> = all.iter().rev().copied().collect();
        let row = list(all.iter().map(|v| short(*v)).collect());
        let off = extrapolate(&newest, ratio.max(1.05));
        let off = off.map_or(String::new(), |e| {
            format!(
                ". By the cells it is off by about {:.1} %, estimated, since they are not all \
                 alike",
                100.0 * e.error / now[k].abs()
            )
        });
        out.push(format!("Meanwhile the {name} was {row} {unit}{off}"));
    }
    if room.case.turbulence == Stirred::Frictionless {
        out.push(
            "Without friction edges have no layer that the cells could follow: the picture gets \
             sharper, drag and losses stay the error of the cells"
                .into(),
        );
    }
    out
}
