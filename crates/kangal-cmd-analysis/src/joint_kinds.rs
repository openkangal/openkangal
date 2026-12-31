// SPDX-License-Identifier: AGPL-3.0-or-later
//! A connection of the document as joints of the engine
//! (docs/design/analysis-bodies.md, "Welds and connectors in the window"):
//! most are one joint, a weld is one for each line it runs along, and a
//! damper is none: it goes with the shaking.

use crate::analysis::{
    self, Analysis, Behaviour, Connection, MotionValues, Start, Study, WeldValues,
};
use crate::analysis_bodies::{material_of_body, Joining, Taking};
use crate::analysis_bolts::{axis_of_bolt, bearing_of, diameter_of, material_of_bolt};
use crate::analysis_case::MM;
use crate::analysis_source::Source;
use crate::analysis_state::edge_of;
use crate::analysis_structure::{body_faces, condition, elastic};
use crate::analysis_symbols::{axis_of, weighted_middle};
use crate::build::Shape;
use crate::welds::lines::{welds, SideOf};
use glam::DVec3;
use kangal_analysis::structure::{
    BodyFace, Bolt, Connector, Damper, FaceJoint, Glue, Joint, JointKind, Motion, Spring, StartGap,
    Strut, Weld,
};
use kangal_analysis::AnalysisError;

/// The joints of the engine for `j`, a connection between bodies of `on`.
pub(crate) fn joints(
    a: &Analysis,
    study: &Study,
    source: &Source,
    on: &[Taking],
    j: &Joining,
) -> Result<Vec<Joint>, AnalysisError> {
    let c = j.connection;
    let ends = || [&j.sides[0], &j.sides[1]].map(|s| body_faces(s));
    let faces = |behaviour| {
        let [first, second] = ends();
        JointKind::Faces {
            first,
            second,
            behaviour,
            start: match c.start {
                Start::Closed => StartGap::Closed,
                Start::AsDrawn => StartGap::AsDrawn,
                Start::Gap(g) => StartGap::Set(g),
            },
            // 0: in proportion to the elements, as when absent.
            reach: c.reach.filter(|r| *r > 0.0),
        }
    };
    let kind = match c.behaviour {
        Behaviour::Bonded => faces(FaceJoint::Bonded),
        Behaviour::Sliding => faces(FaceJoint::Sliding),
        Behaviour::Touching => faces(FaceJoint::Touching),
        Behaviour::Friction(mu) => faces(match c.most_friction {
            Some(most) if mu > 0.0 => FaceJoint::FrictionUpTo(mu, most),
            _ => FaceJoint::Friction(mu),
        }),
        Behaviour::Rough => faces(FaceJoint::Rough),
        Behaviour::Glued(g) => faces(FaceJoint::Glued(Glue {
            toughness: g.toughness,
            mix: g.mix,
            friction: g.friction,
            ..Glue::layer(g.young, g.poisson, g.thickness, g.strength)
        })),
        Behaviour::Bolt(values) => {
            let lacks = |what: &str| condition(format!("{} has no {what}", c.name));
            let axis = axis_of_bolt(a, c, source).ok_or_else(|| lacks("axis"))?;
            let own = material_of_bolt(a, study, source, c).ok_or_else(|| lacks("material"))?;
            let size = diameter_of(c).zip(bearing_of(c));
            let (diameter, bearing) = size.ok_or_else(|| lacks("diameter"))?;
            JointKind::Bolt(Bolt {
                ends: ends(),
                axis,
                diameter,
                bearing,
                material: elastic(&own),
                preload: values.preload,
            })
        }
        Behaviour::Spring(s) => JointKind::Spring(Spring {
            ends: ends(),
            stiffness: s.stiffness.into(),
            turning: DVec3::from(s.turning) * MM,
        }),
        Behaviour::Weld(values) => return weld(a, study, source, on, j, values),
        Behaviour::Joint(values) => JointKind::Connector(connector(on, j, &values, ends())?),
        Behaviour::Strut(s) if s.stiffness == 0.0 => return Ok(Vec::new()),
        Behaviour::Strut(s) => JointKind::Strut(Strut {
            ends: ends(),
            stiffness: s.stiffness,
            tension: s.tension,
        }),
    };
    Ok(vec![Joint {
        name: c.name.clone(),
        kind,
    }])
}

/// The damper of `j`, along the line between its ends.
pub(crate) fn damper(j: &Joining) -> Option<Damper> {
    let Behaviour::Strut(s) = j.connection.behaviour else {
        return None;
    };
    (s.damping > 0.0).then(|| Damper {
        name: j.connection.name.clone(),
        ends: [&j.sides[0], &j.sides[1]].map(|s| body_faces(s)),
        axis: None,
        coefficient: s.damping,
    })
}

/// One body with the faces chosen on it, for each side of `j`.
pub(crate) fn sides_of<'a>(
    on: &[Taking<'a>],
    j: &Joining,
) -> Result<([usize; 2], [SideOf<'a>; 2]), AnalysisError> {
    let of = |side: &Vec<(usize, usize)>| {
        let body = side.first().map(|f| f.0);
        let body = body.filter(|b| side.iter().all(|f| f.0 == *b));
        let body = body.ok_or_else(|| {
            let name = &j.connection.name;
            condition(format!("{name}: each side must be faces of one body"))
        })?;
        let faces = side.iter().map(|f| f.1).collect();
        let shape = on[body].solid;
        Ok::<_, AnalysisError>((
            body,
            SideOf {
                solid: &shape.solid,
                mesh: &shape.mesh,
                faces,
            },
        ))
    };
    let [(a, first), (b, second)] = [of(&j.sides[0])?, of(&j.sides[1])?];
    Ok(([a, b], [first, second]))
}

/// The edges chosen for the line of weld `c`, each with the side of `bodies`
/// it is on.
pub(crate) fn line_given(
    on: &[Taking],
    bodies: [usize; 2],
    c: &Connection,
) -> Result<Vec<(usize, usize)>, AnalysisError> {
    let of = |edge| {
        let on_side = (0..2).find_map(|side| Some((side, edge_of(on[bodies[side]].solid, edge)?)));
        on_side.ok_or_else(|| {
            condition(format!(
                "{}: an edge of its line is on neither of its sides",
                c.name
            ))
        })
    };
    c.line.iter().map(of).collect()
}

fn weld(
    a: &Analysis,
    study: &Study,
    source: &Source,
    on: &[Taking],
    j: &Joining,
    values: WeldValues,
) -> Result<Vec<Joint>, AnalysisError> {
    let c = j.connection;
    let said = |why: &str| condition(format!("{}: {why}", c.name));
    let (bodies, sides) = sides_of(on, j)?;
    let given = line_given(on, bodies, c)?;
    let own = material_of_body(a, study, source, on[bodies[0]].entry)
        .ok_or_else(|| said("its first side has no material"))?;
    // Of a weld of the product the size is that one's.
    let form = match values.seam {
        None => values.form,
        Some(n) => source.weld_form(n).ok_or_else(|| {
            said(&format!("the product has no weld {n} that runs all along its line; give another number, or 0 and the size"))
        })?,
    };
    let lines = welds(form, &sides, &given).map_err(said)?;
    let several = lines.len() > 1;
    let of = |(i, line): (usize, crate::welds::lines::Line)| {
        let ends = [0, 1].map(|side| {
            let body = bodies[side];
            let faces = line.ends[side].iter();
            faces.map(|face| BodyFace { body, face: *face }).collect()
        });
        Joint {
            name: match several {
                true => format!("{}, line {}", c.name, i + 1),
                false => c.name.clone(),
            },
            kind: JointKind::Weld(Weld {
                ends,
                shape: line.shape,
                material: elastic(&own),
            }),
        }
    };
    Ok(lines.into_iter().enumerate().map(of).collect())
}

/// The first round face of the sides: a point of its axis and its direction.
fn round_axis(on: &[Taking], j: &Joining) -> Option<(DVec3, DVec3)> {
    let faces = j.sides.iter().flatten();
    faces
        .copied()
        .find_map(|(body, face)| axis_of(on[body].solid, face))
}

/// The place on `axis`, a point and a direction, beside the middle of `faces`:
/// a part of a round face has its own middle off the axis it turns about.
pub(crate) fn beside_middle<'s>(
    (point, along): (DVec3, DVec3),
    faces: impl Iterator<Item = (&'s Shape, usize)>,
) -> DVec3 {
    let parts = faces.map(|(solid, face)| weighted_middle(solid, &[face]));
    let (sum, area) = parts.fold((DVec3::ZERO, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
    let middle = if area > 0.0 { sum / area } else { point };
    point + along * (middle - point).dot(along)
}

fn connector(
    on: &[Taking],
    j: &Joining,
    values: &MotionValues,
    ends: [Vec<BodyFace>; 2],
) -> Result<Connector, AnalysisError> {
    let round = round_axis(on, j);
    // A joint that turns every way needs no axis.
    let any = values.kind() == BALL;
    let axis = values.axis.map(DVec3::from);
    let axis = axis.or(round.map(|r| r.1)).or(any.then_some(DVec3::X));
    let axis = axis.ok_or_else(|| {
        let name = &j.connection.name;
        condition(format!(
            "{name} has no axis: choose a round face or give its direction"
        ))
    })?;
    let faces = || j.sides.iter().flatten();
    let at = round.map(|axis| beside_middle(axis, faces().map(|&(b, face)| (on[b].solid, face))));
    let mut motions = [Motion::Free; 6];
    for (k, (to, from)) in motions.iter_mut().zip(values.motions).enumerate() {
        // About an axis the document has N·m, the engine N·mm.
        let turning = if k < 3 { 1.0 } else { MM };
        *to = match from {
            analysis::Motion::Free => Motion::Free,
            analysis::Motion::Held => Motion::Held,
            analysis::Motion::Driven(by) => Motion::Driven(by),
            analysis::Motion::Elastic(k) => Motion::Elastic(k * turning),
        };
    }
    Ok(Connector {
        ends,
        at,
        axis,
        // So that its second direction is known: as near to X as it can.
        side: Some(match axis.normalize_or_zero().x.abs() > 0.9 {
            true => DVec3::Y,
            false => DVec3::X,
        }),
        motions,
        rigid: false,
        within: None,
    })
}

/// The row of a ball joint in [`MotionValues::KEYS`].
const BALL: usize = 1;
