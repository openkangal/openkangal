// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ends of bars that are let go against what they are joined to or held by: hinges,
//! ball joints, slides, and joints that give way (docs/design/frame-case.md, "End
//! hinges").
//!
//! The end of the bar keeps its own point; what joins and holds the end uses a second
//! one at the same place, and [`Hinge`] ties the one to the other.

use super::build::named;
use super::joints::Groups;
use super::BarPart;
use crate::AnalysisError;
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_shell::{Hinge, Let, Model, Place, Rail, TURN_X};

/// Directions whose cosine is less are square to each other.
const SQUARE: f64 = 1e-6;

/// In which ways an end is let go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LetGo {
    /// It turns about this direction.
    About(DVec3),
    /// It bends freely both ways, and passes torque.
    Bends,
    /// It turns every way.
    Ball,
    /// It slides along the bar.
    Slides,
}

/// What lets ends of a bar go.
#[derive(Clone, Debug, PartialEq)]
pub struct EndHinge {
    /// What it is called in messages.
    pub name: String,
    /// Of the ends.
    pub faces: Vec<FaceId>,
    pub lets: LetGo,
    /// N·mm to turn by 1 radian, or N to slide by 1 mm; 0: nothing.
    pub stiffness: f64,
}

impl EndHinge {
    /// `along`: the way of the bar at its end.
    fn ways(&self, along: DVec3) -> Result<Vec<Let>, AnalysisError> {
        if !(self.stiffness >= 0.0 && self.stiffness.is_finite()) {
            return Err(AnalysisError::BadInput("the stiffness of an end hinge"));
        }
        let one = along.any_orthonormal_vector();
        let directions = match self.lets {
            LetGo::About(d) => vec![d
                .try_normalize()
                .ok_or(AnalysisError::BadInput("the direction of an end hinge"))?],
            LetGo::Bends => vec![one, along.cross(one)],
            LetGo::Ball => DVec3::AXES.to_vec(),
            LetGo::Slides => vec![along],
        };
        let one = |along| Let {
            turn: self.lets != LetGo::Slides,
            along,
            stiffness: self.stiffness,
        };
        Ok(directions.into_iter().map(one).collect())
    }
}

/// An end that is let go.
pub(super) struct Loose {
    pub bar: usize,
    pub end: usize,
    /// The point that is joined and held in place of the end.
    pub point: u32,
    /// Its hinge in the model.
    hinge: usize,
    name: String,
}

/// What of the direction `v` is square to all of `span`, as a direction; none when
/// hardly anything is.
fn beyond(span: &[DVec3], v: DVec3) -> Option<DVec3> {
    let rest = span.iter().fold(v, |v, s| v - *s * v.dot(*s));
    (rest.length() > 1e-4).then(|| rest.normalize())
}

/// Lets the ends of bar `n` go. `ends`: their points in the model, and the way of the bar
/// there.
pub(super) fn let_go(
    model: &mut Model,
    part: &BarPart,
    n: usize,
    ends: [(u32, DVec3); 2],
    out: &mut Vec<Loose>,
) -> Result<(), AnalysisError> {
    for h in &part.hinges {
        let on_end = |f: &FaceId| part.shape.end_faces.iter().any(|e| e.contains(f));
        if !h.faces.iter().all(on_end) {
            return Err(named(
                part.name,
                format!(
                    "{} is on a side of the bar: pick the face of its end",
                    h.name
                ),
            ));
        }
    }
    for (end, (point, along)) in ends.into_iter().enumerate() {
        let is_here =
            |h: &&EndHinge| (h.faces.iter()).any(|f| part.shape.end_faces[end].contains(f));
        let own: Vec<&EndHinge> = part.hinges.iter().filter(is_here).collect();
        let Some(first) = own.first() else {
            continue;
        };
        let mut lets: Vec<Let> = Vec::new();
        for h in &own {
            for way in h.ways(along)? {
                let mut same = lets.iter().filter(|l| l.turn == way.turn);
                if same.any(|l| l.along.dot(way.along).abs() > SQUARE) {
                    return Err(named(
                        part.name,
                        format!(
                            "{} lets an end go in a way that is let go there already",
                            h.name
                        ),
                    ));
                }
                lets.push(way);
            }
        }
        let on = model.points.len() as u32;
        let at = model.points[point as usize];
        model.points.extend([at, at]);
        out.push(Loose {
            bar: n,
            end,
            point: on,
            hinge: model.hinges.len(),
            name: first.name.clone(),
        });
        model.hinges.push(Hinge {
            point,
            on,
            own: on + 1,
            lets,
        });
    }
    Ok(())
}

impl Loose {
    /// Can the bar turn about itself against what it is joined to?
    fn spins(&self, model: &Model, along: DVec3) -> bool {
        let free = model.hinges[self.hinge].lets.iter();
        let free = free.filter(|l| l.turn && l.stiffness == 0.0);
        let span: Vec<DVec3> = free.map(|l| l.along).collect();
        beyond(&span, along).is_none()
    }

    /// The turns of its point that the bar resists.
    fn resisted(&self, model: &Model) -> Vec<DVec3> {
        let free = model.hinges[self.hinge].lets.iter();
        let free = free.filter(|l| l.turn && l.stiffness == 0.0);
        let mut span: Vec<DVec3> = free.map(|l| l.along).collect();
        let first = span.len();
        for axis in DVec3::AXES {
            if let Some(rest) = beyond(&span, axis) {
                span.push(rest);
            }
        }
        span.split_off(first)
    }
}

/// Refuses bars that would turn about themselves. `ways`: of every bar at both ends;
/// `joined`: is it held between its ends?
pub(super) fn refuse_spinning(
    model: &Model,
    parts: &[BarPart],
    loose: &[Loose],
    ways: &[[DVec3; 2]],
    joined: &[bool],
) -> Result<(), AnalysisError> {
    for (n, part) in parts.iter().enumerate() {
        let own = loose.iter().filter(|l| l.bar == n);
        let free = own.filter(|l| l.spins(model, ways[n][l.end])).count();
        if free == 2 && !joined[n] {
            return Err(named(
                part.name,
                "both its ends let it turn about its own line: let one of them bend only",
            ));
        }
    }
    Ok(())
}

/// Where every bar at a joint lets a turn go, nothing resists the turn of the joint
/// itself, which means nothing: it is held.
pub(super) fn settle(
    model: &mut Model,
    groups: &Groups,
    loose: &[Loose],
) -> Result<(), AnalysisError> {
    let mut done = Vec::new();
    for l in loose {
        let first = groups.first(l.point);
        if done.contains(&first) {
            continue;
        }
        done.push(first);
        let own: Vec<u32> = (0..model.points.len() as u32)
            .filter(|p| groups.first(*p) == first)
            .collect();
        let on_spring = |p: &u32| model.springs.iter().any(|s| s.of.iter().any(|o| o.0 == *p));
        let is_held = groups.held[first as usize];
        let springs = own.iter().any(on_spring);
        if own.len() == 1 && !is_held && !springs {
            return Err(AnalysisError::Condition(format!(
                "{} is on an end that is neither joined nor held: there it lets nothing go",
                l.name
            )));
        }
        let at = model.points[first as usize];
        let apart = |p: &u32| model.points[*p as usize].distance(at) > 1e-6;
        // Bars that pull beside the joint turn it.
        if springs || own.iter().any(apart) {
            continue;
        }
        let mut span: Vec<DVec3> = Vec::new();
        let mut add = |v: DVec3| {
            if let Some(rest) = beyond(&span, v) {
                span.push(rest);
            }
        };
        for p in &own {
            match loose.iter().find(|l| l.point == *p) {
                Some(l) => l.resisted(model).into_iter().for_each(&mut add),
                None => DVec3::AXES.into_iter().for_each(&mut add),
            }
        }
        let place = Place::Point(first);
        for h in model.holds.iter().filter(|h| h.place == place) {
            if h.unknown >= TURN_X {
                add(DVec3::AXES[h.unknown - TURN_X]);
            }
        }
        let held = model.rails.iter().filter(|r| r.turn && r.place == place);
        held.for_each(|r| add(r.direction));
        let mut rails = Vec::new();
        for axis in DVec3::AXES {
            if let Some(direction) = beyond(&span, axis) {
                span.push(direction);
                rails.push(Rail {
                    place,
                    turn: true,
                    direction,
                    value: 0.0,
                });
            }
        }
        model.rails.extend(rails);
    }
    Ok(())
}
