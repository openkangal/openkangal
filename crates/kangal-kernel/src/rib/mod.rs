// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rib and Slot: a planar profile swept along a center curve, the kernel
//! operation behind Rib (adds material) and Slot (removes it)
//! (docs/design/rib_slot.md).
//!
//! The center curve is a chain of lines, circular arcs and B-spline curves
//! joined end to end with a continuous tangent, open or closed. Along it
//! runs a moving frame `F(s) = [n b t]` (`t` the unit tangent):
//!
//! | Profile control | Frame |
//! |-----------------|-------|
//! | Keep angle | rotation-minimizing: constant along a line, turned about the axis along an arc, double reflection along a B-spline |
//! | Pulling direction `D` | `n` is `D` made square to `t` |
//! | Reference surface | `n` is the surface normal at the nearest point, made square to `t` |
//!
//! The profile is placed at an *anchor* `(c*, F*)` on the curve: where the
//! profile plane crosses the curve (the crossing nearest to the profile's
//! middle), or the start of the curve after the profile was moved there
//! (Move profile to path: turned square to the start tangent about the
//! start when the profile already lies there, else carried with its
//! sketch's origin to the start). A profile whose plane does not meet the curve
//! does not reach it: [`SweepError::ProfileOffPath`]. The
//! section at `s` is the profile carried by the rigid motion
//! `x ↦ c(s) + F(s)·F*ᵀ·(x − c*)`, so it keeps its place relative to the
//! frame.
//!
//! Each segment of the curve becomes a piece with exact faces where the
//! motion allows it, and B-spline faces otherwise:
//!
//! - a line along which the motion is a translation square to the profile
//!   plane: a [`prism`] (planes, cylinders, extrusions);
//! - an arc along which the motion is the turn about its axis, the axis in
//!   the profile plane: a [`revolve`] (planes, cylinders, cones, spheres,
//!   tori);
//! - anything else: one face per profile element, a B-spline surface whose
//!   `u` is the element (exact: lines, rational arcs, splines) and whose `v`
//!   interpolates the sections at enough points of the curve to stay within
//!   [`APPROX`] of the true sweep.
//!
//! A twist turns the section about the tangent, evenly over the length of the
//! curve and from nothing at the anchor, on top of any of the controls; every
//! piece is then of the last kind.
//!
//! The pieces are glued at their common sections (the end cap of one and
//! the start cap of the next lie on each other and are dropped), so the
//! result is one solid per profile region with planar caps at the ends of
//! an open curve. Passes [`check_solid`].

mod corner;
mod glue;
mod grow;
mod merge;
mod mitre;
mod path;
mod piece;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_corners;
#[cfg(test)]
mod tests_grooves;
#[cfg(test)]
mod tests_seam;
#[cfg(test)]
mod tests_twist;

use crate::brep::Solid;
use crate::bspline::BsplineCurve;
use crate::check::{check_solid, Defect};
use crate::geom::Plane;
use crate::prism::{prism, FaceTag};
use crate::profile::{LoopKind, Region, Seg};
use crate::revolve::{revolve, RevolveError};
use crate::surface::Surface;
use crate::tol;
use crate::transform::Transform;
use glam::{DMat3, DVec2, DVec3};
use std::f64::consts::{PI, TAU};
use std::fmt;
use std::sync::Arc;

pub use corner::{lengthened, through, with_corners, Corner};
pub use grow::{scaled, Grow};
pub use merge::{merged_end, EndFace, Merged};
pub use path::{edge_path, wire_path};

/// How far a B-spline sweep face may lie from the true sweep (mm).
pub const APPROX: f64 = 1e2 * tol::LINEAR;

/// The fewest points per segment of the center curve where the frame is
/// computed; a long one has a power of two times as many.
const SAMPLES: usize = 256;

/// And for every turn of the curve or of the twist.
const SAMPLES_PER_TURN: f64 = 64.0;

/// The most: a curve that needs more is refused.
const SAMPLES_MAX: usize = 1 << 16;

/// The fewest sections of a B-spline piece; twice, four times, ... as many
/// are tried after it, up to half the points, so that there is always one
/// between two sections to check the surface at.
const SECTIONS: usize = 8;

/// Where two curves of the center curve must meet (mm).
const JOIN: f64 = 1e2 * tol::LINEAR;

/// The largest angle between the tangents where two curves of the center
/// curve meet (radians).
const TANGENT: f64 = 1e3 * tol::ANGULAR;

/// One curve of the center curve.
#[derive(Clone, Debug, PartialEq)]
pub enum PathSeg {
    /// From `a` to `b`.
    Line { a: DVec3, b: DVec3 },
    /// The arc from `start` turning counter-clockwise about the unit `axis`
    /// through `center` by `angle` (in `(0, 2π]`).
    Arc {
        center: DVec3,
        axis: DVec3,
        start: DVec3,
        angle: f64,
    },
    /// A B-spline curve in space, along its parameter.
    Curve(Arc<BsplineCurve>),
}

impl PathSeg {
    /// The parameter range.
    fn domain(&self) -> [f64; 2] {
        match self {
            PathSeg::Line { .. } => [0.0, 1.0],
            PathSeg::Arc { angle, .. } => [0.0, *angle],
            PathSeg::Curve(c) => c.domain(),
        }
    }

    /// The point and the unit tangent (direction of travel) at `s`.
    pub fn eval(&self, s: f64) -> (DVec3, DVec3) {
        match self {
            PathSeg::Line { a, b } => (a.lerp(*b, s), (*b - *a).normalize_or_zero()),
            PathSeg::Arc {
                center,
                axis,
                start,
                ..
            } => {
                let r = DMat3::from_axis_angle(*axis, s) * (*start - *center);
                (*center + r, axis.cross(r).normalize_or_zero())
            }
            PathSeg::Curve(c) => (c.eval(s), c.d1(s).normalize_or_zero()),
        }
    }

    /// The start point and tangent.
    pub fn start(&self) -> (DVec3, DVec3) {
        self.eval(self.domain()[0])
    }

    /// The end point and tangent.
    pub fn end(&self) -> (DVec3, DVec3) {
        self.eval(self.domain()[1])
    }

    /// The length, roughly (for scales).
    fn length(&self) -> f64 {
        match self {
            PathSeg::Line { a, b } => a.distance(*b),
            PathSeg::Arc {
                center,
                start,
                angle,
                ..
            } => center.distance(*start) * angle,
            PathSeg::Curve(c) => {
                let [a, b] = c.domain();
                (0..64)
                    .map(|k| {
                        let t = |k: usize| a + (b - a) * k as f64 / 64.0;
                        c.eval(t(k)).distance(c.eval(t(k + 1)))
                    })
                    .sum()
            }
        }
    }

    /// The segment cut into pieces short enough for the pieces to be
    /// simple: arcs into turns of at most a half turn, a closed B-spline
    /// into two open halves.
    fn split(self) -> Vec<PathSeg> {
        match self {
            PathSeg::Arc {
                center,
                axis,
                start,
                angle,
            } if angle > PI + 1e-9 => {
                let n = (angle / PI).ceil() as usize;
                let step = angle / n as f64;
                (0..n)
                    .map(|k| PathSeg::Arc {
                        center,
                        axis,
                        start: center
                            + DMat3::from_axis_angle(axis, step * k as f64) * (start - center),
                        angle: step,
                    })
                    .collect()
            }
            PathSeg::Curve(c) if c.is_periodic() => {
                let [a, b] = c.domain();
                let m = (a + b) / 2.0;
                match (c.segment(a, m), c.segment(m, b)) {
                    (Ok(x), Ok(y)) => {
                        vec![PathSeg::Curve(Arc::new(x)), PathSeg::Curve(Arc::new(y))]
                    }
                    _ => vec![PathSeg::Curve(c)],
                }
            }
            other => vec![other],
        }
    }
}

/// The center curve: segments joined end to end, in the order of travel.
#[derive(Clone, Debug, PartialEq)]
pub struct CenterCurve {
    pub segs: Vec<PathSeg>,
    /// The end of the last segment returns to the start of the first.
    pub closed: bool,
}

/// How the profile turns along the center curve (Profile control).
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// The profile keeps its angle to the tangent (rotation-minimizing
    /// frame).
    KeepAngle,
    /// The profile keeps its orientation relative to this direction.
    Pulling(DVec3),
    /// The profile keeps its angle to the normal of this surface.
    Surface(Surface),
}

/// The options of a sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepSpec {
    pub control: Control,
    /// Move the profile to the start of the center curve, its normal to the
    /// start tangent: a profile whose plane holds the start within its
    /// extent turns about the start (one already square to the curve stays
    /// where it is), any other is carried with its plane's origin to the
    /// start point.
    pub move_to_path: bool,
    /// The turn of the profile about the tangent over the whole curve
    /// (radians, right-handed about the direction of travel).
    pub twist: f64,
    /// Lines that meet at an angle are cut on the mitre; else a corner is
    /// refused.
    pub mitre: bool,
    /// How the size goes along the center curve.
    pub grow: Grow,
}

impl SweepSpec {
    pub fn new(control: Control) -> SweepSpec {
        SweepSpec {
            control,
            move_to_path: false,
            twist: 0.0,
            mitre: false,
            grow: Grow::No,
        }
    }

    pub fn with_mitre(mut self, on: bool) -> SweepSpec {
        self.mitre = on;
        self
    }

    pub fn with_grow(mut self, grow: Grow) -> SweepSpec {
        self.grow = grow;
        self
    }

    pub fn with_twist(mut self, angle: f64) -> SweepSpec {
        self.twist = angle;
        self
    }

    pub fn with_move_to_path(mut self, on: bool) -> SweepSpec {
        self.move_to_path = on;
        self
    }

    fn validate(&self) -> Result<(), SweepError> {
        if !self.twist.is_finite() {
            return Err(SweepError::BadInput("the twist is no angle"));
        }
        match &self.control {
            Control::Pulling(d) if !d.is_finite() || d.length() <= tol::PARAM => {
                Err(SweepError::BadInput("the pulling direction is zero"))
            }
            Control::Surface(s) => s.validate().map_err(SweepError::BadInput),
            _ => Ok(()),
        }
    }
}

/// What a face of a sweep is, in terms of the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SweepTag {
    /// The face swept by profile curve `curve` along segment `segment` of
    /// the center curve.
    Side { curve: usize, segment: usize },
    /// The cap at the start of the center curve; `outer` lists the curves
    /// of its region's outer loop.
    StartCap { outer: Vec<usize> },
    /// The cap at the end.
    EndCap { outer: Vec<usize> },
}

/// A swept solid. Passes [`check_solid`].
#[derive(Clone, Debug, PartialEq)]
pub struct Swept {
    pub solid: Solid,
    /// What every face is (same indices as the solid's faces).
    pub tags: Vec<SweepTag>,
    /// The rigid motions that carry the profile (in its plane as given) to
    /// the sections at the start and at the end of the center curve.
    pub start: Transform,
    pub end: Transform,
    /// The start and the end of the center curve with the unit tangents
    /// there (along the travel).
    pub ends: [(DVec3, DVec3); 2],
    /// The size of the sections at the start and the end against the profile
    /// as given, about `about` in its plane; `start` and `end` carry the
    /// profile of that size.
    pub sizes: [f64; 2],
    pub about: DVec2,
    /// Some faces are B-spline approximations (within [`APPROX`]).
    pub approximate: bool,
}

/// Why a sweep cannot be made.
#[derive(Clone, Debug, PartialEq)]
pub enum SweepError {
    /// No regions, or no segments.
    Empty,
    /// A value that cannot be used.
    BadInput(&'static str),
    /// The curves of the center curve do not join end to end.
    NotJoined { joint: usize },
    /// The tangent turns at joint `joint` (between segment `joint` and the
    /// next; for a closed curve the last joint is the closure).
    NotTangent { joint: usize },
    /// The corner at `joint` turns back too sharply for a mitre.
    TooSharp { joint: usize },
    /// The corner at `joint` cannot be cut on the mitre: it is not between two
    /// lines, or the profile does not go over it by the smallest turn (another
    /// control than Keep angle, a twist, a changing size).
    Corner { joint: usize },
    /// Leg `segment` is shorter than its corners take.
    ShortLeg { segment: usize },
    /// The guide does not meet the plane of a section, or the center curve.
    GuideMissed,
    /// The pulling direction or the reference surface's normal runs along
    /// the center curve somewhere: the profile's turn is not defined.
    Parallel,
    /// The profile plane does not meet the center curve (without Move
    /// profile to path): the profile does not reach it.
    ProfileOffPath,
    /// The swept profile runs into itself along segment `segment` (the
    /// profile reaches past the centre of curvature of the center curve, or
    /// its plane contains the tangent).
    SelfIntersects { segment: usize },
    /// A closed center curve whose frame does not come back to itself (the
    /// profile would not meet its own start).
    Twisted,
    /// A case the sweep does not handle yet.
    Unsupported(&'static str),
    /// The result failed the checker (a bug; never returned as a solid).
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for SweepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SweepError::Empty => write!(f, "nothing to sweep"),
            SweepError::BadInput(what) => write!(f, "bad input: {what}"),
            SweepError::NotJoined { joint } => {
                write!(f, "the center curve is broken at joint {joint}")
            }
            SweepError::NotTangent { joint } => {
                write!(f, "the center curve turns sharply at joint {joint}")
            }
            SweepError::TooSharp { joint } => {
                write!(f, "the center curve turns back at joint {joint}")
            }
            SweepError::Corner { joint } => write!(f, "no mitre at joint {joint}"),
            SweepError::ShortLeg { segment } => write!(f, "leg {segment} is too short"),
            SweepError::GuideMissed => write!(f, "the guide does not meet every section"),
            SweepError::Parallel => write!(f, "the profile's direction runs along the curve"),
            SweepError::ProfileOffPath => write!(f, "the profile plane does not meet the curve"),
            SweepError::SelfIntersects { segment } => {
                write!(f, "the sweep runs into itself along segment {segment}")
            }
            SweepError::Twisted => write!(f, "the closed sweep does not meet its own start"),
            SweepError::Unsupported(what) => write!(f, "not supported: {what}"),
            SweepError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for SweepError {}

/// The frame of the profile control at a point with unit tangent `t`, for
/// the controls that give it directly (`None` for Keep angle).
fn direct_frame(control: &Control, c: DVec3, t: DVec3) -> Result<Option<DMat3>, SweepError> {
    let up = match control {
        Control::KeepAngle => return Ok(None),
        Control::Pulling(d) => d.normalize(),
        Control::Surface(s) => s.normal(s.project(c)),
    };
    let n = up - t * up.dot(t);
    let n = n
        .try_normalize()
        .filter(|_| n.length() > 1e-6)
        .ok_or(SweepError::Parallel)?;
    Ok(Some(DMat3::from_cols(n, t.cross(n), t)))
}

/// A unit vector square to `t`.
fn perpendicular(t: DVec3) -> DVec3 {
    let a = if t.x.abs() < 0.6 { DVec3::X } else { DVec3::Y };
    (a - t * a.dot(t)).normalize()
}

/// `f` turned to have the tangent `t` (its `n` made square to `t`).
fn retangent(f: DMat3, t: DVec3) -> DMat3 {
    let n = f.x_axis - t * f.x_axis.dot(t);
    let n = n.try_normalize().unwrap_or_else(|| perpendicular(t));
    DMat3::from_cols(n, t.cross(n), t)
}

/// The frame and point of a segment at its samples.
struct Track {
    seg: PathSeg,
    s: Vec<f64>,
    c: Vec<DVec3>,
    f: Vec<DMat3>,
    /// The turn by the twist, about the tangent.
    turn: Vec<f64>,
    /// The size of the section.
    size: Vec<f64>,
}

impl Track {
    /// The motions of a profile placed at `anchor` with the frame `frame`
    /// (its own turn by the twist in it) and the size `size`. Where the size
    /// changes they scale as well.
    fn moves(&self, anchor: DVec3, frame: DMat3, size: f64) -> Vec<Transform> {
        let back = frame.transpose();
        let place = |(((c, f), turn), own): (((&DVec3, &DMat3), &f64), &f64)| {
            let mut rot = twisted(*f, *turn) * back;
            if *own != size {
                rot *= *own / size;
            }
            Transform {
                rot,
                translation: *c - rot * anchor,
            }
        };
        self.c
            .iter()
            .zip(&self.f)
            .zip(&self.turn)
            .zip(&self.size)
            .map(place)
            .collect()
    }
}

/// Frame `f` turned about its tangent.
fn twisted(f: DMat3, turn: f64) -> DMat3 {
    if turn == 0.0 {
        f
    } else {
        f * DMat3::from_rotation_z(turn)
    }
}

/// Spreads the turn `twist` over the length of all `tracks`.
fn spread_twist(tracks: &mut [Track], twist: f64) {
    if twist == 0.0 {
        return;
    }
    let mut length = 0.0;
    for t in tracks.iter_mut() {
        for k in 0..t.c.len() {
            length += if k > 0 {
                t.c[k].distance(t.c[k - 1])
            } else {
                0.0
            };
            t.turn[k] = length;
        }
    }
    for turn in tracks.iter_mut().flat_map(|t| &mut t.turn) {
        *turn *= twist / length;
    }
}

/// How many points of `seg` to begin with, when it is twisted by `twist` at
/// most: the more it turns, the more.
fn samples_of(seg: &PathSeg, twist: f64) -> usize {
    let mut turn = twist.abs();
    if let PathSeg::Curve(c) = seg {
        let [a, b] = c.domain();
        let n = SAMPLES.max(4 * c.points().len());
        let along = |k: usize| seg.eval(a + (b - a) * k as f64 / n as f64).1;
        turn += (0..n)
            .map(|k| along(k).angle_between(along(k + 1)))
            .filter(|t| t.is_finite())
            .sum::<f64>();
    }
    let want = (turn / TAU * SAMPLES_PER_TURN).ceil() as usize;
    want.next_power_of_two().clamp(SAMPLES, SAMPLES_MAX)
}

/// The frames along every segment at `counts` points of each, the keep-angle
/// ones carried from `start` (the frame at the start of the curve).
fn tracks(segs: &[PathSeg], control: &Control, counts: &[usize]) -> Result<Vec<Track>, SweepError> {
    let mut out: Vec<Track> = Vec::with_capacity(segs.len());
    let mut carried: Option<DMat3> = None;
    for (seg, &count) in segs.iter().zip(counts) {
        let [a, b] = seg.domain();
        let s: Vec<f64> = (0..=count)
            .map(|k| a + (b - a) * k as f64 / count as f64)
            .collect();
        let pts: Vec<(DVec3, DVec3)> = s.iter().map(|&x| seg.eval(x)).collect();
        let c: Vec<DVec3> = pts.iter().map(|p| p.0).collect();
        let mut f = Vec::with_capacity(pts.len());
        if matches!(control, Control::KeepAngle) {
            let t0 = pts[0].1;
            let f0 = match carried {
                // Over a corner by the smallest turn.
                Some(prev) if prev.z_axis.angle_between(t0) > TANGENT => {
                    retangent(turn(prev.z_axis, t0) * prev, t0)
                }
                Some(prev) => retangent(prev, t0),
                None => retangent(DMat3::from_cols(perpendicular(t0), DVec3::ZERO, t0), t0),
            };
            match seg {
                PathSeg::Line { .. } => f.extend(std::iter::repeat_n(f0, pts.len())),
                PathSeg::Arc { axis, .. } => {
                    f.extend(s.iter().map(|&x| DMat3::from_axis_angle(*axis, x) * f0))
                }
                PathSeg::Curve(_) => {
                    // Double reflection (rotation-minimizing frames).
                    let mut r = f0.x_axis;
                    f.push(f0);
                    for k in 0..pts.len() - 1 {
                        let (x0, t0) = pts[k];
                        let (x1, t1) = pts[k + 1];
                        let v1 = x1 - x0;
                        let c1 = v1.dot(v1);
                        let (rl, tl) = if c1 > 0.0 {
                            (
                                r - v1 * (2.0 / c1 * v1.dot(r)),
                                t0 - v1 * (2.0 / c1 * v1.dot(t0)),
                            )
                        } else {
                            (r, t0)
                        };
                        let v2 = t1 - tl;
                        let c2 = v2.dot(v2);
                        r = if c2 > 0.0 {
                            rl - v2 * (2.0 / c2 * v2.dot(rl))
                        } else {
                            rl
                        };
                        let frame = retangent(DMat3::from_cols(r, DVec3::ZERO, t1), t1);
                        r = frame.x_axis;
                        f.push(frame);
                    }
                }
            }
        } else {
            for &(p, t) in &pts {
                f.push(direct_frame(control, p, t)?.expect("a direct control"));
            }
        }
        carried = f.last().copied();
        out.push(Track {
            seg: seg.clone(),
            turn: vec![0.0; s.len()],
            size: vec![1.0; s.len()],
            s,
            c,
            f,
        });
    }
    Ok(out)
}

/// The center curve checked and cut into simple segments, with the mitre at the
/// end of each when the next one goes on at an angle.
#[allow(clippy::type_complexity)]
fn prepared(
    path: &CenterCurve,
    spec: &SweepSpec,
) -> Result<(Vec<PathSeg>, Vec<Option<mitre::Mitre>>), SweepError> {
    if path.segs.is_empty() {
        return Err(SweepError::Empty);
    }
    for seg in &path.segs {
        let ok = match seg {
            PathSeg::Line { a, b } => a.is_finite() && b.is_finite() && a.distance(*b) > JOIN,
            PathSeg::Arc {
                center,
                axis,
                start,
                angle,
            } => {
                center.is_finite()
                    && start.is_finite()
                    && axis.is_finite()
                    && (axis.length() - 1.0).abs() < 1e-9
                    && angle.is_finite()
                    && *angle > tol::ANGULAR
                    && *angle <= TAU + 1e-9
                    && center.distance(*start) > JOIN
                    && (start - center).dot(*axis).abs() <= JOIN
            }
            PathSeg::Curve(c) => c.points().iter().all(|p| p.is_finite()),
        };
        if !ok || seg.length() <= JOIN {
            return Err(SweepError::BadInput(
                "a curve of the center curve is degenerate",
            ));
        }
    }
    let n = path.segs.len();
    let joints = if path.closed { n } else { n - 1 };
    let mut mitres = vec![None; n];
    for j in 0..joints {
        let (pa, ta) = path.segs[j].end();
        let (pb, tb) = path.segs[(j + 1) % n].start();
        if pa.distance(pb) > JOIN {
            return Err(SweepError::NotJoined { joint: j });
        }
        let angle = ta.angle_between(tb);
        if angle > TANGENT {
            if !spec.mitre {
                return Err(SweepError::NotTangent { joint: j });
            }
            let line = |k: usize| matches!(path.segs[k % n], PathSeg::Line { .. });
            if !(line(j) && line(j + 1)) || spec.twist != 0.0 || spec.grow != Grow::No {
                return Err(SweepError::Corner { joint: j });
            }
            if angle > corner::SHARPEST {
                return Err(SweepError::TooSharp { joint: j });
            }
            mitres[j] = Some((pa, (ta + tb).normalize()));
        }
    }
    let mut segs = Vec::new();
    let mut ends = Vec::new();
    for (seg, mitre) in path.segs.iter().zip(mitres) {
        segs.extend(seg.clone().split());
        ends.resize(segs.len() - 1, None);
        ends.push(mitre);
    }
    Ok((segs, ends))
}

/// The regions with every loop a chain of at least two edges: a full
/// circle becomes two half arcs, a closed spline two halves (so pieces of
/// every kind cut their caps the same way and glue).
fn chained(regions: &[Region]) -> Vec<Region> {
    // Outer loops run counter-clockwise, holes clockwise.
    let fix = |lp: &crate::profile::Loop, ccw: bool| -> crate::profile::Loop {
        match lp.kind {
            LoopKind::Circle { center, radius } => crate::profile::Loop {
                points: vec![
                    center + DVec2::new(radius, 0.0),
                    center - DVec2::new(radius, 0.0),
                ],
                kind: LoopKind::Chain,
                src: vec![lp.src[0], lp.src[0]],
                segs: vec![
                    Seg::Arc {
                        center,
                        radius,
                        ccw,
                    };
                    2
                ],
            },
            LoopKind::Chain if lp.points.len() == 1 => {
                let Seg::Spline { curve, reversed } = &lp.segs[0] else {
                    return lp.clone();
                };
                let [a, b] = curve.domain();
                let m = (a + b) / 2.0;
                let (Ok(h0), Ok(h1)) = (curve.segment(a, m), curve.segment(m, b)) else {
                    return lp.clone();
                };
                let (first, second) = if *reversed { (h1, h0) } else { (h0, h1) };
                let p0 = if *reversed {
                    first.end()
                } else {
                    first.start()
                };
                let p1 = if *reversed {
                    second.end()
                } else {
                    second.start()
                };
                crate::profile::Loop {
                    points: vec![p0, p1],
                    kind: LoopKind::Chain,
                    src: vec![lp.src[0], lp.src[0]],
                    segs: vec![
                        Seg::Spline {
                            curve: Arc::new(first),
                            reversed: *reversed,
                        },
                        Seg::Spline {
                            curve: Arc::new(second),
                            reversed: *reversed,
                        },
                    ],
                }
            }
            _ => lp.clone(),
        }
    };
    regions
        .iter()
        .map(|r| Region {
            outer: fix(&r.outer, true),
            holes: r.holes.iter().map(|h| fix(h, false)).collect(),
        })
        .collect()
}

/// The area centroid of the outer loops (in the plane).
fn centroid(regions: &[Region]) -> DVec2 {
    let (mut a, mut c) = (0.0, DVec2::ZERO);
    for r in regions {
        let pts = r.outer.outline();
        let n = pts.len();
        for i in 0..n {
            let (p, q) = (pts[i], pts[(i + 1) % n]);
            let w = p.perp_dot(q);
            a += w;
            c += (p + q) * w;
        }
    }
    if a.abs() > 0.0 {
        c / (3.0 * a)
    } else {
        regions
            .first()
            .and_then(|r| r.outer.points.first().copied())
            .unwrap_or_default()
    }
}

/// `p` when it lies on `plane` within the extent of the profile `regions`
/// (the box round their outer loops): the profile already lies at `p`.
fn profile_point_at(plane: &Plane, regions: &[Region], p: DVec3) -> Option<DVec3> {
    let d = p - plane.origin;
    if d.dot(plane.normal()).abs() > tol::LINEAR {
        return None;
    }
    let q = DVec2::new(d.dot(plane.x), d.dot(plane.y));
    let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
    for r in regions {
        for v in r.outer.outline() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let inside = q.cmpge(lo - tol::LINEAR).all() && q.cmple(hi + tol::LINEAR).all();
    inside.then_some(p)
}

/// The rigid motion that turns `from` into `to` about the shortest arc.
fn turn(from: DVec3, to: DVec3) -> DMat3 {
    let axis = from.cross(to);
    let angle = from.angle_between(to);
    if axis.length() <= 1e-12 {
        if from.dot(to) > 0.0 {
            DMat3::IDENTITY
        } else {
            DMat3::from_axis_angle(perpendicular(from), PI)
        }
    } else {
        DMat3::from_axis_angle(axis.normalize(), angle)
    }
}

/// Sweeps `regions` (in the frame of `plane`, as made by
/// [`crate::profile::regions`]) along `path`; see the module
/// documentation. Every region becomes one lump; with an open curve it has
/// a start cap and an end cap.
pub fn sweep(
    plane: &Plane,
    regions: &[Region],
    path: &CenterCurve,
    spec: &SweepSpec,
) -> Result<Swept, SweepError> {
    crate::diag::refused(
        module_path!(),
        "sweep",
        sweep_in(plane, regions, path, spec),
    )
}

/// [`sweep`] without the log line of a refusal.
fn sweep_in(
    plane: &Plane,
    regions: &[Region],
    path: &CenterCurve,
    spec: &SweepSpec,
) -> Result<Swept, SweepError> {
    spec.validate()?;
    if regions.is_empty() {
        return Err(SweepError::Empty);
    }
    let (segs, mitres) = prepared(path, spec)?;
    let regions = chained(regions);
    if path.closed && spec.grow != Grow::No {
        return Err(SweepError::BadInput(
            "a closed center curve with a profile that changes its size",
        ));
    }
    // Points where the frames are worked out: more where the sections turn
    // out to need more.
    let mut counts: Vec<usize> = segs.iter().map(|s| samples_of(s, spec.twist)).collect();
    loop {
        match sweep_at(
            plane,
            &regions,
            (&segs, &mitres),
            path.closed,
            spec,
            &counts,
        ) {
            Ok(swept) => return Ok(swept),
            Err(Stop::Coarse { segment }) if counts[segment] < SAMPLES_MAX => counts[segment] *= 2,
            Err(Stop::Coarse { .. }) => return Err(SweepError::Unsupported(
                "the sweep cannot be approximated closely enough (the center curve bends too fast)",
            )),
            Err(Stop::Failed(e)) => return Err(e),
        }
    }
}

/// Why a sweep with given points stopped.
enum Stop {
    /// The points of the segment are too far apart.
    Coarse {
        segment: usize,
    },
    Failed(SweepError),
}

impl From<SweepError> for Stop {
    fn from(e: SweepError) -> Stop {
        Stop::Failed(e)
    }
}

/// The sweep of `regions` along `segs` with `counts` points of each.
fn sweep_at(
    plane: &Plane,
    regions: &[Region],
    (segs, mitres): (&[PathSeg], &[Option<mitre::Mitre>]),
    closed: bool,
    spec: &SweepSpec,
    counts: &[usize],
) -> Result<Swept, Stop> {
    let mut tracks = tracks(segs, &spec.control, counts)?;
    // The mitre needs the frame that goes over the corner by the smallest turn.
    for (k, mitre) in mitres.iter().enumerate() {
        let next = &tracks[(k + 1) % tracks.len()];
        let (Some(_), Some(before)) = (mitre, tracks[k].f.last()) else {
            continue;
        };
        let last = closed && k + 1 == tracks.len();
        let over = turn(before.z_axis, next.f[0].z_axis) * *before;
        if !last && rot_gap(&over, &next.f[0]) > 1e-7 {
            return Err(SweepError::Corner { joint: k }.into());
        }
    }
    grow::sizes(&mut tracks, &spec.grow)?;
    spread_twist(&mut tracks, spec.twist);
    let (c0, t0) = segs[0].start();
    // The profile's place: moved to the start, or as it is. The point of the
    // sketch that goes to the start is the start itself when the profile
    // already lies there (its plane holds the start, within the profile's
    // extent), else the sketch's origin.
    let mut plane0 = *plane;
    let mut moved = Transform::identity();
    if spec.move_to_path {
        let n = plane.normal();
        let target = if n.dot(t0) >= 0.0 { t0 } else { -t0 };
        let r = turn(n, target);
        let pin = profile_point_at(plane, regions, c0).unwrap_or(plane.origin);
        moved = Transform {
            rot: r,
            translation: c0 - r * pin,
        };
        plane0 = Plane {
            origin: moved.point(plane.origin),
            x: r * plane.x,
            y: r * plane.y,
        };
    }
    let middle = plane0.point(centroid(regions), 0.0);
    // The anchor: the point of the curve the profile is placed at.
    let (anchor_c, anchor_f, size) = if spec.move_to_path {
        (tracks[0].c[0], tracks[0].f[0], tracks[0].size[0])
    } else {
        crossing(&tracks, &plane0, middle, &spec.control)?
    };
    let moves: Vec<Vec<Transform>> = tracks
        .iter()
        .map(|t| t.moves(anchor_c, anchor_f, size))
        .collect();
    if closed {
        let first = &moves[0][0];
        let mut last = *moves.last().and_then(|m| m.last()).expect("samples");
        // Over the corner the curve closes with.
        if let Some(Some((corner, _))) = mitres.last() {
            let (from, to) = (segs[segs.len() - 1].end().1, segs[0].start().1);
            let over = turn(from, to);
            last = Transform {
                rot: over * last.rot,
                translation: *corner + over * (last.translation - *corner),
            };
        }
        let gap = (first.rot - last.rot)
            .to_cols_array()
            .iter()
            .fold(0.0f64, |m, v| m.max(v.abs()));
        if gap > 1e-7 || first.translation.distance(last.translation) > JOIN {
            return Err(SweepError::Twisted.into());
        }
    }
    let segments: Vec<Segment> = tracks
        .into_iter()
        .zip(moves)
        .map(|(t, m)| Segment {
            seg: t.seg,
            s: t.s,
            moves: m,
        })
        .collect();
    let mut swept = build(&plane0, regions, &segments, mitres, closed)?;
    swept.about = plane0.project(anchor_c);
    rigid_ends(&mut swept, anchor_c);
    // Report the motions from the profile as given.
    if spec.move_to_path {
        swept.start = moved.then(&swept.start);
        swept.end = moved.then(&swept.end);
    }
    Ok(swept)
}

/// Takes the size out of the motions at the ends of `swept`; `anchor` is the
/// point the profile was placed at.
fn rigid_ends(swept: &mut Swept, anchor: DVec3) {
    for (place, size) in [&mut swept.start, &mut swept.end]
        .into_iter()
        .zip(&mut swept.sizes)
    {
        let share = place.rot.x_axis.length();
        if (share - 1.0).abs() > 1e-12 {
            let at = place.point(anchor);
            let rot = place.rot * (1.0 / share);
            *place = Transform {
                rot,
                translation: at - rot * anchor,
            };
            *size = share;
        }
    }
}

/// The anchor where the profile plane crosses the curve, nearest to the
/// profile's middle; the frame there from the control (for Keep angle, the
/// rotation-minimizing frame carried from the start) and the twist.
fn crossing(
    tracks: &[Track],
    plane: &Plane,
    middle: DVec3,
    control: &Control,
) -> Result<(DVec3, DMat3, f64), SweepError> {
    let n = plane.normal();
    let g = |p: DVec3| (p - plane.origin).dot(n);
    let mut best: Option<(f64, DVec3, DVec3, DMat3, [f64; 2])> = None;
    for t in tracks {
        for k in 0..t.s.len() - 1 {
            let (ga, gb) = (g(t.c[k]), g(t.c[k + 1]));
            let hit = if ga.abs() <= tol::LINEAR {
                Some(t.s[k])
            } else if gb.abs() <= tol::LINEAR {
                Some(t.s[k + 1])
            } else if ga * gb < 0.0 {
                let (mut lo, mut hi, mut glo) = (t.s[k], t.s[k + 1], ga);
                for _ in 0..80 {
                    let mid = (lo + hi) / 2.0;
                    let gm = g(t.seg.eval(mid).0);
                    if gm * glo <= 0.0 {
                        hi = mid;
                    } else {
                        lo = mid;
                        glo = gm;
                    }
                }
                Some((lo + hi) / 2.0)
            } else {
                None
            };
            if let Some(s) = hit {
                let (p, tan) = t.seg.eval(s);
                let d = p.distance(middle);
                if best.is_none_or(|b| d < b.0) {
                    // The keep-angle frame of the nearer sample, made square
                    // to the tangent here.
                    let near = if s - t.s[k] <= t.s[k + 1] - s {
                        k
                    } else {
                        k + 1
                    };
                    let part = (s - t.s[k]) / (t.s[k + 1] - t.s[k]);
                    let between = |v: &[f64]| v[k] + (v[k + 1] - v[k]) * part;
                    let own = [between(&t.turn), between(&t.size)];
                    best = Some((d, p, tan, retangent(t.f[near], tan), own));
                }
            }
        }
    }
    let (_, p, tan, kept, [turn, size]) = best.ok_or(SweepError::ProfileOffPath)?;
    let f = direct_frame(control, p, tan)?.unwrap_or(kept);
    Ok((p, twisted(f, turn), size))
}

/// A segment with the rigid motions of the profile at its samples.
struct Segment {
    seg: PathSeg,
    s: Vec<f64>,
    moves: Vec<Transform>,
}

/// The largest difference of two rotation matrices.
fn rot_gap(a: &DMat3, b: &DMat3) -> f64 {
    (*a - *b)
        .to_cols_array()
        .iter()
        .fold(0.0f64, |m, v| m.max(v.abs()))
}

/// Sweeps the profile `regions` in `plane` (chains only, see [`chained`])
/// by `segments` and glues the pieces.
fn build(
    plane: &Plane,
    regions: &[Region],
    segments: &[Segment],
    mitres: &[Option<mitre::Mitre>],
    closed: bool,
) -> Result<Swept, Stop> {
    let n0 = plane.normal();
    // The profile points that are checked for running into themselves.
    let probes: Vec<DVec3> = regions
        .iter()
        .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes))
        .flat_map(|lp| lp.outline())
        .map(|p| plane.point(p, 0.0))
        .collect();
    let mut sigma = 0.0;
    let mut pieces = Vec::with_capacity(segments.len());
    let mut approximate = false;
    for (k, sg) in segments.iter().enumerate() {
        // The profile must move through its plane, the same way everywhere.
        for i in 0..sg.moves.len() - 1 {
            let (m0, m1) = (&sg.moves[i], &sg.moves[i + 1]);
            let normal = m0.rot * n0;
            let step = m0.translation.distance(m1.translation)
                + (m1.point(probes[0]) - m0.point(probes[0])).length();
            for &p in &probes {
                let j = (m1.point(p) - m0.point(p)).dot(normal);
                if sigma == 0.0 {
                    sigma = if j > 0.0 { 1.0 } else { -1.0 };
                }
                if sigma * j <= 1e-6 * step {
                    return Err(SweepError::SelfIntersects { segment: k }.into());
                }
            }
        }
        let first = &sg.moves[0];
        let last = sg.moves.last().expect("samples");
        let plane_k = plane.transformed(first);
        let cuts = [mitres[(k + segments.len() - 1) % segments.len()], mitres[k]];
        let cut = cuts.iter().any(Option::is_some);
        let nk = plane_k.normal();
        let mut made = None;
        match &sg.seg {
            PathSeg::Line { a, b } => {
                let translation = sg.moves.iter().all(|m| rot_gap(&m.rot, &first.rot) <= 1e-9);
                let dir = (*b - *a).normalize();
                let len = (last.translation - first.translation).length();
                // A profile translated along a line is a prism: a right one along the
                // plane's normal, an oblique one (sides on elliptic cylinders and
                // extrusions, exact) otherwise. As a B-spline sweep, a thin oblique
                // tube would make every boolean with it march a free-form surface,
                // minutes for one union.
                let along = nk.dot(dir);
                if translation && along.abs() >= OBLIQUE_MIN {
                    made = Some(if cut {
                        mitre::leg(&plane_k, regions, dir, len, cuts, k)?
                    } else {
                        straight(&plane_k, regions, dir, len)
                    });
                }
            }
            PathSeg::Arc {
                center,
                axis,
                angle,
                ..
            } => {
                let turning = sg.moves.iter().zip(&sg.s).all(|(m, &s)| {
                    rot_gap(&m.rot, &(DMat3::from_axis_angle(*axis, s) * first.rot)) <= 1e-9
                });
                let on_axis = nk.dot(*axis).abs() <= 1e-9
                    && (*center - plane_k.origin).dot(nk).abs() <= tol::LINEAR;
                if turning && on_axis {
                    let origin = plane_k.project(*center);
                    let dir = DVec2::new(axis.dot(plane_k.x), axis.dot(plane_k.y));
                    match revolve(&plane_k, regions, origin, dir, *angle) {
                        Ok(r) => made = Some(r),
                        Err(RevolveError::CrossesAxis { .. }) => {
                            return Err(SweepError::SelfIntersects { segment: k }.into())
                        }
                        // Spindle tori and splines: a B-spline piece.
                        Err(_) => {}
                    }
                }
            }
            PathSeg::Curve(_) => {}
        }
        let (solid, tags) = match made {
            Some(m) => m,
            None if cut => return Err(SweepError::Corner { joint: k }.into()),
            None => {
                approximate = true;
                let pick = sections(plane, regions, sg)?.ok_or(Stop::Coarse { segment: k })?;
                let params: Vec<f64> = pick.iter().map(|&i| sg.s[i]).collect();
                let moves: Vec<Transform> = pick.iter().map(|&i| sg.moves[i]).collect();
                piece::general(plane, regions, &params, &moves, sigma)?
            }
        };
        pieces.push(glue::Piece {
            solid,
            tags,
            segment: k,
        });
    }
    let (mut solid, tags) = glue::glue(pieces, closed)?;
    if closed {
        glue::voids(&mut solid, &tags, regions)?;
    }
    check_solid(&solid).map_err(SweepError::InvalidResult)?;
    let first = &segments[0];
    let last = segments.last().expect("segments");
    Ok(Swept {
        solid,
        tags,
        start: first.moves[0],
        end: *last.moves.last().expect("samples"),
        ends: [first.seg.start(), last.seg.end()],
        sizes: [1.0; 2],
        about: DVec2::ZERO,
        approximate,
    })
}

/// The profile `regions` in `plane` moved by `length` along the unit `dir`.
fn straight(plane: &Plane, regions: &[Region], dir: DVec3, length: f64) -> (Solid, Vec<FaceTag>) {
    let along = plane.normal().dot(dir);
    let forward = along > 0.0;
    let (h0, h1) = if forward {
        (0.0, length)
    } else {
        (-length, 0.0)
    };
    let (solid, mut tags) = if along.abs() >= 1.0 - 1e-12 {
        prism(plane, regions, h0, h1)
    } else {
        // Heights along `d`, which leaves the plane on the side of its normal.
        let d = if forward { dir } else { -dir };
        crate::prism::prism_along(plane, regions, h0, h1, d)
    };
    if !forward {
        for t in &mut tags {
            *t = match std::mem::replace(t, FaceTag::Side { curve: 0 }) {
                FaceTag::StartCap { outer } => FaceTag::EndCap { outer },
                FaceTag::EndCap { outer } => FaceTag::StartCap { outer },
                side => side,
            };
        }
    }
    (solid, tags)
}

/// The smallest cosine between a straight center curve and the normal of
/// the profile plane for which a translated profile is built as an
/// oblique prism (about 89.9 degrees off the normal); flatter sweeps stay
/// B-spline pieces.
const OBLIQUE_MIN: f64 = 1e-3;

/// The samples of `sg` where a B-spline piece takes its sections: the
/// fewest for which every profile point's path, interpolated, stays within
/// [`APPROX`] of the true one. `None`: the samples are too few to tell.
fn sections(
    plane: &Plane,
    regions: &[Region],
    sg: &Segment,
) -> Result<Option<Vec<usize>>, SweepError> {
    let probes: Vec<DVec3> = regions
        .iter()
        .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes))
        .flat_map(|lp| lp.outline())
        .map(|p| plane.point(p, 0.0))
        .collect();
    let total = sg.s.len() - 1;
    let tried = std::iter::successors(Some(SECTIONS), |n| Some(2 * n));
    for n in tried.take_while(|n| 2 * n <= total) {
        let stride = total / n;
        let pick: Vec<usize> = (0..=n).map(|k| k * stride).collect();
        let params: Vec<f64> = pick.iter().map(|&i| sg.s[i]).collect();
        let mut worst = 0.0f64;
        for &p in &probes {
            let col: Vec<DVec3> = pick.iter().map(|&i| sg.moves[i].point(p)).collect();
            let curve = crate::bspline::Bspline::interpolate_at(&col, &params, 3, false)
                .map_err(|_| SweepError::Unsupported("the sweep's sections"))?;
            for i in 0..=total {
                if i % stride != 0 {
                    worst = worst.max(curve.eval(sg.s[i]).distance(sg.moves[i].point(p)));
                }
            }
            if worst > APPROX {
                break;
            }
        }
        if worst <= APPROX {
            return Ok(Some(pick));
        }
    }
    Ok(None)
}

/// The profile `regions` in `plane`, first carried by `place`, then
/// extruded along the unit `dir` by `length` (the extension of a sweep's
/// end; `dir` need not be square to the placed profile). Faces are tagged
/// as a sweep's with segment 0.
pub fn extrude_placed(
    plane: &Plane,
    regions: &[Region],
    place: &Transform,
    dir: DVec3,
    length: f64,
) -> Result<Swept, SweepError> {
    crate::diag::refused(
        module_path!(),
        "extrude_placed",
        extrude_placed_in(plane, regions, place, dir, length),
    )
}

/// [`extrude_placed`] without the log line of a refusal.
fn extrude_placed_in(
    plane: &Plane,
    regions: &[Region],
    place: &Transform,
    dir: DVec3,
    length: f64,
) -> Result<Swept, SweepError> {
    if regions.is_empty() {
        return Err(SweepError::Empty);
    }
    if !(length.is_finite() && length > JOIN) || !dir.is_finite() || dir.length() <= tol::PARAM {
        return Err(SweepError::BadInput("the extension's length or direction"));
    }
    let dir = dir.normalize();
    let regions = chained(regions);
    let a = place.point(plane.origin);
    let s: Vec<f64> = (0..=SAMPLES).map(|k| k as f64 / SAMPLES as f64).collect();
    let moves = s
        .iter()
        .map(|&x| place.then(&Transform::translation(dir * (length * x))))
        .collect();
    let segment = Segment {
        seg: PathSeg::Line {
            a,
            b: a + dir * length,
        },
        s,
        moves,
    };
    build(plane, &regions, &[segment], &[None], false).map_err(|stop| match stop {
        Stop::Failed(e) => e,
        Stop::Coarse { .. } => SweepError::Unsupported("the extension of the sweep"),
    })
}
