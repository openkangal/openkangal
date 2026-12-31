// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each joint of a structure carries
//! (docs/design/analysis-bodies.md).

use super::fastener::{Fastened, GlueResult};
use super::fasteners::{connector_result, sum_of, weld_result, WeldParts};
use super::joints::Parts;
use super::{JointResult, JointState, Structure};
use glam::DVec3;
use kangal_fe::coupling::{Bonding, Carried, Model, ModelSolution, PointJointForces, Standing};

/// One piece of a joint between faces.
struct Piece {
    carried: Carried,
    area: f64,
    pressure: f64,
    gap: f64,
    state: JointState,
}

/// The results of the joints, in their order. Adds to `notes` what the user
/// should know about them.
pub(super) fn joint_results(
    structure: &Structure,
    parts: &[Parts],
    model: &Model,
    solved: &ModelSolution,
    notes: &mut Vec<String>,
) -> Vec<JointResult> {
    let mut out = Vec::with_capacity(parts.len());
    for (joint, parts) in structure.joints.iter().zip(parts) {
        out.push(match parts {
            Parts::Ties(all) => together(all.iter().map(|&i| of_tie(solved, i)).collect()),
            Parts::Contacts(all) => together(all.iter().map(|&i| of_contact(solved, i)).collect()),
            Parts::Bolt { bolt, link, area } => {
                let tension = solved.bolts[*bolt].tension;
                if tension < 0.0 {
                    notes.push(format!(
                        "{}: the loads press it with {:.0} N; a real bolt would come loose",
                        joint.name, -tension
                    ));
                }
                let mut own = of_link(&solved.links[*link]);
                own.tension = Some(tension);
                own.area = *area;
                own.pressure = tension.max(0.0) / area;
                own
            }
            Parts::Spring { link } => of_link(&solved.links[*link]),
            Parts::Weld(weld) => of_points(weld.joints.clone(), model, &solved.joints),
            Parts::Connector(own) => of_points(*own..*own + 1, model, &solved.joints),
            Parts::Apart => together(Vec::new()),
        });
        if matches!(out.last(), Some(r) if r.state == JointState::Open) {
            notes.push(format!("{}: the faces do not touch any more", joint.name));
        }
        if let Parts::Weld(WeldParts {
            element, pieces, ..
        }) = parts
        {
            if !pieces.is_empty() {
                notes.push(format!(
                    "{}: its bending is averaged along the seam over {:.1} mm, one element to either side; the whole of it stays the same",
                    joint.name,
                    2.0 * element
                ));
            }
        }
    }
    out
}

/// What welds, connectors and glue carry: `carried` for each joint between
/// points of `model`, `bonding` for a contact.
pub(super) fn fastened(
    parts: &[Parts],
    model: &Model,
    carried: &[PointJointForces],
    bonding: impl Fn(usize) -> Option<Bonding>,
) -> Fastened {
    let mut out = Fastened::default();
    for (number, parts) in parts.iter().enumerate() {
        match parts {
            Parts::Weld(weld) => out.welds.push(weld_result(number, weld, model, carried)),
            Parts::Connector(own) => {
                (out.connectors).push(connector_result(number, *own, model, carried));
            }
            Parts::Contacts(all) => {
                let layers = all.iter().filter_map(|&i| bonding(i));
                let add = |sum: GlueResult, b: Bonding| GlueResult {
                    joint: number,
                    holds: sum.holds + b.holds,
                    gone: sum.gone + b.gone,
                    used: sum.used.max(b.used),
                };
                let none = GlueResult {
                    joint: number,
                    holds: 0.0,
                    gone: 0.0,
                    used: 0.0,
                };
                let sum = layers.fold(none, add);
                if sum.holds + sum.gone > 0.0 {
                    out.glue.push(sum);
                }
            }
            _ => {}
        }
    }
    out
}

/// The resultants of the welds, connectors and struts, by the numbers of their
/// joints.
pub(super) fn resultants(
    parts: &[Parts],
    model: &Model,
    carried: &[PointJointForces],
) -> Vec<(usize, JointResult)> {
    let of = |(number, own): (usize, &Parts)| {
        let all = match own {
            Parts::Weld(weld) => weld.joints.clone(),
            Parts::Connector(own) => *own..*own + 1,
            _ => return None,
        };
        Some((number, of_points(all, model, carried)))
    };
    parts.iter().enumerate().filter_map(of).collect()
}

/// The resultant of joints between points.
fn of_points(
    all: std::ops::Range<usize>,
    model: &Model,
    carried: &[PointJointForces],
) -> JointResult {
    let (force, moment, at) = sum_of(all, model, carried);
    JointResult {
        force,
        moment,
        at,
        area: 0.0,
        pressure: 0.0,
        gap: 0.0,
        tension: None,
        state: JointState::Holding,
    }
}

fn of_link(link: &Carried) -> JointResult {
    JointResult {
        force: link.force.into(),
        moment: link.moment.into(),
        at: link.about.into(),
        area: 0.0,
        pressure: 0.0,
        gap: 0.0,
        tension: None,
        state: JointState::Holding,
    }
}

fn of_tie(solved: &ModelSolution, i: usize) -> Piece {
    Piece {
        carried: solved.ties[i].clone(),
        area: solved.tie_reports[i].area,
        pressure: solved.tie_pressure[i],
        gap: 0.0,
        state: JointState::Holding,
    }
}

fn of_contact(solved: &ModelSolution, i: usize) -> Piece {
    let c = &solved.contacts[i];
    Piece {
        carried: c.carried.clone(),
        area: c.area,
        pressure: c.pressure,
        gap: c.gap,
        state: match c.standing {
            Standing::Holding => JointState::Holding,
            Standing::Sliding => JointState::Sliding,
            Standing::PartlyOpen => JointState::PartlyOpen,
            Standing::Open => JointState::Open,
        },
    }
}

/// The pieces of one joint as one.
fn together(pieces: Vec<Piece>) -> JointResult {
    let area: f64 = pieces.iter().map(|p| p.area).sum();
    let about = |p: &Piece| DVec3::from(p.carried.about);
    let at = if area > 0.0 {
        pieces.iter().map(|p| about(p) * p.area).sum::<DVec3>() / area
    } else {
        pieces.iter().map(about).sum::<DVec3>() / pieces.len().max(1) as f64
    };
    let mut out = JointResult {
        force: DVec3::ZERO,
        moment: DVec3::ZERO,
        at,
        area,
        pressure: 0.0,
        gap: 0.0,
        tension: None,
        state: state_of(&pieces),
    };
    for p in &pieces {
        let force = DVec3::from(p.carried.force);
        out.force += force;
        out.moment += DVec3::from(p.carried.moment) + (about(p) - at).cross(force);
        out.pressure = out.pressure.max(p.pressure);
        out.gap = out.gap.max(p.gap);
    }
    out
}

fn state_of(pieces: &[Piece]) -> JointState {
    let any = |s: JointState| pieces.iter().any(|p| p.state == s);
    if pieces.iter().all(|p| p.state == JointState::Open) {
        JointState::Open
    } else if any(JointState::Open) || any(JointState::PartlyOpen) {
        JointState::PartlyOpen
    } else if any(JointState::Sliding) {
        JointState::Sliding
    } else {
        JointState::Holding
    }
}
