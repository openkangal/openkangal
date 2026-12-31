// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the joints of an impact carried when they carried most, as a static
//! case tells it (docs/design/impact.md, "Links").

use super::super::fastener::{ConnectorResult, Fastened, GlueResult};
use super::super::fasteners::{sum_of, weld_result, WeldParts};
use super::super::{Joint, JointKind, JointResult, JointState, Structure};
use glam::DVec3;
use kangal_fe::coupling::{Model, PointJointForces};
use kangal_impact::{LayerMost, Link, LinkLaw, LinkMost, Outcome};
use std::ops::Range;

/// A joint that is links or a layer of glue.
pub(super) struct Fastener {
    /// Its number in the structure.
    pub joint: usize,
    pub kind: Kind,
}

pub(super) enum Kind {
    Link(usize),
    Weld {
        links: Range<usize>,
        parts: WeldParts,
    },
    /// One for each pair of its faces.
    Glue(Range<usize>),
}

/// What the joints carried.
#[derive(Default)]
pub(super) struct Carried {
    pub joints: Vec<(usize, JointResult)>,
    pub fastened: Fastened,
    /// Of the joints that are one link each.
    pub links: Vec<(usize, LinkMost)>,
    pub notes: Vec<String>,
}

pub(super) fn carried(
    structure: &Structure,
    model: &Model,
    links: &[Link],
    fasteners: &[Fastener],
    out: &Outcome,
) -> Carried {
    let mut told = Carried::default();
    for own in fasteners {
        let joint = &structure.joints[own.joint];
        let result = match &own.kind {
            Kind::Link(i) => {
                let (link, most) = (&links[*i], &out.links[*i]);
                told.notes.extend(super::links::said(&joint.name, most));
                told.links.push((own.joint, *most));
                if matches!(joint.kind, JointKind::Connector(_) | JointKind::Strut(_)) {
                    (told.fastened.connectors).push(connector(own.joint, link, most));
                }
                of_link(joint, link, most)
            }
            Kind::Weld { links, parts } => {
                let all = &out.links[links.clone()];
                told.notes.extend(said(&joint.name, all));
                let mut forces = vec![PointJointForces::default(); model.joints.len()];
                for (to, most) in forces[parts.joints.clone()].iter_mut().zip(all) {
                    (to.force, to.motion) = (most.force, most.motion);
                }
                let weld = weld_result(own.joint, parts, model, &forces);
                told.fastened.welds.push(weld);
                let (force, moment, at) = sum_of(parts.joints.clone(), model, &forces);
                resultant(force, moment, at)
            }
            Kind::Glue(layers) => {
                let all = &out.layers[layers.clone()];
                let glue = glue(own.joint, all);
                told.notes.extend(torn(&joint.name, all, &glue));
                told.fastened.glue.push(glue);
                JointResult {
                    area: glue.holds,
                    state: match (glue.holds, glue.gone) {
                        (h, _) if h <= 0.0 => JointState::Open,
                        (_, g) if g > 0.0 => JointState::PartlyOpen,
                        _ => JointState::Holding,
                    },
                    ..resultant(
                        all.iter().map(|l| DVec3::from(l.force)).sum(),
                        DVec3::ZERO,
                        DVec3::ZERO,
                    )
                }
            }
        };
        told.joints.push((own.joint, result));
    }
    told
}

fn resultant(force: DVec3, moment: DVec3, at: DVec3) -> JointResult {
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

/// The axes of a link as drawn; it turns with its first end.
fn axes(link: &Link) -> [DVec3; 3] {
    match &link.law {
        LinkLaw::Point { axes, .. } => axes.map(DVec3::from),
        LinkLaw::Line { .. } => {
            let line = DVec3::from(link.at[1]) - DVec3::from(link.at[0]);
            let first = line.normalize_or(DVec3::X);
            let second = first.any_orthonormal_vector();
            [first, second, first.cross(second)]
        }
    }
}

fn of_link(joint: &Joint, link: &Link, most: &LinkMost) -> JointResult {
    let sum = |from: usize| -> DVec3 {
        let own = axes(link).into_iter().zip(&most.force[from..]);
        own.map(|(a, f)| a * *f).sum()
    };
    let bolt = matches!(joint.kind, JointKind::Bolt(_));
    JointResult {
        tension: bolt.then_some(most.force[0]),
        ..resultant(sum(0), sum(3), link.at[0].into())
    }
}

fn connector(joint: usize, link: &Link, most: &LinkMost) -> ConnectorResult {
    ConnectorResult {
        joint,
        at: link.at[0].into(),
        axes: axes(link),
        motion: most.motion,
        force: most.force,
    }
}

fn glue(joint: usize, all: &[LayerMost]) -> GlueResult {
    GlueResult {
        joint,
        holds: all.iter().map(|l| l.holds).sum(),
        gone: all.iter().map(|l| l.gone).sum(),
        used: all.iter().map(|l| l.used).fold(0.0, kangal_field::larger),
    }
}

/// How much of its stiffness something had, when that is not all of it.
fn softer(name: &str, left: f64) -> Option<String> {
    (left < 0.99).then(|| {
        format!(
            "{name}: counts with {:.0} % of its stiffness where it is softest, for the light \
             nodes it holds on to; larger elements there leave it more",
            100.0 * left
        )
    })
}

fn said(name: &str, pieces: &[LinkMost]) -> Vec<String> {
    let broke = || pieces.iter().filter_map(|p| p.broke_at);
    let first = broke().reduce(f64::min).map(|at| {
        format!(
            "{name}: breaks from {:.3} ms on; {} of its {} pieces or spots let go",
            1e3 * at,
            broke().count(),
            pieces.len()
        )
    });
    let left = pieces.iter().map(|p| p.left).fold(1.0, f64::min);
    first.into_iter().chain(softer(name, left)).collect()
}

fn torn(name: &str, all: &[LayerMost], glue: &GlueResult) -> Vec<String> {
    let mut out = Vec::new();
    if glue.holds + glue.gone <= 0.0 {
        out.push(format!(
            "{name}: its faces are too far apart, nothing glues them"
        ));
    }
    let first = all.iter().filter_map(|l| l.torn_at).reduce(f64::min);
    if let Some(first) = first {
        out.push(format!(
            "{name}: gives way from {:.3} ms on; {:.0} % of it is gone in the end",
            1e3 * first,
            100.0 * glue.gone / (glue.gone + glue.holds)
        ));
    }
    out.extend(softer(name, all.iter().map(|l| l.left).fold(1.0, f64::min)));
    out
}
