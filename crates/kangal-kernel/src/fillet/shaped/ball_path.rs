// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way the centre of a ball of one radius goes while it rolls between
//! two faces (docs/design/fillet-options.md §6).

use super::super::fit::no_ball;
use super::super::general::{foot_beyond, GeneralError};
use super::face_face::Roller;
use super::stretches::Stretch;
use crate::brep::FaceId;
use crate::tol;
use glam::DVec3;

/// Most steps of the ball's path.
const STEPS: usize = 20_000;
/// The largest turn of the path in one step (cosine).
const TURN: f64 = 0.995;

/// The way of the ball's centre: points a short step apart.
#[derive(Default)]
pub(super) struct Path {
    pub points: Vec<DVec3>,
    /// The direction at each point.
    pub ways: Vec<DVec3>,
    pub along: Vec<f64>,
    pub closed: bool,
}

/// One way of the path: its places with their directions, the faces the ball
/// touches from each to the next, and whether it came round to the start.
#[derive(Default)]
struct Run {
    stands: Vec<(DVec3, DVec3)>,
    legs: Vec<[FaceId; 2]>,
    closed: bool,
}

impl Path {
    pub fn length(&self) -> f64 {
        self.along[self.along.len() - 1]
    }

    /// The point and direction at length `s`; straight on past the ends of
    /// an open path.
    pub fn at(&self, s: f64) -> (DVec3, DVec3) {
        let (l, n) = (self.length(), self.points.len());
        let s = if self.closed { s.rem_euclid(l) } else { s };
        if s <= 0.0 {
            return (self.points[0] + self.ways[0] * s, self.ways[0]);
        }
        if s >= l {
            return (
                self.points[n - 1] + self.ways[n - 1] * (s - l),
                self.ways[n - 1],
            );
        }
        let i = self.along.partition_point(|&a| a <= s).clamp(1, n - 1);
        let f = (s - self.along[i - 1]) / (self.along[i] - self.along[i - 1]);
        // Between two points as a cubic that leaves and reaches them in
        // their directions, so that the sections turn evenly.
        let h = self.along[i] - self.along[i - 1];
        let (p, q) = (self.points[i - 1], self.points[i]);
        let (d, e) = (self.ways[i - 1] * h, self.ways[i] * h);
        let (f2, f3) = (f * f, f * f * f);
        let x = p * (2.0 * f3 - 3.0 * f2 + 1.0)
            + d * (f3 - 2.0 * f2 + f)
            + q * (3.0 * f2 - 2.0 * f3)
            + e * (f3 - f2);
        let v = p * (6.0 * f2 - 6.0 * f)
            + d * (3.0 * f2 - 4.0 * f + 1.0)
            + q * (6.0 * f - 6.0 * f2)
            + e * (3.0 * f2 - 2.0 * f);
        (x, v.normalize_or(self.ways[i]))
    }
}

impl Roller<'_> {
    /// The centre's path from `c` both ways to where a contact leaves its
    /// face, or round to where it began, and the faces along it.
    pub(super) fn roll_along(&mut self, c: DVec3) -> Result<(Path, Vec<Stretch>), GeneralError> {
        let ahead = self.one_way(c, 1.0)?;
        let closed = ahead.closed;
        let (mut all, mut legs) = (ahead.stands, ahead.legs);
        if !closed {
            let mut back = self.one_way(c, -1.0)?;
            back.stands.remove(0);
            back.stands.reverse();
            back.stands.append(&mut all);
            back.legs.reverse();
            back.legs.append(&mut legs);
            (all, legs) = (back.stands, back.legs);
        }
        let mut along = vec![0.0];
        for w in all.windows(2) {
            // An arc between two directions is a little longer than its
            // chord.
            let chord = w[0].0.distance(w[1].0);
            let turn = w[0].1.angle_between(w[1].1);
            let half = 0.5 * turn;
            let arc = if half > 1e-6 {
                chord * half / half.sin()
            } else {
                chord
            };
            along.push(along[along.len() - 1] + arc);
        }
        let mut stretches: Vec<Stretch> = Vec::new();
        for (&from, &faces) in along.iter().zip(&legs) {
            if stretches.last().is_none_or(|x| x.faces != faces) {
                stretches.push(Stretch { from, faces });
            }
        }
        let path = Path {
            points: all.iter().map(|x| x.0).collect(),
            ways: all.iter().map(|x| x.1).collect(),
            along,
            closed,
        };
        Ok((path, stretches))
    }

    /// The path from `c` onward (`sign` 1) or back, the directions always
    /// along it. Where a contact goes over an edge smoothly the path has a
    /// place, and the ball goes on with the face beyond.
    fn one_way(&mut self, c: DVec3, sign: f64) -> Result<Run, GeneralError> {
        let r = self.spec.radius;
        let start = self.faces;
        let mut faces = start;
        let [pa, pb] = faces.map(|f| foot_beyond(&self.solid.faces[f], c).0);
        let first = self.way(faces, c, pa, pb).ok_or_else(no_ball)?;
        let longest = 0.25 * r;
        let mut run = Run {
            stands: vec![(c, first)],
            ..Run::default()
        };
        let (mut x, mut d, mut h) = (c, first, longest);
        // The face just left, until the ball has got on.
        let mut left = None;
        while run.stands.len() < STEPS {
            let stand = |faces: [FaceId; 2], h: f64| {
                let o = x + d * (sign * h);
                let (c, pa, pb) = self.ball(faces, r, self.sign, [o, d])?;
                Some((c, self.way(faces, c, pa, pb)?, [pa, pb]))
            };
            let next =
                stand(faces, h).filter(|n| n.1.dot(d) >= TURN && (n.0 - x).dot(d) * sign > 0.0);
            let Some((y, e, on)) = next else {
                h *= 0.5;
                // At the end of a free-form face its foot stays behind and
                // the ball touches it no longer.
                if self.open && h < tol::LINEAR {
                    // Or it goes on with the next face.
                    let Some((side, onto)) = self.carried_over(faces, x, left) else {
                        return Ok(run);
                    };
                    left = Some(faces[side]);
                    self.know(onto)?;
                    faces[side] = onto;
                    h = longest;
                    continue;
                }
                if !self.open && h < 1e-4 * longest {
                    return Err(GeneralError::Unsupported("the ball does not get along between the two faces (it is too large for a bend of one of them)"));
                }
                continue;
            };
            let contact = |side: usize, h: f64| Some(stand(faces, h)?.2[side]);
            let over = self
                .goes_over(faces, &contact, [0.0, h])
                .filter(|o| o.at > tol::LINEAR || left != Some(o.onto));
            // Round: the start lies between the last place and this one, or
            // the edge that comes before it.
            let to = c - x;
            let by = over.as_ref().map_or(y.distance(x), |o| o.at);
            if faces == start
                && run.stands.len() > 3
                && d.dot(first) > 0.9
                && to.dot(d) * sign > 0.0
                && to.length() <= by * 1.01
            {
                if to.length() < 0.1 * h && run.legs.last() == Some(&faces) {
                    run.stands.pop();
                    run.legs.pop();
                }
                run.stands.push((c, first));
                run.legs.push(faces);
                run.closed = true;
                return Ok(run);
            }
            if let Some(over) = over {
                if over.at > tol::LINEAR {
                    let (y, e, _) = stand(faces, over.at).ok_or_else(no_ball)?;
                    run.stands.push((y, e));
                    run.legs.push(faces);
                    (x, d) = (y, e);
                }
                left = Some(faces[over.side]);
                self.know(over.onto)?;
                faces[over.side] = over.onto;
                h = longest;
                continue;
            }
            let on = self.on(faces[0], on[0]) || self.on(faces[1], on[1]);
            run.stands.push((y, e));
            run.legs.push(faces);
            if !on {
                return Ok(run);
            }
            left = None;
            (x, d) = (y, e);
            h = (1.5 * h).min(longest);
        }
        Err(GeneralError::Unsupported(
            "the ball's path between the two faces does not end",
        ))
    }
}
