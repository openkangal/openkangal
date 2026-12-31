// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laying a fillet between two faces on the body: a ribbon for every two
//! faces the ball touches on its way, cut off by what closes the ends
//! (docs/design/fillet-options.md §6).

use super::super::fit::no_ball;
use super::super::general::GeneralError;
use super::super::open::{cut_off, until_beyond};
use super::super::skin::{skin, skin_between, Skin};
use super::ball_size::HeldLine;
use super::cutter::Cutter;
use super::edges::{crossing, flat_in};
use super::exact;
use super::face_face::{Roller, GRID};
use super::ribbon::{lay, square, Finish, Lie, Ribbon};
use super::{Part, Patch};
use crate::brep::{EdgeId, FaceId};
use crate::surface::Surface;
use crate::tol;

impl Roller<'_> {
    /// Lays the round on the body; also the faces that close its ends.
    #[allow(clippy::type_complexity)]
    pub(super) fn lay(
        &self,
        cutter: &mut Cutter,
    ) -> Result<(Vec<(Patch, Part)>, Vec<FaceId>), GeneralError> {
        let length = self.length();
        let joints: Vec<f64> = self.held.iter().flat_map(HeldLine::joints).collect();
        if self.is_closed() {
            let ribbons = self.ribbons_round(&joints)?;
            for r in &ribbons {
                self.stays(&r.skin, r.skin.range())?;
            }
            return Ok((lay(cutter, ribbons, None)?.patches, Vec::new()));
        }
        // The faces the contacts leave their faces for, at each end.
        let mut ends = Vec::new();
        let (mut from, mut to) = (0.0, length);
        let mut extra = joints;
        for last in [false, true] {
            let end = self.end(last)?;
            let (wall, s) = (end.wall, end.place);
            let face = &self.solid.faces[wall];
            let (q, t) = self.at(s).ok_or_else(no_ball)?;
            let out = if last { t } else { -t };
            let n = face.normal(face.surface.project(q));
            let flat = matches!(face.surface, Surface::Plane(_));
            let square = flat
                && (self.held.is_some() || n.cross(t).length() <= tol::ANGULAR)
                && self.section(s).is_some_and(|sec| flat_in(&sec, q, n));
            let sign = if last { 1.0 } else { -1.0 };
            let mut to_here = s;
            if !square {
                let mm = until_beyond(&|d| self.section(s + sign * d), (face, q), out)?;
                to_here += sign * mm;
                extra.extend(places(s, to_here, 4));
            }
            if last {
                to = to_here;
            } else {
                from = to_here;
            }
            ends.push((end, q, out, square));
        }
        let ribbons = self.ribbons(from, to, &extra)?;
        let ends_on = [&ribbons[0], &ribbons[ribbons.len() - 1]];
        let mut cuts = Vec::new();
        for (i, (end, q, out, flat)) in ends.iter().enumerate() {
            let r = ends_on[i];
            let cut = if *flat {
                square(r, i == 1)?
            } else {
                cut_off(&r.skin, (&self.solid.faces[end.wall], *q), *out, i == 1)?
            };
            // A face that goes on past the wall is still there.
            let faces = self.faces_at(middle(&r.skin));
            let there = |side: usize| self.is_held(side) || self.on(faces[side], cut.contact[side]);
            if end.corner.is_some() && !(there(0) && there(1)) {
                return Err(GeneralError::DoesNotFit(faces.to_vec()));
            }
            cuts.push(cut);
        }
        for (k, r) in ribbons.iter().enumerate() {
            let [mut a, mut b] = r.skin.range();
            if k == 0 {
                a = cuts[0].u[0].max(cuts[0].u[1]);
            }
            if k + 1 == ribbons.len() {
                b = cuts[1].u[0].min(cuts[1].u[1]);
            }
            self.stays(&r.skin, [a, b])?;
        }
        let walls: Vec<FaceId> = ends.iter().map(|e| e.0.wall).collect();
        let finishes: Vec<Finish> = ends
            .iter()
            .zip(cuts)
            .map(|((end, ..), c)| Finish::Face(end.wall, end.corner, c))
            .collect();
        let finishes: [Finish; 2] = finishes.try_into().map_err(|_| no_ball())?;
        Ok((lay(cutter, ribbons, Some(finishes))?.patches, walls))
    }

    /// A ribbon for every stretch between `from` and `to` of an open path,
    /// with sections at the places `extra` too.
    fn ribbons(&self, from: f64, to: f64, extra: &[f64]) -> Result<Vec<Ribbon<'_>>, GeneralError> {
        let mut bounds = vec![from];
        bounds.extend(self.changes(from, to));
        bounds.push(to);
        let parted = bounds.len() > 2;
        let near = 1e-6 * self.length();
        let mut out = Vec::new();
        for w in bounds.windows(2) {
            let mut s = places(w[0], w[1], GRID);
            s.extend(
                extra
                    .iter()
                    .filter(|x| **x > w[0] + near && **x < w[1] - near),
            );
            out.push(self.ribbon(sorted(s, near), None, parted)?);
        }
        Ok(out)
    }

    /// The ribbons of a closed path: one that closes on itself, or from
    /// where the faces first change all the way round.
    fn ribbons_round(&self, joints: &[f64]) -> Result<Vec<Ribbon<'_>>, GeneralError> {
        let l = self.length();
        if let Some((first, ..)) = self.breaks().next() {
            let on: Vec<f64> = joints.iter().flat_map(|x| [*x, x + l]).collect();
            return self.ribbons(first, first + l, &on);
        }
        let mut s = places(0.0, l, GRID);
        s.pop();
        s.extend(joints);
        Ok(vec![self.ribbon(sorted(s, 1e-6 * l), Some(l), false)?])
    }

    /// The contacts of `skin` lie on the two faces between `u[0]` and `u[1]`;
    /// those on a held line do by themselves.
    fn stays(&self, skin: &Skin, u: [f64; 2]) -> Result<(), GeneralError> {
        let faces = self.faces_at(middle(skin));
        let off = skin.u.iter().zip(&skin.profiles).any(|(&x, p)| {
            let leaves =
                |side: usize| !self.is_held(side) && !self.on(faces[side], p.sec.pts[side * 2]);
            x > u[0] && x < u[1] && (leaves(0) || leaves(1))
        });
        if off {
            return Err(GeneralError::DoesNotFit(faces.to_vec()));
        }
        Ok(())
    }

    /// The ribbon through the sections at `s`; `parted`: it goes on into
    /// others.
    fn ribbon(
        &self,
        s: Vec<f64>,
        period: Option<f64>,
        parted: bool,
    ) -> Result<Ribbon<'_>, GeneralError> {
        let many = crate::parallel::worth_threads(self.solid);
        let make = |x: f64| self.profile(x);
        let skin = if parted {
            skin_between(&make, s, many)?
        } else {
            skin(&make, s, period, many)?
        };
        let faces = self.faces_at(middle(&skin));
        let [a, b] = skin.range();
        let mid = self.section(skin.s_at(0.5 * (a + b))).ok_or_else(no_ball)?;
        let lies = [0, 1].map(|side| {
            if let Some(line) = self.held.as_ref().filter(|l| l.side == side) {
                return Lie::Edges(&line.edges, self.going(line));
            }
            let f = faces[side];
            let mut seams: Vec<EdgeId> = self.solid.faces[f]
                .loops
                .iter()
                .flatten()
                .map(|ce| ce.edge)
                .filter(|&e| self.solid.edges[e].seam)
                .collect();
            seams.sort_unstable();
            seams.dedup();
            Lie::Faces {
                breaks: seams
                    .into_iter()
                    .filter_map(|e| Some((crossing(self.solid, &skin.rows[side], e)?, e)))
                    .collect(),
                face_at: Box::new(move |_| f),
            }
        });
        let away = mid.pts[1] - exact::centre(&mid);
        Ok(Ribbon {
            skin,
            lies,
            edges: Vec::new(),
            shape: self.spec.shape,
            outward: away * -self.sign,
        })
    }
}

/// A place of the path well inside `skin`.
fn middle(skin: &Skin) -> f64 {
    let [a, b] = skin.range();
    skin.s_at(0.5 * (a + b))
}

/// `n + 1` places from `a` to `b`.
fn places(a: f64, b: f64, n: usize) -> Vec<f64> {
    (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect()
}

/// `s` in order, each place once.
fn sorted(mut s: Vec<f64>, near: f64) -> Vec<f64> {
    s.sort_by(f64::total_cmp);
    s.dedup_by(|a, b| (*a - *b).abs() <= near);
    s
}
