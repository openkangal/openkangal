// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding a picked face, edge or corner again whose name rests on an order
//! number (docs/design/naming.md, "Picks that rest on a number"): by what it
//! was when it was picked, and never by a guess.

use crate::body::{face_center, Body, Named};
use crate::naming::{FaceName, Role, Seen, SeenKind, SubRef};
use glam::DVec3;
use kangal_kernel::brep::{Edge, Solid, Surface};
use kangal_kernel::curve::Curve;

/// How far apart two places, lengths or radii that are the same may lie, mm.
const SAME: f64 = 1e-3;
/// The sine of the angle between two directions that are the same.
const PARALLEL: f64 = 1e-6;
/// The nearest of several is meant when the next one is this many times as
/// far away.
const CLEAR: f64 = 2.0;

/// What an element is, wherever it lies. Read off its surface or curve, so
/// that a body of many facets is looked through without their outlines.
#[derive(Clone, Copy)]
struct Form {
    kind: SeenKind,
    dir: DVec3,
    /// Less than 0 for a hollow one.
    radius: f64,
}

/// An element as it is now.
#[derive(Clone, Copy)]
struct Look {
    form: Form,
    at: DVec3,
    size: f64,
}

fn chords(e: &Edge) -> f64 {
    let at = |k: u32| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 4.0);
    (0..4).map(|k| at(k).distance(at(k + 1))).sum()
}

/// The middle of the outline of face `f` and how long it is: the same however
/// its edges run, wherever it begins and into how many edges it is cut.
fn outline(solid: &Solid, f: usize) -> (DVec3, f64) {
    let (mut sum, mut long) = (DVec3::ZERO, 0.0);
    for ce in solid.faces[f].loops.first().into_iter().flatten() {
        let e = &solid.edges[ce.edge];
        let at = |k: u32| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 4.0);
        for [a, b] in (0..4).map(|k| [at(k), at(k + 1)]) {
            let own = a.distance(b);
            sum += 0.5 * own * (a + b);
            long += own;
        }
    }
    if long > 0.0 {
        (sum / long, long)
    } else {
        (face_center(solid, f), 0.0)
    }
}

fn form_of_face(solid: &Solid, f: usize) -> Form {
    let face = &solid.faces[f];
    let (kind, dir, radius) = match &face.surface {
        Surface::Plane(_) => {
            let normal = face.plane().map_or(DVec3::ZERO, |p| p.normal());
            (SeenKind::Plane, normal, 0.0)
        }
        Surface::Cylinder(c) => (SeenKind::Cylinder, c.frame.z, c.radius),
        Surface::Cone(c) => (SeenKind::Cone, c.frame.z, c.radius),
        Surface::Sphere(s) => (SeenKind::Sphere, DVec3::ZERO, s.radius),
        Surface::Torus(t) => (SeenKind::Torus, t.frame.z, t.minor),
        _ => (SeenKind::Free, DVec3::ZERO, 0.0),
    };
    Form {
        kind,
        dir: dir.normalize_or_zero(),
        radius: if face.reversed { -radius } else { radius },
    }
}

fn form_of_edge(e: &Edge) -> Form {
    let (kind, dir, radius) = match &e.curve {
        Curve::Line(l) => (SeenKind::Line, l.dir, 0.0),
        Curve::Circle(c) => (SeenKind::Circle, c.normal(), c.radius),
        _ => (SeenKind::Curve, DVec3::ZERO, 0.0),
    };
    Form {
        kind,
        dir: dir.normalize_or_zero(),
        radius,
    }
}

impl Form {
    /// Of `sub`, in the coordinates of its part.
    fn of(named: &Named, sub: SubRef) -> Form {
        let mut own = match sub {
            SubRef::Face(f) => form_of_face(named.solid, f),
            SubRef::Edge(e) => form_of_edge(&named.solid.edges[e]),
            SubRef::Vertex(_) => Form {
                kind: SeenKind::Corner,
                dir: DVec3::ZERO,
                radius: 0.0,
            },
        };
        if let Some(moved) = named.moved {
            own.dir = moved.inverse().direction(own.dir);
        }
        own
    }

    /// The same kind and direction, and both hollow or neither. Only a plane
    /// has two sides.
    fn is_like(&self, other: &Form) -> bool {
        self.kind == other.kind
            && (self.radius < 0.0) == (other.radius < 0.0)
            && self.dir.cross(other.dir).length() <= PARALLEL
            && (self.kind != SeenKind::Plane || self.dir.dot(other.dir) > 0.0)
    }
}

impl Look {
    /// `sub` in the coordinates of its part.
    fn of(named: &Named, sub: SubRef) -> Look {
        let (at, size) = match sub {
            SubRef::Face(f) => outline(named.solid, f),
            SubRef::Edge(e) => {
                let e = &named.solid.edges[e];
                (e.eval(0.5 * (e.t0 + e.t1)), chords(e))
            }
            SubRef::Vertex(v) => (named.solid.vertices[v], 0.0),
        };
        let at = in_part(named, at);
        let form = Form::of(named, sub);
        Look { form, at, size }
    }

    fn was(seen: &Seen) -> Look {
        Look {
            form: Form {
                kind: seen.kind,
                dir: DVec3::from_array(seen.dir),
                radius: seen.radius,
            },
            at: DVec3::from_array(seen.at),
            size: seen.size,
        }
    }

    fn is_like(&self, other: &Look) -> bool {
        self.form.is_like(&other.form)
    }

    fn is_corner(&self) -> bool {
        self.form.kind == SeenKind::Corner
    }

    /// Is there a number for all of it?
    fn is_finite(&self) -> bool {
        let numbers = [self.form.radius, self.size];
        self.at.is_finite() && self.form.dir.is_finite() && numbers.iter().all(|v| v.is_finite())
    }

    /// How much it differs in place and radius.
    fn off(&self, other: &Look) -> f64 {
        self.at.distance(other.at) + (self.form.radius - other.form.radius).abs()
    }

    fn has_size_of(&self, other: &Look) -> bool {
        self.is_corner() || (self.size - other.size).abs() <= SAME * (1.0 + 1e-3 * self.size)
    }

    /// Is neither more than twice as large as the other? No for what is no
    /// number.
    fn is_comparable(&self, other: &Look) -> bool {
        let holds = |a: f64, b: f64| a <= 2.0 * b + SAME;
        self.is_corner() || (holds(self.size, other.size) && holds(other.size, self.size))
    }

    /// The very element, unchanged.
    fn is(&self, other: &Look) -> bool {
        self.is_like(other) && self.off(other) <= SAME && self.has_size_of(other)
    }

    /// In the plane, or on the line, of the other?
    fn is_level_with(&self, other: &Look) -> bool {
        let d = other.at - self.at;
        match self.form.kind {
            SeenKind::Plane => d.dot(self.form.dir).abs() <= SAME,
            SeenKind::Line => d.cross(self.form.dir).length() <= SAME,
            _ => false,
        }
    }
}

fn in_part(named: &Named, at: DVec3) -> DVec3 {
    named.moved.map_or(at, |m| m.inverse().point(at))
}

/// Is `sub` the element `was`, unchanged? Its outline is only measured when
/// its form agrees.
fn is_still(named: &Named, sub: SubRef, was: &Look) -> bool {
    Form::of(named, sub).is_like(&was.form) && Look::of(named, sub).is(was)
}

/// How far corner `at` lies from the nearest other one of `all`.
fn room(named: &Named, at: SubRef, all: &[SubRef]) -> f64 {
    let own = Look::of(named, at).at;
    let others = all.iter().filter(|s| **s != at);
    let far = others.map(|s| Look::of(named, *s).at.distance(own));
    far.min_by(f64::total_cmp).unwrap_or(0.0)
}

/// The description of `sub`, one of `all` whose names differ in the number
/// alone; `made`: how many its feature made with its role, of a face.
/// `None` for a broken one without a place or a size: a file cannot hold that.
pub(crate) fn describe(named: &Named, sub: SubRef, all: &[SubRef], made: u32) -> Option<Seen> {
    let mut own = Look::of(named, sub);
    if own.is_corner() {
        own.size = room(named, sub, all);
    }
    if !own.is_finite() {
        return None;
    }
    let form = own.form;
    let alike = |s: &&SubRef| {
        let other = Form::of(named, **s);
        other.is_like(&form) && (other.radius - form.radius).abs() <= SAME
    };
    // A nanometre: not the noise of the last digits.
    let round = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
    Some(Seen {
        kind: form.kind,
        at: own.at.to_array().map(round),
        // Finer: it is compared by its angle.
        dir: form.dir.to_array().map(|v| (v * 1e12).round() / 1e12 + 0.0),
        radius: round(form.radius),
        size: round(own.size),
        of: all.len() as u32,
        alike: all.iter().filter(alike).count() as u32,
        made,
    })
}

/// What `sub` looks like now, whatever others are called.
pub(crate) fn seen_now(named: &Named, sub: SubRef) -> Option<Seen> {
    describe(named, sub, &[sub], 0)
}

/// Do all faces lie on one surface: the pieces of one face that was cut? Their
/// order on it is theirs as long as none is added or taken away.
fn are_pieces(named: &Named, all: &[SubRef], looks: &[Look]) -> bool {
    let surface = |s: &SubRef| match s {
        SubRef::Face(f) => Some(&named.solid.faces[*f].surface),
        _ => None,
    };
    let (Some(first), Some(look)) = (all.first().and_then(surface), looks.first()) else {
        return false;
    };
    let level = |l: &Look| l.is_like(look) && l.is_level_with(look);
    all.iter()
        .zip(looks)
        .all(|(s, l)| surface(s).is_some_and(|s| s == first) || level(l))
}

/// Which of `all` is what `seen` describes. `numbered` is the one
/// that has the number now. `only_number`: nothing but the number tells them
/// apart, so it counts for nothing once they changed.
pub(crate) fn follow(
    named: &Named,
    seen: &Seen,
    all: &[SubRef],
    numbered: Option<SubRef>,
    only_number: bool,
) -> Result<SubRef, &'static str> {
    if all.is_empty() {
        return Err("err_ref_missing");
    }
    let was = Look::was(seen);
    let unchanged = |s: &SubRef| Look::of(named, *s).is(&was);
    if let Some(sub) = numbered.filter(unchanged) {
        return Ok(sub);
    }
    let looks: Vec<Look> = all.iter().map(|s| Look::of(named, *s)).collect();
    let mut same = (0..all.len()).filter(|&i| looks[i].is(&was));
    match (same.next(), same.next()) {
        (Some(i), None) => return Ok(all[i]),
        (Some(_), Some(_)) => return Err("err_ref_ambiguous"),
        _ => {}
    }
    // Whole again, or always: there is nothing to mistake it for.
    if let ([one], false) = (all, only_number) {
        return Ok(*one);
    }
    // Cut since: its pieces lie on its surface, and the first stands for it.
    if seen.of == 1 && !only_number {
        let first = numbered.or_else(|| are_pieces(named, all, &looks).then_some(all[0]));
        return first.ok_or("err_ref_ambiguous");
    }
    let as_many = all.len() == seen.of as usize;
    if let Some(sub) = numbered.filter(|_| as_many && !only_number) {
        if are_pieces(named, all, &looks) {
            return Ok(sub);
        }
    }
    let like: Vec<usize> = (0..all.len()).filter(|&i| looks[i].is_like(&was)).collect();
    let level: Vec<usize> = (like.iter().copied())
        .filter(|&i| was.is_level_with(&looks[i]))
        .collect();
    let kind: Vec<usize> = (0..all.len())
        .filter(|&i| looks[i].form.kind == was.form.kind)
        .collect();
    let mut pool = match (level.is_empty(), like.is_empty()) {
        (false, _) => level,
        (true, false) => like.clone(),
        // One that was turned: only its number, unchanged, can say so.
        (true, true) if as_many && !only_number => kind,
        _ => return Err("err_ref_missing"),
    };
    pool.sort_by(|&a, &b| looks[a].off(&was).total_cmp(&looks[b].off(&was)));
    let Some(&nearest) = pool.first() else {
        return Err("err_ref_missing");
    };
    let off = looks[nearest].off(&was);
    let next = pool.get(1).map(|&n| looks[n].off(&was));
    // Two in the very place cannot be told apart: neither is meant.
    let is_double = next.is_some_and(|next| next <= SAME);
    let is_clear = !is_double && next.is_none_or(|next| next >= CLEAR * off);
    // One further away than it is large is another one.
    let reach = looks[nearest].size.max(was.size) / 4.0;
    let is_near = is_clear && off <= reach && looks[nearest].is_comparable(&was);
    if !like.is_empty() && is_near {
        return Ok(all[nearest]);
    }
    // The only one of its kind, before and now.
    if let [one] = like[..] {
        if seen.alike == 1 && (!only_number || looks[one].has_size_of(&was)) {
            return Ok(all[one]);
        }
    }
    // As many as before, and number and place agree: none is nearer than the
    // one that has the number.
    let is_nearest = |s: &SubRef| (pool.iter()).any(|&i| all[i] == *s && looks[i].off(&was) <= off);
    if as_many && !only_number && !is_double {
        if let Some(sub) = numbered.filter(is_nearest) {
            return Ok(sub);
        }
    }
    Err(match pool.len() {
        1 => "err_ref_missing",
        _ => "err_ref_ambiguous",
    })
}

/// The face `name`, whole when it was picked, under another number: a feature
/// that numbers its faces by their place in a list made more or fewer, `now`
/// has the number, and one other is just as the picked one was. Another version
/// of an imported solid may give as many in another order.
pub(crate) fn renumbered(named: &Named, name: &FaceName, now: SubRef) -> Option<SubRef> {
    let seen = name.seen.as_ref()?;
    let all = named.of_one_make(name);
    let as_many = seen.made == 0 || all.len() == seen.made as usize;
    if as_many && name.role != Role::Imported {
        return None;
    }
    let was = Look::was(seen);
    if is_still(named, now, &was) {
        return None;
    }
    let mut same = all.into_iter().filter(|s| is_still(named, *s, &was));
    match (same.next(), same.next()) {
        (Some(one), None) => Some(one),
        _ => None,
    }
}

impl Body {
    /// All that the face `name` is now: every piece of one that was whole
    /// when it was picked. For features that work on the area of a face; one
    /// that needs its surface takes [`Body::resolve_face`].
    pub fn resolve_faces(&self, name: &FaceName) -> Result<Vec<usize>, &'static str> {
        let one = self.resolve_face(name)?;
        let own = self.faces[one];
        if !name.was_whole() || own.whole() != name.whole() {
            return Ok(vec![one]);
        }
        let is_piece = |f: &usize| self.faces[*f].whole() == own.whole();
        let all: Vec<usize> = (0..self.faces.len()).filter(is_piece).collect();
        let subs: Vec<SubRef> = all.iter().map(|f| SubRef::Face(*f)).collect();
        let named = self.named();
        let looks: Vec<Look> = subs.iter().map(|s| Look::of(&named, *s)).collect();
        Ok(match are_pieces(&named, &subs, &looks) {
            true => all,
            false => vec![one],
        })
    }
}

#[cfg(test)]
#[path = "picked_tests.rs"]
mod tests;
