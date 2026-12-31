// SPDX-License-Identifier: AGPL-3.0-or-later
//! What becomes of the struts of a lattice at the border of a body, and of
//! those too flat to print (docs/design/implicit-core.md, "Loose ends").

use super::{point_key, struts_in, Place};
use crate::dag::LatticeKind;
use crate::error::MeshError;
use crate::eval::PointEval;
use crate::tape::Tape;
use glam::DVec3;
use std::collections::{HashMap, HashSet};

/// What to do with the ends that stand loose at the border.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ends {
    /// They stay as the border cuts them.
    #[default]
    Stay,
    /// Cut struts go, and what hangs loose after that.
    Drop,
    /// A net on the border joins them (cells of cube edges only).
    Net,
}

/// Which struts are too flat to print.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slope {
    /// The build direction, a unit vector.
    pub up: DVec3,
    /// Flatter than this to the plate, radians.
    pub angle: f64,
    /// Longer than this across, mm: a shorter one the printer spans.
    pub bridge: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rule {
    pub ends: Ends,
    /// What the border cuts is held there, by a skin.
    pub held: bool,
    pub flat: Option<Slope>,
}

/// The struts that are left, by their middles, and what was counted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub lines: Vec<(DVec3, DVec3)>,
    /// Struts wholly inside, and those the border cuts.
    pub whole: usize,
    pub cut: usize,
    /// Left out: too flat; hanging loose, or apart from the rest.
    pub flat: usize,
    pub loose: usize,
    /// Places where the border cuts a strut, and the struts of the net.
    pub ends: usize,
    pub net: usize,
}

type Key = [i64; 3];

/// A strut from node to node.
struct Strut {
    a: DVec3,
    b: DVec3,
    keys: [Key; 2],
    /// Where the border cuts it, from 0 at `a` to 1 at `b`.
    cuts: Vec<f64>,
    /// `a` lies inside.
    begins_inside: bool,
}

impl Strut {
    fn at(&self, t: f64) -> DVec3 {
        self.a + (self.b - self.a) * t
    }

    fn whole(&self) -> bool {
        self.begins_inside && self.cuts.is_empty()
    }
}

/// The body the lattice stands in.
struct Border<'a> {
    body: &'a Tape,
    /// Its values are distances.
    distance: bool,
    eval: PointEval,
}

impl Border<'_> {
    fn inside(&mut self, p: DVec3) -> bool {
        self.eval.eval(self.body, p) < 0.0
    }

    /// Where the line crosses the border, and whether it begins inside.
    fn cuts(&mut self, a: DVec3, b: DVec3) -> (Vec<f64>, bool) {
        const STEPS: usize = 8;
        let half = 0.5 * a.distance(b);
        if self.distance {
            let v = self.eval.eval(self.body, (a + b) * 0.5);
            if v.abs() > half * (1.0 + 1e-9) {
                return (Vec::new(), v < 0.0);
            }
        }
        let at = |n: f64| a + (b - a) * (n / STEPS as f64);
        let begins = self.inside(a);
        let (mut cuts, mut was) = (Vec::new(), begins);
        for n in 0..STEPS {
            let is = self.inside(at((n + 1) as f64));
            if is != was {
                let (mut from, mut to) = (n as f64, (n + 1) as f64);
                for _ in 0..40 {
                    let middle = 0.5 * (from + to);
                    if self.inside(at(middle)) == was {
                        from = middle;
                    } else {
                        to = middle;
                    }
                }
                cuts.push(0.5 * (from + to) / STEPS as f64);
            }
            was = is;
        }
        (cuts, begins)
    }

    /// The line `a b` laid on the border, in pieces no longer than `step`.
    fn laid(&mut self, a: DVec3, b: DVec3, step: f64) -> Vec<(DVec3, DVec3)> {
        let pieces = ((a.distance(b) / step).ceil() as usize).clamp(1, 64);
        let mut last = a;
        let mut out = Vec::with_capacity(pieces);
        for n in 1..=pieces {
            let mut p = a + (b - a) * (n as f64 / pieces as f64);
            if n < pieces {
                for _ in 0..4 {
                    let (far, slope) = self.body.gradient(p);
                    let steep = slope.length_squared();
                    if !(far.is_finite() && steep > 1e-6) {
                        break;
                    }
                    p -= slope * (far / steep);
                }
            }
            out.push((last, p));
            last = p;
        }
        out
    }
}

/// The struts of a lattice in the box `[lo, hi]`, each from node to node in
/// the lattice's own axes. [`struts_in`] parts a strut where cells meet.
fn whole_struts(
    kind: LatticeKind,
    cell: f64,
    lo: DVec3,
    hi: DVec3,
) -> Result<Vec<(DVec3, DVec3)>, MeshError> {
    let halves = struts_in(kind, cell, lo, hi)?;
    let mut at: HashMap<Key, Vec<usize>> = HashMap::new();
    for (n, (a, b)) in halves.iter().enumerate() {
        for p in [a, b] {
            at.entry(point_key(*p, cell)).or_default().push(n);
        }
    }
    let mut gone = vec![false; halves.len()];
    let mut out = Vec::new();
    for (n, &(a, b)) in halves.iter().enumerate() {
        if gone[n] {
            continue;
        }
        gone[n] = true;
        let mut ends = [a, b];
        for k in 0..2 {
            // On through every joint of two struts in one line.
            loop {
                let (end, other) = (ends[k], ends[1 - k]);
                let next = match at.get(&point_key(end, cell)).map(Vec::as_slice) {
                    Some([x, y]) => [*x, *y].into_iter().find(|m| !gone[*m]),
                    _ => None,
                };
                let Some(m) = next else { break };
                let (c, d) = halves[m];
                let far = if point_key(c, cell) == point_key(end, cell) {
                    d
                } else {
                    c
                };
                let straight = (end - other)
                    .normalize_or_zero()
                    .dot((far - end).normalize_or_zero());
                if straight < 1.0 - 1e-9 {
                    break;
                }
                gone[m] = true;
                ends[k] = far;
            }
        }
        out.push((ends[0], ends[1]));
    }
    Ok(out)
}

/// The struts of the lattice `kind` that stand in `body`, by `rule`. `distance`
/// says that the values of `body` are distances; `stop` ends the work early,
/// with nothing.
#[allow(clippy::too_many_arguments)]
pub fn keep(
    kind: LatticeKind,
    cell: f64,
    place: Place,
    body: &Tape,
    distance: bool,
    bounds: (DVec3, DVec3),
    rule: &Rule,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Kept>, MeshError> {
    // A cell more all round: a strut cut off by the box is outside.
    let (lo, hi) = place.box_back(bounds.0, bounds.1);
    let lines = whole_struts(kind, cell, lo - DVec3::splat(cell), hi + DVec3::splat(cell))?;
    let mut border = Border {
        body,
        distance,
        eval: PointEval::new(),
    };
    let mut struts = Vec::new();
    for (n, (a, b)) in lines.into_iter().enumerate() {
        if n % 1000 == 0 && stop() {
            return Ok(None);
        }
        let keys = [point_key(a, cell), point_key(b, cell)];
        let (a, b) = (place.put(a), place.put(b));
        let (cuts, begins_inside) = border.cuts(a, b);
        if begins_inside || !cuts.is_empty() {
            struts.push(Strut {
                a,
                b,
                keys,
                cuts,
                begins_inside,
            });
        }
    }
    let mut out = Kept {
        whole: struts.iter().filter(|s| s.whole()).count(),
        ends: struts.iter().map(|s| s.cuts.len()).sum(),
        ..Kept::default()
    };
    out.cut = struts.len() - out.whole;
    if let Some(slope) = &rule.flat {
        let all = struts.len();
        struts.retain(|s| !too_flat(s, slope));
        out.flat = all - struts.len();
    }
    let lines = match rule.ends {
        _ if rule.held => {
            // Only what flat struts leave behind can hang loose.
            if out.flat > 0 {
                out.loose = drop_loose(&mut struts);
            }
            struts.iter().map(|s| (s.a, s.b)).collect()
        }
        Ends::Stay => struts.iter().map(|s| (s.a, s.b)).collect(),
        Ends::Drop => {
            struts.retain(Strut::whole);
            out.loose = drop_loose(&mut struts);
            struts.iter().map(|s| (s.a, s.b)).collect()
        }
        Ends::Net => {
            let mut lines = Vec::new();
            for s in &struts {
                lines.extend(inside_parts(s));
            }
            let net = net(&struts);
            out.net = net.len();
            for (a, b) in net {
                lines.extend(border.laid(a, b, 0.125 * cell));
            }
            lines
        }
    };
    out.lines = lines;
    Ok(Some(out))
}

fn too_flat(s: &Strut, slope: &Slope) -> bool {
    let d = s.b - s.a;
    let up = d.dot(slope.up).abs();
    let across = (d.length_squared() - up * up).max(0.0).sqrt();
    // The angle to the plate has the tangent up / across.
    up < across * slope.angle.tan() * (1.0 - 1e-9) && across > slope.bridge
}

/// Drops struts with an end nothing else meets, again and again, then every
/// piece but the largest. What the border cuts is held there. Returns how many
/// went.
fn drop_loose(struts: &mut Vec<Strut>) -> usize {
    let all = struts.len();
    // Ends outside are in the skin.
    let held = |s: &Strut, k: usize| {
        let outside_a = !s.begins_inside;
        let outside_b = s.begins_inside == (s.cuts.len() % 2 == 1);
        if k == 0 {
            outside_a
        } else {
            outside_b
        }
    };
    let mut met: HashMap<Key, usize> = HashMap::new();
    for s in struts.iter() {
        for key in s.keys {
            *met.entry(key).or_default() += 1;
        }
    }
    loop {
        let before = struts.len();
        let mut left: Vec<Key> = Vec::new();
        struts.retain(|s| {
            let loose = (0..2).any(|k| met[&s.keys[k]] < 2 && !held(s, k));
            if loose {
                left.extend(s.keys);
            }
            !loose
        });
        for key in left {
            if let Some(n) = met.get_mut(&key) {
                *n -= 1;
            }
        }
        if struts.len() == before {
            break;
        }
    }
    // Pieces that hang together, by their nodes; the skin joins its own.
    let mut group: HashMap<Key, Key> = HashMap::new();
    fn root(group: &mut HashMap<Key, Key>, mut key: Key) -> Key {
        while let Some(up) = group.get(&key).copied().filter(|up| *up != key) {
            // Halves the way for the next one.
            let above = group.get(&up).copied().unwrap_or(up);
            group.insert(key, above);
            key = up;
        }
        key
    }
    const SKIN: Key = [i64::MIN; 3];
    for s in struts.iter() {
        let ends = [0, 1].map(|k| if held(s, k) { SKIN } else { s.keys[k] });
        let [a, b] = ends.map(|key| root(&mut group, key));
        if a != b {
            group.insert(a, b);
        }
    }
    let of: Vec<Key> = struts
        .iter()
        .map(|s| root(&mut group, if held(s, 0) { SKIN } else { s.keys[0] }))
        .collect();
    let mut sizes: HashMap<Key, usize> = HashMap::new();
    for key in &of {
        *sizes.entry(*key).or_default() += 1;
    }
    let largest = sizes.into_iter().max_by_key(|(key, n)| (*n, *key));
    if let Some((largest, _)) = largest {
        let mut n = 0;
        struts.retain(|_| {
            n += 1;
            of[n - 1] == largest
        });
    }
    all - struts.len()
}

/// The parts of a strut inside.
fn inside_parts(s: &Strut) -> Vec<(DVec3, DVec3)> {
    let mut from = s.begins_inside.then_some(0.0);
    let mut out = Vec::new();
    for t in &s.cuts {
        match from.take() {
            Some(begin) => out.push((s.at(begin), s.at(*t))),
            None => from = Some(*t),
        }
    }
    if let Some(begin) = from {
        out.push((s.at(begin), s.b));
    }
    out
}

/// The lines that join the cut ends round each side of each cube: the border
/// leaves a side of a cube where it came in.
fn net(struts: &[Strut]) -> Vec<(DVec3, DVec3)> {
    // Nodes counted in cells; every strut runs along one axis of the cells.
    let whole = |key: Key| key.map(|v| (v as f64 * 1e-6).round() as i64);
    let mut edges: HashMap<(Key, usize), &Strut> = HashMap::new();
    let mut sides: HashSet<(Key, usize, usize)> = HashSet::new();
    let mut order = Vec::new();
    for s in struts {
        let [a, b] = s.keys.map(whole);
        let (least, axis) = match (0..3).find(|k| a[*k] != b[*k]) {
            Some(axis) => (if a[axis] < b[axis] { a } else { b }, axis),
            None => continue,
        };
        edges.insert((least, axis), s);
        if s.cuts.is_empty() {
            continue;
        }
        for other in (0..3).filter(|k| *k != axis) {
            for back in 0..2 {
                let mut corner = least;
                corner[other] -= back;
                let side = (corner, axis.min(other), axis.max(other));
                if sides.insert(side) {
                    order.push(side);
                }
            }
        }
    }
    let mut out = Vec::new();
    for (corner, i, j) in order {
        let step = |mut c: Key, k: usize| {
            c[k] += 1;
            c
        };
        // Round the side: along i, along j, back along i, back along j.
        let round = [
            (corner, i, true),
            (step(corner, i), j, true),
            (step(corner, j), i, false),
            (corner, j, false),
        ];
        // The cuts in this order, and whether the way goes inside there.
        let mut cuts: Vec<(DVec3, bool)> = Vec::new();
        for (from, axis, onward) in round {
            let Some(s) = edges.get(&(from, axis)) else {
                continue;
            };
            // The strut may be listed from its far end.
            let along = (whole(s.keys[0]) == from) == onward;
            let mut inside = if along {
                s.begins_inside
            } else {
                s.begins_inside == (s.cuts.len() % 2 == 0)
            };
            let mut ts = s.cuts.clone();
            if !along {
                ts.reverse();
            }
            for t in ts {
                inside = !inside;
                cuts.push((s.at(t), inside));
            }
        }
        // In and out take turns round a closed way.
        if cuts.len() < 2 || cuts.len() % 2 == 1 {
            continue;
        }
        // Joined are both ends of each stretch inside.
        let first = usize::from(!cuts[0].1);
        for n in (first..cuts.len() + first).step_by(2) {
            let (a, b) = (cuts[n % cuts.len()].0, cuts[(n + 1) % cuts.len()].0);
            out.push((a, b));
        }
    }
    out
}
