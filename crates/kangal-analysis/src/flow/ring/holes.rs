// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of single holes gas comes out of, as a film on a blade: where they are on the wall, and
//! what a builder asks of them (docs/design/blade-passage.md, "Rows of holes").

use super::super::PER_MM;
use super::case::{Blown, RingBlow};
use super::Passage;
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{Bound, Fed, Jet, JetSeen, Place, Walls};
use std::f64::consts::PI;

/// Holes in a straight row over the faces of a [`RingBlow`], on every blade the same. Places
/// are parts of the face from 0 to 1: along the axis the way the fluid goes, and outwards.
#[derive(Clone, Debug, PartialEq)]
pub struct Holes {
    pub name: String,
    pub first: [f64; 2],
    pub last: [f64; 2],
    /// On one blade.
    pub count: u32,
    /// mm
    pub diameter: f64,
    /// Against the wall, rad.
    pub angle: f64,
    /// The jets go along the wall the way the fluid goes, turned by this, rad.
    pub turn: f64,
}

/// What a row of holes came to.
#[derive(Clone, Debug, PartialEq)]
pub struct HolesSeen {
    pub name: String,
    /// On all blades, and their mass flow, kg/s.
    pub count: u32,
    pub mass: f64,
    /// Density times speed over that of the gas beside, in the mean, and density times the
    /// square of the speed, at the hole where it is most.
    pub blowing: f64,
    pub push: f64,
    /// The area of the holes over the length of the row, mm; 0 for a single hole.
    pub slot: f64,
    /// The edge of a cell over the diameter.
    pub cells: f64,
    /// So many of the row would need more than the speed of sound, or let nothing through.
    pub choked: u32,
    pub shut: u32,
}

/// Rounds in which a place on a wall is found.
const LOOKED: usize = 40;
/// Where less of the way of the fluid lies along the wall than this, the wall faces it and the
/// jets lean outwards.
const FACES: f64 = 0.2;

fn refused(why: String) -> AnalysisError {
    AnalysisError::Condition(why)
}

impl Holes {
    pub(super) fn is_sound(&self) -> bool {
        let ends = self.first.iter().chain(&self.last);
        let inside = ends.into_iter().all(|v| (0.0..=1.0).contains(v));
        inside
            && (1..=500).contains(&self.count)
            && self.diameter > 0.0
            && self.diameter.is_finite()
            && self.angle > 0.05
            && self.angle <= 0.5 * PI + 1e-9
            && self.turn.is_finite()
    }

    /// The parts of the face the hole `k` is at.
    fn part(&self, k: u32) -> [f64; 2] {
        let t = match self.count {
            1 => 0.5,
            n => f64::from(k) / f64::from(n - 1),
        };
        [0, 1].map(|i| self.first[i] + (self.last[i] - self.first[i]) * t)
    }
}

impl Passage<'_> {
    /// The jets of all rows of holes in this passage, those of a row together. A row of blades
    /// may have none of a face.
    pub(super) fn jets(&self) -> Result<Vec<Jet>, AnalysisError> {
        let mut out = Vec::new();
        for (b, holes) in self.rows_of_holes() {
            let places = self.places(&b.faces);
            let mesh = &self.region.mesh;
            let own: Vec<&Bound> = (mesh.bounds.iter())
                .filter(|x| places.contains(&x.place))
                .collect();
            if own.is_empty() {
                continue;
            }
            let mut ends = [[f64::INFINITY, f64::NEG_INFINITY]; 2];
            for x in &own {
                for (e, v) in ends.iter_mut().zip(self.way.flat(mesh.bound_centre(x))) {
                    *e = [e[0].min(v), e[1].max(v)];
                }
            }
            let fed = match b.amount {
                Blown::Mass(m) => {
                    let all = f64::from(self.case.blades) * f64::from(holes.count);
                    Fed::Mass(m / all)
                }
                Blown::From { pressure, part } => Fed::From { pressure, part },
                Blown::Speed(_) => {
                    return Err(refused(format!(
                        "{}: holes are told how much passes them or the pressure behind them",
                        holes.name
                    )))
                }
            };
            for k in 0..holes.count {
                let part = holes.part(k);
                let goal = [0, 1].map(|i| ends[i][0] + (ends[i][1] - ends[i][0]) * part[i]);
                let (place, at, up) = self.on_wall(&own, goal, &holes.name)?;
                out.push(Jet {
                    place,
                    at,
                    up,
                    along: self.leans(at, up, holes.turn),
                    diameter: holes.diameter * PER_MM,
                    angle: holes.angle,
                    fed,
                    temperature: b.temperature,
                    turns: self.turns(place).then(|| self.turning()),
                });
            }
        }
        Ok(out)
    }

    fn rows_of_holes(&self) -> impl Iterator<Item = (&RingBlow, &Holes)> {
        let all = self.case.pressed.iter().flat_map(|p| &p.blows);
        all.filter_map(|b| Some((b, b.holes.as_ref()?)))
    }

    /// The place of the wall `own` is of that stands `goal` along the axis and away from it,
    /// and the direction out of the material there.
    fn on_wall(
        &self,
        own: &[&Bound],
        goal: [f64; 2],
        name: &str,
    ) -> Result<(Place, DVec3, DVec3), AnalysisError> {
        let mesh = &self.region.mesh;
        let off = |p: DVec3| {
            let [q, r] = self.way.flat(p);
            (q - goal[0]).hypot(r - goal[1])
        };
        let far = |x: &&&Bound| off(mesh.bound_centre(x));
        let Some(best) = own.iter().min_by(|a, b| far(a).total_cmp(&far(b))) else {
            return Err(AnalysisError::BadInput("the faces of the holes"));
        };
        let size = best.area.length().sqrt();
        let up = -best.area.normalize_or_zero();
        let other = own.iter().any(|x| {
            far(&x) < far(&best) + 0.5 * size && x.area.normalize_or_zero().dot(-up) < -0.5
        });
        if other {
            return Err(refused(format!(
                "{name}: the faces lie on both sides of the blade there: give each side its own \
                 row, or move the row away from the edge"
            )));
        }
        // From the nearest piece in turns to the place asked for and back to the wall.
        let lift = 0.25 * size;
        let mut p = mesh.bound_centre(best);
        let mut near = self.walls.nearest(p + up * lift);
        for _ in 0..LOOKED {
            let [q, r] = self.way.flat(near.point);
            let on_axis = self.way.through + self.way.on * q;
            let out = (near.point - on_axis).normalize_or(self.way.zero);
            let step = self.way.on * (goal[0] - q) + out * (goal[1] - r);
            if step.length() < 1e-6 * size {
                break;
            }
            p = near.point + step;
            let next = self.walls.nearest(p + up * lift);
            // Over an edge the wall is another one.
            if Place::Wall(next.face) != best.place {
                break;
            }
            near = next;
        }
        let above = near.point + up * lift;
        let near = self.walls.nearest(above);
        let out = (above - near.point).normalize_or(up);
        Ok((
            best.place,
            near.point,
            if out.dot(up) > 0.0 { out } else { up },
        ))
    }

    /// The way along the wall jets go: that of the fluid, turned.
    fn leans(&self, at: DVec3, up: DVec3, turn: f64) -> DVec3 {
        let flat = |v: DVec3| v - up * v.dot(up);
        let mut along = flat(self.way.on);
        if along.length() < FACES {
            let [q, _] = self.way.flat(at);
            along = flat(at - (self.way.through + self.way.on * q));
        }
        let along = along.normalize_or(up.any_orthonormal_vector());
        (along * turn.cos() + up.cross(along) * turn.sin()).normalize_or(along)
    }

    /// `seen`: of the jets in the order of [`Passage::jets`].
    pub(super) fn holes_seen(&self, seen: &[JetSeen]) -> Vec<HolesSeen> {
        let mut out = Vec::new();
        let mut from = 0;
        for (b, holes) in self.rows_of_holes() {
            let places = self.places(&b.faces);
            // A row none of whose faces are here has no jets.
            let here = seen.get(from).is_some_and(|j| places.contains(&j.place));
            let Some(own) = here
                .then(|| seen.get(from..from + holes.count as usize))
                .flatten()
            else {
                continue;
            };
            from += own.len();
            let blades = f64::from(self.case.blades);
            let open: Vec<&JetSeen> = own.iter().filter(|j| j.mass > 0.0).collect();
            let count = open.len().max(1) as f64;
            let long = (own.iter().zip(&own[1..]))
                .map(|(a, b)| a.at.distance(b.at))
                .sum::<f64>();
            let hole = 0.25 * PI * holes.diameter * holes.diameter;
            out.push(HolesSeen {
                name: holes.name.clone(),
                count: self.case.blades * holes.count,
                mass: blades * own.iter().map(|j| j.mass).sum::<f64>(),
                blowing: open.iter().map(|j| j.blowing()).sum::<f64>() / count,
                push: (open.iter().map(|j| j.push())).fold(0.0, kangal_field::larger),
                // From middle to middle there is one hole less than in the row.
                slot: if long > 0.0 {
                    hole * (own.len() - 1) as f64 / (long / PER_MM)
                } else {
                    0.0
                },
                cells: own.iter().map(|j| j.cells).sum::<f64>() / own.len().max(1) as f64,
                choked: own.iter().filter(|j| j.choked).count() as u32,
                shut: (own.len() - open.len()) as u32,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_goes_from_its_first_hole_to_its_last() {
        let row = Holes {
            name: "Blowing Wall.1".into(),
            first: [0.2, 0.1],
            last: [0.4, 0.9],
            count: 5,
            diameter: 0.5,
            angle: 0.5,
            turn: 0.0,
        };
        assert!(row.is_sound());
        assert_eq!(row.part(0), [0.2, 0.1]);
        let middle = row.part(2);
        assert!((middle[0] - 0.3).abs() < 1e-12 && (middle[1] - 0.5).abs() < 1e-12);
        let one = Holes {
            count: 1,
            ..row.clone()
        };
        assert!((one.part(0)[1] - 0.5).abs() < 1e-12);
        assert!(!Holes { angle: 0.0, ..row }.is_sound());
    }
}
