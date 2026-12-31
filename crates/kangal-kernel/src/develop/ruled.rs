// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat picture of a free-form or swept surface that bends one way only
//! (docs/design/develop.md).
//!
//! Such a surface is made of straight lines, its rulings, along each of which
//! its normal stays (Pottmann and Wallner, *Computational Line Geometry*;
//! Patrikalakis and Maekawa, *Shape Interrogation for Computer Aided Design and
//! Manufacturing*). They are followed over the surface, and one curve that
//! crosses all of them is laid flat: its length and the turn of the rulings
//! against it, which are measured within the surface, stay. A point then lies
//! on its ruling as far from that curve as on the surface.
//!
//! Whether it bends one way is judged twice: by the product of the principal
//! curvatures before, and by the lengths of the finished picture.

use super::crossing::crossing;
use super::DevelopError;
use crate::bspline::BsplineCurve;
use crate::gsd_ops::analysis::curvatures;
use crate::surface::Surface;
use glam::{DVec2, DVec3};

/// The most a length may change: a tenth of a millimetre in a metre.
pub(super) const STRETCH: f64 = 1e-4;
/// A bend below this over the size of the surface has no direction.
const FLAT: f64 = 1e-5;
/// How far a flat stretch may reach between two bent ones, by the size: the
/// place where an S turns over is one ruling, not an area.
const FLAT_REACH: f64 = 0.03;
/// How far a point may be off its ruling, by the size.
const OFF: f64 = 1e-5;
/// The shortest step from ruling to ruling, by the size: what is left at a
/// corner.
const SHORTEST: f64 = 1e-6;
/// Steps over the size of the surface, more until the picture is right.
const STEPS: [usize; 4] = [128, 256, 512, 1024];
/// Rulings a closed surface is read on past either end of its turn: a spline is
/// least exact at its ends, and a curve that goes on round would have a kink
/// there.
const PAST: usize = 6;
/// Most rulings followed.
const MOST: usize = 8192;

#[derive(Debug)]
pub(super) struct Ruled {
    surface: Surface,
    size: f64,
    /// A curve across the rulings and their directions, by one parameter.
    base: BsplineCurve,
    ways: BsplineCurve,
    /// The flat place of the curve, and in `z` the angle of the ruling there.
    flat: BsplineCurve,
    nodes: Vec<Node>,
    /// 1 or -1: the side the base runs to, seen along the ruling with the
    /// normal up.
    side: f64,
    round: Option<Round>,
}

/// A ruling in the table.
#[derive(Clone, Copy, Debug)]
struct Node {
    s: f64,
    point: DVec3,
    way: DVec3,
    flat: DVec2,
    angle: f64,
    /// The parameter that is counted round a closed surface.
    turned: f64,
}

/// A closed surface: the direction it is closed in, its period, and what a
/// turn does to the flat picture.
#[derive(Clone, Copy, Debug)]
struct Round {
    dir: usize,
    period: f64,
    angle: f64,
    shift: DVec2,
}

impl Round {
    fn once(&self, q: DVec2) -> DVec2 {
        DVec2::from_angle(self.angle).rotate(q) + self.shift
    }

    fn back(&self, q: DVec2) -> DVec2 {
        DVec2::from_angle(-self.angle).rotate(q - self.shift)
    }

    fn times(&self, mut q: DVec2, n: i64) -> DVec2 {
        for _ in 0..n.unsigned_abs() {
            q = if n > 0 { self.once(q) } else { self.back(q) };
        }
        q
    }
}

/// The frame of the ruling at a parameter, on the surface and flat.
struct Place {
    point: DVec3,
    way: DVec3,
    across: DVec3,
    flat: DVec2,
    flat_way: DVec2,
}

/// The surface seen as a sheet: where it is read and how large it is.
struct Sheet<'a> {
    surface: &'a Surface,
    lo: DVec2,
    hi: DVec2,
    period: [Option<f64>; 2],
    /// Places all over it.
    grid: Vec<DVec2>,
    size: f64,
}

/// A ruling as it was found.
#[derive(Clone, Copy)]
pub(super) struct Line {
    uv: DVec2,
    pub(super) point: DVec3,
    /// `None` in a flat stretch.
    way: Option<DVec3>,
}

impl<'a> Sheet<'a> {
    fn of(surface: &'a Surface) -> Option<Sheet<'a>> {
        let d = surface.domain();
        let (lo, hi) = (DVec2::new(d.u[0], d.v[0]), DVec2::new(d.u[1], d.v[1]));
        if !(lo.is_finite() && hi.is_finite() && hi.x > lo.x && hi.y > lo.y) {
            return None;
        }
        let places = |dir: usize| {
            let spans = match surface {
                Surface::Bspline(b) => b.breaks(dir).len().saturating_sub(1),
                _ => 1,
            };
            let n = (3 * spans).clamp(12, 48);
            (0..=n).map(move |k| lo[dir] + (hi[dir] - lo[dir]) * k as f64 / n as f64)
        };
        let vs: Vec<f64> = places(1).collect();
        let grid: Vec<DVec2> = places(0)
            .flat_map(|u| vs.iter().map(move |&v| DVec2::new(u, v)))
            .collect();
        let points = grid.iter().map(|&uv| surface.eval(uv));
        let (a, b) = points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), p| {
            (a.min(p), b.max(p))
        });
        let size = a.distance(b);
        (size.is_finite() && size > 0.0).then_some(Sheet {
            surface,
            lo,
            hi,
            period: [d.u_period, d.v_period],
            grid,
            size,
        })
    }

    /// Half its smaller width, about.
    fn half_width(&self) -> f64 {
        let middle = 0.5 * (self.lo + self.hi);
        let long = |dir: usize| -> f64 {
            let at = |k: usize| {
                let mut uv = middle;
                uv[dir] = self.lo[dir] + (self.hi[dir] - self.lo[dir]) * k as f64 / 32.0;
                self.surface.eval(uv)
            };
            (0..32).map(|k| at(k).distance(at(k + 1))).sum()
        };
        0.5 * long(0).min(long(1))
    }

    fn holds(&self, uv: DVec2) -> bool {
        (0..2).all(|d| self.period[d].is_some() || (uv[d] >= self.lo[d] && uv[d] <= self.hi[d]))
    }

    /// The direction the surface does not bend in, turned the way of `like`.
    fn way(&self, uv: DVec2, like: Option<DVec3>) -> Option<DVec3> {
        let c = curvatures(self.surface, uv, self.surface.normal(uv))?;
        let (way, bend) = match c.min.abs() < c.max.abs() {
            true => (c.min_dir, c.max.abs()),
            false => (c.max_dir, c.min.abs()),
        };
        if bend * self.size <= FLAT || !(way.length() > 0.5) {
            return None;
        }
        Some(match like {
            Some(l) if l.dot(way) < 0.0 => -way,
            _ => way,
        })
    }

    /// The parameters of the step `by` in the tangent plane at `uv`.
    fn step(&self, uv: DVec2, by: DVec3) -> Option<DVec2> {
        let [su, sv] = self.surface.d1(uv);
        let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
        let det = e * g - f * f;
        if !(det > 1e-12 * e * g) {
            return None;
        }
        let (a, b) = (su.dot(by), sv.dot(by));
        Some(uv + DVec2::new(g * a - f * b, e * b - f * a) / det)
    }

    /// The parameters of `p`, a place of the surface near `uv`; `None` off
    /// the surface.
    fn at(&self, mut uv: DVec2, p: DVec3) -> Option<DVec2> {
        for _ in 0..12 {
            let off = p - self.surface.eval(uv);
            let next = self.step(uv, off)?;
            let moved = self.surface.eval(next).distance(self.surface.eval(uv));
            uv = next;
            if !self.holds(uv) {
                return None;
            }
            if moved < 1e-9 * self.size {
                break;
            }
        }
        (self.surface.eval(uv).distance(p) <= 1e-3 * self.size).then_some(uv)
    }

    /// The middle of the ruling through `uv`, within the surface.
    fn middle(&self, uv: DVec2, way: DVec3) -> DVec2 {
        let from = self.surface.eval(uv);
        let reach = |sign: f64| {
            let (mut far, mut there) = (0.0, uv);
            let mut step = self.size / 8.0;
            while step > 1e-3 * self.size {
                match self.at(there, from + way * sign * (far + step)) {
                    Some(next) => (far, there) = (far + step, next),
                    None => step *= 0.5,
                }
                if far > 2.0 * self.size {
                    break;
                }
            }
            sign * far
        };
        let half = 0.5 * (reach(1.0) + reach(-1.0));
        self.at(uv, from + way * half).unwrap_or(uv)
    }

    fn line(&self, uv: DVec2, like: Option<DVec3>) -> Line {
        let way = self.way(uv, like);
        let uv = match way.or(like) {
            Some(w) => self.middle(uv, w),
            None => uv,
        };
        // Read again there: it is the same ruling, better known.
        let way = self.way(uv, way.or(like)).or(way);
        Line {
            uv,
            point: self.surface.eval(uv),
            way,
        }
    }

    /// The rulings from `start` on to one side, `start` not among them; round
    /// a closed surface until it comes again.
    fn follow(&self, start: Line, side: f64, steps: usize) -> Result<Vec<Line>, DevelopError> {
        let full = self.size / steps as f64;
        let (mut step, mut flat) = (full, 0.0);
        let mut like = start.way.ok_or(DevelopError::FlatPart)?;
        let (mut last, mut out) = (start, Vec::new());
        while step > SHORTEST * self.size {
            if out.len() > MOST {
                return Err(DevelopError::Unread);
            }
            let across = self.surface.normal(last.uv).cross(like) * side;
            let uv = self.step(last.uv, across * step);
            let next = (uv.filter(|&uv| self.holds(uv))).map(|uv| self.line(uv, Some(like)));
            // Two rulings that turn far from each other are not neighbours.
            let near = |l: &Line| l.way.is_none_or(|w| w.dot(like) > 0.95);
            let Some(next) = next.filter(|l| near(l) && l.point.is_finite()) else {
                step *= 0.5;
                continue;
            };
            let whole = (0..2).find_map(|d| {
                let period = self.period[d]?;
                let gone = next.uv[d] - start.uv[d];
                (gone.abs() >= period).then_some((d, period * gone.signum()))
            });
            if let Some((d, turn)) = whole {
                // One that comes back turned over has one side only.
                if start.way.is_some_and(|w| w.dot(like) < 0.0) {
                    return Err(DevelopError::Unread);
                }
                let mut again = start;
                again.uv[d] += turn;
                if last.point.distance(start.point) < 0.3 * full && out.len() > 4 {
                    out.pop();
                }
                out.push(again);
                return Ok(out);
            }
            flat = match next.way {
                Some(_) => 0.0,
                None => flat + step,
            };
            if flat > FLAT_REACH * self.size {
                return Err(DevelopError::FlatPart);
            }
            like = next.way.unwrap_or(like);
            last = next;
            out.push(next);
            step = (1.5 * step).min(full);
        }
        Ok(out)
    }
}

/// What a free-form or swept surface is.
pub(super) enum Found {
    /// Flat all over: the plane it lies in.
    Flat {
        origin: DVec3,
        x: DVec3,
        y: DVec3,
    },
    Ruled(Box<Ruled>),
}

/// The flat picture of `surface`, or why it has none.
pub(super) fn find(surface: &Surface) -> Result<Found, DevelopError> {
    let sheet = Sheet::of(surface).ok_or(DevelopError::NotDevelopable)?;
    let (mut both, mut bend, mut start) = (0.0_f64, 0.0_f64, None);
    for &uv in &sheet.grid {
        let Some(c) = curvatures(surface, uv, surface.normal(uv)) else {
            continue;
        };
        both = both.max(c.gaussian().abs());
        let most = c.min.abs().max(c.max.abs());
        bend = bend.max(most);
        // The start: well bent, and well inside.
        let share = (uv - sheet.lo) / (sheet.hi - sheet.lo);
        let inside = share.min(1.0 - share).min_element();
        if inside > 0.0 && start.is_none_or(|s: (f64, DVec2)| most * inside > s.0) {
            start = Some((most * inside, uv));
        }
    }
    // The rim of a disc of radius r on a surface with the product K of its
    // bends is shorter by the part K r²/6 than that of a flat one.
    let share = both * sheet.half_width().powi(2) / 6.0;
    if share > STRETCH {
        return Err(DevelopError::Stretches { share });
    }
    let (_, start) = start.ok_or(DevelopError::NotDevelopable)?;
    if bend * sheet.size <= FLAT {
        let n = surface.normal(start);
        let x = surface.d1(start)[0].normalize();
        return Ok(Found::Flat {
            origin: surface.eval(start),
            x,
            y: n.cross(x),
        });
    }
    let mut why = DevelopError::Unread;
    for steps in STEPS {
        if crate::interrupt::stopped() {
            return Err(DevelopError::Unread);
        }
        match Ruled::of(&sheet, start, steps) {
            Ok(made) => return Ok(Found::Ruled(Box::new(made))),
            Err(DevelopError::FlatPart) => return Err(DevelopError::FlatPart),
            Err(e) => why = e,
        }
    }
    // Rulings are lost where it bends the other way about as much, slightly as
    // it may be: laid flat along straight lines, lengths change at its rim by
    // K r²/2.
    let rim = 3.0 * share;
    match why {
        DevelopError::Unread if rim > STRETCH => Err(DevelopError::Stretches { share: rim }),
        why => Err(why),
    }
}

/// Two points and weights of Gauss over 0 to 1.
const GAUSS: [f64; 2] = [0.211_324_865_405_187_1, 0.788_675_134_594_812_9];

impl Ruled {
    fn of(sheet: &Sheet, start: DVec2, steps: usize) -> Result<Ruled, DevelopError> {
        let first = sheet.line(start, None);
        let ahead = sheet.follow(first, 1.0, steps)?;
        // Round once, or on to both borders.
        let round = ahead.last().and_then(|last| {
            (0..2).find_map(|dir| {
                let period = sheet.period[dir]?;
                let gone = last.uv[dir] - first.uv[dir];
                ((gone.abs() - period).abs() <= 1e-9 * period).then_some((dir, period))
            })
        });
        let mut lines: Vec<Line> = match round {
            Some(_) => Vec::new(),
            None => sheet.follow(first, -1.0, steps)?,
        };
        lines.reverse();
        let mut middle = lines.len();
        lines.push(first);
        lines.extend(ahead);
        if lines.len() < 5 {
            return Err(DevelopError::Unread);
        }
        let dir = round.map_or(0, |r| r.0);
        let mut past = 0;
        if round.is_some() {
            // The first and the last are the same ruling, a turn apart.
            let m = lines.len() - 1;
            past = PAST.min(m);
            let turn = lines[m].uv - lines[0].uv;
            let moved = |l: &Line, by: DVec2| Line {
                uv: l.uv + by,
                ..*l
            };
            let after: Vec<Line> = (lines[1..=past].iter()).map(|l| moved(l, turn)).collect();
            let before: Vec<Line> = (lines[m - past..m].iter())
                .map(|l| moved(l, -turn))
                .collect();
            lines.splice(0..0, before);
            lines.extend(after);
            middle += past;
        }
        let ways = filled(&lines)?;
        let points = crossing(&lines, &ways, middle, round.is_some())?;
        let mut at = vec![0.0];
        for w in points.windows(2) {
            let long = w[0].distance(w[1]);
            if !(long > 1e-12 * sheet.size) {
                return Err(DevelopError::Unread);
            }
            at.push(at[at.len() - 1] + long);
        }
        let through = |points: &[DVec3]| {
            BsplineCurve::interpolate_on_nodes(points, &at).map_err(|_| DevelopError::Unread)
        };
        let (base, turned) = (through(&points)?, through(&ways)?);
        let normal = sheet.surface.normal(first.uv);
        let ahead = base.d1(at[middle]);
        let mut made = Ruled {
            surface: sheet.surface.clone(),
            size: sheet.size,
            flat: base.clone(),
            base,
            ways: turned,
            nodes: Vec::new(),
            side: normal.cross(ways[middle]).dot(ahead).signum(),
            round: None,
        };
        let (mut flat, mut angle) = (DVec2::ZERO, 0.0);
        for (k, line) in lines.iter().enumerate() {
            if k > 0 {
                (flat, angle) = made.onward(at[k - 1], at[k], flat, angle);
            }
            made.nodes.push(Node {
                s: at[k],
                point: points[k],
                way: ways[k],
                flat,
                angle,
                turned: line.uv[dir],
            });
        }
        let picture: Vec<DVec3> = made.nodes.iter().map(|n| n.flat.extend(n.angle)).collect();
        made.flat = through(&picture)?;
        made.nodes.truncate(lines.len() - past);
        made.nodes.drain(..past);
        if let Some((dir, period)) = round {
            made.round = Some(made.once_round(dir, period));
        }
        made.check(sheet)?;
        Ok(made)
    }

    /// What a turn does: the first and the last ruling are the same one.
    fn once_round(&self, dir: usize, period: f64) -> Round {
        let (a, b) = (self.nodes[0], self.nodes[self.nodes.len() - 1]);
        // Counted the way the parameter grows.
        let (a, b) = if b.turned > a.turned { (a, b) } else { (b, a) };
        let to = b.flat + DVec2::from_angle(b.angle) * (a.point - b.point).dot(b.way);
        let angle = b.angle - a.angle;
        Round {
            dir,
            period,
            angle,
            shift: to - DVec2::from_angle(angle).rotate(a.flat),
        }
    }

    /// The base at `s`: its point, the ruling, the direction square to it in
    /// the surface, and how both move there: the base along and across the
    /// ruling, and the ruling's turn.
    fn moving(&self, s: f64) -> (DVec3, DVec3, DVec3, DVec2, f64) {
        let [point, d, _] = self.base.ders(s);
        let [raw, turning, _] = self.ways.ders(s);
        let way = raw.normalize_or_zero();
        let across = (d - way * d.dot(way)).normalize_or_zero() * self.side;
        let turn = turning.dot(across) / raw.length();
        (
            point,
            way,
            across,
            DVec2::new(d.dot(way), d.dot(across)),
            turn,
        )
    }

    /// The flat place and angle at `b`, from those at `a` before it.
    fn onward(&self, a: f64, b: f64, flat: DVec2, angle: f64) -> (DVec2, f64) {
        let turned = |to: f64| {
            let long = to - a;
            let part = GAUSS.map(|g| self.moving(a + long * g).4);
            0.5 * long * (part[0] + part[1])
        };
        let mut moved = DVec2::ZERO;
        for g in GAUSS {
            let s = a + (b - a) * g;
            let by = self.moving(s).3;
            moved += DVec2::from_angle(angle + turned(s)).rotate(by) * (0.5 * (b - a));
        }
        (flat + moved, angle + turned(b))
    }

    fn place(&self, s: f64) -> Place {
        let (point, way, across, _, _) = self.moving(s);
        let flat = self.flat.eval(s);
        Place {
            point,
            way,
            across,
            flat: flat.truncate(),
            flat_way: DVec2::from_angle(flat.z),
        }
    }

    /// Between the rulings `k` and `k + 1`, where `off` (how far across the
    /// ruling something lies) is nothing.
    fn between(&self, k: usize, off: &dyn Fn(&Place) -> f64) -> f64 {
        let (mut a, mut b) = (self.nodes[k].s, self.nodes[k + 1].s);
        let (mut fa, mut fb) = (off(&self.place(a)), off(&self.place(b)));
        if fa * fb > 0.0 {
            return if fa.abs() < fb.abs() { a } else { b };
        }
        // False position, the value of an end that stays halved (Illinois).
        let mut kept = 0;
        for _ in 0..60 {
            if fa == 0.0 {
                return a;
            }
            if fb == 0.0 || b - a <= 1e-14 * (1.0 + a.abs()) {
                return b;
            }
            let s = (a * fb - b * fa) / (fb - fa);
            let f = off(&self.place(s));
            if f.abs() <= 1e-13 * self.size {
                return s;
            }
            if (f < 0.0) == (fa < 0.0) {
                (a, fa) = (s, f);
                if kept == 1 {
                    fb *= 0.5;
                }
                kept = 1;
            } else {
                (b, fb) = (s, f);
                if kept == -1 {
                    fa *= 0.5;
                }
                kept = -1;
            }
        }
        0.5 * (a + b)
    }

    /// The ruling a point of the surface lies on, by its parameter.
    fn ruling(&self, p: DVec3) -> f64 {
        let off = |n: &Node| (p - n.point).reject_from_normalized(n.way).length_squared();
        let near = (0..self.nodes.len())
            .map(|k| (k, off(&self.nodes[k])))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let k = near.map_or(0, |n| n.0);
        let across = |at: &Place| (p - at.point).dot(at.across);
        // The first and the last ruling of a closed surface are one: whichever
        // of them was found, what lies past it is looked for beyond the other.
        let last = self.nodes.len() - 1;
        let twin = match k {
            0 => self.round.map(|_| last),
            _ => self.round.filter(|_| k == last).map(|_| 0),
        };
        for k in std::iter::once(k).chain(twin) {
            let here = across(&self.place(self.nodes[k].s));
            // The side it is on says which neighbour is the other one.
            for j in [k.checked_sub(1), (k < last).then_some(k)] {
                let Some(j) = j else { continue };
                let other = if j == k { k + 1 } else { j };
                if here * across(&self.place(self.nodes[other].s)) <= 0.0 {
                    return self.between(j, &across);
                }
            }
        }
        self.nodes[k].s
    }

    /// The turned parameter of the ruling at `s`, between those of its
    /// neighbours.
    fn turned(&self, s: f64) -> f64 {
        let k = self.nodes.partition_point(|n| n.s <= s);
        let (a, b) = (
            &self.nodes[k.clamp(1, self.nodes.len() - 1) - 1],
            &self.nodes[k.clamp(1, self.nodes.len() - 1)],
        );
        a.turned + (b.turned - a.turned) * (s - a.s) / (b.s - a.s)
    }

    /// The flat place of the parameters, and how far they are off the ruling
    /// they are held to be on.
    fn read(&self, uv: DVec2) -> (DVec2, f64) {
        let p = self.surface.eval(uv);
        let s = self.ruling(p);
        let at = self.place(s);
        let from = p - at.point;
        // Past the last ruling, at a corner, a little is left across it.
        let local = DVec2::new(from.dot(at.way), from.dot(at.across));
        let off = (from - at.way * local.x - at.across * local.y).length();
        let mut flat = at.flat + at.flat_way.rotate(local);
        if let Some(r) = &self.round {
            let turns = ((uv[r.dir] - self.turned(s)) / r.period).round();
            flat = r.times(flat, turns as i64);
        }
        (flat, off.max(local.y.abs()))
    }

    pub fn flat(&self, uv: DVec2) -> DVec2 {
        self.read(uv).0
    }

    /// The parameters of the flat place `q`, on a closed surface the turn
    /// nearest to `near`; `None` where the surface has no such place.
    pub fn rolled(&self, q: DVec2, near: f64) -> Option<DVec2> {
        let turns = match &self.round {
            Some(r) => {
                let n = ((near - self.turned(self.nodes[0].s)) / r.period).round() as i64;
                n - 2..=n + 2
            }
            None => 0..=0,
        };
        let mut best: Option<(f64, DVec2)> = None;
        for n in turns {
            let q = self.round.map_or(q, |r| r.times(q, -n));
            let across = |at: &Place| at.flat_way.perp_dot(q - at.flat);
            let side = |n: &Node| DVec2::from_angle(n.angle).perp_dot(q - n.flat);
            let mut places: Vec<f64> = (1..self.nodes.len())
                .filter(|&k| side(&self.nodes[k - 1]) * side(&self.nodes[k]) <= 0.0)
                .map(|k| self.between(k - 1, &across))
                .collect();
            for end in [&self.nodes[0], &self.nodes[self.nodes.len() - 1]] {
                if side(end).abs() <= 10.0 * SHORTEST * self.size {
                    places.push(end.s);
                }
            }
            for s in places {
                let at = self.place(s);
                let by = q - at.flat;
                let p =
                    at.point + at.way * at.flat_way.dot(by) + at.across * at.flat_way.perp_dot(by);
                let (mut uv, foot) = self.surface.closest(p);
                let off = foot.distance(p);
                if !(off <= 2.0 * OFF * self.size) {
                    continue;
                }
                let mut worth = off;
                if let Some(r) = &self.round {
                    let there = self.turned(s) + n as f64 * r.period;
                    uv[r.dir] += ((there - uv[r.dir]) / r.period).round() * r.period;
                    worth = (uv[r.dir] - near).abs();
                }
                if best.is_none_or(|b| worth < b.0) {
                    best = Some((worth, uv));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The flat direction of `way`, a direction of space, at `uv`.
    pub fn toward(&self, uv: DVec2, way: DVec3) -> DVec2 {
        let s = self.ruling(self.surface.eval(uv));
        let at = self.place(s);
        let flat = at
            .flat_way
            .rotate(DVec2::new(way.dot(at.way), way.dot(at.across)));
        match &self.round {
            Some(r) => {
                let turns = ((uv[r.dir] - self.turned(s)) / r.period).round();
                DVec2::from_angle(turns * r.angle).rotate(flat)
            }
            None => flat,
        }
    }

    /// The direction the surface is closed in, and its period.
    pub fn round(&self) -> Option<(usize, f64)> {
        self.round.map(|r| (r.dir, r.period))
    }

    /// The knots of the surface in direction `dir` and its period there.
    pub fn knots(&self, dir: usize) -> (Vec<f64>, Option<f64>) {
        match &self.surface {
            Surface::Bspline(b) => (b.breaks(dir), b.period(dir)),
            Surface::Sweep(x) if dir == 0 => (x.breaks_in(0.0, x.period()), Some(x.period())),
            _ => (Vec::new(), None),
        }
    }

    /// Holds the picture against the surface: every place lies on its ruling,
    /// and short ways are as long flat as they are.
    fn check(&self, sheet: &Sheet) -> Result<(), DevelopError> {
        let range = sheet.hi - sheet.lo;
        let mut share = 0.0_f64;
        for &uv in &sheet.grid {
            let (q, off) = self.read(uv);
            if !(off <= OFF * self.size) {
                return Err(DevelopError::Unread);
            }
            let p = self.surface.eval(uv);
            // Towards the middle, so that the other end is on the surface too.
            let sign = (0.5 * (sheet.lo + sheet.hi) - uv).signum();
            for by in [DVec2::X, DVec2::Y, DVec2::ONE] {
                let to = uv + by * sign * range * 1e-3;
                let long = self.surface.eval(to).distance(p);
                if long > 1e-6 * self.size {
                    share = share.max((self.flat(to).distance(q) / long - 1.0).abs());
                }
            }
        }
        if share <= STRETCH {
            Ok(())
        } else {
            Err(DevelopError::Stretches { share })
        }
    }
}

/// The directions of the rulings, those of a short flat stretch between those
/// beside it.
fn filled(lines: &[Line]) -> Result<Vec<DVec3>, DevelopError> {
    let known: Vec<usize> = (0..lines.len())
        .filter(|&k| lines[k].way.is_some())
        .collect();
    let way = |k: usize| lines[k].way.ok_or(DevelopError::FlatPart);
    (0..lines.len())
        .map(|k| {
            let after = known.partition_point(|&j| j < k);
            let before = known[..after].last().copied();
            match (before, known.get(after).copied()) {
                (_, Some(j)) if j == k => way(k),
                (Some(a), Some(b)) => {
                    let long = |i: usize, j: usize| lines[i].point.distance(lines[j].point);
                    let share = long(a, k) / (long(a, k) + long(k, b)).max(1e-300);
                    Ok(way(a)?.lerp(way(b)?, share).normalize_or_zero())
                }
                (Some(a), None) => way(a),
                (None, Some(b)) => way(b),
                (None, None) => Err(DevelopError::FlatPart),
            }
        })
        .collect()
}
