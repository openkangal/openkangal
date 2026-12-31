// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sections of a fillet along a chain of edges, and its ribbons: the
//! ball on both faces, or on an edge the fillet keeps where it would reach
//! over it (docs/design/fillet-options.md §2, §4).

use super::super::fit::no_ball;
use super::super::general::{
    arc_section, foot, roll, Chain, Ctx, GeneralError, Kind, LawSpec, Section,
};
use super::super::open::{context, cut_off, end_at, until_beyond};
use super::super::profile::{bend, easing, Bend, Profile, SectionShape};
use super::super::skin::{skin, skin_between, Skin};
use super::super::turns_back::lines_run_on;
use super::super::variable::points_on;
use super::cutter::Cutter;
use super::limits::{square_wall, Bound, Span};
use super::ribbon::{lay, square, Finish, Laid, Lie, Ribbon, Stop};
use super::setback::Lines;
use super::{exact, FilletSize, FilletSpec};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::bspline::BsplineCurve;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// Places looked at along an edge for where the ball reaches over one it
/// keeps.
const LOOKS: usize = 64;
/// Sections along an edge to begin with, and along any stretch.
const GRID: usize = 16;
const LEAST: usize = 4;
/// Chords an edge is measured by.
const MEASURES: usize = 256;
/// Nearer than this to a kept edge the ball touches it.
const TOUCH: f64 = 0.01 * tol::LINEAR;

/// Curvatures of two faces that differ by less than this share of one over
/// the fillet's reach are passed over smoothly.
const SLIGHT: f64 = 0.05;

/// Per side, whether the ball touches a kept edge instead of the face.
type Held = [bool; 2];

/// A stretch of the chain and the sides held along it.
type Piece = (f64, f64, Held);

/// One tangent chain and the ball along it.
pub(super) struct Track<'a> {
    solid: &'a Solid,
    chain: &'a Chain,
    ctx: Ctx<'a>,
    size: FilletSize,
    shape: SectionShape,
    /// The kept edges on each side.
    keep: [Vec<EdgeId>; 2],
}

impl<'a> Track<'a> {
    pub fn new(
        solid: &'a Solid,
        chain: &'a Chain,
        spec: &FilletSpec,
        chamfer: Option<Kind>,
    ) -> Result<Track<'a>, GeneralError> {
        let keep = [0, 1].map(|side| {
            let mut own: Vec<EdgeId> = spec.keep.clone();
            own.retain(|&e| {
                let faces = solid.edge_faces(e);
                faces.iter().any(|&f| chain.on_side(side, f))
            });
            own
        });
        let radius = match spec.size {
            FilletSize::Radius(r) => r,
            // Between flat faces as they stand in the middle of an edge.
            FilletSize::Width(w) => {
                let path = Ctx::new(solid, chain, Kind::Fillet(w), true);
                let (q, _) = path.at(0.5);
                let [a, b] = [0, 1].map(|side| foot(path.chain_face(side, 0.5), q).1);
                w / a.distance(b).max(0.1)
            }
            FilletSize::Hold => {
                let path = Ctx::new(solid, chain, Kind::Fillet(1.0), true);
                let q = path.at(0.5).0;
                let away = |&e: &EdgeId| {
                    let edge = &solid.edges[e];
                    let t = edge.curve.project_in(q, edge.t0, edge.t1);
                    edge.eval(t).distance(q)
                };
                let near = keep
                    .iter()
                    .flatten()
                    .map(away)
                    .fold(f64::INFINITY, f64::min);
                if !near.is_finite() || keep.iter().all(|k| !k.is_empty()) {
                    return Err(HOLD);
                }
                near
            }
        };
        // The ball's own path is followed for one size of ball that is free.
        let free = matches!(spec.size, FilletSize::Radius(_)) && keep.iter().all(Vec::is_empty);
        let ctx = match chamfer {
            Some(kind) => context(solid, chain, kind, None, false)?,
            None => {
                let law = spec.law.as_ref().map(|law| LawSpec {
                    points: points_on(solid, chain, law),
                    kind: law.law,
                    end: radius,
                });
                context(solid, chain, Kind::Fillet(radius), law.as_ref(), free)?
            }
        };
        let track = Track {
            solid,
            chain,
            ctx,
            size: spec.size,
            shape: spec.shape,
            keep,
        };
        track.same_curvature()?;
        Ok(track)
    }

    /// Refuses a chamfer whose lines run back over themselves within `span`.
    pub fn runs_on(&self, span: &Span) -> Result<(), GeneralError> {
        let range = match span {
            Span::Round => None,
            Span::Stretch { ends, .. } => Some([ends[0].0, ends[1].0]),
        };
        lines_run_on(&self.ctx, self.chain, range)
    }

    /// The faces that may go as a whole: those a kept edge bounds.
    pub fn may_go(&self) -> Vec<FaceId> {
        (0..2)
            .filter(|&side| !self.keep[side].is_empty())
            .flat_map(|side| self.chain.side_faces(side))
            .collect()
    }

    /// A curvature continuous section needs faces that go on into each other
    /// with nearly one curvature across the edge ([`Track::eased`]).
    fn same_curvature(&self) -> Result<(), GeneralError> {
        let SectionShape::Curvature(_) = self.shape else {
            return Ok(());
        };
        let k = self.chain.edges.len();
        for i in usize::from(!self.chain.closed)..k {
            for side in 0..2 {
                let faces = &self.chain.sides[side];
                let (f, g) = (faces[(i + k - 1) % k], faces[i]);
                if f == g {
                    continue;
                }
                let s = i as f64;
                let sec = self.held(s).and_then(|held| self.section(s, held));
                let sec = sec.ok_or_else(no_ball)?;
                let p = sec.pts[side * 2];
                let along = sec.pts[1] - p;
                let bends = [f, g].map(|f| bend(&self.solid.faces[f], p, along));
                let [Some(a), Some(b)] = bends else {
                    return Err(NO_CURVATURE);
                };
                if (a.curvature - b.curvature).abs() * along.length() > SLIGHT {
                    return Err(GeneralError::Unsupported("the faces beside the edge run into each other smoothly but with different curvatures across it, so no curvature continuous fillet follows them (use a circular or conic section)"));
                }
            }
        }
        Ok(())
    }

    /// The ball's section at chain parameter `s`.
    fn section(&self, s: f64, held: Held) -> Option<Section> {
        if self.shape == SectionShape::Flat {
            return self.ctx.section(s);
        }
        match self.size {
            FilletSize::Radius(_) if held == [false; 2] => self.ctx.section(s),
            FilletSize::Radius(r) => self.ball(s, held, self.ctx.radius(s, r)),
            FilletSize::Width(w) => self.sized(w, |r| {
                let sec = self.ball(s, held, r)?;
                Some((sec, sec.pts[0].distance(sec.pts[2])))
            }),
            FilletSize::Hold => {
                let side = held.iter().position(|h| *h)?;
                // How far the contact is from the edge, measured from the
                // chain: as far as the kept edge is.
                let (q, t) = self.ctx.at(s);
                let far = |p: DVec3| (p - q).reject_from_normalized(t).length();
                let on = self.crossed(side, q, t)?;
                let mut sec = self.sized(0.0, |r| {
                    let sec = self.ball(s, [false; 2], r)?;
                    Some((sec, far(sec.pts[side * 2]) - far(on)))
                })?;
                sec.pts[side * 2] = on;
                Some(sec)
            }
        }
    }

    /// The section of the ball whose measure is `size`; `at` gives the
    /// section of a radius with its measure, which grows almost evenly.
    fn sized(&self, size: f64, at: impl Fn(f64) -> Option<(Section, f64)>) -> Option<Section> {
        let Kind::Fillet(mut r) = self.ctx.kind() else {
            return None;
        };
        let scale = 1.0 + size;
        let (first, mut off) = at(r)?;
        off -= size;
        if off == 0.0 {
            return Some(first);
        }
        let mut next = if size > 0.0 {
            r * size / (size + off)
        } else {
            r * (r / (r + off)).clamp(0.5, 2.0)
        };
        for _ in 0..50 {
            let (sec, now) = at(next)?;
            let now = now - size;
            if now.abs() <= 1e-13 * scale || next == r {
                return Some(sec);
            }
            let slope = (now - off) / (next - r);
            (r, off) = (next, now);
            // Rounding is all that is left to change.
            if slope <= 0.0 || (now / slope).abs() <= 1e-15 * r {
                return (now.abs() <= 1e-11 * scale).then_some(sec);
            }
            next = r - now / slope;
        }
        None
    }

    /// The section of the ball of radius `r` in the plane square to the
    /// chain, touching a kept edge on the sides `held` says.
    fn ball(&self, s: f64, held: Held, r: f64) -> Option<Section> {
        let (q, t) = self.ctx.at(s);
        let sg = self.ctx.sign();
        let feet = |side: usize| {
            move |p: DVec3| {
                if !held[side] {
                    return self.ctx.foot(side, s, p);
                }
                let (_, on) = self.kept(side, p, r);
                (on, (p - on).normalize_or_zero() * sg)
            }
        };
        let [na, nb] = [0, 1].map(|side| foot(self.ctx.chain_face(side, s), q).1);
        let c = q + (na + nb) * (sg * r / (1.0 + na.dot(nb)));
        let (c, pa, pb) = roll(&feet(0), &feet(1), c, q, t, r, sg)?;
        arc_section(q, pa, pb, c, r)
    }

    /// The kept edge of `side` nearest to `p` and its point there; an edge
    /// goes on past its ends by `on`, as the chain does.
    fn kept(&self, side: usize, p: DVec3, on: f64) -> (Option<EdgeId>, DVec3) {
        let mut best = (None, DVec3::INFINITY);
        for &e in &self.keep[side] {
            let edge = &self.solid.edges[e];
            let within = edge.curve.project_in(p, edge.t0, edge.t1);
            let mut x = edge.eval(within);
            let d = edge.curve.d1(within).normalize_or_zero();
            let more = (p - x).dot(d).clamp(-on, on);
            if (within <= edge.t0 && more < 0.0) || (within >= edge.t1 && more > 0.0) {
                x += d * more;
            }
            if x.distance(p) < best.1.distance(p) {
                best = (Some(e), x);
            }
        }
        best
    }

    /// Where the kept edges of `side` cross the plane through `q` square to
    /// `t`, the nearest place; an edge goes on straight past its ends.
    fn crossed(&self, side: usize, q: DVec3, t: DVec3) -> Option<DVec3> {
        let one = |&e: &EdgeId| {
            let edge = &self.solid.edges[e];
            let mut u = edge.curve.project_in(q, edge.t0, edge.t1);
            for _ in 0..50 {
                let within = u.clamp(edge.t0, edge.t1);
                let d = edge.curve.d1(within);
                let x = edge.eval(within) + d * (u - within);
                let off = (q - x).dot(t);
                if off.abs() <= 1e-13 * (1.0 + x.length()) {
                    // Another edge of the row answers further on.
                    let past = (u - within).abs() * d.length();
                    return Some((past, x));
                }
                u += off / d.dot(t);
                if !u.is_finite() {
                    return None;
                }
            }
            None
        };
        let all = self.keep[side].iter().filter_map(one);
        let near = |a: &(f64, DVec3), b: &(f64, DVec3)| {
            let far = |x: &(f64, DVec3)| x.0 + x.1.distance(q);
            far(a).total_cmp(&far(b))
        };
        all.min_by(near).map(|x| x.1)
    }

    /// Which sides are held at `s`: where the ball would touch the face
    /// beyond an edge that is kept.
    fn held(&self, s: f64) -> Option<Held> {
        let mut held = [false; 2];
        if self.keep.iter().all(Vec::is_empty) {
            return Some(held);
        }
        if self.size == FilletSize::Hold {
            return Some([0, 1].map(|side| !self.keep[side].is_empty()));
        }
        for _ in 0..2 {
            let sec = self.section(s, held)?;
            let mut changed = false;
            for (side, held) in held.iter_mut().enumerate() {
                if !*held && self.over(side, &sec) {
                    *held = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        Some(held)
    }

    /// Whether the contact of `sec` on `side` lies on or beyond a kept edge.
    fn over(&self, side: usize, sec: &Section) -> bool {
        let p = sec.pts[side * 2];
        let (Some(e), on) = self.kept(side, p, sec.reach) else {
            return false;
        };
        // Beside the edge, not past its end.
        let edge = &self.solid.edges[e];
        let d = edge.curve.d1(edge.curve.project_in(p, edge.t0, edge.t1));
        if (p - on).dot(d.normalize_or_zero()).abs() > 1e-6 * (1.0 + sec.reach) {
            return false;
        }
        let used = super::super::general::uses(self.solid, e);
        let own = used.iter().find(|(f, _)| self.chain.on_side(side, *f));
        own.is_some_and(|&(f, reversed)| {
            let (_, n) = foot(&self.solid.faces[f], on);
            let inward = n.cross(if reversed { -d } else { d }).normalize_or_zero();
            (p - on).dot(inward) <= TOUCH
        })
    }

    /// The section at `s` in the shape asked for.
    fn profile(&self, s: f64, held: Held) -> Option<Profile> {
        let sec = self.section(s, held)?;
        let tension = match self.shape {
            SectionShape::Circular | SectionShape::Flat => return Some(Profile::plain(sec)),
            SectionShape::Conic(rho) => return Some(Profile::conic(sec, rho)),
            SectionShape::Curvature(tension) => tension,
        };
        let c = exact::centre(&sec);
        let mut bends = [Bend {
            normal: DVec3::ZERO,
            curvature: 0.0,
        }; 2];
        for side in 0..2 {
            let p = sec.pts[side * 2];
            let (f, _, _) = self.ctx.foot_on(side, s, p);
            let mut face = bend(&self.solid.faces[f], p, sec.pts[1] - p)?;
            face.curvature += self.eased(side, f, p, &sec)?;
            bends[side] = Bend {
                // Square to the section's tangent, on a kept edge too.
                normal: (c - p).normalize() * self.ctx.sign(),
                ..face
            };
        }
        Some(Profile::curvature(sec, tension, bends))
    }

    /// What to add to the curvature of face `f` at the contact `p` where the
    /// faces beside the edge change to one of slightly other curvature: a
    /// drafted wall into its rounded corner, whose axis leans. The section
    /// passes over from one to the other along a stretch as long as the
    /// fillet is wide, both sides meeting halfway.
    fn eased(&self, side: usize, f: FaceId, p: DVec3, sec: &Section) -> Option<f64> {
        let along = sec.pts[1] - p;
        let reach = along.length();
        let mut add = 0.0;
        for (faces, off) in self.ctx.changes(side, p, reach) {
            let sign = match faces.map(|x| x == f) {
                [true, false] => 1.0,
                [false, true] => -1.0,
                _ => continue,
            };
            let share = easing(off, reach);
            if share > 0.0 {
                let [a, b] = faces.map(|f| bend(&self.solid.faces[f], p, along));
                let jump = b?.curvature - a?.curvature;
                add += sign * jump * share;
            }
        }
        Some(add)
    }

    /// The chain parameter `mm` past `s`, onward (`sign` 1) or back (-1).
    fn past(&self, s: f64, sign: f64, mm: f64) -> f64 {
        let k = self.chain.edges.len() as f64;
        if !self.chain.closed && (s + sign * tol::PARAM > k || s + sign * tol::PARAM < 0.0) {
            return s + sign * mm;
        }
        // The length of a small step says how far the parameter goes.
        let h = 1e-4;
        let step = self.ctx.at(s).0.distance(self.ctx.at(s + sign * h).0);
        let on = s + sign * mm * h / step.max(1e-12);
        if self.chain.closed {
            return on;
        }
        // Past the chain's end one is one mm.
        let end = if sign > 0.0 { k } else { 0.0 };
        if (on - end) * sign > 0.0 {
            end + (on - end) * step / h
        } else {
            on
        }
    }

    /// The way the contacts run at the chain's end (its start unless `last`),
    /// where other fillets meet it.
    pub fn lines(&self, last: bool) -> Option<Lines> {
        let (s, sign) = if last {
            (self.chain.edges.len() as f64, -1.0)
        } else {
            (0.0, 1.0)
        };
        let (q, t) = self.ctx.at(s);
        let sec = self.section(s, self.held(s)?)?;
        let side = [0, 1].map(|side| {
            let (f, _, n) = self.ctx.foot_on(side, s + sign * 1e-6, sec.pts[side * 2]);
            (sec.pts[side * 2] - q, n, f)
        });
        Some(Lines {
            out: t * sign,
            side,
        })
    }

    /// The length of the chain between two of its parameters.
    pub fn length(&self, from: f64, to: f64) -> f64 {
        self.measured(from, to).last().map_or(0.0, |x| x.1)
    }

    /// The chain parameter `mm` past `s`, onward when positive, along the
    /// chain.
    pub fn on(&self, s: f64, mm: f64) -> f64 {
        let end = if mm > 0.0 {
            self.chain.edges.len() as f64
        } else {
            0.0
        };
        let way = self.measured(s, end);
        let i = way
            .partition_point(|x| x.1 < mm.abs())
            .clamp(1, way.len() - 1);
        let ((a, la), (b, lb)) = (way[i - 1], way[i]);
        a + (b - a) * (mm.abs() - la) / (lb - la)
    }

    /// Places from `from` to `to` with the length of the chain up to each.
    fn measured(&self, from: f64, to: f64) -> Vec<(f64, f64)> {
        let n = ((to - from).abs().ceil() as usize).max(1) * MEASURES;
        let mut out = vec![(from, 0.0)];
        let mut before = self.ctx.at(from).0;
        for i in 1..=n {
            let s = from + (to - from) * i as f64 / n as f64;
            let q = self.ctx.at(s).0;
            out.push((s, out[i - 1].1 + q.distance(before)));
            before = q;
        }
        out
    }

    /// Lays the fillet of `span` on the body; its new faces.
    pub fn lay(&self, cutter: &mut Cutter, span: &Span) -> Result<Laid, GeneralError> {
        let k = self.chain.edges.len() as f64;
        let Span::Stretch { ends, .. } = span else {
            let mut pieces = self.pieces(0.0, k)?;
            if self.chain.edges.len() == 1 {
                // The edge begins somewhere along one round fillet.
                if let [(_, _, held)] = pieces[..] {
                    let made = self.ribbon(grid(0.0, k, true), [0.0, k], true, held)?;
                    return lay(cutter, vec![made], None);
                }
                let (first, last) = (pieces[0], pieces[pieces.len() - 1]);
                if first.2 == last.2 {
                    pieces.remove(0);
                    if let Some(p) = pieces.last_mut() {
                        p.1 = first.1 + k;
                    }
                }
            } else {
                pieces = self.per_edge(pieces, &[]);
            }
            let ribbons = pieces
                .iter()
                .map(|&(a, b, held)| self.ribbon(grid(a, b, false), [a, b], false, held))
                .collect::<Result<Vec<_>, _>>()?;
            return lay(cutter, ribbons, None);
        };
        let (from, to) = (ends[0].0, ends[1].0);
        let pieces = self.pieces(from, to)?;
        let held = [pieces[0].2, pieces[pieces.len() - 1].2];
        let walls = [0, 1].map(|i| self.wall(ends[i].0, &ends[i].1, i == 1, held[i]));
        let [first, last] = walls;
        let walls = [first?, last?];
        let slanted: Vec<DVec3> = walls
            .iter()
            .filter(|w| !w.square)
            .map(|w| w.stop.q)
            .collect();
        let pieces = self.per_edge(pieces, &slanted);
        let n = pieces.len();
        let mut ribbons = Vec::new();
        for (i, &(a, b, held)) in pieces.iter().enumerate() {
            let mut s = grid(a, b, false);
            // On past the ends until the wall there cuts all of the section.
            for (end, wall) in walls.iter().enumerate() {
                if wall.square || i != [0, n - 1][end] {
                    continue;
                }
                let (at, sign) = (ends[end].0, [-1.0, 1.0][end]);
                let section = |d: f64| self.section(self.past(at, sign, d), held);
                let out = self.ctx.at(at).1 * sign;
                let mm = until_beyond(&section, (&wall.stop.wall, wall.stop.q), out)?;
                for j in 1..=LEAST {
                    s.push(self.past(at, sign, mm * j as f64 / LEAST as f64));
                }
            }
            s.sort_by(f64::total_cmp);
            ribbons.push(self.ribbon(s, [a, b], false, held)?);
        }
        let mut finishes = Vec::new();
        for (end, wall) in walls.into_iter().enumerate() {
            let r = &ribbons[[0, n - 1][end]];
            let cut = if wall.square {
                square(r, end == 1)?
            } else {
                let out = self.ctx.at(ends[end].0).1 * [-1.0, 1.0][end];
                cut_off(&r.skin, (&wall.stop.wall, wall.stop.q), out, end == 1)?
            };
            finishes.push(match (&ends[end].1, wall.face) {
                (Bound::Corner | Bound::Mitre(_), _) => Finish::Corner(cut),
                (_, Some(f)) => {
                    let at = [0, self.chain.edges.len()][end];
                    Finish::Face(f, Some(self.chain.vertex(self.solid, at)), cut)
                }
                (_, None) => Finish::Wall(Box::new(wall.stop), cut),
            });
        }
        let finishes: [Finish; 2] = finishes.try_into().map_err(|_| no_ball())?;
        lay(cutter, ribbons, Some(finishes))
    }

    /// The stretches of `[a, b]` along which the same sides are held.
    fn pieces(&self, a: f64, b: f64) -> Result<Vec<Piece>, GeneralError> {
        let free = self.keep.iter().all(Vec::is_empty);
        let n = if free {
            1
        } else {
            ((b - a).ceil() as usize).max(1) * LOOKS
        };
        let at = |i: usize| a + (b - a) * i as f64 / n as f64;
        let held = |s: f64| self.held(s).ok_or_else(no_ball);
        // A little inside: at the ends an edge may just be reached.
        let nudge = 1e-3 * (b - a) / n as f64;
        let mut now = held(a + nudge)?;
        let mut pieces = Vec::new();
        let mut from = a;
        for i in 0..n {
            let next = at(i + 1).min(b - nudge);
            let then = held(next)?;
            if then == now {
                continue;
            }
            let (mut lo, mut hi) = (at(i).max(a + nudge), next);
            for _ in 0..60 {
                let m = 0.5 * (lo + hi);
                if held(m)? == now {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            pieces.push((from, hi, now));
            (from, now) = (hi, then);
        }
        pieces.push((from, b, now));
        Ok(pieces)
    }

    /// `pieces` parted where an edge of the chain ends and the next begins:
    /// one face per edge, each as smooth as its edge (where a straight edge
    /// runs into an arc the path's curvature jumps, and a surface over both
    /// would need a crowd of sections there). Next to a wall that cuts the
    /// fillet at a slant, at `slanted`, the face goes on: the cut may reach
    /// back over a short edge.
    fn per_edge(&self, pieces: Vec<Piece>, slanted: &[DVec3]) -> Vec<Piece> {
        let mut out = Vec::new();
        for (a, b, held) in pieces {
            let mut from = a;
            let mut v = (a + 1e-6).floor() + 1.0;
            while v < b - 1e-6 {
                let q = self.ctx.at(v).0;
                let reach = self.section(v, held).map_or(0.0, |sec| sec.reach);
                if slanted.iter().all(|w| w.distance(q) > 2.0 * reach) {
                    out.push((from, v, held));
                    from = v;
                }
                v += 1.0;
            }
            out.push((from, b, held));
        }
        out
    }

    /// The face through the sections from `s` on, along the stretch `along`
    /// of the chain; `round` when it closes on itself.
    fn ribbon(
        &self,
        s: Vec<f64>,
        along: [f64; 2],
        round: bool,
        held: Held,
    ) -> Result<Ribbon<'_>, GeneralError> {
        let many = crate::parallel::worth_threads(self.solid);
        let make = |x| self.profile(x, held);
        let skin = if round {
            skin(&make, s, Some(along[1] - along[0]), many)?
        } else {
            skin_between(&make, s, many)?
        };
        let k = self.chain.edges.len() as i64;
        let (first, last) = (
            (along[0] + 1e-6).floor() as i64,
            (along[1] - 1e-6).floor() as i64,
        );
        let mut edges: Vec<EdgeId> = Vec::new();
        for i in first..=last {
            let e = self.chain.edges[i.rem_euclid(k) as usize];
            if !edges.contains(&e) {
                edges.push(e);
            }
        }
        let [a, b] = skin.range();
        let mid = self
            .section(skin.s_at(0.5 * (a + b)), held)
            .ok_or_else(no_ball)?;
        // Towards the edge that goes.
        let top = match self.shape {
            SectionShape::Flat => mid.q,
            _ => mid.pts[1],
        };
        let corner = top - 0.5 * (mid.pts[0] + mid.pts[2]);
        let lies = [0, 1].map(|side| {
            if held[side] {
                return Lie::Edges(&self.keep[side], self.chain.side_faces(side));
            }
            let row = skin.rows[side].clone();
            let (u, s) = (skin.u.clone(), skin.s.clone());
            Lie::Faces {
                breaks: self.breaks(side, &skin),
                face_at: Box::new(move |x| {
                    let i = u.partition_point(|y| *y <= x).clamp(1, s.len() - 1);
                    let f = (x - u[i - 1]) / (u[i] - u[i - 1]);
                    let s = s[i - 1] + f * (s[i] - s[i - 1]);
                    self.ctx.foot_on(side, s, row.eval(x)).0
                }),
            }
        });
        Ok(Ribbon {
            skin,
            lies,
            edges,
            shape: self.shape,
            outward: corner * -self.ctx.sign(),
        })
    }

    /// Where the contacts of `side` cross the edges that end on the chain
    /// there: seams, and edges where the side changes face.
    fn breaks(&self, side: usize, skin: &Skin) -> Vec<(f64, EdgeId)> {
        let k = self.chain.edges.len();
        let mut out = Vec::new();
        for i in 0..=k {
            if self.chain.closed && i == k {
                continue;
            }
            if !self.chain.closed && (i == 0 || i == k) {
                continue;
            }
            let v = self.chain.vertex(self.solid, i);
            for (g, edge) in self.solid.edges.iter().enumerate() {
                let ends_here = edge.start == v || edge.end == v;
                let faces = self.solid.edge_faces(g);
                if !ends_here
                    || self.chain.edges.contains(&g)
                    || !faces.iter().all(|&f| self.chain.on_side(side, f))
                {
                    continue;
                }
                out.extend(crossing(self.solid, &skin.rows[side], g).map(|u| (u, g)));
            }
        }
        out
    }

    /// What closes the fillet at `s`, the end of the span when `last`.
    fn wall(&self, s: f64, bound: &Bound, last: bool, held: Held) -> Result<WallAt, GeneralError> {
        let (q, t) = self.ctx.at(s);
        let k = self.chain.edges.len();
        let (wall, face) = match bound {
            Bound::Chain => {
                let end = end_at(self.solid, self.chain, s)?;
                (self.solid.faces[end.face].clone(), Some(end.face))
            }
            Bound::Wall { wall, .. } | Bound::Mitre(wall) => (wall.clone(), None),
            Bound::Corner => (square_wall(q, t), None),
        };
        let n = wall.normal(wall.surface.project(q));
        // The ball's section there lies in the wall. (One through a kept
        // edge that slants against the path leans.)
        let square = matches!(bound, Bound::Corner)
            || matches!(wall.surface, Surface::Plane(_))
                && n.cross(t).length() <= tol::ANGULAR
                && self.section(s, held).is_some_and(|sec| flat_in(&sec, q, n));
        // Where material goes the end face looks along the fillet, where it
        // comes away from it.
        let onward = if last { 1.0 } else { -1.0 };
        let outward = t * (onward * self.ctx.sign());
        // The faces beside the edge just within the fillet.
        let inside = s - onward * 1e-6;
        let faces = [0, 1].map(|side| self.ctx.foot_on(side, inside, self.ctx.at(inside).0).0);
        let i = (inside.rem_euclid(k as f64).floor() as usize).min(k - 1);
        Ok(WallAt {
            face,
            square,
            stop: Stop {
                edge: self.chain.edges[i],
                q,
                faces,
                wall,
                outward,
            },
        })
    }
}

const HOLD: GeneralError = GeneralError::Unsupported("a fillet up to a kept edge needs edges to keep on one of the two faces beside the filleted edge, and none on the other");

const NO_CURVATURE: GeneralError =
    GeneralError::Unsupported("the curvature of a face beside the edge cannot be told");

/// What closes a fillet at an end of its span.
struct WallAt {
    /// The body's face there; `None`: the fillet stops with one of its own.
    face: Option<FaceId>,
    /// A plane square to the edge.
    square: bool,
    stop: Stop,
}

/// Whether section `sec` lies in the plane through `q` square to `n`.
pub(super) fn flat_in(sec: &Section, q: DVec3, n: DVec3) -> bool {
    sec.pts.iter().all(|p| (*p - q).dot(n).abs() <= tol::PARAM)
}

/// Path parameters from `a` to `b` to begin a skin with: the places an edge
/// of the chain begins among them. Round a closed chain `b` is left out.
fn grid(a: f64, b: f64, closed: bool) -> Vec<f64> {
    let mut s = vec![a];
    let (first, last) = ((a * GRID as f64).floor(), (b * GRID as f64).ceil());
    let mut x = first;
    while x <= last {
        let at = x / GRID as f64;
        if at > a + 1e-6 && at < b - 1e-6 {
            s.push(at);
        }
        x += 1.0;
    }
    if !closed {
        s.push(b);
    }
    if s.len() <= LEAST {
        return (0..=LEAST)
            .map(|i| a + (b - a) * i as f64 / LEAST as f64)
            .collect();
    }
    s
}

/// The parameter where `row` crosses edge `e`.
pub(super) fn crossing(solid: &Solid, row: &BsplineCurve, e: EdgeId) -> Option<f64> {
    let edge = &solid.edges[e];
    let face = &solid.faces[solid.edge_faces(e)[0]];
    // The signed way from the edge, and how far off its curve.
    let side = |u: f64| {
        let x = row.eval(u);
        let t = edge.curve.project_in(x, edge.t0, edge.t1);
        let p = edge.eval(t);
        let (_, n) = foot(face, p);
        let way = n.cross(edge.curve.d1(t)).normalize_or_zero();
        ((x - p).dot(way), x.distance(p))
    };
    let mut places = Vec::new();
    for w in row.breaks().windows(2) {
        places.extend((0..4).map(|i| w[0] + (w[1] - w[0]) * i as f64 / 4.0));
    }
    places.push(row.domain()[1]);
    let values: Vec<(f64, f64)> = places.iter().map(|&u| side(u)).collect();
    for i in 1..places.len() {
        let ((a, _), (b, _)) = (values[i - 1], values[i]);
        if (a <= 0.0) == (b <= 0.0) {
            continue;
        }
        let (mut lo, mut hi) = (places[i - 1], places[i]);
        for _ in 0..100 {
            let m = 0.5 * (lo + hi);
            if (side(m).0 <= 0.0) == (a <= 0.0) {
                lo = m;
            } else {
                hi = m;
            }
        }
        let u = 0.5 * (lo + hi);
        if side(u).1 <= 0.5 * tol::LINEAR {
            return Some(u);
        }
    }
    None
}
