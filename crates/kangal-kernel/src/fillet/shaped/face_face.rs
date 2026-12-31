// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fillet between two faces that need not touch: the ball rolls between
//! them over whatever lies there, a step, a groove, a small edge or round
//! (docs/design/fillet-options.md §6).

use super::super::fit::no_ball;
use super::super::general::{arc_section, foot_beyond, roll, GeneralError, Section};
use super::super::profile::{bend, Profile, SectionShape};
use super::super::routes::refused;
use super::super::{FilletError, FilletFace, Filleted};
use super::ball_path::Path;
use super::ball_size::{touching_at, BallSize, HeldLine, Law};
use super::checked;
use super::cutter::Cutter;
use super::stretches::Stretch;
use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{EdgeId, Face, FaceId, Solid};
use crate::check::check_solid;
use crate::tol;
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;

/// Places looked at on the first face, each way, for one the ball fits at.
const LOOKS: usize = 24;
/// Places looked at for one where a ball of changing size touches both faces.
const LAW_LOOKS: usize = 64;
/// Balls tried for the one whose contacts are a given distance apart.
const RADIUS_TRIES: usize = 12;
const CLOSED_LAW: GeneralError = GeneralError::Unsupported(
    "a fillet that closes on itself has no ends to go from one radius to another",
);
/// Sections along the path to begin with.
pub(super) const GRID: usize = 24;

/// What is asked of a fillet between two faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceFillet {
    pub radius: f64,
    pub shape: SectionShape,
}

/// Rolls a ball between `faces` of `solid` and puts its trace in place of
/// what lies between them (see the module docs). A face goes on over the
/// edges it runs into its neighbours smoothly over. The round has one
/// [`FilletFace::Fillet`] for every two faces it touches on its way, all
/// named by an edge of the first face.
pub fn fillet_faces(
    solid: &Solid,
    faces: [FaceId; 2],
    spec: &FaceFillet,
) -> Result<Filleted, FilletError> {
    fillet_faces_sized(solid, faces, spec, &BallSize::Even)
}

/// [`fillet_faces`] with a ball that need not be as large everywhere; the
/// radius of `spec` is not used when `size` holds edges.
pub fn fillet_faces_sized(
    solid: &Solid,
    faces: [FaceId; 2],
    spec: &FaceFillet,
    size: &BallSize,
) -> Result<Filleted, FilletError> {
    crate::diag::refused(
        module_path!(),
        "face-face fillet",
        between(solid, faces, spec, size),
    )
}

fn between(
    solid: &Solid,
    faces: [FaceId; 2],
    spec: &FaceFillet,
    size: &BallSize,
) -> Result<Filleted, FilletError> {
    let bad = |r: f64| !r.is_finite() || r <= 10.0 * tol::LINEAR || r >= tol::MODEL_SIZE;
    if match size {
        BallSize::Even => bad(spec.radius),
        BallSize::To(end, _) => bad(spec.radius) || bad(*end),
        BallSize::Width(w) => bad(*w),
        BallSize::Hold(_) => false,
    } {
        return Err(FilletError::BadRadius);
    }
    if !spec.shape.valid() || spec.shape == SectionShape::Flat {
        return Err(FilletError::BadShape);
    }
    check_solid(solid).map_err(FilletError::InvalidInput)?;
    let edge = faces
        .first()
        .and_then(|&f| solid.faces.get(f))
        .map(|f| f.loops[0][0].edge)
        .ok_or(FilletError::NoEdges)?;
    if faces[1] >= solid.faces.len() {
        return Err(FilletError::NoEdges);
    }
    if let BallSize::Hold(edges) = size {
        if let Some(&e) = edges.iter().find(|&&e| e >= solid.edges.len()) {
            return Err(FilletError::UnknownEdge(e));
        }
    }
    let refuse = |e| refused(e, edge, faces.to_vec(), &[]);
    if faces[0] == faces[1] {
        return Err(refuse(GeneralError::Unsupported(
            "the fillet needs two different faces",
        )));
    }
    let roller = Roller::new(solid, faces, spec, size).map_err(refuse)?;
    let mut cutter = Cutter::new(solid);
    let (laid, ends) = roller.lay(&mut cutter).map_err(refuse)?;
    let patches: Vec<_> = laid.into_iter().map(|(p, _)| p).collect();
    let touched = roller.touched();
    let round = FilletFace::Fillet {
        edge,
        merged: Vec::new(),
    };
    let made = vec![round; patches.len()];
    let cut = cutter
        .finish(patches, &|f| !touched.contains(&f) || roller.may_go(f))
        .map_err(refuse)?;
    let beside: Vec<FaceId> = touched.iter().chain(&ends).copied().collect();
    let (solid, faces) = checked(cut, made, &beside)?;
    Ok(Filleted {
        solid,
        faces,
        edges: vec![edge],
    })
}

pub(super) struct Roller<'a> {
    pub(super) solid: &'a Solid,
    /// The two faces asked for.
    pub(super) faces: [FaceId; 2],
    /// Those the ball touches along the path, in its order.
    pub(super) stretches: Vec<Stretch>,
    charts: BTreeMap<FaceId, FaceChart>,
    pub(super) spec: FaceFillet,
    /// A radius that changes along the path.
    law: Option<Law>,
    /// The straight distance of the contacts, in place of a radius.
    width: Option<f64>,
    /// The line the ball touches one of the faces along, in place of a path
    /// it rolls.
    pub(super) held: Option<HeldLine>,
    /// The side of the faces the ball lies on: 1 outside, -1 in the
    /// material.
    pub(super) sign: f64,
    /// The faces bound no body: the path ends where a face does.
    pub(super) open: bool,
    path: Path,
}

impl<'a> Roller<'a> {
    fn new(
        solid: &'a Solid,
        faces: [FaceId; 2],
        spec: &FaceFillet,
        size: &BallSize,
    ) -> Result<Roller<'a>, GeneralError> {
        match size {
            BallSize::Even => Roller::starting(solid, faces, spec, false),
            BallSize::To(end, kind) => {
                let mut roller = Roller::starting(solid, faces, spec, false)?;
                if roller.path.closed {
                    return Err(CLOSED_LAW);
                }
                roller.law = Some(Law {
                    radii: [spec.radius, *end],
                    kind: *kind,
                    between: None,
                });
                let ends = [roller.end(false)?.place, roller.end(true)?.place];
                if let Some(law) = &mut roller.law {
                    law.between = Some(ends);
                }
                roller.follow_law()?;
                Ok(roller)
            }
            BallSize::Width(width) => Roller::of_width(solid, faces, spec, *width, false),
            BallSize::Hold(edges) => {
                let mut roller = Roller::unplaced(solid, faces, spec, false)?;
                roller.hold(HeldLine::new(solid, faces, edges)?)?;
                Ok(roller)
            }
        }
    }

    /// A ball whose contacts are `width` apart. Its sections stand on the way
    /// of a ball of one radius, the one that fits in the middle.
    fn of_width(
        solid: &'a Solid,
        faces: [FaceId; 2],
        spec: &FaceFillet,
        width: f64,
        open: bool,
    ) -> Result<Roller<'a>, GeneralError> {
        let mut own = FaceFillet {
            radius: width * std::f64::consts::FRAC_1_SQRT_2,
            shape: spec.shape,
        };
        let mut found = None;
        for _ in 0..RADIUS_TRIES {
            let roller = Roller::starting(solid, faces, &own, open)?;
            let middle = 0.5 * roller.length();
            let (_, a, b, r) = roller.touching(middle).ok_or_else(no_ball)?;
            let next = r * width / a.distance(b);
            let near = (next - r).abs() <= 1e-3 * r;
            own.radius = next;
            found = Some(roller);
            if near {
                break;
            }
        }
        let mut roller = found.ok_or_else(no_ball)?;
        roller.width = Some(width);
        roller.follow_law()?;
        Ok(roller)
    }

    /// Finds the faces a ball of changing size touches: from a place where it
    /// touches the two asked for.
    fn follow_law(&mut self) -> Result<(), GeneralError> {
        let [lo, hi] = self.span();
        let both = |s: f64| {
            let ball = self.touching_on(self.faces, s);
            ball.is_some_and(|x| self.on(self.faces[0], x.1) && self.on(self.faces[1], x.2))
        };
        let at = |k: usize| lo + (hi - lo) * (k as f64 + 0.5) / LAW_LOOKS as f64;
        let start = (0..LAW_LOOKS)
            .map(at)
            .filter(|&s| both(s))
            .min_by(|a, b| {
                let off = |s: f64| (s - 0.5 * (lo + hi)).abs();
                off(*a).total_cmp(&off(*b))
            })
            .ok_or_else(no_ball)?;
        self.follow(start)
    }

    /// Lets the ball touch its face along `line`.
    fn hold(&mut self, line: HeldLine) -> Result<(), GeneralError> {
        let (length, side) = (line.length, line.side);
        self.held = Some(line);
        // From the middle to the ends: a place where it reaches the other
        // face.
        let places = (1..=LOOKS).map(|k| {
            let off = (k / 2) as f64 / LOOKS as f64;
            length * (0.5 + if k % 2 == 0 { off } else { -off })
        });
        // Between sheets the sides are chosen by their normals.
        let signs: &[f64] = if self.open { &[1.0] } else { &[1.0, -1.0] };
        for s in places {
            for &sign in signs {
                self.sign = sign;
                let Some((c, pa, pb, _)) = self.touching(s) else {
                    continue;
                };
                if !self.on(self.faces[1 - side], [pa, pb][1 - side]) {
                    continue;
                }
                let along = self.at(s).ok_or_else(no_ball)?.1;
                let way = self.way(self.faces, c, pa, pb).ok_or_else(no_ball)?;
                let back = way.dot(along) < 0.0;
                if let Some(line) = self.held.as_mut().filter(|_| back) {
                    line.turn_round();
                }
                return self.follow(if back { length - s } else { s });
            }
        }
        Err(GeneralError::Unsupported(
            "no ball that touches one face along the edges to hold reaches the other face",
        ))
    }

    /// The ball between two faces of sheets (side by side in `sheets`). A
    /// radius that changes goes from one end of the round to the other;
    /// `ends` tells where those are for a ball of the first radius.
    pub(super) fn between_sheets(
        sheets: &'a Solid,
        faces: [FaceId; 2],
        spec: &FaceFillet,
        size: &BallSize,
        ends: &dyn Fn(&Roller) -> Option<[f64; 2]>,
    ) -> Result<Roller<'a>, GeneralError> {
        match size {
            BallSize::Even => Roller::starting(sheets, faces, spec, true),
            BallSize::To(end, kind) => {
                let mut roller = Roller::starting(sheets, faces, spec, true)?;
                if roller.path.closed {
                    return Err(CLOSED_LAW);
                }
                let between = ends(&roller).ok_or_else(no_ball)?;
                roller.law = Some(Law {
                    radii: [spec.radius, *end],
                    kind: *kind,
                    between: Some(between),
                });
                roller.follow_law()?;
                Ok(roller)
            }
            BallSize::Width(width) => Roller::of_width(sheets, faces, spec, *width, true),
            BallSize::Hold(edges) => {
                let mut roller = Roller::unplaced(sheets, faces, spec, true)?;
                roller.hold(HeldLine::new(sheets, faces, edges)?)?;
                Ok(roller)
            }
        }
    }

    pub(super) fn length(&self) -> f64 {
        self.held
            .as_ref()
            .map_or_else(|| self.path.length(), |l| l.length)
    }

    pub(super) fn is_closed(&self) -> bool {
        self.held.as_ref().map_or(self.path.closed, |l| l.closed)
    }

    /// The stretch of an open path the ends are looked for on.
    pub(super) fn span(&self) -> [f64; 2] {
        let l = self.length();
        let more = match (&self.held, &self.law) {
            (Some(_), _) => 0.25 * l,
            // A larger ball may leave a slanting end later than the one the
            // path was found with.
            (_, Some(law)) => (law.radii[1] - law.radii[0]).abs(),
            _ if self.width.is_some() => 0.5 * self.spec.radius,
            _ => 0.0,
        };
        [-more, l + more]
    }

    /// The ball's centre at `s` and the way it goes.
    pub(super) fn at(&self, s: f64) -> Option<(DVec3, DVec3)> {
        let Some(line) = &self.held else {
            return Some(self.path.at(s));
        };
        let h = 1e-3 * line.length;
        let centre = |s: f64| self.touching(s).map(|x| x.0);
        let way = (centre(s + h)? - centre(s - h)?).try_normalize()?;
        Some((centre(s)?, way))
    }

    /// The edges the ball is held on.
    pub(super) fn held_edges(&self) -> &[EdgeId] {
        self.held.as_ref().map_or(&[], |l| &l.edges)
    }

    /// Whether the ball is held on its face on `side`.
    pub(super) fn is_held(&self, side: usize) -> bool {
        self.held.as_ref().is_some_and(|l| l.side == side)
    }

    /// Whether the contact `p` of `side` at `s` lies on its face; on a held
    /// line, whether the line is still there.
    pub(super) fn lies(&self, side: usize, s: f64, p: DVec3) -> bool {
        match self.held.as_ref().filter(|l| l.side == side) {
            Some(line) => line.closed || (0.0..=line.length).contains(&s),
            None => self.on(self.faces_at(s)[side], p),
        }
    }

    /// Whether face `f` of the two may go as a whole: the one between the
    /// line the ball is held on and the round.
    fn may_go(&self, f: FaceId) -> bool {
        let held = self.held.as_ref();
        held.is_some_and(|l| self.faces[l.side] == f && self.going(l) == [f])
    }

    /// The faces that go along the held line.
    pub(super) fn going(&self, line: &HeldLine) -> Vec<FaceId> {
        let s = 0.5 * line.length;
        let other = self.touching(s).map(|x| [x.1, x.2][1 - line.side]);
        let other = other.unwrap_or_else(|| line.at(self.solid, s));
        line.going(self.solid, self.faces[line.side], s, other)
    }

    /// Whether the ball at length `s` of the path touches both faces.
    pub(super) fn touches_both(&self, s: f64) -> bool {
        (self.section(s)).is_some_and(|x| self.lies(0, s, x.pts[0]) && self.lies(1, s, x.pts[2]))
    }

    /// Whether it touches one of them at least.
    pub(super) fn touches_one(&self, s: f64) -> bool {
        (self.section(s)).is_some_and(|x| self.lies(0, s, x.pts[0]) || self.lies(1, s, x.pts[2]))
    }

    fn starting(
        solid: &'a Solid,
        faces: [FaceId; 2],
        spec: &FaceFillet,
        open: bool,
    ) -> Result<Roller<'a>, GeneralError> {
        let mut roller = Roller::unplaced(solid, faces, spec, open)?;
        let start = roller.start().ok_or(GeneralError::Unsupported(
            "the ball touches the two faces nowhere at once: it is too large to reach between them, too small to reach from one to the other, or the faces do not face each other",
        ))?;
        roller.sign = start.0;
        (roller.path, roller.stretches) = roller.roll_along(start.1)?;
        Ok(roller)
    }

    /// The ball before it is known where it goes.
    fn unplaced(
        solid: &'a Solid,
        faces: [FaceId; 2],
        spec: &FaceFillet,
        open: bool,
    ) -> Result<Roller<'a>, GeneralError> {
        let mut roller = Roller {
            solid,
            faces,
            stretches: vec![Stretch { from: 0.0, faces }],
            charts: BTreeMap::new(),
            spec: *spec,
            law: None,
            width: None,
            held: None,
            sign: 1.0,
            open,
            path: Path::default(),
        };
        for f in faces {
            roller.know(f)?;
        }
        Ok(roller)
    }

    /// Makes ready to tell what lies on face `f`.
    pub(super) fn know(&mut self, f: FaceId) -> Result<(), GeneralError> {
        if !self.charts.contains_key(&f) {
            let s = self.solid;
            let chart = FaceChart::new(&s.vertices, &s.edges, &s.faces[f])
                .map_err(|_| GeneralError::Unsupported("a face cannot be sampled"))?;
            self.charts.insert(f, chart);
        }
        Ok(())
    }

    fn face(&self, f: FaceId) -> &'a Face {
        &self.solid.faces[f]
    }

    /// The ball of radius `r` that touches `faces` in the plane through `o`
    /// square to `t`: its centre and its contacts.
    pub(super) fn ball(
        &self,
        faces: [FaceId; 2],
        r: f64,
        sign: f64,
        [o, t]: [DVec3; 2],
    ) -> Option<(DVec3, DVec3, DVec3)> {
        let feet = |side: usize| {
            let face = self.face(faces[side]);
            move |p: DVec3| foot_beyond(face, p)
        };
        roll(&feet(0), &feet(1), o, o, t, r, sign)
    }

    /// The ball at `s`: its centre, its contacts and its radius.
    fn touching(&self, s: f64) -> Option<(DVec3, DVec3, DVec3, f64)> {
        self.touching_on(self.faces_at(s), s)
    }

    /// The ball at `s` if it touches `faces` there.
    pub(super) fn touching_on(
        &self,
        faces: [FaceId; 2],
        s: f64,
    ) -> Option<(DVec3, DVec3, DVec3, f64)> {
        if let Some(line) = &self.held {
            let h = line.at(self.solid, s);
            let [own, other] = [line.side, 1 - line.side].map(|side| self.face(faces[side]));
            let (c, p, r) = touching_at(own, other, h, self.sign)?;
            return Some(if line.side == 0 {
                (c, h, p, r)
            } else {
                (c, p, h, r)
            });
        }
        if let Some(width) = self.width {
            return self.as_wide(faces, s, width);
        }
        let r = match &self.law {
            Some(law) => law.radius(s),
            None => self.spec.radius,
        };
        if r <= 10.0 * tol::LINEAR {
            return None;
        }
        let (o, t) = self.path.at(s);
        let (c, pa, pb) = self.ball(faces, r, self.sign, [o, t])?;
        Some((c, pa, pb, r))
    }

    /// The ball at `s` whose contacts are `width` apart: they are as many times
    /// farther apart as the ball is larger, but for the bend of the faces.
    fn as_wide(
        &self,
        faces: [FaceId; 2],
        s: f64,
        width: f64,
    ) -> Option<(DVec3, DVec3, DVec3, f64)> {
        let (o, t) = self.path.at(s);
        let mut r = self.spec.radius;
        for _ in 0..100 {
            let (c, pa, pb) = self.ball(faces, r, self.sign, [o, t])?;
            let now = pa.distance(pb);
            if (now - width).abs() <= 1e-12 * (1.0 + width) {
                return Some((c, pa, pb, r));
            }
            r *= width / now;
            if !(r > 10.0 * tol::LINEAR && r < tol::MODEL_SIZE) {
                return None;
            }
        }
        None
    }

    /// Whether `p` lies on face `f`, one that is known ([`Roller::know`]).
    pub(super) fn on(&self, f: FaceId, p: DVec3) -> bool {
        let chart = self.charts.get(&f);
        chart.is_some_and(|c| c.contains(p) != Where::Out)
    }

    /// The way the centre goes at `c` with side 0 on its left, seen from
    /// outside.
    pub(super) fn way(&self, faces: [FaceId; 2], c: DVec3, pa: DVec3, pb: DVec3) -> Option<DVec3> {
        let [na, nb] = faces.map(|f| foot_beyond(self.face(f), c).1);
        let t = na.cross(nb).try_normalize()?;
        // Into the face, away from the other contact.
        let into = na.cross(t).dot(pa - pb);
        Some(if into < 0.0 { -t } else { t })
    }

    /// A place where the ball touches both faces, and the side it lies on.
    fn start(&self) -> Option<(f64, DVec3)> {
        let [first, second] = self.faces;
        let chart = self.charts.get(&first)?;
        let (lo, hi) = (chart.lo, chart.hi);
        let r = self.spec.radius;
        let mut best: Option<(f64, f64, DVec3)> = None;
        for i in 0..LOOKS * LOOKS {
            let (a, b) = (i % LOOKS, i / LOOKS);
            let share = DVec2::new(a as f64 + 0.5, b as f64 + 0.5) / LOOKS as f64;
            let uv = lo + (hi - lo) * share;
            if !chart.inside_uv(uv) {
                continue;
            }
            let (p, n) = (chart.surface.eval(uv), self.face(first).normal(uv));
            // Between sheets the sides are chosen by their normals.
            let signs: &[f64] = if self.open { &[1.0] } else { &[1.0, -1.0] };
            for &sign in signs {
                let o = p + n * (sign * r);
                let (_, m) = foot_beyond(self.face(second), o);
                let Some(t) = n.cross(m).try_normalize() else {
                    continue;
                };
                let Some((c, pa, pb)) = self.ball(self.faces, r, sign, [o, t]) else {
                    continue;
                };
                // Contacts that face each other over the arc, both on
                // their faces.
                if !self.on(first, pa) || !self.on(second, pb) || !self.faces_gap(sign, c, pa, pb) {
                    continue;
                }
                let far = o.distance(c);
                if best.is_none_or(|b| far < b.0) {
                    best = Some((far, sign, c));
                }
            }
        }
        best.map(|(_, sign, c)| (sign, c))
    }

    /// Whether both faces go on away from the arc between the contacts.
    fn faces_gap(&self, sign: f64, c: DVec3, pa: DVec3, pb: DVec3) -> bool {
        // Each contact moved a little away from the other is on its face.
        let r = self.spec.radius;
        [(0, pa, pb), (1, pb, pa)].iter().all(|&(side, p, q)| {
            let n = (c - p) * (sign / r);
            let away = (p - q).reject_from_normalized(n).normalize_or_zero();
            let f = self.faces[side];
            let (x, _) = foot_beyond(self.face(f), p + away * (1e-3 * r));
            self.on(f, x)
        })
    }

    pub(super) fn section(&self, s: f64) -> Option<Section> {
        let (c, pa, pb, r) = self.touching(s)?;
        let mut sec = arc_section(0.5 * (pa + pb), pa, pb, c, r)?;
        sec.q = sec.pts[1];
        Some(sec)
    }

    pub(super) fn profile(&self, s: f64) -> Option<Profile> {
        let sec = self.section(s)?;
        Some(match self.spec.shape {
            SectionShape::Circular | SectionShape::Flat => Profile::plain(sec),
            SectionShape::Conic(rho) => Profile::conic(sec, rho),
            SectionShape::Curvature(tension) => {
                let faces = self.faces_at(s);
                let at = |side: usize| {
                    let p = sec.pts[side * 2];
                    let mut own = bend(self.face(faces[side]), p, sec.pts[1] - p)?;
                    own.curvature += self.eased(side, s, p, sec.pts[1])?;
                    Some(own)
                };
                Profile::curvature(sec, tension, [at(0)?, at(1)?])
            }
        })
    }
}
