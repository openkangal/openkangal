// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands between a heap of surfaces and a closed skin
//! (docs/design/join.md, "Faults of a skin"): gaps, open edges, faces that lie
//! twice, tiny ones, turned ones. Nothing is changed here.
//!
//! Every edge is looked at through nine points. The free edge `x` *meets* the
//! others when each of its points lies within the distance `d` of some other
//! free edge; two edges are a *pair* when that holds both ways between the
//! two. So a long edge may meet several short ones. Faces hang together over
//! the edges they share and over the pairs; walking over them tells which are
//! turned: two faces that agree run their common edge in opposite senses.
//!
//! The vector `½ ∮ r × dr` around a face is its area times its normal whatever
//! its shape. Summed over a closed piece it is nothing; over an open one it is
//! the opening, seen from outside.

use crate::brep::{Edge, EdgeId, Face, FaceId, Lump, Shell, Solid};
use crate::curve::Curve;
use crate::measure::{edge_length, face_properties, solid_properties};
use crate::sew::snap::nearest_on;
use crate::tol;
use glam::DVec3;
use std::collections::{BTreeMap, HashMap};

/// Points along an edge.
const POINTS: usize = 9;
/// Free edges up to this many distances apart are a gap, farther ones an
/// opening.
const GAP: f64 = 20.0;
/// Edges shorter than this many distances are tiny.
const SHORT: f64 = 10.0;
/// Faces narrower than this many distances are tiny.
const NARROW: f64 = 5.0;
/// A step of this ratio between the gaps of a skin and its openings tells one
/// from the other.
const STEP: f64 = 10.0;
/// The most that is ever offered, mm: a wider gap shows in the workpiece.
const MOST: f64 = 0.1;
/// Below this two edges are together as good as exactly, mm.
const EXACT: f64 = 1e-6;

/// What is wrong at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FaultKind {
    /// A face that lies on another one.
    Doubled,
    /// Faces that look to the other side than the rest of their piece.
    Turned,
    /// More than two faces meet at an edge.
    ThirdFace,
    /// The faces cannot all look to one side.
    OneSided,
    /// Free edges that nearly meet.
    Gap,
    /// An edge that lies off its face.
    OffFace,
    /// A face hardly wider than the distance.
    TinyFace,
    /// An edge hardly longer than the distance.
    TinyEdge,
    /// Free edges with nothing near them: the piece is open there.
    Open,
}

/// A fault with its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub kind: FaultKind,
    /// A point on it.
    pub at: DVec3,
    /// Its size, mm: the width of a gap or a tiny face, the length of an edge
    /// or an opening, how far an edge is off. Of turned faces their number.
    pub size: f64,
    /// Its faces, by element.
    pub faces: Vec<(usize, FaceId)>,
    /// Its edges, by element.
    pub edges: Vec<(usize, EdgeId)>,
}

/// Faces that hang together.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub faces: usize,
    /// Without a free edge that meets nothing.
    pub closed: bool,
    /// Of a closed piece; `None` also when it is folded flat or cannot be
    /// measured.
    pub volume: Option<f64>,
    /// The area of its opening times the direction out of it, mm². Nothing for
    /// a closed one.
    pub opening: DVec3,
}

/// What a skin is like.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin {
    /// The worst kinds first.
    pub faults: Vec<Fault>,
    pub pieces: Vec<Piece>,
    /// Pairs of edges that meet within the distance.
    pub pairs: usize,
    /// Free edges that meet nothing.
    pub free: usize,
    /// The distance that closes the gaps and leaves the openings, mm, when the
    /// skin says it plainly.
    pub offered: Option<f64>,
}

struct Around {
    lo: DVec3,
    hi: DVec3,
}

impl Around {
    fn of(points: impl IntoIterator<Item = DVec3>) -> Around {
        let (lo, hi) = (points.into_iter())
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            });
        Around { lo, hi }
    }

    fn near(&self, o: &Around, by: f64) -> bool {
        (self.lo - by).cmple(o.hi).all() && (o.lo - by).cmple(self.hi).all()
    }

    fn equal(&self, o: &Around, by: f64) -> bool {
        (self.lo - o.lo).abs().max_element() <= by && (self.hi - o.hi).abs().max_element() <= by
    }
}

/// An edge of an element with the faces that use it.
struct Line<'a> {
    at: (usize, EdgeId),
    edge: &'a Edge,
    points: [DVec3; POINTS],
    around: Around,
    /// The face (by its place in the list of all) and whether it runs the edge
    /// backwards.
    uses: Vec<(usize, bool)>,
}

impl Line<'_> {
    fn free(&self) -> bool {
        self.uses.len() == 1
    }

    /// Its length along the points: never more than its own.
    fn chords(&self) -> f64 {
        self.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// How far each point of `self` is from `other`.
    fn to(&self, other: &Line) -> [f64; POINTS] {
        self.points.map(|p| nearest_on(other.edge, p).distance(p))
    }

    /// Does `other` run the way this edge does, near its point `k`?
    fn along(&self, other: &Line, k: usize) -> bool {
        let k = k.clamp(1, POINTS - 2);
        let own = self.points[k + 1] - self.points[k - 1];
        let e = other.edge;
        let t = e.curve.project_in(self.points[k], e.t0, e.t1);
        own.dot(e.curve.d1(t)) > 0.0
    }
}

fn points(e: &Edge) -> [DVec3; POINTS] {
    let step = (e.t1 - e.t0) / (POINTS - 1) as f64;
    std::array::from_fn(|k| e.eval(e.t0 + step * k as f64))
}

fn most(d: &[f64; POINTS]) -> f64 {
    d.iter().copied().fold(0.0, f64::max)
}

/// The faces that lie on another one of `parts`, all but the first of them;
/// with the one they lie on.
pub fn doubled(parts: &[&Solid], d: f64) -> Vec<((usize, FaceId), (usize, FaceId))> {
    let mut all: Vec<((usize, FaceId), Vec<[DVec3; POINTS]>, Around)> = Vec::new();
    for (p, part) in parts.iter().enumerate() {
        for (f, face) in part.faces.iter().enumerate() {
            let edges = face.loops.iter().flatten().map(|ce| &part.edges[ce.edge]);
            let lines: Vec<_> = edges.map(points).collect();
            if !lines.is_empty() {
                let around = Around::of(lines.iter().flatten().copied());
                all.push(((p, f), lines, around));
            }
        }
    }
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|&a, &b| all[a].2.lo.x.total_cmp(&all[b].2.lo.x).then(a.cmp(&b)));
    let mut out = Vec::new();
    for (i, &a) in order.iter().enumerate() {
        for &b in &order[i + 1..] {
            if all[b].2.lo.x > all[a].2.lo.x + d {
                break;
            }
            let (first, second) = (a.min(b), a.max(b));
            if all[a].2.equal(&all[b].2, d) && lies_on(parts, &all[first], &all[second], d) {
                out.push((all[second].0, all[first].0));
            }
        }
    }
    out.sort_unstable();
    out.dedup_by_key(|x| x.0);
    out
}

type Outlined = ((usize, FaceId), Vec<[DVec3; POINTS]>, Around);

/// Do the outlines of two faces run along each other, and the inside of one on
/// the surface of the other?
fn lies_on(parts: &[&Solid], a: &Outlined, b: &Outlined, d: f64) -> bool {
    let face = |x: &Outlined| &parts[x.0 .0].faces[x.0 .1];
    let (fa, fb) = (face(a), face(b));
    if std::mem::discriminant(&fa.surface) != std::mem::discriminant(&fb.surface) {
        return false;
    }
    let runs = |x: &Outlined, y: &Outlined| {
        let part = parts[y.0 .0];
        let used = face(y).loops.iter().flatten();
        let edges: Vec<&Edge> = used.map(|ce| &part.edges[ce.edge]).collect();
        x.1.iter()
            .flatten()
            .all(|p| edges.iter().any(|e| nearest_on(e, *p).distance(*p) <= d))
    };
    if !runs(a, b) || !runs(b, a) {
        return false;
    }
    let inside = inner(fa, &a.1);
    inside
        .iter()
        .all(|p| fb.surface.closest(*p).1.distance(*p) <= d)
}

/// Nine points of the surface of `face` between the points of its outline.
fn inner(face: &Face, outline: &[[DVec3; POINTS]]) -> Vec<DVec3> {
    let on = |p: DVec3| face.surface.closest(p).1;
    let all: Vec<DVec3> = outline.iter().flatten().copied().collect();
    let n = all.len();
    (0..9)
        .map(|k| on(0.5 * (all[k * n / 9] + all[(k * n / 9 + n / 2) % n])))
        .collect()
}

/// `½ ∮ r × dr` around `face`, about `o`.
fn area_vector(s: &Solid, face: &Face, o: DVec3) -> DVec3 {
    // Three-point Gauss over pieces: a straight edge is exact with one.
    const X: f64 = 0.774_596_669_241_483_4;
    let mut sum = DVec3::ZERO;
    for ce in face.loops.iter().flatten() {
        let e = &s.edges[ce.edge];
        let n = match e.curve {
            Curve::Line(_) => 1,
            _ => 16,
        };
        let h = 0.5 * (e.t1 - e.t0) / n as f64;
        let mut own = DVec3::ZERO;
        for k in 0..n {
            let mid = e.t0 + h * (2 * k + 1) as f64;
            for (x, w) in [(-X, 5.0 / 9.0), (0.0, 8.0 / 9.0), (X, 5.0 / 9.0)] {
                let t = mid + h * x;
                own += (e.curve.eval(t) - o).cross(e.curve.d1(t)) * (w * h);
            }
        }
        sum += if ce.reversed { -own } else { own };
    }
    0.5 * sum
}

/// The width of `face` when it is narrower than `limit`: twice its area over
/// its perimeter.
fn narrow(s: &Solid, f: FaceId, limit: f64) -> Option<f64> {
    let face = &s.faces[f];
    let round: f64 = (face.loops.iter().flatten())
        .map(|ce| edge_length(&s.edges[ce.edge]).value)
        .sum();
    if round <= tol::LINEAR {
        return None;
    }
    // The area is at least that of the vector: the quick way out.
    let o = s.vertices[s.edges[face.loops.first()?.first()?.edge].start];
    if 2.0 * area_vector(s, face, o).length() / round >= limit {
        return None;
    }
    let width = 2.0 * face_properties(s, f)?.area / round;
    (width < limit).then_some(width)
}

/// The faces of `parts` narrower than `limit`, with their width.
pub fn slivers(parts: &[&Solid], limit: f64) -> Vec<((usize, FaceId), f64)> {
    let mut out = Vec::new();
    for (p, part) in parts.iter().enumerate() {
        for f in 0..part.faces.len() {
            out.extend(narrow(part, f, limit).map(|w| ((p, f), w)));
        }
    }
    out
}

fn root(of: &mut [usize], mut k: usize) -> usize {
    while of[k] != k {
        of[k] = of[of[k]];
        k = of[k];
    }
    k
}

/// The faults of the sheets `parts` when they are to be sewn within `d`.
pub fn faults(parts: &[&Solid], d: f64) -> Skin {
    let mut skin = Skin::default();
    if !(d.is_finite() && d > 0.0) {
        return skin;
    }
    let faces: Vec<(usize, FaceId)> = (parts.iter().enumerate())
        .flat_map(|(p, s)| (0..s.faces.len()).map(move |f| (p, f)))
        .collect();
    let mut left_out = vec![false; faces.len()];
    let place: HashMap<(usize, FaceId), usize> =
        faces.iter().enumerate().map(|(k, f)| (*f, k)).collect();
    for (twice, first) in doubled(parts, d) {
        left_out[place[&twice]] = true;
        skin.faults.push(Fault {
            kind: FaultKind::Doubled,
            at: face_at(parts, twice),
            size: outline(parts, twice),
            faces: vec![twice, first],
            edges: Vec::new(),
        });
    }
    let mut tiny = vec![false; faces.len()];
    for (f, width) in slivers(parts, NARROW * d) {
        tiny[place[&f]] = true;
        if left_out[place[&f]] {
            continue;
        }
        skin.faults.push(Fault {
            kind: FaultKind::TinyFace,
            at: face_at(parts, f),
            size: width,
            faces: vec![f],
            edges: Vec::new(),
        });
    }
    let lines = lines(parts, &place, &left_out);
    single_edges(parts, &faces, &tiny, &lines, d, &mut skin);
    let met = meetings(&lines, &tiny, d, &mut skin);
    let turned = pieces(parts, &faces, &left_out, &lines, &met, d, &mut skin);
    skin.faults.extend(turned);
    openings(&faces, &lines, &met, d, &mut skin);
    skin.faults.sort_by_key(|f| f.kind);
    skin
}

/// Every edge in use, with its faces.
fn lines<'a>(
    parts: &[&'a Solid],
    place: &HashMap<(usize, FaceId), usize>,
    left_out: &[bool],
) -> Vec<Line<'a>> {
    let mut out = Vec::new();
    for (p, part) in parts.iter().enumerate() {
        let mut uses = vec![Vec::new(); part.edges.len()];
        for (f, face) in part.faces.iter().enumerate() {
            let k = place[&(p, f)];
            if !left_out[k] {
                for ce in face.loops.iter().flatten() {
                    uses[ce.edge].push((k, ce.reversed));
                }
            }
        }
        for (e, uses) in uses.into_iter().enumerate().filter(|(_, u)| !u.is_empty()) {
            let edge = &part.edges[e];
            let points = points(edge);
            out.push(Line {
                at: (p, e),
                edge,
                points,
                around: Around::of(points),
                uses,
            });
        }
    }
    out
}

/// Faults an edge has of its own.
fn single_edges(
    parts: &[&Solid],
    faces: &[(usize, FaceId)],
    tiny: &[bool],
    lines: &[Line],
    d: f64,
    skin: &mut Skin,
) {
    for l in lines {
        let mut say = |kind, size, at| {
            skin.faults.push(Fault {
                kind,
                at,
                size,
                faces: l.uses.iter().map(|u| faces[u.0]).collect(),
                edges: vec![l.at],
            })
        };
        let middle = l.points[POINTS / 2];
        if l.uses.len() > 2 {
            say(FaultKind::ThirdFace, l.uses.len() as f64, middle);
        }
        // The short sides of a tiny face go with it.
        if l.chords() < SHORT * d && !l.uses.iter().all(|u| tiny[u.0]) {
            let long = edge_length(l.edge).value;
            if long < SHORT * d {
                say(FaultKind::TinyEdge, long, middle);
            }
        }
        let mut off = (0.0, middle);
        for u in &l.uses {
            let (p, f) = faces[u.0];
            for q in l.points.iter().step_by(2) {
                let away = parts[p].faces[f].surface.closest(*q).1.distance(*q);
                if away > off.0 {
                    off = (away, *q);
                }
            }
        }
        if off.0 > d {
            say(FaultKind::OffFace, off.0, off.1);
        }
    }
}

/// How the free edges lie to each other.
struct Meetings {
    /// The free edges that meet the others all along.
    met: Vec<bool>,
    /// How far each is from the others, at the most.
    away: Vec<f64>,
    /// Two edges that run together, and whether they run the same way.
    links: Vec<(usize, usize, bool)>,
}

/// Another edge, how far each point is from it, and the gap both ways.
type Near = (usize, [f64; POINTS], f64);

fn meetings(lines: &[Line], tiny: &[bool], d: f64, skin: &mut Skin) -> Meetings {
    // Openings are told from gaps by what lies farther than any gap offered.
    let reach = (GAP * d).max(STEP * MOST);
    // Shorter than the distance an edge has no direction: it vanishes in the
    // sewing.
    let short = |l: &Line| l.chords() <= d;
    let mut cover = vec![[reach; POINTS]; lines.len()];
    let mut near: Vec<Vec<Near>> = vec![Vec::new(); lines.len()];
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|&a, &b| lines[a].around.lo.x.total_cmp(&lines[b].around.lo.x));
    for (i, &a) in order.iter().enumerate() {
        for &b in &order[i + 1..] {
            let (x, y) = (&lines[a], &lines[b]);
            if y.around.lo.x > x.around.hi.x + reach {
                break;
            }
            if !(x.free() || y.free()) || !x.around.near(&y.around, reach) {
                continue;
            }
            // The two long sides of a sliver are no pair.
            let same = |u: &(usize, bool)| y.uses.iter().any(|v| v.0 == u.0);
            if x.uses.iter().any(|u| same(u) && tiny[u.0]) {
                continue;
            }
            let (dx, dy) = (x.to(y), y.to(x));
            let gap = most(&dx).max(most(&dy));
            // An edge inside a piece is no partner: at it a third face stands.
            if !(x.free() && y.free()) {
                if gap <= d && !short(x) && !short(y) {
                    third(lines, &[a, b], skin);
                }
                continue;
            }
            for k in 0..POINTS {
                cover[a][k] = cover[a][k].min(dx[k]);
                cover[b][k] = cover[b][k].min(dy[k]);
            }
            near[a].push((b, dx, gap));
            near[b].push((a, dy, gap));
        }
    }
    let away: Vec<f64> = cover.iter().map(most).collect();
    let met: Vec<bool> = (lines.iter().zip(&away))
        .map(|(l, a)| !l.free() || *a <= d || short(l))
        .collect();
    let mut links = Vec::new();
    for (a, l) in lines.iter().enumerate() {
        if !l.free() || !met[a] || short(l) {
            continue;
        }
        let partners: Vec<usize> = (near[a].iter())
            .filter(|n| n.2 <= d && !short(&lines[n.0]))
            .map(|n| n.0)
            .collect();
        match partners[..] {
            [b] => {
                if a < b {
                    skin.pairs += 1;
                    links.push((a, b, l.along(&lines[b], POINTS / 2)));
                }
            }
            // It meets several edges, a piece of it each.
            [] => {
                for (b, dx, _) in &near[a] {
                    if let Some(k) = (1..POINTS - 1).find(|&k| dx[k] <= d) {
                        links.push((a, *b, l.along(&lines[*b], k)));
                    }
                }
            }
            _ => {
                if partners.iter().all(|&b| a < b) {
                    let mut all = vec![a];
                    all.extend(&partners);
                    third(lines, &all, skin);
                }
            }
        }
    }
    skin.offered = offered(lines, &away);
    Meetings { met, away, links }
}

fn third(lines: &[Line], all: &[usize], skin: &mut Skin) {
    skin.faults.push(Fault {
        kind: FaultKind::ThirdFace,
        at: lines[all[0]].points[POINTS / 2],
        size: all.iter().map(|&k| lines[k].uses.len()).sum::<usize>() as f64,
        faces: Vec::new(),
        edges: all.iter().map(|&k| lines[k].at).collect(),
    });
}

/// The distance behind the widest gap, where the next free edge is ten times
/// farther from anything: `1.5` times that gap, but not over a quarter of the
/// shortest edge nor over [`MOST`]. Without such a step the person chooses.
fn offered(lines: &[Line], away: &[f64]) -> Option<f64> {
    let long = lines.iter().map(Line::chords).filter(|l| *l > MOST);
    let cap = (0.25 * long.fold(f64::INFINITY, f64::min)).min(MOST);
    let free = lines.iter().zip(away).filter(|(l, _)| l.free());
    // Edges that are together have no gap: the step from them to the first real
    // one would be the largest of all.
    let mut gaps: Vec<f64> = free.map(|(_, g)| *g).filter(|g| *g > EXACT).collect();
    if gaps.is_empty() {
        return None;
    }
    // A skin whose edges all have a partner has no opening to compare with.
    gaps.push(STEP * MOST);
    gaps.sort_by(f64::total_cmp);
    let (ratio, gap) =
        (gaps.windows(2).map(|w| (w[1] / w[0], w[0]))).max_by(|a, b| a.0.total_cmp(&b.0))?;
    (ratio >= STEP && gap <= cap).then(|| (1.5 * gap).min(cap))
}

/// The pieces, and the faces that are turned in them.
fn pieces(
    parts: &[&Solid],
    faces: &[(usize, FaceId)],
    left_out: &[bool],
    lines: &[Line],
    met: &Meetings,
    d: f64,
    skin: &mut Skin,
) -> Vec<Fault> {
    // Neighbours, and whether one of the two has to turn.
    let mut beside: Vec<Vec<(usize, bool)>> = vec![Vec::new(); faces.len()];
    let mut link = |a: (usize, bool), b: (usize, bool), same_way: bool| {
        let odd = (a.1 == b.1) == same_way;
        beside[a.0].push((b.0, odd));
        beside[b.0].push((a.0, odd));
    };
    for l in lines {
        if let [a, b] = l.uses[..] {
            if a.0 != b.0 {
                link(a, b, true);
            }
        }
    }
    for &(x, y, same_way) in &met.links {
        let (a, b) = (lines[x].uses[0], lines[y].uses[0]);
        if a.0 != b.0 {
            link(a, b, same_way);
        }
    }
    let mut open = vec![false; faces.len()];
    for (l, met) in lines.iter().zip(&met.met) {
        if !met {
            open[l.uses[0].0] = true;
        }
    }
    let mut out = Vec::new();
    let mut turn: Vec<Option<bool>> = vec![None; faces.len()];
    for seed in 0..faces.len() {
        if left_out[seed] || turn[seed].is_some() {
            continue;
        }
        turn[seed] = Some(false);
        let mut own = vec![seed];
        let mut one_sided = None;
        let mut k = 0;
        while let Some(&f) = own.get(k) {
            k += 1;
            for &(g, odd) in &beside[f] {
                let want = turn[f].unwrap_or(false) ^ odd;
                match turn[g] {
                    None => {
                        turn[g] = Some(want);
                        own.push(g);
                    }
                    Some(is) if is != want => one_sided = Some(g),
                    Some(_) => {}
                }
            }
        }
        // The fewer are the turned ones.
        let count = own.iter().filter(|&&f| turn[f] == Some(true)).count();
        let odd_one = 2 * count <= own.len();
        let is_turned = |f: usize| (turn[f] == Some(true)) == odd_one;
        let turned: Vec<_> = (own.iter())
            .filter(|&&f| is_turned(f))
            .map(|&f| faces[f])
            .collect();
        if let Some(f) = one_sided {
            out.push(Fault {
                kind: FaultKind::OneSided,
                at: face_at(parts, faces[f]),
                size: own.len() as f64,
                faces: vec![faces[f]],
                edges: Vec::new(),
            });
        } else if let Some(&first) = turned.first() {
            out.push(Fault {
                kind: FaultKind::Turned,
                at: face_at(parts, first),
                size: turned.len() as f64,
                faces: turned,
                edges: Vec::new(),
            });
        }
        let closed = one_sided.is_none() && !own.iter().any(|&f| open[f]);
        let looks: Vec<((usize, FaceId), bool)> =
            own.iter().map(|&f| (faces[f], is_turned(f))).collect();
        skin.pieces.push(Piece {
            faces: own.len(),
            closed,
            volume: closed.then(|| volume(parts, &looks, d)).flatten(),
            opening: match closed {
                true => DVec3::ZERO,
                false => opening(parts, &looks),
            },
        });
    }
    out
}

fn opening(parts: &[&Solid], looks: &[((usize, FaceId), bool)]) -> DVec3 {
    let o = looks.first().map_or(DVec3::ZERO, |l| face_at(parts, l.0));
    (looks.iter())
        .map(|&((p, f), turned)| {
            let own = area_vector(parts[p], &parts[p].faces[f], o);
            if turned {
                -own
            } else {
                own
            }
        })
        .sum()
}

/// The volume inside a closed piece; `None` for one folded flat, thinner than
/// the distance everywhere.
fn volume(parts: &[&Solid], looks: &[((usize, FaceId), bool)], d: f64) -> Option<f64> {
    let mut by_part: BTreeMap<usize, Vec<(FaceId, bool)>> = BTreeMap::new();
    for &((p, f), turned) in looks {
        by_part.entry(p).or_default().push((f, turned));
    }
    let own: Vec<Solid> = (by_part.iter())
        .map(|(&p, faces)| {
            let mut s = parts[p].clone();
            s.faces = (faces.iter())
                .map(|&(f, turned)| {
                    let mut face = parts[p].faces[f].clone();
                    if turned {
                        face.invert();
                    }
                    face
                })
                .collect();
            s.shells.clear();
            s.lumps.clear();
            s
        })
        .collect();
    let mut whole = Solid::side_by_side(&own.iter().collect::<Vec<_>>());
    whole.shells = vec![Shell {
        faces: (0..whole.faces.len()).collect(),
    }];
    whole.lumps = vec![Lump { shells: vec![0] }];
    let p = solid_properties(&whole)?;
    (p.volume.abs() >= 0.5 * d * p.area).then_some(p.volume.abs())
}

/// The free edges that meet nothing, end to end: each chain a gap or an
/// opening.
fn openings(faces: &[(usize, FaceId)], lines: &[Line], met: &Meetings, d: f64, skin: &mut Skin) {
    let lone: Vec<usize> = (0..lines.len()).filter(|&k| !met.met[k]).collect();
    skin.free = lone.len();
    let mut of: Vec<usize> = (0..lone.len()).collect();
    let mut ends: HashMap<[i64; 3], Vec<(usize, DVec3)>> = HashMap::new();
    let cell = 2.0 * d;
    for (i, &k) in lone.iter().enumerate() {
        for p in [lines[k].points[0], lines[k].points[POINTS - 1]] {
            let at = (p / cell).floor().to_array().map(|x| x as i64);
            for n in 0..27 {
                let by = [n % 3 - 1, n / 3 % 3 - 1, n / 9 - 1];
                let there = std::array::from_fn(|c| at[c].saturating_add(by[c]));
                for (j, q) in ends.get(&there).into_iter().flatten() {
                    if p.distance(*q) <= d {
                        let (a, b) = (root(&mut of, i), root(&mut of, *j));
                        of[a.max(b)] = a.min(b);
                    }
                }
            }
            ends.entry(at).or_default().push((i, p));
        }
    }
    let mut chains: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &k) in lone.iter().enumerate() {
        chains.entry(root(&mut of, i)).or_default().push(k);
    }
    for chain in chains.into_values() {
        let widest = chain.iter().copied().max_by(|&a, &b| {
            let by = |k: usize| met.away[k];
            by(a).total_cmp(&by(b))
        });
        let Some(widest) = widest else { continue };
        let gap = met.away[widest];
        let long: f64 = chain
            .iter()
            .map(|&k| edge_length(lines[k].edge).value)
            .sum();
        let (kind, size) = match gap <= GAP * d {
            true => (FaultKind::Gap, gap),
            false => (FaultKind::Open, long),
        };
        skin.faults.push(Fault {
            kind,
            at: lines[widest].points[POINTS / 2],
            size,
            faces: chain.iter().map(|&k| faces[lines[k].uses[0].0]).collect(),
            edges: chain.iter().map(|&k| lines[k].at).collect(),
        });
    }
}

/// A point on a face, by its outline.
fn face_at(parts: &[&Solid], (p, f): (usize, FaceId)) -> DVec3 {
    let part = parts[p];
    let edges = part.faces[f].loops.iter().flatten();
    let all: Vec<DVec3> = edges.flat_map(|ce| points(&part.edges[ce.edge])).collect();
    let surface = &part.faces[f].surface;
    match all.len() {
        0 => surface.eval(glam::DVec2::ZERO),
        n => surface.closest(all.iter().sum::<DVec3>() / n as f64).1,
    }
}

/// The length around a face.
fn outline(parts: &[&Solid], (p, f): (usize, FaceId)) -> f64 {
    let edges = parts[p].faces[f].loops.iter().flatten();
    edges
        .map(|ce| edge_length(&parts[p].edges[ce.edge]).value)
        .sum()
}

/// The lines a fault is drawn with: its edges, else the outline of its faces.
pub fn drawn(parts: &[&Solid], fault: &Fault) -> Vec<[DVec3; 2]> {
    let of_faces = || -> Vec<(usize, EdgeId)> {
        let loops = |&(p, f): &(usize, FaceId)| {
            let all = parts[p].faces[f].loops.iter().flatten();
            all.map(|ce| (p, ce.edge)).collect::<Vec<_>>()
        };
        fault.faces.iter().flat_map(loops).collect()
    };
    let edges = match fault.edges.is_empty() {
        true => of_faces(),
        false => fault.edges.clone(),
    };
    let lines = edges.iter().flat_map(|&(p, e)| {
        let points = points(&parts[p].edges[e]);
        (0..POINTS - 1).map(move |k| [points[k], points[k + 1]])
    });
    lines.collect()
}
