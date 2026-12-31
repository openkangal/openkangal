// SPDX-License-Identifier: AGPL-3.0-or-later
//! The line of a bar cut into beams, and which of its points a place on a face
//! moves with.

use super::shape::{foot, BarShape};
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_shell::{Load as Own, Place};

/// Beams of a bar when nothing joins it on its way.
const PIECES: usize = 16;
/// A joint nearer to an even place than this part of a piece takes it over.
const TAKES: f64 = 0.35;
/// Beams of a bar at most.
const MOST: f64 = 800.0;
/// Joints that are nearer than this part of the length are one.
const SAME: f64 = 1e-5;
/// A face is cut finer than this part of the length.
const SPOT: f64 = 1.0 / 64.0;

/// The points of a bar in the model.
pub(super) struct Line {
    points: Vec<DVec3>,
    length: f64,
    /// The first point in the model.
    pub first: u32,
    /// Where they are, 0 to 1.
    pub at: Vec<f64>,
    /// The piece of the shape's line each beam lies on.
    pub pieces: Vec<usize>,
}

/// A small piece of a face.
pub(super) struct Spot {
    pub at: DVec3,
    pub area: f64,
    /// Out of the material.
    pub normal: DVec3,
}

/// The places between the beams of a bar nothing joins on its way.
fn even_places(shape: &BarShape) -> Vec<f64> {
    match shape.is_even() {
        true => (0..=PIECES).map(|k| k as f64 / PIECES as f64).collect(),
        false => shape.parts(),
    }
}

impl Line {
    /// `joints`: places something is joined at, 0 to 1.
    pub fn new(shape: &BarShape, first: u32, joints: &[f64]) -> Line {
        Line::cut(shape, first, joints, even_places(shape))
    }

    /// Beams no longer than `finest`, mm: a bar in the ground.
    pub fn fine(shape: &BarShape, first: u32, joints: &[f64], finest: f64) -> Line {
        let step = (finest / shape.length()).max(1.0 / MOST);
        let mut at = vec![0.0];
        for ends in even_places(shape).windows(2) {
            let count = ((ends[1] - ends[0]) / step).ceil().max(1.0) as usize;
            let inside = (1..count).map(|k| k as f64 / count as f64);
            at.extend(inside.map(|s| ends[0] + s * (ends[1] - ends[0])));
            at.push(ends[1]);
        }
        Line::cut(shape, first, joints, at)
    }

    /// A rope, which is one piece from joint to joint.
    pub fn rope(shape: &BarShape, first: u32, joints: &[f64]) -> Line {
        Line::cut(shape, first, joints, vec![0.0, 1.0])
    }

    fn cut(shape: &BarShape, first: u32, joints: &[f64], mut at: Vec<f64>) -> Line {
        let parts = shape.parts();
        let mut own: Vec<f64> = joints
            .iter()
            .copied()
            .filter(|t| *t > SAME && *t < 1.0 - SAME)
            .collect();
        own.sort_by(f64::total_cmp);
        own.dedup_by(|a, b| (*a - *b).abs() < SAME);
        // A bend of a pipe begins and ends where it does.
        let corners = shape.corners();
        own.retain(|t| !corners.iter().any(|c| (c - t).abs() < SAME));
        let stays = |k: usize| {
            let t = at[k];
            if k == 0 || k + 1 == at.len() || corners.contains(&t) {
                return true;
            }
            let takes = TAKES * (t - at[k - 1]).min(at[k + 1] - t);
            !own.iter().any(|j| (j - t).abs() < takes)
        };
        at = (0..at.len()).filter(|k| stays(*k)).map(|k| at[k]).collect();
        at.extend(&own);
        at.sort_by(f64::total_cmp);
        let piece = |ends: &[f64]| {
            let middle = 0.5 * (ends[0] + ends[1]);
            parts
                .partition_point(|p| *p <= middle)
                .clamp(1, parts.len() - 1)
                - 1
        };
        Line {
            points: at.iter().map(|t| shape.at(*t)).collect(),
            length: shape.length(),
            first,
            pieces: at.windows(2).map(piece).collect(),
            at,
        }
    }

    pub fn points(&self) -> impl Iterator<Item = DVec3> + '_ {
        self.points.iter().copied()
    }

    pub fn beams(&self) -> usize {
        self.at.len() - 1
    }

    /// The point of the model nearest to a part `t` of the length.
    pub fn nearest(&self, t: f64) -> u32 {
        let own = self.at.iter().enumerate();
        let best = own.min_by(|a, b| (a.1 - t).abs().total_cmp(&(b.1 - t).abs()));
        self.first + best.map_or(0, |b| b.0 as u32)
    }

    /// The two points `x` lies between, with their shares, and the way from the
    /// line to it.
    pub fn between(&self, x: DVec3) -> ([(u32, f64); 2], DVec3) {
        let foot = foot(&self.points, &self.at, x);
        let t = foot.t;
        let after = self.at.partition_point(|a| *a <= t).clamp(1, self.beams());
        let (a, b) = (self.at[after - 1], self.at[after]);
        let share = (t - a) / (b - a);
        let first = self.first + after as u32 - 1;
        ([(first, 1.0 - share), (first + 1, share)], x - foot.at)
    }

    /// A force and a moment at `x` on the points beside it.
    pub fn push(&self, x: DVec3, force: DVec3, moment: DVec3, out: &mut Vec<Own>) {
        let (points, arm) = self.between(x);
        let moment = moment + arm.cross(force);
        for (point, share) in points.into_iter().filter(|p| p.1 > 0.0) {
            out.push(Own::Force {
                place: Place::Point(point),
                force: force * share,
                moment: moment * share,
            });
        }
    }

    /// `faces` of the bar in small pieces.
    pub fn spots(&self, shape: &BarShape, faces: &[FaceId]) -> Vec<Spot> {
        let mut out = Vec::new();
        let own = shape.skin.tris.iter();
        for t in own.filter(|t| faces.contains(&(t.face as usize))) {
            let [a, b, c] = t.p;
            let across = (b - a).cross(c - a);
            let Some(normal) = across.try_normalize() else {
                continue;
            };
            let reach = match shape.is_even() {
                true => {
                    let along = self.points[1] - self.points[0];
                    let far = [a, b, c].map(|p| p.dot(along.normalize()));
                    far.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                        - far.iter().copied().fold(f64::INFINITY, f64::min)
                }
                false => a.distance(b).max(b.distance(c)).max(c.distance(a)),
            };
            let cuts = (reach / (SPOT * self.length)).ceil().clamp(4.0, 80.0) as usize;
            let area = 0.5 * across.length() / (cuts * cuts) as f64;
            let (e, f) = ((b - a) / cuts as f64, (c - a) / cuts as f64);
            for i in 0..cuts {
                for j in 0..cuts - i {
                    let corner = a + e * i as f64 + f * j as f64;
                    let mut add = |at: DVec3| out.push(Spot { at, area, normal });
                    add(corner + (e + f) / 3.0);
                    if i + j + 1 < cuts {
                        add(corner + (e + f) * (2.0 / 3.0));
                    }
                }
            }
        }
        out
    }
}
