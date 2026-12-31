// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a steady flow begins from: rest, a flow computed before, or the same flow in larger
//! cells, which also tells what the size of the cells does to the numbers.

use super::case::{Begins, FluidPlace, Until};
use super::compute::FlowRoom;
use super::outcome::{across, named, watched};
use super::{fast, KELVIN, PER_MM};
use crate::{AnalysisError, Watch};
use kangal_field::{RoomGrid, WallState};
use kangal_flow::{build, extrapolate, told, Fineness, Finer, Flow, Mesh, Start, Watched};

/// The sets of larger cells, the largest first, by how many times larger they are.
const LARGER: [f64; 2] = [4.0, 2.0];
/// Fewer cells than this across the narrowest place are no flow to begin from.
const FEWEST: f64 = 4.0;
/// How well the numbers of the larger cells have to be known.
const ROUGHLY: f64 = 0.01;
/// Forces below this part of the largest are not compared: they are what is left of a balance.
const COUNTS: f64 = 0.05;

/// What a flow begins from, and what is to be told of it.
#[derive(Default)]
pub(super) struct Begun {
    pub start: Option<Start>,
    notes: Vec<String>,
    /// The numbers that are followed, of each set of larger cells, and how many times larger
    /// those are.
    sizes: Vec<(f64, Vec<f64>)>,
}

impl Begun {
    pub fn of(
        room: &FlowRoom,
        walls: Option<&WallState>,
        watch: &mut Watch,
    ) -> Result<Begun, AnalysisError> {
        match &room.case.runs.begins {
            Begins::Rest => Ok(Begun::default()),
            _ if room.case.fire.is_some() => Ok(Begun {
                notes: vec!["A flame is always begun from rest".into()],
                ..Begun::default()
            }),
            Begins::Known(grid) => Ok(Begun {
                start: Some(in_terms(room, from_grid(room, grid))),
                notes: vec![
                    "Begun from a flow computed before: the result is the same as from rest \
                     unless the flow has more than one way to go"
                        .into(),
                ],
                sizes: Vec::new(),
            }),
            Begins::Coarse => coarse(room, walls, watch),
        }
    }

    /// The same with what the sizes of the cells tell, once `flow` is there.
    pub fn told(self, room: &FlowRoom, flow: &Flow) -> Vec<String> {
        let mut out = self.notes;
        out.extend(by_size(&self.sizes, &numbers(room, flow), &watched(room)));
        out
    }
}

/// The numbers that are followed, as the rounds of `flow` tell them.
pub(super) fn numbers(room: &FlowRoom, flow: &Flow) -> Vec<f64> {
    let told = told(&flow.rounds, &watched(room));
    if !told.is_empty() {
        return told.iter().map(|t| t.value).collect();
    }
    flow.rounds.last().map_or(Vec::new(), |r| r.watched.clone())
}

fn coarse(
    room: &FlowRoom,
    walls: Option<&WallState>,
    watch: &mut Watch,
) -> Result<Begun, AnalysisError> {
    let mut out = Begun::default();
    // The cells and the flow of the set before.
    let mut last: Option<(Mesh, Flow)> = None;
    for times in LARGER {
        let of = |m: &Mesh| {
            let (mesh, flow) = last.as_ref()?;
            Some(in_terms(room, flow.carried_over(mesh, m, &*room.walls)))
        };
        if across(room) / times < FEWEST {
            continue;
        }
        let cells = FlowRoom::with(room.case, watch, |w, r, f, stopped| {
            build(w, r, &larger(f, times), stopped)
        });
        let own = match cells {
            Ok(own) => own,
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            // Too coarse for the part, not for the study.
            Err(_) => continue,
        };
        let start = of(&own.region.mesh);
        match own.solve_until(walls, start, Until::Known(ROUGHLY), watch) {
            Ok(flow) => {
                out.sizes.push((times, numbers(&own, &flow)));
                last = Some((own.region.mesh, flow));
            }
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            Err(_) => {}
        }
    }
    out.start = last.map(|(mesh, flow)| {
        let new = &room.region.mesh;
        in_terms(room, flow.carried_over(&mesh, new, &*room.walls))
    });
    if out.start.is_none() {
        out.notes.push(
            "Begun from rest: cells twice as large would be too few across the narrowest place"
                .into(),
        );
    }
    Ok(out)
}

/// Every size as many times larger, so that the sets of cells are alike.
fn larger(f: &Fineness, times: f64) -> Fineness {
    Fineness {
        size: f.size * times,
        within: (f.within.iter())
            .map(|w| Finer {
                place: w.place,
                size: w.size * times,
            })
            .collect(),
        on_faces: f.on_faces.iter().map(|(k, s)| (*k, s * times)).collect(),
        // They tell where to begin, not the friction.
        layers: None,
        ..f.clone()
    }
}

/// As the solver counts: a gas that is pressed together by absolute pressures and K.
pub(super) fn in_terms(room: &FlowRoom, mut start: Start) -> Start {
    if let Some(gas) = &room.case.gas {
        fast::absolute(&mut start, gas);
    }
    start
}

fn from_grid(room: &FlowRoom, grid: &RoomGrid) -> Start {
    let mesh = &room.region.mesh;
    let found: Vec<_> = (mesh.centre[..mesh.fluid].iter())
        .map(|p| {
            let at = grid.at((*p / PER_MM).to_array());
            at.filter(|v| v.depth > 0.0 && v.fluid > 0.0)
        })
        .collect();
    let known = found.iter().flatten().count().max(1) as f64;
    let mean = found.iter().flatten().map(|v| v.pressure).sum::<f64>() / known;
    // Beyond the grid of a stream there is nothing but the stream.
    let (else_u, else_p) = match room.case.place {
        FluidPlace::Around(s) => (s.velocity, 0.0),
        _ => (glam::DVec3::ZERO, mean),
    };
    let warm = room.is_warm() && mesh.cells() == mesh.fluid && !grid.temperature.is_empty();
    let begins = room.closed.temperature(room.case);
    let temperature = |v: &Option<kangal_field::RoomPoint>| match v {
        Some(v) if v.temperature > 0.0 => v.temperature - KELVIN,
        _ => begins,
    };
    Start {
        velocity: (found.iter())
            .map(|v| v.map_or(else_u, |v| glam::DVec3::from_array(v.velocity)))
            .collect(),
        pressure: found
            .iter()
            .map(|v| v.map_or(else_p, |v| v.pressure))
            .collect(),
        temperature: match warm {
            true => found.iter().map(temperature).collect(),
            false => Vec::new(),
        },
        ..Start::default()
    }
}

/// What a number tends to with ever smaller cells, in words. `sizes`: its values in larger
/// cells, the largest first.
fn by_size(sizes: &[(f64, Vec<f64>)], own: &[f64], wanted: &[Watched]) -> Vec<String> {
    let is_force = |k: usize| matches!(wanted[k], Watched::Force { .. });
    if own.len() != wanted.len() || sizes.last().is_none_or(|s| s.0 != 2.0) {
        return Vec::new();
    }
    let force = (0..own.len()).filter(|k| is_force(*k));
    let force = force.map(|k| own[k].abs()).fold(0.0, kangal_field::larger);
    let mut out = Vec::new();
    for (k, value) in own.iter().enumerate() {
        if *value == 0.0 || (is_force(k) && value.abs() < COUNTS * force) {
            continue;
        }
        let larger = sizes.iter().rev().filter_map(|s| s.1.get(k).copied());
        let all: Vec<f64> = std::iter::once(*value).chain(larger).collect();
        let (name, unit) = named(&wanted[k], k);
        let list: Vec<String> = all.iter().rev().map(|v| short(*v)).collect();
        let list = format!("{} {unit}", list.join(", "));
        out.push(match extrapolate(&all, 2.0) {
            Some(e) => format!(
                "With cells ever half as large the {name} is {list}. It tends to {} {unit}, so by \
                 the cells it is off by about {:.1} %",
                short(e.value),
                100.0 * e.error / value.abs()
            ),
            None => {
                let ends =
                    (all.iter()).fold([f64::MAX, f64::MIN], |[l, h], v| [l.min(*v), h.max(*v)]);
                format!(
                    "With cells ever half as large the {name} is {list}: it goes to and fro, so no \
                     limit can be told and it may be off by {:.0} %",
                    300.0 * (ends[1] - ends[0]) / value.abs()
                )
            }
        });
    }
    out
}

/// A number with four digits.
pub(super) fn short(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{v}");
    }
    let digits = 3 - v.abs().log10().floor() as i32;
    match digits {
        0..=6 => format!("{v:.*}", digits as usize),
        -3..0 => format!("{v:.0}"),
        _ => format!("{v:.3e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn three_sizes_tell_a_limit() {
        let force = Watched::Force {
            walls: Vec::new(),
            along: DVec3::X,
        };
        let wanted = [force.clone(), force];
        let sizes = [(4.0, vec![0.850, 1e-3]), (2.0, vec![0.820, 2e-3])];
        let said = by_size(&sizes, &[0.812, 1e-3], &wanted);
        // The small force across is not worth a word.
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("0.8500, 0.8200, 0.8120 N"), "{}", said[0]);
        assert!(said[0].contains("tends to 0.8091"), "{}", said[0]);
        assert!(said[0].contains("0.4 %"), "{}", said[0]);
        let fro = [(4.0, vec![0.80, 0.0]), (2.0, vec![0.82, 0.0])];
        assert!(by_size(&fro, &[0.81, 0.0], &wanted)[0].contains("to and fro"));
        // One set failed: the rest are not half as large each.
        assert!(by_size(&sizes[..1], &[0.812, 0.0], &wanted).is_empty());
    }

    #[test]
    fn a_short_number_has_four_digits() {
        assert_eq!(short(12.3456), "12.35");
        assert_eq!(short(-0.00123456), "-0.001235");
        assert_eq!(short(123456.0), "123456");
        assert_eq!(short(1.5e9), "1.500e9");
    }
}
