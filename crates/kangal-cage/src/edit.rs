// SPDX-License-Identifier: AGPL-3.0-or-later
//! Commands on a cage (docs/design/cage.md §5): each takes a cage and gives
//! another one that keeps every rule, or says why not. Points and faces that
//! stay keep their numbers as far as nothing before them went.

use crate::cage::{key, sides, Cage, CageError, Crease, ENDLESS};
use glam::DVec3;
use std::collections::{BTreeSet, HashMap, HashSet};

/// A sum of normals this much shorter than its parts gives no way.
const NO_WAY: f64 = 1e-6;

/// The faces of `set` moved out by `distance` along the mean of their normals,
/// with a band of new faces round them. A whole open sheet pushed out leaves
/// its old faces behind, turned over: it becomes a closed body.
pub fn push_out(cage: &Cage, set: &[usize], distance: f64) -> Result<Cage, CageError> {
    cage.has_its_points()?;
    let set: BTreeSet<usize> = set.iter().copied().collect();
    if set.is_empty() || set.iter().any(|k| *k >= cage.faces.len()) {
        return Err(CageError::NoWay);
    }
    if !(distance.is_finite() && distance != 0.0) {
        return Err(CageError::BadValue);
    }
    let sum: DVec3 = set.iter().map(|k| cage.area(*k)).sum();
    let size: f64 = set.iter().map(|k| cage.area(*k).length()).sum();
    if sum.length() <= NO_WAY * size {
        return Err(CageError::NoWay);
    }
    let by = sum.normalize() * distance;
    let within: HashSet<(u32, u32)> = set.iter().flat_map(|k| sides(&cage.faces[*k])).collect();
    let all: HashSet<(u32, u32)> = cage.faces.iter().flat_map(|f| sides(f)).collect();
    // In a fixed order: as the faces run.
    let rim: Vec<(u32, u32)> = (set.iter().flat_map(|k| sides(&cage.faces[*k])))
        .filter(|(a, b)| !within.contains(&(*b, *a)))
        .collect();
    if rim.is_empty() {
        return Err(CageError::NoWay);
    }
    let is_alone = rim.iter().all(|(a, b)| !all.contains(&(*b, *a)));
    let mut out = cage.clone();
    let mut to: HashMap<u32, u32> = HashMap::new();
    let on_rim: HashSet<u32> = rim.iter().flat_map(|(a, b)| [*a, *b]).collect();
    let mut points: Vec<u32> = (set.iter().flat_map(|k| cage.faces[*k].iter().copied())).collect();
    points.sort_unstable();
    points.dedup();
    for p in points {
        let place = cage.points[p as usize] + by;
        if on_rim.contains(&p) || is_alone {
            to.insert(p, out.points.len() as u32);
            out.points.push(place);
        } else {
            out.points[p as usize] = place;
        }
    }
    let new = |p: u32| to.get(&p).copied().unwrap_or(p);
    if is_alone {
        for k in &set {
            let back = cage.faces[*k].iter().rev().copied().collect();
            out.faces.push(back);
        }
    }
    for k in &set {
        out.faces[*k].iter_mut().for_each(|p| *p = new(*p));
    }
    out.faces
        .extend(rim.iter().map(|&(a, b)| vec![a, b, new(b), new(a)]));
    // Sharp lines within the faces go with them.
    let rims: HashSet<[u32; 2]> = rim.iter().map(|(a, b)| key(*a, *b)).collect();
    let mut creases: Vec<Crease> = Vec::new();
    for c in &cage.creases {
        let [a, b] = c.edge;
        let inside = within.contains(&(a, b)) || within.contains(&(b, a));
        if inside && !rims.contains(&key(a, b)) {
            creases.push(Crease {
                edge: key(new(a), new(b)),
                ..*c
            });
            if is_alone {
                creases.push(*c);
            }
        } else {
            creases.push(*c);
        }
    }
    creases.sort_by_key(|c| c.edge);
    out.creases = creases;
    checked(out)
}

/// A loop of new edges across the faces beside each other, begun at `edge`:
/// from an edge to the opposite one of every four-sided face, until it closes
/// or comes to another face or a border. The new points lie at `share` of the
/// edges, counted from the first point of `edge`.
pub fn cut_loop(cage: &Cage, edge: [u32; 2], share: f64) -> Result<Cage, CageError> {
    cage.has_its_points()?;
    if !(share > 0.0 && share < 1.0) {
        return Err(CageError::BadValue);
    }
    let ways: HashMap<(u32, u32), usize> = (cage.faces.iter().enumerate())
        .flat_map(|(k, f)| sides(f).map(move |s| (s, k)))
        .collect();
    let [a, b] = edge;
    if !ways.contains_key(&(a, b)) && !ways.contains_key(&(b, a)) {
        return Err(CageError::Loop);
    }
    // Edges crossed, each from the same side of the loop to the other, and the
    // faces crossed.
    let mut edges = vec![(a, b)];
    let mut faces: Vec<usize> = Vec::new();
    let mut is_closed = false;
    for turned in [false, true] {
        let mut at = (a, b);
        loop {
            // The face that runs along the edge from its first point, or back.
            let way = if turned { (at.1, at.0) } else { at };
            let Some(&k) = ways.get(&way) else { break };
            let f = &cage.faces[k];
            if f.len() != 4 {
                break;
            }
            if faces.contains(&k) {
                return Err(CageError::Crossing);
            }
            let c = f.iter().position(|p| *p == way.0).unwrap_or(0);
            let (over, before) = (f[(c + 2) % 4], f[(c + 3) % 4]);
            faces.push(k);
            // Across from the first point of `way` lies `before`.
            at = if turned {
                (over, before)
            } else {
                (before, over)
            };
            if key(at.0, at.1) == key(a, b) {
                if at != (a, b) {
                    return Err(CageError::Crossing);
                }
                is_closed = true;
                break;
            }
            edges.push(at);
        }
        if is_closed {
            break;
        }
    }
    let mut out = cage.clone();
    let mut middle: HashMap<[u32; 2], u32> = HashMap::new();
    for (p, q) in &edges {
        if middle.contains_key(&key(*p, *q)) {
            return Err(CageError::Crossing);
        }
        middle.insert(key(*p, *q), out.points.len() as u32);
        let (from, to) = (cage.points[*p as usize], cage.points[*q as usize]);
        out.points.push(from.lerp(to, share));
    }
    for k in 0..cage.faces.len() {
        let f = &cage.faces[k];
        if faces.contains(&k) {
            // Its two opposite edges that are cut.
            let c = (0..2).find(|c| middle.contains_key(&key(f[*c], f[c + 1])));
            let c = c.ok_or(CageError::Crossing)?;
            let [p, q, r, s] = [0, 1, 2, 3].map(|k| f[(c + k) % 4]);
            let (m, n) = (middle[&key(p, q)], middle.get(&key(r, s)));
            let n = *n.ok_or(CageError::Crossing)?;
            out.faces[k] = vec![p, m, n, s];
            out.faces.push(vec![m, q, r, n]);
        } else if sides(f).any(|(p, q)| middle.contains_key(&key(p, q))) {
            // Where the loop ends the face gets one corner more.
            let mut own = Vec::new();
            for (p, q) in sides(f) {
                own.push(p);
                own.extend(middle.get(&key(p, q)));
            }
            out.faces[k] = own;
        }
    }
    let mut creases = Vec::new();
    for c in &cage.creases {
        match middle.get(&key(c.edge[0], c.edge[1])) {
            Some(m) => creases.extend(c.edge.map(|p| Crease {
                edge: key(p, *m),
                ..*c
            })),
            None => creases.push(*c),
        }
    }
    creases.sort_by_key(|c| c.edge);
    out.creases = creases;
    checked(out)
}

/// Where a loop of edges is: round a face, or the border an edge lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopAt {
    Face(usize),
    Border([u32; 2]),
}

/// The points of a loop in the order a face closing it would have.
fn loop_of(cage: &Cage, at: LoopAt) -> Result<Vec<u32>, CageError> {
    let edge = match at {
        LoopAt::Face(k) => return cage.faces.get(k).cloned().ok_or(CageError::Loop),
        LoopAt::Border(edge) => edge,
    };
    let ways: HashSet<(u32, u32)> = cage.faces.iter().flat_map(|f| sides(f)).collect();
    // The missing face runs against its neighbours.
    let next: HashMap<u32, u32> = (ways.iter())
        .filter(|(a, b)| !ways.contains(&(*b, *a)))
        .map(|(a, b)| (*b, *a))
        .collect();
    let start = (next.get(&edge[0]) == Some(&edge[1])).then_some(edge[0]);
    let start = start.or((next.get(&edge[1]) == Some(&edge[0])).then_some(edge[1]));
    let start = start.ok_or(CageError::Loop)?;
    let mut out = vec![start];
    let mut at = next[&start];
    while at != start {
        out.push(at);
        if out.len() > next.len() {
            return Err(CageError::Loop);
        }
        at = *next.get(&at).ok_or(CageError::Loop)?;
    }
    Ok(out)
}

/// A band of faces between two loops of as many edges, turned so that its
/// edges are the shortest. Faces that were the loops go.
pub fn bridge(cage: &Cage, first: LoopAt, second: LoopAt) -> Result<Cage, CageError> {
    cage.has_its_points()?;
    let (a, b) = (loop_of(cage, first)?, loop_of(cage, second)?);
    let n = a.len();
    if first == second || b.len() != n || a.iter().any(|p| b.contains(p)) {
        return Err(CageError::Loop);
    }
    let at = |p: u32| cage.points[p as usize];
    // The second runs back beside the first.
    let across = |turn: usize, i: usize| b[(turn + n - i % n) % n];
    let long =
        |turn: usize| -> f64 { (0..n).map(|i| at(a[i]).distance(at(across(turn, i)))).sum() };
    let turn = (0..n).min_by(|x, y| long(*x).total_cmp(&long(*y)));
    let turn = turn.unwrap_or(0);
    let mut out = cage.clone();
    let mut gone: Vec<usize> = Vec::new();
    for l in [first, second] {
        if let LoopAt::Face(k) = l {
            gone.push(k);
        }
    }
    let band = (0..n).map(|i| {
        let j = (i + 1) % n;
        vec![a[i], a[j], across(turn, i + 1), across(turn, i)]
    });
    out.faces.extend(band);
    without(out, &gone)
}

/// The hole whose border holds `edge` closed by one face.
pub fn fill(cage: &Cage, edge: [u32; 2]) -> Result<Cage, CageError> {
    let face = loop_of(cage, LoopAt::Border(edge))?;
    let mut out = cage.clone();
    out.faces.push(face);
    checked(out)
}

/// The points of `set` as one, in the middle of them. Faces left with fewer
/// than three corners go.
pub fn weld(cage: &Cage, set: &[u32]) -> Result<Cage, CageError> {
    cage.has_its_points()?;
    let set: BTreeSet<u32> = set.iter().copied().collect();
    let first = *set.first().ok_or(CageError::Loop)?;
    if set.len() < 2 || set.iter().any(|p| *p as usize >= cage.points.len()) {
        return Err(CageError::Loop);
    }
    let sum: DVec3 = set.iter().map(|p| cage.points[*p as usize]).sum();
    let mut out = cage.clone();
    out.points[first as usize] = sum / set.len() as f64;
    let new = |p: u32| if set.contains(&p) { first } else { p };
    for f in &mut out.faces {
        f.iter_mut().for_each(|p| *p = new(*p));
        f.dedup();
        if f.len() > 1 && f.first() == f.last() {
            f.pop();
        }
    }
    let gone: Vec<usize> = (0..out.faces.len())
        .filter(|k| out.faces[*k].len() < 3)
        .collect();
    let out = taken_out(out.renumbered(|p| Some(new(p))), &gone);
    out.check()?;
    Ok(out)
}

/// The cage without these faces.
pub fn delete(cage: &Cage, faces: &[usize]) -> Result<Cage, CageError> {
    cage.has_its_points()?;
    without(cage.clone(), faces)
}

fn without(cage: Cage, gone: &[usize]) -> Result<Cage, CageError> {
    checked(taken_out(cage, gone))
}

fn taken_out(mut cage: Cage, gone: &[usize]) -> Cage {
    let mut k = 0;
    cage.faces.retain(|_| {
        k += 1;
        !gone.contains(&(k - 1))
    });
    cage.tidy()
}

fn checked(cage: Cage) -> Result<Cage, CageError> {
    cage.check()?;
    Ok(cage)
}

/// The cage and its picture behind the plane through `origin` square to
/// `normal`. Points of its border within `near` of the plane are set on it and
/// are one with their picture; there the skin runs on smoothly, or with a
/// sharp line when `is_sharp`. The faces of the picture follow the others in
/// the same order.
pub fn mirrored(
    cage: &Cage,
    origin: DVec3,
    normal: DVec3,
    near: f64,
    is_sharp: bool,
) -> Result<Cage, CageError> {
    cage.check()?;
    let normal = normal.try_normalize().ok_or(CageError::BadValue)?;
    let ways: HashSet<(u32, u32)> = cage.faces.iter().flat_map(|f| sides(f)).collect();
    let border = cage.border();
    let off = cage.points.iter().map(|p| (*p - origin).dot(normal));
    if off.clone().any(|d| d > near) && off.clone().any(|d| d < -near) {
        return Err(CageError::Across);
    }
    let mut out = cage.clone();
    let mut to: Vec<u32> = Vec::with_capacity(cage.points.len());
    for (k, p) in cage.points.iter().enumerate() {
        let off = (*p - origin).dot(normal);
        if off.abs() <= near && border.contains(&(k as u32)) {
            out.points[k] = *p - normal * off;
            to.push(k as u32);
        } else {
            to.push(out.points.len() as u32);
            out.points.push(*p - normal * (2.0 * off));
        }
    }
    let new = |p: u32| to[p as usize];
    for f in &cage.faces {
        out.faces.push(f.iter().rev().map(|p| new(*p)).collect());
    }
    for c in &cage.creases {
        let edge = key(new(c.edge[0]), new(c.edge[1]));
        if edge != key(c.edge[0], c.edge[1]) {
            out.creases.push(Crease { edge, ..*c });
        }
    }
    for p in &cage.corners {
        if new(*p) != *p {
            out.corners.push(new(*p));
        }
    }
    if is_sharp {
        for (a, b) in ways.iter().filter(|(a, b)| !ways.contains(&(*b, *a))) {
            if new(*a) == *a && new(*b) == *b {
                out.set_sharp([*a, *b], ENDLESS);
            }
        }
    }
    out.creases.sort_by_key(|c| c.edge);
    checked(out)
}
