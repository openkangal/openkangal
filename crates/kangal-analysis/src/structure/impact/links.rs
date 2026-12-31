// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolts, springs, connectors and struts as links of an impact
//! (docs/design/impact.md, "Links").

use super::super::check::refuse;
use super::super::faces::Group;
use super::super::fastener::Motion;
use super::super::joints::{middle, pressed};
use super::super::{Bolt, Joint, JointKind, Structure};
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::coupling::{Model, Zone};
use kangal_impact::{Link, LinkEnd, LinkLaw, LinkMost};
use std::f64::consts::PI;

/// The part of a round section that carries shear, as for a bolt at rest.
const SHEAR: f64 = 0.9;

/// The link that stands for `joint`; `None` for faces and welds (`welds.rs`). `notes`
/// gets what does not count. `pull`: of a bolt at the start, N.
pub(super) fn link(
    structure: &Structure,
    joint: &Joint,
    sides: &[Vec<Group>; 2],
    model: &Model,
    pull: Option<f64>,
    notes: &mut Vec<String>,
) -> Result<Option<Link>, AnalysisError> {
    let ends = |zones: [Option<Zone>; 2]| -> Result<(LinkEnd, Option<LinkEnd>), AnalysisError> {
        let first = sides[0]
            .first()
            .ok_or(AnalysisError::BadInput("the faces of a connection"))?;
        let second = sides[1].first();
        Ok((
            end(model, first, zones[0]),
            second.map(|g| end(model, g, zones[1])),
        ))
    };
    let middles = || -> Result<Vec<DVec3>, AnalysisError> {
        let all = sides.iter().flatten();
        all.map(|g| middle(&model.bodies[g.body].mesh, &g.faces))
            .collect()
    };
    let between = |all: Vec<DVec3>| all.iter().sum::<DVec3>() / all.len().max(1) as f64;
    let (zones, at, law) = match &joint.kind {
        JointKind::Faces { .. } | JointKind::Weld(_) => return Ok(None),
        JointKind::Bolt(bolt) => {
            if pull.is_none() && bolt.preload.is_some_and(|p| p != 0.0) {
                notes.push(format!(
                    "{}: its tightening does not count, so what it holds together parts sooner \
                     than it would; start from a Static study in which it is tightened",
                    joint.name
                ));
            }
            let zones = [0, 1].map(|e| {
                let side = sides[e].first();
                side.map(|g| pressed(structure, bolt, e, g))
            });
            let at = 0.5 * (bolt.axis[0] + bolt.axis[1]);
            (zones, [at; 2], beam(bolt))
        }
        JointKind::Spring(spring) => {
            let (along, about) = (spring.stiffness, spring.turning);
            let law = LinkLaw::Point {
                axes: [DVec3::X, DVec3::Y, DVec3::Z].map(|a| a.to_array()),
                stiffness: [along.x, along.y, along.z, about.x, about.y, about.z],
            };
            ([None; 2], [between(middles()?); 2], law)
        }
        JointKind::Connector(connector) => {
            let axes = connector.axes();
            let axes =
                axes.ok_or_else(|| refuse(format!("{}: its axis has no direction", joint.name)))?;
            let mut stiffness = [0.0; 6];
            for (own, motion) in stiffness.iter_mut().zip(connector.motions) {
                *own = match motion {
                    Motion::Free => 0.0,
                    Motion::Held => f64::INFINITY,
                    Motion::Elastic(k) => k,
                    Motion::Driven(by) if by == 0.0 => f64::INFINITY,
                    Motion::Driven(_) => {
                        return Err(refuse(format!(
                            "{}: a connector that is moved does not say how fast; hold that \
                             motion in an impact",
                            joint.name
                        )))
                    }
                };
            }
            let place = match connector.at {
                Some(at) => at,
                None => between(middles()?),
            };
            let axes = axes.map(|a| a.to_array());
            ([None; 2], [place; 2], LinkLaw::Point { axes, stiffness })
        }
        JointKind::Strut(strut) => {
            let [a, b] = middles()?[..] else {
                return Err(refuse(format!("{}: it needs two ends", joint.name)));
            };
            let law = LinkLaw::Line {
                stiffness: strut.stiffness,
                tension: strut.tension,
            };
            ([None; 2], [a, b], law)
        }
    };
    let (from, to) = ends(zones)?;
    let count = |e: &LinkEnd| e.nodes.len();
    if count(&from).min(to.as_ref().map_or(usize::MAX, count)) < 3 {
        return Err(refuse(format!(
            "{}: too few nodes lie where it holds on; take smaller elements there",
            joint.name
        )));
    }
    Ok(Some(Link {
        from,
        to,
        at: at.map(|p| p.to_array()),
        law,
        tension: pull.filter(|_| matches!(joint.kind, JointKind::Bolt(_))),
        breaks: None,
    }))
}

/// A beam seen from its middle, where pulling, shearing, twisting and bending
/// do not mix.
fn beam(bolt: &Bolt) -> LinkLaw {
    let along = bolt.axis[1] - bolt.axis[0];
    let length = along.length();
    let first = along.normalize_or(DVec3::Z);
    let second = first.any_orthonormal_vector();
    let young = bolt.material.young;
    let shear = 0.5 * young / (1.0 + bolt.material.poisson);
    let area = 0.25 * PI * bolt.diameter.powi(2);
    let bending = young * PI * bolt.diameter.powi(4) / 64.0;
    let softer = 12.0 * bending / (SHEAR * shear * area * length * length);
    let across = 12.0 * bending / (length.powi(3) * (1.0 + softer));
    // The section resists twisting with twice what it resists bending with.
    let twisting = 2.0 * bending / young * shear / length;
    let bends = bending / length;
    LinkLaw::Point {
        axes: [first, second, first.cross(second)].map(|a| a.to_array()),
        stiffness: [
            young * area / length,
            across,
            across,
            twisting,
            bends,
            bends,
        ],
    }
}

/// The nodes of the faces of `group`, those in `zone` when there is one.
fn end(model: &Model, group: &Group, zone: Option<Zone>) -> LinkEnd {
    let mesh = &model.bodies[group.body].mesh;
    let faces = mesh.side_sets.get(&group.at.set);
    let mut nodes: Vec<u32> = (faces.into_iter().flatten())
        .flat_map(|&(e, f)| {
            let own = mesh.element(e as usize);
            let corners = mesh.element_type(e as usize).faces()[f as usize];
            corners.iter().map(move |i| own[*i])
        })
        .collect();
    nodes.sort_unstable();
    nodes.dedup();
    if let Some(zone) = zone {
        nodes.retain(|n| {
            let arm = DVec3::from(mesh.nodes[*n as usize]) - DVec3::from(zone.point);
            let axis = DVec3::from(zone.axis);
            // Nodes on the border count.
            let within = |v: f64, most: f64| v <= most * (1.0 + 1e-6);
            within(arm.dot(axis).abs(), zone.reach) && within(arm.cross(axis).length(), zone.radius)
        });
    }
    LinkEnd {
        body: group.body,
        nodes,
    }
}

/// What a link carried at most, and whether it counted as stiff as it is.
pub(super) fn said(name: &str, most: &LinkMost) -> Vec<String> {
    let mut out = vec![format!(
        "{name}: carries {:.0} N along and {:.0} N across at most, at {:.3} ms",
        most.along,
        most.across,
        1e3 * most.time
    )];
    if let Some(at) = most.broke_at {
        out.push(format!("{name}: breaks from {:.3} ms on", 1e3 * at));
    }
    if most.left < 0.99 {
        out.push(format!(
            "{name}: counts with {:.0} % of its stiffness only, for the light nodes it holds on \
             to; larger elements there leave it more",
            100.0 * most.left
        ));
    }
    out
}
