// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheels in a flow: discs that stand for blades which are not drawn (`Bladed Disc`), and drawn
//! ones that are computed in several positions (docs/design/flow-case.md).

use super::input::{refused, stands_on};
use super::moved::short;
use super::{BodyOf, Job};
use crate::analysis::{FlowZone, Item, Load, Settings, BLADED_DISC};
use crate::analysis_case::per_second;
use crate::analysis_symbols::axis_of;
use glam::DVec3;
use kangal_analysis::flow::{
    by_rings, held_by_rings, AtPosition, BladedDisc, DiscSeen, FlowCase, FlowOutcome, FluidPlace,
    Foil, Station, ZoneDoes,
};
use kangal_analysis::AnalysisError;
use std::sync::Arc;

/// Rings of the comparison.
const RINGS: usize = 240;
/// The axis of the body leaves the way it pushes by no more than this, as a cosine.
const ALONG: f64 = 0.9;
const MM: f64 = 1e-3;

/// The settings of `l` when it is a disc of blades.
pub(super) fn disc_of(l: &Item<Load>) -> Option<Settings> {
    match l.what {
        Load::Form(f) if f.of.id == BLADED_DISC.id => Some(f.settings),
        _ => None,
    }
}

/// The disc a body stands for.
pub(super) fn bladed(
    l: &Item<Load>,
    s: &Settings,
    body: &BodyOf,
) -> Result<ZoneDoes, &'static str> {
    if l.rows.len() < 2 {
        return Err("type its blades first: radius, chord and angle in two rows or more");
    }
    let faces = 0..body.solid.solid.faces.len();
    let axis = faces.filter_map(|f| axis_of(body.solid, f)).next();
    let (through, along) =
        axis.ok_or("its body has no round face, so there is no axis to turn about")?;
    let along = along.normalize_or_zero();
    let k = ["x", "y", "z", "neg_x", "neg_y", "neg_z"];
    let k = k
        .iter()
        .position(|id| *id == s.chosen("toward"))
        .unwrap_or(0);
    let mut toward = DVec3::ZERO;
    toward[k % 3] = if k < 3 { 1.0 } else { -1.0 };
    let side = along.dot(toward);
    if side.abs() < ALONG {
        return Err(
            "it pushes along the axis of its body: choose the direction that lies along it",
        );
    }
    let hand = match s.chosen("hand") {
        "left" => -1.0,
        _ => 1.0,
    };
    // Typed for each degree.
    let degree = 1f64.to_radians();
    Ok(ZoneDoes::Bladed(Arc::new(BladedDisc {
        middle: through * MM,
        toward: along * side.signum(),
        turns: hand * per_second(s.get("turns")),
        blades: s.count("blades") as u32,
        // That of the body, once its place is known.
        thickness: 1.0,
        stations: (l.rows.iter())
            .map(|r| Station {
                radius: r[0] * MM,
                chord: r[1] * MM,
                angle: r[2] * degree,
            })
            .collect(),
        foil: Foil {
            slope: s.get("slope") / degree,
            none: s.get("none"),
            most: s.get("most"),
            drag: s.get("drag"),
            grows: s.get("grows") / (degree * degree),
        },
        tip_loss: s.is_on("tip_loss"),
        turned: s.get("turned"),
        held: s.is_on("held").then(|| s.get("thrust")),
    })))
}

/// What a disc does, in words.
fn told(name: &str, disc: &BladedDisc, seen: &DiscSeen, case: &FlowCase) -> Vec<String> {
    let mut out = format!(
        "{name}: the blades push the fluid with {} N and take {} N·m, {} W. The fluid passes the \
         disc with {} m/s",
        short(seen.thrust),
        short(seen.moment),
        short(seen.power),
        short(seen.through)
    );
    if disc.held.is_some() {
        out += &format!(
            ". For that all blades are turned by {}°",
            short(seen.turned.to_degrees())
        );
    }
    let mut out = vec![out];
    if let Some(held) = disc.held {
        if (seen.thrust - held).abs() > 0.01 * held {
            out.push(format!(
                "{name}: the thrust of {} N is not reached: more rounds, or blades that cannot \
                 push so much",
                short(held)
            ));
        }
    }
    if seen.beyond > 0.0 {
        out.push(format!(
            "{name}: on {} % of the disc the blades stand steeper to the flow than their largest \
             lift bears; there lift and drag are only guessed",
            short(100.0 * seen.beyond)
        ));
    }
    if let FluidPlace::Around(s) = case.place {
        let speed = s.velocity.dot(disc.toward);
        if speed >= 0.0 {
            if speed > 0.0 && seen.power > 0.0 {
                out.push(format!(
                    "{name}: {} % of the power goes into thrust times the speed of the stream",
                    short(100.0 * seen.thrust * speed / seen.power)
                ));
            }
            let rings = match disc.held {
                Some(held) => {
                    held_by_rings(disc, speed, case.fluid.density, held, RINGS).map(|(_, all)| all)
                }
                None => Some(by_rings(
                    disc,
                    speed,
                    case.fluid.density,
                    disc.turned,
                    RINGS,
                )),
            };
            if let Some(all) = rings {
                out.push(format!(
                    "{name}: alone in this stream, ring by ring without cells, it would push with \
                     {} N and take {} N·m",
                    short(all.thrust),
                    short(all.moment)
                ));
            }
        }
    }
    out
}

/// The discs of a result, by the names of their loads.
pub(super) fn of_discs(
    job: &Job,
    bodies: &[BodyOf],
    case: &FlowCase,
    out: &FlowOutcome,
) -> Vec<String> {
    let mut names = Vec::new();
    for l in job.study.loads.iter().filter(|l| disc_of(l).is_some()) {
        let count = bodies.iter().filter(|b| stands_on(job, l, b)).count();
        names.extend(std::iter::repeat_n(l.name.as_str(), count));
    }
    let discs = case.zones.iter().filter_map(|z| match &z.does {
        ZoneDoes::Bladed(disc) => Some(disc),
        _ => None,
    });
    let all = names.into_iter().zip(discs).zip(&out.discs);
    all.flat_map(|((name, disc), seen)| told(name, disc, seen, case))
        .collect()
}

/// A wheel that asks for more positions than the one it is drawn in.
pub(super) struct Asked {
    pub name: String,
    /// Among the zones of the case.
    pub zone: usize,
    pub positions: u32,
    pub blades: u32,
}

pub(super) fn positions(job: &Job, bodies: &[BodyOf]) -> Result<Option<Asked>, AnalysisError> {
    let mut out = None;
    let mut zone = 0;
    for l in job.study.loads.iter().filter(|l| l.what.is_zone()) {
        let count = bodies.iter().filter(|b| stands_on(job, l, b)).count();
        if let Load::Zone(FlowZone::Rotor {
            positions, blades, ..
        }) = l.what
        {
            if positions > 1 && count > 0 {
                if out.is_some() || count > 1 {
                    return Err(refused(
                        "one wheel at a time can be computed in several positions: ask only one \
                         zone for them",
                    ));
                }
                out = Some(Asked {
                    name: l.name.clone(),
                    zone,
                    positions,
                    blades,
                });
            }
        }
        zone += count;
    }
    Ok(out)
}

/// Mean and spread of what a wheel does in its positions.
pub(super) fn of_positions(asked: &Asked, all: &[AtPosition]) -> Vec<String> {
    let name = &asked.name;
    let spread = |of: &dyn Fn(&AtPosition) -> Option<f64>| {
        let v: Option<Vec<f64>> = all.iter().map(of).collect();
        let v = v.filter(|v| !v.is_empty())?;
        let low = v.iter().copied().fold(f64::INFINITY, f64::min);
        let high = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        Some(format!(
            "{} ({} to {})",
            short(mean),
            short(low),
            short(high)
        ))
    };
    let mut parts = Vec::new();
    if let Some(p) = spread(&|p| p.rise) {
        parts.push(format!("the total pressure rises by {p} Pa"));
    }
    if let Some(m) = spread(&|p| Some(-p.wheel.moment)) {
        parts.push(format!("the shaft gives {m} N·m"));
    }
    if let Some(f) = spread(&|p| Some(p.wheel.side)) {
        parts.push(format!("the fluid pushes to the side with {f} N"));
    }
    let degrees: Vec<String> = (all.iter()).map(|p| short(p.turned.to_degrees())).collect();
    vec![
        format!(
            "{name}: mean and range over {} positions of the wheel: {}",
            all.len(),
            parts.join(", ")
        ),
        format!(
            "{name}: turned by {}° from where it is drawn. The picture and the other numbers are \
             those as drawn. Each position is a steady flow of its own: the swing as a blade \
             passes is told only roughly",
            degrees.join(", ")
        ),
    ]
}
