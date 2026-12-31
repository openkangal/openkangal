// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stretches of a fillet between two faces: where a contact reaches an
//! edge its face goes on over smoothly, a wall into its rounded corner, the
//! ball goes on with the neighbour (docs/design/fillet-options.md §6).

use super::super::fit::no_ball;
use super::super::general::{foot, uses, GeneralError};
use super::super::profile::{bend, easing};
use super::face_face::Roller;
use crate::brep::{EdgeId, FaceId};
use crate::tol;
use glam::DVec3;

/// Steps over the length of a path when its faces are looked for.
const STEPS: usize = 256;
/// Two faces go on into each other over an edge when their normals differ by
/// less than this there.
const SMOOTH: f64 = 1e-6;
/// The same for the faces of a sheet, which may be joined less exactly.
const SMOOTH_SHEET: f64 = 1e-4;
/// Nearer than this to an edge a contact has come to it.
const AT_EDGE: f64 = 10.0 * tol::LINEAR;
/// Halvings that find a place on the way.
const HALVINGS: usize = 60;

/// A part of the path with the two faces the ball touches there; it reaches
/// to the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stretch {
    pub from: f64,
    pub faces: [FaceId; 2],
}

/// A place where a contact goes over an edge.
pub(super) struct Crossing {
    pub at: f64,
    pub side: usize,
    pub onto: FaceId,
}

impl Roller<'_> {
    /// The faces the ball touches at `s` of the path.
    pub(super) fn faces_at(&self, s: f64) -> [FaceId; 2] {
        let s = if self.is_closed() {
            s.rem_euclid(self.length())
        } else {
            s
        };
        let i = self.stretches.partition_point(|x| x.from <= s).max(1) - 1;
        self.stretches.get(i).map_or(self.faces, |x| x.faces)
    }

    /// Every face the ball touches on its way, with the two it was asked for.
    pub(super) fn touched(&self) -> Vec<FaceId> {
        let along = self.stretches.iter().flat_map(|x| x.faces);
        let mut out: Vec<FaceId> = self.faces.into_iter().chain(along).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The places strictly between `a` and `b` where the faces change.
    pub(super) fn changes(&self, a: f64, b: f64) -> Vec<f64> {
        let l = self.length();
        let inside = |x: f64| x > a + tol::LINEAR && x < b - tol::LINEAR;
        let mut out: Vec<f64> = self.breaks().map(|(at, ..)| at).collect();
        if self.is_closed() {
            out.extend(out.clone().iter().map(|x| x + l));
        }
        out.retain(|&x| inside(x));
        out.sort_by(f64::total_cmp);
        out
    }

    /// Where the faces change, with those before and after.
    pub(super) fn breaks(&self) -> impl Iterator<Item = (f64, [FaceId; 2], [FaceId; 2])> + '_ {
        let list = &self.stretches;
        let round = self.is_closed() && !list.is_empty();
        let first = round.then(|| (list[0].from, list[list.len() - 1].faces, list[0].faces));
        let inner = list.windows(2).map(|w| (w[1].from, w[0].faces, w[1].faces));
        first.into_iter().chain(inner).filter(|x| x.1 != x.2)
    }

    /// The first place between `inside`, where every contact is on its face
    /// of `faces`, and `outside` where one goes over an edge smoothly onto
    /// another face. `contact` gives the contact of a side at a place.
    pub(super) fn goes_over(
        &self,
        faces: [FaceId; 2],
        contact: &dyn Fn(usize, f64) -> Option<DVec3>,
        [inside, outside]: [f64; 2],
    ) -> Option<Crossing> {
        let one = |side: usize| {
            let f = faces[side];
            let on = |x: f64| contact(side, x).is_some_and(|p| self.on(f, p));
            if self.is_held(side) || on(outside) || !on(inside) {
                return None;
            }
            let near = halved(&on, inside, outside);
            let edge = self.nearest_edge(f, contact(side, near)?)?;
            let onto = self.smooth_neighbour(f, edge, contact(side, near)?)?;
            if onto == faces[1 - side] {
                return None;
            }
            let at = self.on_the_edge(f, edge, &|x| contact(side, x), [inside, outside])?;
            Some(Crossing { at, side, onto })
        };
        let far = |x: &Crossing| (x.at - inside).abs();
        [one(0), one(1)]
            .into_iter()
            .flatten()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// The edge of face `f` nearest to `p` that parts it from another face
    /// and that the ball is not held on.
    pub(super) fn nearest_edge(&self, f: FaceId, p: DVec3) -> Option<EdgeId> {
        let near = |e: EdgeId| {
            let edge = &self.solid.edges[e];
            let t = edge.curve.project_in(p, edge.t0, edge.t1);
            edge.eval(t).distance(p)
        };
        let held = self.held_edges();
        let around = self.solid.faces[f].loops.iter().flatten().map(|ce| ce.edge);
        around
            .filter(|e| !self.solid.edges[*e].seam && !held.contains(e))
            .min_by(|&a, &b| near(a).total_cmp(&near(b)))
    }

    /// The face `f` goes on into smoothly over `edge` at `p`.
    fn smooth_neighbour(&self, f: FaceId, edge: EdgeId, p: DVec3) -> Option<FaceId> {
        let g = self.solid.edge_faces(edge).into_iter().find(|&g| g != f)?;
        let [n, m] = [f, g].map(|f| foot(&self.solid.faces[f], p).1);
        let smooth = if self.open { SMOOTH_SHEET } else { SMOOTH };
        (n.dot(m) > 0.0 && n.cross(m).length() <= smooth).then_some(g)
    }

    /// The side whose face ends right where the ball about `c` touches it and
    /// the face it goes on into there, not the one just `left`. A free-form
    /// face is not carried on past its ends, so that its contact comes to the
    /// edge and no farther.
    pub(super) fn carried_over(
        &self,
        faces: [FaceId; 2],
        c: DVec3,
        left: Option<FaceId>,
    ) -> Option<(usize, FaceId)> {
        (0..2).find_map(|side| {
            let f = faces[side];
            let p = foot(&self.solid.faces[f], c).0;
            let edge = self.nearest_edge(f, p)?;
            let e = &self.solid.edges[edge];
            if e.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p) > AT_EDGE {
                return None;
            }
            let onto = self.smooth_neighbour(f, edge, p)?;
            (onto != faces[1 - side] && Some(onto) != left).then_some((side, onto))
        })
    }

    /// The place between two others where the contact lies right on `edge`
    /// of `f`: `f` lies on one side of the edge, the contact goes over to the
    /// other.
    fn on_the_edge(
        &self,
        f: FaceId,
        edge: EdgeId,
        contact: &dyn Fn(f64) -> Option<DVec3>,
        [inside, outside]: [f64; 2],
    ) -> Option<f64> {
        let used = uses(self.solid, edge);
        let back = used.iter().find(|u| u.0 == f)?.1;
        let e = &self.solid.edges[edge];
        let within = |x: f64| {
            let p = contact(x)?;
            let t = e.curve.project_in(p, e.t0, e.t1);
            let d = e.curve.d1(t) * if back { -1.0 } else { 1.0 };
            let q = e.eval(t);
            Some((p - q).dot(foot(&self.solid.faces[f], q).1.cross(d)))
        };
        // Right at the start the contact may lie on the edge by a rounding.
        if within(inside)? <= 0.0 {
            return Some(inside);
        }
        (within(outside)? < 0.0)
            .then(|| halved(&|x| within(x).is_some_and(|w| w > 0.0), inside, outside))
    }

    /// Finds the stretches of a path along which the sections are known but
    /// for their faces, from `start`, where the ball touches the two faces
    /// asked for.
    pub(super) fn follow(&mut self, start: f64) -> Result<(), GeneralError> {
        let first = self.faces;
        if self.is_closed() {
            let l = self.length();
            let mut round = self.follow_to(start, start + l)?;
            // A start right on an edge: the way round ends there before it
            // goes over that edge, back to the first faces.
            if round.last().is_some_and(|x| x.faces != first) {
                round.push(Stretch {
                    from: start,
                    faces: first,
                });
            }
            let mut all: Vec<Stretch> = round
                .into_iter()
                .map(|x| Stretch {
                    from: x.from.rem_euclid(l),
                    ..x
                })
                .collect();
            all.sort_by(|a, b| a.from.total_cmp(&b.from));
            // The last faces go on over the place the path is counted from.
            let faces = all.last().map_or(first, |x| x.faces);
            all.insert(0, Stretch { from: 0.0, faces });
            self.stretches = all;
            return Ok(());
        }
        let [lo, hi] = self.span();
        let ahead = self.follow_to(start, hi)?;
        let back = self.follow_to(start, lo)?;
        // Backwards each change leads onto the faces before it.
        let mut all = Vec::new();
        let mut from = lo;
        for (k, x) in back.iter().enumerate().rev() {
            all.push(Stretch {
                from,
                faces: x.faces,
            });
            from = back[k].from;
        }
        all.push(Stretch { from, faces: first });
        all.extend(ahead);
        self.stretches = all;
        Ok(())
    }

    /// The changes of face on the way from `start`, where the ball touches
    /// the two faces asked for, to `end`: each with the faces after it. The
    /// way ends early where no ball fits.
    fn follow_to(&mut self, start: f64, end: f64) -> Result<Vec<Stretch>, GeneralError> {
        let step = self.length() / STEPS as f64 * (end - start).signum();
        let (mut faces, mut x) = (self.faces, start);
        let mut out: Vec<Stretch> = Vec::new();
        while (end - x) * step > 0.0 {
            let to = if ((end - x) / step) < 1.0 {
                end
            } else {
                x + step
            };
            let over = {
                let contact = |side: usize, s: f64| {
                    let ball = self.touching_on(faces, s)?;
                    Some([ball.1, ball.2][side])
                };
                if contact(0, to).is_none() {
                    break;
                }
                self.goes_over(faces, &contact, [x, to])
            };
            let Some(over) = over else {
                x = to;
                continue;
            };
            faces[over.side] = over.onto;
            self.know(over.onto)?;
            match out.last_mut() {
                Some(last) if (last.from - over.at).abs() <= 2.0 * tol::LINEAR => {
                    last.faces = faces;
                }
                _ => out.push(Stretch {
                    from: over.at,
                    faces,
                }),
            }
            if out.len() > STEPS {
                return Err(no_ball());
            }
            // On past the edge, so that it is not crossed again.
            x = over.at + step.signum() * tol::LINEAR;
        }
        Ok(out)
    }

    /// What to add to the curvature of the face of `side` at the contact `p`
    /// near a place where the faces change: both sections there are the
    /// same, halfway between the two.
    pub(super) fn eased(&self, side: usize, s: f64, p: DVec3, corner: DVec3) -> Option<f64> {
        let (along, l) = (corner - p, self.length());
        let own = self.faces_at(s)[side];
        let mut add = 0.0;
        for (at, before, after) in self.breaks() {
            let (before, after) = (before[side], after[side]);
            let sign = match (own == before, own == after) {
                (true, false) => 1.0,
                (false, true) => -1.0,
                _ => continue,
            };
            let mut off = (s - at).abs();
            if self.is_closed() {
                off = off.rem_euclid(l);
                off = off.min(l - off);
            }
            let share = easing(off, along.length());
            if share > 0.0 {
                let [a, b] = [before, after].map(|f| bend(&self.solid.faces[f], p, along));
                add += sign * share * (b?.curvature - a?.curvature);
            }
        }
        Some(add)
    }
}

/// The last place where `is` holds between `yes`, where it does, and `no`.
pub(super) fn halved(is: &dyn Fn(f64) -> bool, mut yes: f64, mut no: f64) -> f64 {
    for _ in 0..HALVINGS {
        let m = 0.5 * (yes + no);
        if is(m) {
            yes = m;
        } else {
            no = m;
        }
    }
    yes
}
