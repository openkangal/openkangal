// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sweeps with an implicit profile (docs/design/gsd-depth.md §3): a line, a
//! circle or a conic made anew in every plane square to the spine from the
//! guides and supports it meets there, and the explicit profile and the pipe
//! whose angle or radius follows a law.
//!
//! The spine is the first guide unless one is given. Where the guides do not
//! all reach along the spine the sheet covers the part they share.

use super::conic::Arc2;
use super::fitted::{fitted_sheet, Rims, Row, Target};
use super::options::chain_at;
use super::paths::{kept, PathLimits};
use super::tangent_points::{TangentTo, Touch};
use super::track::{turned, Rail, Track};
use super::value::Value;
use super::{Chain, Frame, SurfError};
use crate::brep::Solid;
use crate::gsd_ops::support_normal;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};
use std::rc::Rc;

/// Steps the shared part of the spine is looked for in.
const SHARE_STEPS: usize = 64;

/// The profile of a line sweep.
#[derive(Clone, Debug)]
pub enum LineShape<'a> {
    /// From the guide to a second one, `length1` beyond the first and
    /// `length2` beyond the second.
    TwoLimits { second: &'a Chain },
    /// From the guide to `middle` and as far beyond it.
    LimitMiddle { middle: &'a Chain },
    /// From the guide at an angle to the surface it lies on.
    ReferenceSurface { support: &'a Solid, angle: Value },
    /// From the guide at an angle to the line towards another curve.
    ReferenceCurve { curve: &'a Chain, angle: Value },
    /// From the guide at an angle to a direction laid into the plane of the
    /// profile.
    Draft { direction: DVec3, angle: Value },
    /// From the guide, square to it, the wall that leans by an angle against a
    /// direction however the guide climbs.
    Wall { direction: DVec3, angle: Value },
    /// From the guide to where it touches a surface.
    TangencySurface { support: &'a Solid },
}

/// The profile of a circle sweep.
#[derive(Clone, Debug)]
pub enum CircleShape<'a> {
    /// An arc of a radius from the first guide to the second.
    TwoGuidesRadius { second: &'a Chain, radius: Value },
    /// An arc about the guide, its radius and angle 0 given by a curve.
    CenterAngles {
        reference: &'a Chain,
        start: Value,
        end: Value,
    },
    /// An arc that leaves the guide tangent to the surface the guide lies on
    /// and ends on the second guide.
    TangentGuide {
        support: &'a Solid,
        second: &'a Chain,
    },
    /// An arc of a radius from the guide to where it touches a surface.
    GuideTangency { support: &'a Solid, radius: Value },
}

/// How a conic leaves (reaches) an end guide: at an angle to the surface the
/// guide lies on.
#[derive(Clone, Debug)]
pub struct Tangency<'a> {
    pub support: &'a Solid,
    /// Radians out of the surface's tangent plane.
    pub angle: f64,
}

/// A conic sweep: two guides with both tangencies and the parameter, three
/// with both tangencies, four with the first, or five.
#[derive(Clone, Debug)]
pub struct ConicSpec<'a> {
    pub guides: Vec<&'a Chain>,
    pub start: Option<Tangency<'a>>,
    pub end: Option<Tangency<'a>>,
    /// Between 0 and 1 all along, for two guides.
    pub parameter: Value,
}

/// The planes of a sweep: a spine and the guides crossing them.
#[derive(Clone)]
pub(super) struct Stations {
    track: Track,
    rails: Vec<Rail>,
    /// The first guide is the spine.
    own: bool,
    pub(super) from: f64,
    pub(super) to: f64,
    /// What shares are counted over.
    whole: [f64; 2],
    /// The sweep ends where it starts.
    closed: bool,
}

/// One plane: its frame, the guides' points in it and its share of the
/// swept part of the spine.
pub(super) struct Station {
    pub(super) frame: Frame,
    pub(super) at: Vec<DVec3>,
    pub(super) share: f64,
}

impl Station {
    /// `v` laid into the plane, of unit length.
    pub(super) fn lay(&self, v: DVec3) -> Option<DVec3> {
        let v = v - self.frame.t * v.dot(self.frame.t);
        (v.length() > 1e-9).then(|| v.normalize())
    }

    /// `v` turned by `a` about the spine.
    fn turn(&self, v: DVec3, a: f64) -> DVec3 {
        let t = self.frame.t;
        v * a.cos() + t.cross(v) * a.sin() + t * (v.dot(t) * (1.0 - a.cos()))
    }

    /// The angle from `a` to `b` about the spine, in `(-π, π]`.
    fn angle(&self, a: DVec3, b: DVec3) -> f64 {
        a.cross(b).dot(self.frame.t).atan2(a.dot(b))
    }

    fn flat(&self, p: DVec3) -> DVec2 {
        let d = p - self.frame.at;
        DVec2::new(d.dot(self.frame.r), d.dot(self.frame.t.cross(self.frame.r)))
    }

    fn lift(&self, q: DVec2) -> DVec3 {
        self.frame.at + self.frame.r * q.x + self.frame.t.cross(self.frame.r) * q.y
    }
}

/// Where along the sweep of `guides` its planes pass nearest `points`: 0 at the
/// start of the part between the limits, 1 at its end.
pub fn shares(
    guides: &[&Chain],
    spine: Option<&Chain>,
    limits: &PathLimits,
    points: &[DVec3],
) -> Result<Vec<f64>, SurfError> {
    let mut stations = Stations::new(guides, spine)?;
    if limits.iter().any(Option::is_some) {
        stations.keep(limits)?;
    }
    let [from, to] = stations.whole;
    let share = |p: &DVec3| (stations.track.nearest(*p) - from) / (to - from);
    Ok(points.iter().map(|p| share(p).clamp(0.0, 1.0)).collect())
}

impl Stations {
    pub(super) fn new(guides: &[&Chain], spine: Option<&Chain>) -> Result<Stations, SurfError> {
        let first = *guides.first().ok_or(SurfError::Empty)?;
        let track = Track::new(spine.unwrap_or(first))?;
        let length = track.length();
        let mut out = Stations {
            track,
            rails: guides.iter().map(|g| Rail::new(g)).collect(),
            own: spine.is_none(),
            from: 0.0,
            to: length,
            whole: [0.0, length],
            closed: false,
        };
        out.closed = out.track.closed;
        // The longest run of planes every guide crosses.
        let at = |k: usize| length * k as f64 / SHARE_STEPS as f64;
        let ok: Vec<bool> = (0..=SHARE_STEPS)
            .map(|k| out.points(at(k)).is_some())
            .collect();
        if ok.iter().all(|x| *x) {
            return Ok(out);
        }
        let mut best = (0, 0);
        let mut k = 0;
        while k <= SHARE_STEPS {
            let run = ok[k..].iter().take_while(|x| **x).count();
            if run > best.1 {
                best = (k, run);
            }
            k += run.max(1);
        }
        if best.1 < 2 || out.track.closed {
            return Err(SurfError::GuidesApart);
        }
        let edge = |good: f64, bad: f64| {
            let (mut good, mut bad) = (good, bad);
            for _ in 0..50 {
                let mid = 0.5 * (good + bad);
                if out.points(mid).is_some() {
                    good = mid;
                } else {
                    bad = mid;
                }
            }
            good
        };
        let (lo, hi) = (best.0, best.0 + best.1 - 1);
        let from = if lo == 0 {
            0.0
        } else {
            edge(at(lo), at(lo - 1))
        };
        let to = if hi == SHARE_STEPS {
            length
        } else {
            edge(at(hi), at(hi + 1))
        };
        (out.from, out.to) = (from, to);
        out.whole = [from, to];
        Ok(out)
    }

    /// The stretch between two lengths, its shares still those of the whole.
    pub(super) fn part(&self, [from, to]: [f64; 2]) -> Stations {
        Stations {
            from,
            to,
            closed: false,
            ..self.clone()
        }
    }

    /// The bend of the path at a length.
    pub(super) fn bend(&self, s: f64) -> DVec3 {
        self.track.curvature(s)
    }

    pub(super) fn on_path(&self, s: f64) -> DVec3 {
        self.track.arc.at(s).0
    }

    /// Lengths close enough together to see every change of the path.
    pub(super) fn places(&self) -> Vec<f64> {
        let (from, to) = (self.from, self.to);
        let mut out: Vec<f64> = (0..=SHARE_STEPS)
            .map(|k| from + (to - from) * k as f64 / SHARE_STEPS as f64)
            .collect();
        for w in self.track.arc.knots().windows(2) {
            out.extend((0..=8).map(|k| w[0] + (w[1] - w[0]) * f64::from(k) / 8.0));
        }
        out.retain(|s| (from..=to).contains(s));
        out.sort_by(f64::total_cmp);
        out.dedup();
        out
    }

    /// Only the part between the limits on the spine.
    pub(super) fn keep(&mut self, limits: &PathLimits) -> Result<(), SurfError> {
        let [lo, hi] = kept(&self.track.arc, self.closed, limits)?;
        (self.from, self.to) = (self.from.max(lo), self.to.min(hi));
        self.whole = [self.from, self.to];
        self.closed = false;
        if self.to - self.from <= tol::LINEAR {
            return Err(SurfError::PathLimit);
        }
        Ok(())
    }

    fn points(&self, s: f64) -> Option<(Frame, Vec<DVec3>)> {
        let f = self.track.frame(s);
        let at = self
            .rails
            .iter()
            .enumerate()
            .map(|(k, r)| {
                if k == 0 && self.own {
                    Some(f.at)
                } else {
                    r.cross(&f, 0.0, f.at)
                }
            })
            .collect::<Option<Vec<_>>>()?;
        Some((f, at))
    }

    pub(super) fn station(&self, s: f64) -> Result<Station, SurfError> {
        let share = (s - self.whole[0]) / (self.whole[1] - self.whole[0]);
        let (frame, at) = self.points(s).ok_or(SurfError::NoShape { at: share })?;
        Ok(Station { frame, at, share })
    }

    /// The sheet whose rows are the profiles `shape` makes.
    pub(super) fn sheet<'a>(
        &'a self,
        shape: &'a dyn Fn(&Station) -> Option<Row<'a>>,
        columns: Vec<[f64; 2]>,
        closed_u: bool,
        ruled: bool,
    ) -> Result<Solid, SurfError> {
        let row = |s: f64| -> Result<Row<'a>, SurfError> {
            let st = self.station(s)?;
            shape(&st).ok_or(SurfError::NoShape { at: st.share })
        };
        // A patch between every two joints of the spine.
        let mut cuts = vec![self.from];
        cuts.extend(
            self.track
                .arc
                .joints()
                .into_iter()
                .filter(|&x| x > self.from + 1e-6 && x < self.to - 1e-6),
        );
        cuts.push(self.to);
        fitted_sheet(&Target {
            row: &row,
            columns: columns.iter().map(|c| c.to_vec()).collect(),
            rows: cuts.windows(2).map(<[f64]>::to_vec).collect(),
            closed_u,
            closed_v: self.closed,
            ruled,
            rims: Rims::default(),
        })
    }
}

fn segment<'a>(a: DVec3, b: DVec3) -> Option<Row<'a>> {
    (a.distance(b) > tol::LINEAR).then(|| Rc::new(move |u: f64| a.lerp(b, u)) as Row<'a>)
}

/// The arc about `o` from `a` by the signed angle `turn`.
fn arc<'a>(st: &Station, o: DVec3, a: DVec3, turn: f64) -> Row<'a> {
    let t = st.frame.t;
    let x = a - o;
    let y = t.cross(x);
    Rc::new(move |u: f64| {
        let (s, c) = (turn * u).sin_cos();
        o + x * c + y * s
    })
}

/// The line sweep `shape` from `guide`, `length1` one way and `length2` the
/// other (not used to a middle curve or a touched surface). `solution` turns
/// the line to the other side (its lowest bit).
pub fn sweep_line_shape(
    guide: &Chain,
    spine: Option<&Chain>,
    shape: &LineShape<'_>,
    length1: &Value,
    length2: &Value,
    solution: u32,
) -> Result<Solid, SurfError> {
    let by_length = !matches!(
        shape,
        LineShape::TwoLimits { .. }
            | LineShape::LimitMiddle { .. }
            | LineShape::TangencySurface { .. }
    );
    if by_length && length1.is_zero() && length2.is_zero() {
        return Err(SurfError::Length);
    }
    let guides: Vec<&Chain> = match shape {
        LineShape::TwoLimits { second } => vec![guide, second],
        LineShape::LimitMiddle { middle } => vec![guide, middle],
        LineShape::ReferenceCurve { curve, .. } => vec![guide, curve],
        _ => vec![guide],
    };
    let stations = Stations::new(&guides, spine)?;
    let touch = match shape {
        LineShape::TangencySurface { support } => Some(TangentTo::new(support)),
        _ => None,
    };
    let side = if solution % 2 == 0 { 1.0 } else { -1.0 };
    // The unit direction of the rulings by length.
    let ruling = |st: &Station| -> Option<DVec3> {
        let a = st.at[0];
        match shape {
            LineShape::ReferenceSurface { support, angle } => {
                let n = support_normal(support, a)?.0;
                let along = st.lay(n.cross(st.frame.t))? * side;
                let up = st.lay(n)?;
                let x = angle.at(st.share);
                Some(along * x.cos() + up * x.sin())
            }
            LineShape::ReferenceCurve { angle, .. } => {
                Some(st.turn(st.lay(st.at[1] - a)?, side * angle.at(st.share)))
            }
            LineShape::Draft { direction, angle } => {
                Some(st.turn(st.lay(*direction)?, side * angle.at(st.share)))
            }
            LineShape::Wall { direction, angle } => {
                let t = st.frame.t;
                let d = direction.try_normalize()?;
                let e = st.lay(d)?;
                // The most the wall can lean while it holds the guide.
                let q = angle.at(st.share).sin() / d.dot(e);
                if !(q.abs() <= 1.0) {
                    return None;
                }
                let normal = e * q + t.cross(e) * (side * (1.0 - q * q).sqrt());
                let l = normal.cross(t);
                Some(if l.dot(d) < 0.0 { -l } else { l })
            }
            _ => None,
        }
    };
    let make = |st: &Station| -> Option<Row<'_>> {
        let a = st.at[0];
        match shape {
            LineShape::TwoLimits { .. } => {
                let b = st.at[1];
                let d = (b - a).try_normalize()?;
                segment(a - d * length1.at(st.share), b + d * length2.at(st.share))
            }
            LineShape::LimitMiddle { .. } => segment(a, 2.0 * st.at[1] - a),
            LineShape::TangencySurface { .. } => {
                let b = touch.as_ref()?.line(&st.frame, a, side)?;
                segment(a, b.at)
            }
            _ => {
                let d = ruling(st)?;
                segment(a + d * length1.at(st.share), a - d * length2.at(st.share))
            }
        }
    };
    stations.sheet(&make, vec![[0.0, 1.0]], false, true)
}

/// The circle sweep `shape` from `guide` (its centre curve for
/// [`CircleShape::CenterAngles`]). Bit 0 of `solution` takes the centre on
/// the other side, bit 1 the rest of the circle.
pub fn sweep_circle_shape(
    guide: &Chain,
    spine: Option<&Chain>,
    shape: &CircleShape<'_>,
    solution: u32,
) -> Result<Solid, SurfError> {
    let guides: Vec<&Chain> = match shape {
        CircleShape::TwoGuidesRadius { second, .. } | CircleShape::TangentGuide { second, .. } => {
            vec![guide, second]
        }
        CircleShape::CenterAngles { reference, .. } => vec![guide, reference],
        CircleShape::GuideTangency { .. } => vec![guide],
    };
    let stations = Stations::new(&guides, spine)?;
    let touch = match shape {
        CircleShape::GuideTangency { support, .. } => Some(TangentTo::new(support)),
        _ => None,
    };
    let side = if solution % 2 == 0 { 1.0 } else { -1.0 };
    let rest = solution / 2 % 2 == 1;
    let whole = |turn: f64| {
        if rest {
            turn - TAU * turn.signum()
        } else {
            turn
        }
    };
    let radius_at = |r: &Value, st: &Station| {
        let r = r.at(st.share);
        (r.is_finite() && r > tol::LINEAR).then_some(r)
    };
    let make = |st: &Station| -> Option<Row<'_>> {
        let a = st.at[0];
        let t = st.frame.t;
        match shape {
            CircleShape::TwoGuidesRadius { radius, .. } => {
                let b = st.at[1];
                let r = radius_at(radius, st)?;
                let half = 0.5 * a.distance(b);
                let high = r * r - half * half;
                if high < 0.0 || half <= tol::LINEAR {
                    return None;
                }
                let o = 0.5 * (a + b) + t.cross((b - a).normalize()) * (side * high.sqrt());
                // On a half circle the side says which half.
                let mut turn = st.angle(a - o, b - o);
                if turn.abs() > PI - 1e-9 {
                    turn = PI * side;
                }
                Some(arc(st, o, a, whole(turn)))
            }
            CircleShape::CenterAngles { start, end, .. } => {
                let x = st.at[1] - a;
                let (from, to) = (start.at(st.share), end.at(st.share));
                if x.length() <= tol::LINEAR || (to - from).abs() <= tol::ANGULAR {
                    return None;
                }
                Some(arc(st, a, a + st.turn(x, from), to - from))
            }
            CircleShape::TangentGuide { support, .. } => {
                let chord = st.at[1] - a;
                let n = support_normal(support, a)?.0;
                let d = st.lay(n.cross(t))?;
                let d = if chord.dot(d) < 0.0 { -d } else { d } * side;
                let e = t.cross(d);
                let high = chord.dot(e);
                if high.abs() <= 1e-9 * chord.length() {
                    // The second guide is straight ahead: no arc, a line.
                    return if chord.dot(d) > 0.0 {
                        segment(a, st.at[1])
                    } else {
                        None
                    };
                }
                let o = a + e * (chord.length_squared() / (2.0 * high));
                let turn = st.angle(a - o, st.at[1] - o);
                // From the guide along `d`.
                let turn = if high > 0.0 {
                    turn.rem_euclid(TAU)
                } else {
                    turn.rem_euclid(TAU) - TAU
                };
                Some(arc(st, o, a, turn))
            }
            CircleShape::GuideTangency { radius, .. } => {
                let r = radius_at(radius, st)?;
                let Touch { at, centre } = touch.as_ref()?.circle(&st.frame, a, r, side)?;
                Some(arc(st, centre, a, whole(st.angle(a - centre, at - centre))))
            }
        }
    };
    let round = matches!(shape, CircleShape::CenterAngles { start, end, .. }
    if (0..=16).all(|k| {
        let x = f64::from(k) / 16.0;
        ((end.at(x) - start.at(x)).abs() - TAU).abs() <= 1e-9
    }));
    let columns = if round {
        vec![[0.0, 0.5], [0.5, 1.0]]
    } else {
        vec![[0.0, 1.0]]
    };
    stations.sheet(&make, columns, round, false)
}

/// The conic sweep `spec`: the first and the last guide bound it.
pub fn sweep_conic(spec: &ConicSpec<'_>, spine: Option<&Chain>) -> Result<Solid, SurfError> {
    let n = spec.guides.len();
    let tangencies = usize::from(spec.start.is_some()) + usize::from(spec.end.is_some());
    let given = match n {
        2 | 3 => tangencies == 2,
        4 => spec.start.is_some() && tangencies == 1,
        5 => tangencies == 0,
        _ => false,
    };
    let between = (0..=64).all(|k| {
        let x = spec.parameter.at(f64::from(k) / 64.0);
        x > 0.0 && x < 1.0
    });
    if !given || !between {
        return Err(SurfError::ConicSpec);
    }
    let stations = Stations::new(&spec.guides, spine)?;
    let tangent = |st: &Station, y: &Option<Tangency<'_>>, p: DVec3| -> Option<DVec2> {
        let y = y.as_ref()?;
        let n = support_normal(y.support, p)?.0;
        let d = st.turn(st.lay(n.cross(st.frame.t))?, y.angle);
        let r = st.frame.r;
        Some(DVec2::new(d.dot(r), d.dot(st.frame.t.cross(r))))
    };
    let make = |st: &Station| -> Option<Row<'_>> {
        let q: Vec<DVec2> = st.at.iter().map(|&p| st.flat(p)).collect();
        let (a, b) = (q[0], q[n - 1]);
        let ends = || {
            Some((
                tangent(st, &spec.start, st.at[0])?,
                tangent(st, &spec.end, st.at[n - 1])?,
            ))
        };
        let made = match n {
            2 => {
                let (ta, tb) = ends()?;
                Arc2::tangents(a, ta, b, tb, spec.parameter.at(st.share))?
            }
            3 => {
                let (ta, tb) = ends()?;
                Arc2::through(a, ta, q[1], b, tb)?
            }
            4 => Arc2::fitted(&q, Some(tangent(st, &spec.start, st.at[0])?))?,
            _ => Arc2::fitted(&q, None)?,
        };
        let plane = Station {
            frame: st.frame,
            at: Vec::new(),
            share: st.share,
        };
        Some(Rc::new(move |u: f64| plane.lift(made.eval(u))))
    };
    stations.sheet(&make, vec![[0.0, 1.0]], false, false)
}

/// The explicit sweep of `profile` along `guide`, turned about it by
/// `angle`; the profile's planes square to `spine` when there is one.
pub fn sweep_explicit_law(
    profile: &Chain,
    guide: &Chain,
    spine: Option<&Chain>,
    angle: &Value,
) -> Result<Solid, SurfError> {
    let stations = Stations::new(&[guide], spine)?;
    let first = stations.station(stations.from)?;
    let start = Frame {
        at: first.at[0],
        ..first.frame
    };
    let n = profile.curves.len();
    let make = |st: &Station| -> Option<Row<'_>> {
        let a = angle.at(st.share);
        if !a.is_finite() {
            return None;
        }
        let here = Frame {
            at: st.at[0],
            ..turned(&st.frame, a)
        };
        let m = here.matrix() * start.matrix().transpose();
        Some(Rc::new(move |u: f64| {
            // Past the seam of a closed profile halved in two.
            here.at + m * (chain_at(profile, u) - start.at)
        }))
    };
    let columns = if profile.closed && n == 1 {
        vec![[0.0, 0.5], [0.5, 1.0]]
    } else {
        (0..n).map(|k| [k as f64, k as f64 + 1.0]).collect()
    };
    stations.sheet(&make, columns, profile.closed, false)
}

/// The pipe about `center` whose radius follows `radius`.
pub fn sweep_pipe_law(
    center: &Chain,
    spine: Option<&Chain>,
    radius: &Value,
) -> Result<Solid, SurfError> {
    if (0..=64).any(|k| {
        let r = radius.at(f64::from(k) / 64.0);
        !(r.is_finite() && r > tol::LINEAR)
    }) {
        return Err(SurfError::Radius);
    }
    let stations = Stations::new(&[center], spine)?;
    let make = |st: &Station| -> Option<Row<'_>> {
        let r = radius.at(st.share);
        Some(arc(st, st.at[0], st.at[0] + st.frame.r * r, TAU))
    };
    stations.sheet(&make, vec![[0.0, 0.5], [0.5, 1.0]], true, false)
}
