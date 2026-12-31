// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the nodes of one face follow the nodes of another whose mesh does
//! not match: rows `Σ w x = 0` over node numbers. They hold for each
//! component of any nodal field (displacement, temperature, position).
//!
//! Two ways: [`TieMethod::Mortar`] asks for equal averages over the common
//! area, with a dual multiplier basis so each node of the following face
//! stands alone in its row; [`TieMethod::Points`] ties each node to the
//! point under it. Only the first passes the patch test; the second is
//! kept for comparison. Design: `docs/design/mesh-connections.md`.

use super::dense;
use super::surface::{face_shape, triangle_rule, Facet, FacetGrid, Patch};
use super::vec3::{add_scaled, cross, dot, norm, sub, V3};
use crate::face_shape::{face_corners, FACE_NODES};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TieMethod {
    #[default]
    Mortar,
    Points,
}

/// Rows of a tie; the key is the node the row belongs to.
pub(crate) type Rows = BTreeMap<usize, Vec<(usize, f64)>>;

/// The relation between the two faces of a tie.
#[derive(Clone, Debug)]
pub(crate) struct TieWeights {
    pub rows: Rows,
    /// Nodes that share a face, both with a row.
    pub neighbours: BTreeMap<usize, BTreeSet<usize>>,
    /// Common area (zero for the point method) and its centre.
    pub common: f64,
    pub centre: V3,
    /// Largest distance between the faces where they are tied.
    pub gap: f64,
}

/// The functions the pressure between the faces is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MultiplierBasis {
    /// Each node stands alone in its row; the functions change sign.
    Dual,
    /// Nowhere negative, so a pressure made of them never pulls.
    Positive,
}

/// Faces turned further apart than this do not face each other.
const FACING: f64 = -0.5;
/// From this covered share on a face uses the dual basis of its covered
/// part; below, the plain one, which stays well conditioned.
const DUAL_FROM: f64 = 0.95;
/// A node with less than this share of its weight covered has no row of
/// its own: the row is added to those of its neighbours.
const SMALL: f64 = 0.05;
/// Share of the mid functions given to the corner functions, so all have
/// a positive average on a face with middle nodes (Popp et al. 2012).
pub(crate) const BLEND: f64 = 0.2;

/// A point of the common area seen from both faces.
struct CommonPoint {
    follower_face: usize,
    follower: [f64; 2],
    leader_face: usize,
    leader: [f64; 2],
    weight: f64,
}

/// The common area of two patches, by the faces of the following one.
pub(crate) struct Common {
    points: Vec<Vec<CommonPoint>>,
    pub area: f64,
    centre: V3,
    gap: f64,
    /// Points whose place on a face with bent edges was not found; they have
    /// that of the flat piece they lie on.
    pub unsettled: usize,
}

impl Common {
    /// Whether some face of `follower` is covered more than once.
    pub fn overfull(&self, follower: &Patch) -> bool {
        self.points
            .iter()
            .zip(&follower.faces)
            .any(|(points, face)| points.iter().map(|p| p.weight).sum::<f64>() > 1.02 * face.area)
    }

    pub fn centre(&self) -> V3 {
        self.centre
    }

    /// The part of the common area that belongs to each node of the
    /// following face and of the other one.
    pub fn shares(&self, follower: &Patch, leader: &Patch) -> [BTreeMap<usize, f64>; 2] {
        let mut out = [BTreeMap::new(), BTreeMap::new()];
        for p in self.points.iter().flatten() {
            let own = (follower.faces[p.follower_face].nodes(), p.follower);
            let other = (leader.faces[p.leader_face].nodes(), p.leader);
            for (sums, (nodes, at)) in out.iter_mut().zip([own, other]) {
                let shapes = blended(nodes.len(), face_shape(nodes.len(), at));
                for (n, s) in nodes.iter().zip(shapes) {
                    *sums.entry(*n).or_insert(0.0) += p.weight * s;
                }
            }
        }
        out
    }
}

/// Cuts every facet of `follower` with the facets of `leader` over it.
pub(crate) fn common_area(follower: &Patch, leader: &Patch, max_gap: f64) -> Common {
    let grid = FacetGrid::new(leader, max_gap);
    let mut out = Common {
        points: (0..follower.faces.len()).map(|_| Vec::new()).collect(),
        area: 0.0,
        centre: [0.0; 3],
        gap: 0.0,
        unsettled: 0,
    };
    let mut moment = [0.0; 3];
    for facet in &follower.facets {
        let plane = Plane::of(facet);
        let own = facet.corners.map(|p| plane.flat(p));
        for m in grid.near(&facet.corners) {
            let other = &leader.facets[m];
            if dot(other.normal, facet.normal) > FACING {
                continue;
            }
            let can = |only: &BTreeSet<_>| only.contains(&(facet.face, other.face));
            if !follower.only.as_ref().is_none_or(can) {
                continue;
            }
            // Seen along this normal the other facet runs backwards.
            let back = [2, 1, 0];
            let over = back.map(|i| plane.flat(other.corners[i]));
            let piece = clip(&own, &over);
            let twice = twice_area(&piece);
            if twice <= 1e-12 * facet.area {
                continue;
            }
            let middle = mean(&piece);
            for i in 0..piece.len() {
                let tri = [middle, piece[i], piece[(i + 1) % piece.len()]];
                let area = 0.5 * twice_area(&tri);
                for (b, w) in triangle_rule() {
                    let p: P2 = [0, 1].map(|k| (0..3).map(|j| b[j] * tri[j][k]).sum());
                    let (Some(mine), Some(theirs)) = (barycentric(&own, p), barycentric(&over, p))
                    else {
                        continue;
                    };
                    let theirs = back.map(|i| theirs[i]);
                    let gap = plane.height(other.at(theirs));
                    if gap.abs() > max_gap {
                        continue;
                    }
                    let weight = area * w;
                    out.area += weight;
                    out.gap = out.gap.max(gap.abs());
                    moment = add_scaled(moment, weight, facet.at(mine));
                    let (own_at, own_found) = follower.local_at(facet, mine);
                    let (other_at, other_found) = leader.local_at(other, theirs);
                    out.unsettled += usize::from(!(own_found && other_found));
                    out.points[facet.face].push(CommonPoint {
                        follower_face: facet.face,
                        follower: own_at,
                        leader_face: other.face,
                        leader: other_at,
                        weight,
                    });
                }
            }
        }
    }
    if out.area > 0.0 {
        out.centre = moment.map(|x| x / out.area);
    }
    out
}

/// Equal averages over the common area.
pub(crate) fn mortar(follower: &Patch, leader: &Patch, common: &Common) -> TieWeights {
    let sums = sums(
        follower,
        leader,
        common,
        MultiplierBasis::Dual,
        |_, _, _| [1.0],
    );
    let single = |r: BTreeMap<usize, [f64; 1]>| r.into_iter().map(|(n, [c])| (n, c)).collect();
    TieWeights {
        rows: (sums.rows.into_iter())
            .map(|(n, r)| (n, tidy(single(r))))
            .collect(),
        neighbours: sums.neighbours,
        common: common.area,
        centre: common.centre,
        gap: common.gap,
    }
}

/// `N` sums for every node of the following face with a row: the nodes of
/// both faces with their coefficients.
pub(crate) struct Sums<const N: usize> {
    pub rows: BTreeMap<usize, BTreeMap<usize, [f64; N]>>,
    pub neighbours: BTreeMap<usize, BTreeSet<usize>>,
    /// The area each row stands for.
    pub areas: BTreeMap<usize, f64>,
}

/// Integrates the function of each node times the difference of the two
/// faces over the common area, with `N` factors. `factors` gets the node the
/// row belongs to, and the nodes of the face of a point with their shape
/// functions there.
pub(crate) fn sums<const N: usize>(
    follower: &Patch,
    leader: &Patch,
    common: &Common,
    basis: MultiplierBasis,
    factors: impl Fn(usize, &[usize], &[f64; FACE_NODES]) -> [f64; N],
) -> Sums<N> {
    let mut areas: BTreeMap<usize, f64> = BTreeMap::new();
    let mut rows: BTreeMap<usize, BTreeMap<usize, [f64; N]>> = BTreeMap::new();
    let mut covered: BTreeMap<usize, f64> = BTreeMap::new();
    let mut whole: BTreeMap<usize, f64> = BTreeMap::new();
    let mut neighbours: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for facet in &follower.facets {
        let nodes = follower.faces[facet.face].nodes();
        for (b, w) in triangle_rule() {
            let (at, _) = follower.local_at(facet, b);
            let n = blended(nodes.len(), face_shape(nodes.len(), at));
            for (i, node) in nodes.iter().enumerate() {
                *whole.entry(*node).or_insert(0.0) += w * facet.area * n[i] * n[i];
            }
        }
    }
    for (face, points) in follower.faces.iter().zip(&common.points) {
        if points.is_empty() {
            continue;
        }
        let nodes = face.nodes();
        let basis = match basis {
            MultiplierBasis::Dual => multiplier_basis(nodes.len(), points, face.area),
            MultiplierBasis::Positive => identity(),
        };
        for p in points {
            let shape = face_shape(nodes.len(), p.follower);
            let blend = blended(nodes.len(), shape);
            let others = leader.faces[p.leader_face].nodes();
            let other_shape = face_shape(others.len(), p.leader);
            for (j, node) in nodes.iter().enumerate() {
                *covered.entry(*node).or_insert(0.0) += p.weight * blend[j] * blend[j];
                let psi: f64 = (0..nodes.len()).map(|k| basis[j][k] * blend[k]).sum();
                *areas.entry(*node).or_insert(0.0) += p.weight * psi;
                let factors = factors(*node, nodes, &shape);
                let row = rows.entry(*node).or_default();
                for (n, i) in shape.iter().zip(nodes) {
                    add(row, *i, p.weight * psi * n, &factors);
                }
                for (n, i) in other_shape.iter().zip(others) {
                    add(row, *i, -p.weight * psi * n, &factors);
                }
            }
        }
        for a in nodes {
            let set = neighbours.entry(*a).or_default();
            set.extend(nodes.iter().filter(|b| *b != a));
        }
    }
    let share: BTreeMap<usize, f64> = covered.iter().map(|(n, c)| (*n, c / whole[n])).collect();
    merge_small(&mut rows, &mut areas, &mut neighbours, &share);
    Sums {
        rows,
        neighbours,
        areas,
    }
}

fn add<const N: usize>(
    row: &mut BTreeMap<usize, [f64; N]>,
    node: usize,
    weight: f64,
    values: &[f64; N],
) {
    let sum = row.entry(node).or_insert([0.0; N]);
    for (s, v) in sum.iter_mut().zip(values) {
        *s += weight * v;
    }
}

/// Every node of `follower` tied to the nearest point of `leader`.
pub(crate) fn points(follower: &Patch, leader: &Patch, max_gap: f64) -> TieWeights {
    let grid = FacetGrid::new(leader, max_gap);
    let mut out = TieWeights {
        rows: Rows::new(),
        neighbours: BTreeMap::new(),
        common: 0.0,
        centre: [0.0; 3],
        gap: 0.0,
    };
    let mut places: BTreeMap<usize, (V3, V3)> = BTreeMap::new();
    for facet in &follower.facets {
        let nodes = follower.faces[facet.face].nodes();
        for (corner, at) in facet.corners.iter().zip(facet.local) {
            // A corner of a facet is a node: the one whose shape is 1.
            let shape = face_shape(nodes.len(), at);
            for (n, s) in nodes.iter().zip(shape) {
                if s > 0.5 {
                    places.insert(*n, (*corner, facet.normal));
                }
            }
        }
    }
    // The middle nodes of straight sides are no corners of facets.
    for facet in &follower.facets {
        let nodes = follower.faces[facet.face].nodes();
        let corners = face_corners(nodes.len());
        for (k, middle) in nodes[corners..].iter().enumerate() {
            let ends = [k, (k + 1) % corners].map(|c| places.get(&nodes[c]).copied());
            if let ([Some((p, _)), Some((q, _))], false) = (ends, places.contains_key(middle)) {
                let place = add_scaled(p, 0.5, sub(q, p));
                places.insert(*middle, (place, facet.normal));
            }
        }
    }
    for (node, (place, normal)) in places {
        let mut best: Option<(f64, usize, V3)> = None;
        for m in grid.near(&[place]) {
            let other = &leader.facets[m];
            if dot(other.normal, normal) > FACING {
                continue;
            }
            let b = nearest(other, place);
            let d = norm(sub(other.at(b), place));
            if d <= max_gap && best.is_none_or(|x| d < x.0) {
                best = Some((d, m, b));
            }
        }
        let Some((d, m, b)) = best else { continue };
        let facet = &leader.facets[m];
        let nodes = leader.faces[facet.face].nodes();
        let shape = face_shape(nodes.len(), leader.local_at(facet, b).0);
        let mut row = BTreeMap::from([(node, 1.0)]);
        for (n, s) in nodes.iter().zip(shape) {
            *row.entry(*n).or_insert(0.0) -= s;
        }
        out.rows.insert(node, tidy(row));
        out.gap = out.gap.max(d);
        out.centre = add_scaled(out.centre, 1.0, place);
    }
    let count = out.rows.len().max(1) as f64;
    out.centre = out.centre.map(|x| x / count);
    out
}

/// Shape functions with a positive average each and the same sum.
pub(crate) fn blended(count: usize, n: [f64; FACE_NODES]) -> [f64; FACE_NODES] {
    let corners = face_corners(count);
    if count == corners {
        return n;
    }
    let mut out = [0.0; FACE_NODES];
    for i in 0..corners {
        // The sides before and after this corner.
        let before = corners + (i + corners - 1) % corners;
        out[i] = n[i] + BLEND * (n[corners + i] + n[before]);
        out[corners + i] = (1.0 - 2.0 * BLEND) * n[corners + i];
    }
    out
}

type Basis = [[f64; FACE_NODES]; FACE_NODES];

/// Rows of coefficients that turn the blended shape functions into the
/// multiplier functions of one face. They always sum to one, which is
/// what carries a constant pressure exactly.
fn multiplier_basis(count: usize, points: &[CommonPoint], area: f64) -> Basis {
    let plain = identity();
    let covered: f64 = points.iter().map(|p| p.weight).sum();
    if covered < DUAL_FROM * area {
        return plain;
    }
    let mut mass = vec![0.0; count * count];
    let mut average = vec![0.0; count * count];
    for p in points {
        let n = blended(count, face_shape(count, p.follower));
        for i in 0..count {
            average[i * count + i] += p.weight * n[i];
            for j in 0..count {
                mass[i * count + j] += p.weight * n[i] * n[j];
            }
        }
    }
    // The transpose of `average · mass⁻¹`; both are symmetric.
    let Some(x) = dense::solve(mass, average, count, 1e-10) else {
        return plain;
    };
    let mut basis = [[0.0; FACE_NODES]; FACE_NODES];
    for i in 0..count {
        for j in 0..count {
            basis[i][j] = x[j * count + i];
        }
    }
    basis
}

fn identity() -> Basis {
    std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))))
}

/// Adds the rows of barely covered nodes to those of their neighbours.
/// The sum of all rows stays, so a constant pressure still passes.
fn merge_small<const N: usize>(
    rows: &mut BTreeMap<usize, BTreeMap<usize, [f64; N]>>,
    areas: &mut BTreeMap<usize, f64>,
    neighbours: &mut BTreeMap<usize, BTreeSet<usize>>,
    share: &BTreeMap<usize, f64>,
) {
    let mut small: Vec<usize> = share
        .iter()
        .filter(|s| *s.1 < SMALL)
        .map(|s| *s.0)
        .collect();
    let mut kept: BTreeSet<usize> = share.keys().copied().collect();
    for n in &small {
        kept.remove(n);
    }
    small.sort_by(|a, b| share[b].total_cmp(&share[a]).then(a.cmp(b)));
    for n in small {
        let into: Vec<usize> = neighbours[&n].intersection(&kept).copied().collect();
        if into.is_empty() {
            kept.insert(n);
            continue;
        }
        let Some(row) = rows.remove(&n) else { continue };
        let area = areas.remove(&n).unwrap_or(0.0);
        for to in &into {
            *areas.entry(*to).or_insert(0.0) += area / into.len() as f64;
            let target = rows.entry(*to).or_default();
            for (&i, c) in &row {
                add(target, i, 1.0 / into.len() as f64, c);
            }
        }
    }
    neighbours.retain(|n, _| kept.contains(n));
    for set in neighbours.values_mut() {
        set.retain(|n| kept.contains(n));
    }
}

/// Without the terms that are rounding.
fn tidy(row: BTreeMap<usize, f64>) -> Vec<(usize, f64)> {
    let floor = 1e-13 * row.values().fold(0.0f64, |m, c| m.max(c.abs()));
    row.into_iter().filter(|c| c.1.abs() > floor).collect()
}

/// The plane of a facet with axes of its own.
struct Plane {
    origin: V3,
    axes: [V3; 2],
    normal: V3,
}

impl Plane {
    fn of(f: &Facet) -> Plane {
        let e = sub(f.corners[1], f.corners[0]);
        let l = norm(e);
        let u = e.map(|x| x / l);
        Plane {
            origin: f.corners[0],
            axes: [u, cross(f.normal, u)],
            normal: f.normal,
        }
    }

    fn flat(&self, p: V3) -> [f64; 2] {
        self.axes.map(|a| dot(a, sub(p, self.origin)))
    }

    fn height(&self, p: V3) -> f64 {
        dot(self.normal, sub(p, self.origin))
    }
}

type P2 = [f64; 2];

fn side(a: P2, b: P2, p: P2) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// The part of the triangle `subject` inside the triangle `window`, both
/// counter-clockwise (Sutherland and Hodgman).
fn clip(subject: &[P2; 3], window: &[P2; 3]) -> Vec<P2> {
    let mut poly = subject.to_vec();
    for i in 0..3 {
        let (a, b) = (window[i], window[(i + 1) % 3]);
        let mut out = Vec::with_capacity(poly.len() + 1);
        for j in 0..poly.len() {
            let (p, q) = (poly[j], poly[(j + 1) % poly.len()]);
            let (sp, sq) = (side(a, b, p), side(a, b, q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp > 0.0 && sq < 0.0) || (sp < 0.0 && sq > 0.0) {
                let t = sp / (sp - sq);
                out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
        }
        poly = out;
    }
    poly
}

fn twice_area(poly: &[P2]) -> f64 {
    (1..poly.len().max(2) - 1)
        .map(|i| side(poly[0], poly[i], poly[i + 1]))
        .sum()
}

fn mean(poly: &[P2]) -> P2 {
    let n = poly.len() as f64;
    [0, 1].map(|k| poly.iter().map(|p| p[k]).sum::<f64>() / n)
}

fn barycentric(t: &[P2; 3], p: P2) -> Option<V3> {
    let whole = side(t[0], t[1], t[2]);
    (whole > 0.0).then(|| {
        let b = side(t[2], t[0], p) / whole;
        let c = side(t[0], t[1], p) / whole;
        [1.0 - b - c, b, c]
    })
}

/// Barycentric coordinates of the point of a facet nearest to `p`.
fn nearest(f: &Facet, p: V3) -> V3 {
    let plane = Plane::of(f);
    let t = f.corners.map(|c| plane.flat(c));
    let q = plane.flat(p);
    if let Some(b) = barycentric(&t, q) {
        if b.iter().all(|&x| x >= 0.0) {
            return b;
        }
    }
    let mut best = (f64::INFINITY, [1.0, 0.0, 0.0]);
    for i in 0..3 {
        let j = (i + 1) % 3;
        let e = [t[j][0] - t[i][0], t[j][1] - t[i][1]];
        let r = [q[0] - t[i][0], q[1] - t[i][1]];
        let s = ((e[0] * r[0] + e[1] * r[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
        let d = (r[0] - s * e[0]).hypot(r[1] - s * e[1]);
        if d < best.0 {
            let mut b = [0.0; 3];
            b[i] = 1.0 - s;
            b[j] = s;
            best = (d, b);
        }
    }
    best.1
}
