// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study on several bodies says, as `kangal_analysis::structure` takes
//! it (docs/design/analysis-bodies.md): the bodies at their places, the
//! connections as joints, what holds and what loads them. And the way back:
//! what a solution of the engine says about the bodies and connections of
//! the document.

use crate::analysis::{self, Analysis, ItemId, SolvedBody, Study, Support};
use crate::analysis_bodies::{face_among, joining, material_of_body, taking, Taking};
use crate::analysis_body_meshes::Planned;
use crate::analysis_case::{action_on_faces, hold, narrow, per_second, MM};
use crate::analysis_source::Source;
use crate::analysis_standing::{closed_room, floating, mass_of, on_edges};
use crate::analysis_symbols::turning_line;
use crate::force_pair;
use crate::joint_kinds::{damper, joints};
use crate::material::Material;
use crate::point_holds;
use crate::values_by_place;
use glam::DVec3;
use kangal_analysis::structure::{
    Body, BodyFace, BodyRange, CarriedMass, Damper, Load, Restraint, Structure,
};
use kangal_analysis::{AnalysisError, Narrow};
use std::sync::Arc;

/// A study on several bodies ready to compute, with the items of the
/// document its bodies and joints stand for.
pub struct StructureCase<'a> {
    pub structure: Structure<'a>,
    pub loads: Vec<Load>,
    pub bodies: Vec<ItemId>,
    /// Of each joint; one connection can stand for several. The joints of what
    /// holds at a point come behind them and have none.
    pub connections: Vec<ItemId>,
    /// They count in studies of shaken parts.
    pub dampers: Vec<Damper>,
}

pub(crate) fn condition(what: String) -> AnalysisError {
    AnalysisError::Condition(what)
}

pub(crate) fn elastic(m: &Material) -> kangal_analysis::Material {
    kangal_analysis::Material {
        young: m.young_modulus,
        poisson: m.poisson_ratio,
    }
}

pub(crate) fn body_faces(sides: &[(usize, usize)]) -> Vec<BodyFace> {
    let of = |&(body, face): &(usize, usize)| BodyFace { body, face };
    sides.iter().map(of).collect()
}

/// The faces `supports` stand on, each once.
fn faces(bodies: &[Taking], supports: &[Support]) -> Vec<BodyFace> {
    let whole = supports.iter().filter(|s| s.edge.is_none());
    let mut out: Vec<(usize, usize)> = whole.filter_map(|s| face_among(bodies, s)).collect();
    out.sort_unstable();
    out.dedup();
    body_faces(&out)
}

/// `study` of `a` as the engine takes it, with the meshes of `plan`.
pub fn case_of<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
    plan: &[Planned],
) -> Result<StructureCase<'a>, AnalysisError> {
    let on = taking(a, source);
    if on.is_empty() {
        return Err(condition("no body takes part".to_owned()));
    }
    let joins = joining(a, &on);
    let bodies = (on.iter().zip(plan)).map(|(t, p)| body(a, study, source, t, p));
    let mut connections = Vec::new();
    let mut made = Vec::new();
    for j in &joins {
        for joint in joints(a, study, source, &on, j)? {
            connections.push(j.connection.id);
            made.push(joint);
        }
    }
    made.extend(point_holds::joints(study, |r| {
        let supports = a.with_groups(&r.supports, &r.groups);
        let first = supports.iter().find_map(|s| face_among(&on, s));
        let whole = faces(&on, &supports);
        (first.map(|(body, _)| on[body].solid), supports, whole)
    })?);
    Ok(StructureCase {
        structure: Structure {
            bodies: bodies.collect::<Result<_, _>>()?,
            joints: made,
            restraints: restraints(a, study, &on)?,
            masses: masses(a, study, &on),
            floating: floating(study),
        },
        loads: loads(a, study, &on)?,
        bodies: on.iter().map(|t| t.entry.id).collect(),
        connections,
        dampers: joins.iter().filter_map(damper).collect(),
    })
}

fn body<'a>(
    a: &Analysis,
    study: &Study,
    source: &Source,
    t: &Taking<'a>,
    planned: &Planned,
) -> Result<Body<'a>, AnalysisError> {
    let own = material_of_body(a, study, source, t.entry)
        .ok_or_else(|| condition(format!("{} has no material", t.entry.name)))?;
    // What its holes leave of its mass, evenly.
    let holes = t.entry.flaws.as_ref();
    let holes = holes.filter(|_| study.kind.takes_own_state());
    let share = holes.and_then(|h| Some(h.volume() / source.volume(t.solid.feature)?));
    let left = (1.0 - share.unwrap_or(0.0)).max(0.0);
    Ok(Body {
        name: t.entry.name.clone(),
        solid: &t.solid.solid,
        material: elastic(&own),
        by_place: None,
        density: Some(left * own.density),
        expansion: Some(own.thermal_expansion),
        mesh: planned.spec.clone(),
    })
}

fn restraints(a: &Analysis, study: &Study, on: &[Taking]) -> Result<Vec<Restraint>, AnalysisError> {
    let of = |r: &analysis::Item<analysis::Restraint>| {
        let supports = a.with_groups(&r.supports, &r.groups);
        let first = supports.iter().find_map(|s| face_among(on, s));
        let (body, _) = first.ok_or_else(|| condition(format!("{} is on no face", r.name)))?;
        Ok(Restraint {
            hold: hold(&r.what, on[body].solid, &supports)?,
            faces: faces(on, &supports),
            narrow: edges(on, &supports),
        })
    };
    point_holds::on_faces(study).map(of).collect()
}

/// The edges and corners of `on` that `supports` stand on.
fn edges(on: &[Taking], supports: &[Support]) -> Vec<(usize, Narrow)> {
    let of = |(b, t): (usize, &Taking)| {
        let own = narrow(t.solid, supports);
        own.into_iter().map(move |n| (b, n))
    };
    on.iter().enumerate().flat_map(of).collect()
}

/// What the bodies carry.
fn masses(a: &Analysis, study: &Study, on: &[Taking]) -> Vec<CarriedMass> {
    let of = |l: &analysis::Item<analysis::Load>| {
        mass_of(l, faces(on, &a.with_groups(&l.supports, &l.groups)))
    };
    study.loads.iter().filter_map(of).collect()
}

fn loads(a: &Analysis, study: &Study, on: &[Taking]) -> Result<Vec<Load>, AnalysisError> {
    let mut out = Vec::new();
    for l in study.acting_loads() {
        let supports = a.with_groups(&l.supports, &l.groups);
        let pair = force_pair::loads(l, &supports, |s| {
            let (body, face) = face_among(on, s)?;
            Some((BodyFace { body, face }, on[body].solid))
        })?;
        if !pair.is_empty() {
            out.extend(pair);
            continue;
        }
        let spread = values_by_place::load(l, &supports, |s| {
            let (body, face) = face_among(on, s)?;
            Some((BodyFace { body, face }, on[body].solid))
        })?;
        if let Some(spread) = spread {
            out.push(spread);
            continue;
        }
        let whole = faces(on, &supports);
        if let Some(room) = closed_room(l, &whole) {
            out.push(Load::Room(Arc::new(room)));
            continue;
        }
        if let Some(load) = on_edges(l, edges(on, &supports), !whole.is_empty())? {
            out.push(Load::Edges(load));
            continue;
        }
        let first = supports.iter().find_map(|s| face_among(on, s));
        let solid = on[first.map_or(0, |f| f.0)].solid;
        out.push(match action_on_faces(&l.what, solid, first.map(|f| f.1))? {
            Some(action) => Load::Faces {
                action,
                faces: whole,
            },
            None => load_of_mass(&l.what, solid, &supports),
        });
    }
    Ok(out)
}

/// A load that stands on no face: weight, rotation, warmth.
pub(crate) fn load_of_mass(
    load: &analysis::Load,
    solid: &crate::build::Shape,
    supports: &[Support],
) -> Load {
    match *load {
        analysis::Load::Rotation {
            speed,
            spin_up,
            point,
            direction,
        } => {
            let (point, direction) = turning_line(solid, supports, point.into(), direction.into());
            Load::Spin {
                point,
                direction,
                speed: per_second(speed),
                spin_up,
            }
        }
        analysis::Load::Temperature(rise) => Load::Heat {
            rise,
            bodies: Vec::new(),
        },
        analysis::Load::Acceleration(pull) => Load::Gravity {
            pull: DVec3::from(pull) * MM,
        },
        _ => Load::Gravity { pull: DVec3::ZERO },
    }
}

/// Which part of the fields belongs to which of `bodies`.
pub fn solved_bodies(bodies: &[ItemId], ranges: &[BodyRange]) -> Vec<SolvedBody> {
    (bodies.iter().zip(ranges))
        .map(|(&body, r)| SolvedBody {
            body,
            nodes: [r.nodes.start, r.nodes.end],
            skin: [r.skin.start, r.skin.end],
        })
        .collect()
}
