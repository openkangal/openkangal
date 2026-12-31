// SPDX-License-Identifier: AGPL-3.0-or-later
//! Element faces that something acts on, as nodes and integration points.
//! Design: `docs/design/heat.md`.

use crate::element::{Element, FACE_NODES, TRIANGLE};
use crate::model::{Face, HeatBody, Zone};
use crate::vec3::{add, dot, norm, sub, V3};

/// How often a face across the border of a zone is cut in four.
const CUTS: usize = 4;

/// The share of each node of a face at one of its points, and the area that
/// belongs to the point.
#[derive(Clone, Copy)]
pub(crate) struct FacePoint {
    pub n: [f64; FACE_NODES],
    pub area: f64,
    pub place: V3,
    /// Its number among the points of the same condition.
    pub number: u32,
}

impl FacePoint {
    /// The value here of what is known at the nodes.
    pub fn value(&self, at_nodes: &[f64; FACE_NODES]) -> f64 {
        self.n.iter().zip(at_nodes).map(|(n, v)| n * v).sum()
    }
}

/// One element face.
pub(crate) struct SurfaceFace {
    nodes: [u32; FACE_NODES],
    count: usize,
    pub points: Vec<FacePoint>,
    /// Its place in the matrix, when it has one.
    pub cluster: usize,
    /// Its place in the list of faces it came from.
    pub face: usize,
    /// The body, its element and the side of it.
    pub of: (usize, usize, usize),
}

impl SurfaceFace {
    /// Freedoms, numbered over all bodies.
    pub fn nodes(&self) -> &[u32] {
        &self.nodes[..self.count]
    }

    /// Gives each of its freedoms the number `to` says.
    pub fn renumber(&mut self, to: impl Fn(u32) -> u32) {
        for n in &mut self.nodes[..self.count] {
            *n = to(*n);
        }
    }

    /// `values` at its nodes; zeros behind them.
    pub fn pick(&self, values: &[f64]) -> [f64; FACE_NODES] {
        let mut out = [0.0; FACE_NODES];
        for (o, n) in out.iter_mut().zip(self.nodes()) {
            *o = values[*n as usize];
        }
        out
    }

    pub fn area(&self) -> f64 {
        self.points.iter().map(|p| p.area).sum()
    }
}

/// The element faces of `faces`, or what of them lies in `zone`. The nodes
/// of body `b` are numbered from `offsets[b]` on.
pub(crate) fn surface(
    bodies: &[HeatBody],
    offsets: &[usize],
    faces: &[Face],
    zone: Option<Zone>,
) -> Vec<SurfaceFace> {
    let mut out: Vec<SurfaceFace> = Vec::new();
    for (number, f) in faces.iter().enumerate() {
        let mesh = &bodies[f.body].mesh;
        for &(element, face) in mesh.side_sets.get(&f.set).into_iter().flatten() {
            let (element, face) = (element as usize, face as usize);
            let own = Element::of(mesh, element);
            let conn = mesh.element(element);
            let local = own.face_nodes(face);
            let mut points = Vec::new();
            for half in own.halves(face) {
                cut(&own, face, *half, zone, CUTS, &mut |at, w| {
                    let l = own.on_face(face, at);
                    let all = own.shapes(&l);
                    let mut n = [0.0; FACE_NODES];
                    (n.iter_mut().zip(&local)).for_each(|(n, i)| *n = all[*i]);
                    points.push(FacePoint {
                        n,
                        area: w * norm(own.area(face, at)),
                        place: own.place(&l),
                        number: 0,
                    });
                });
            }
            let mut nodes = [0; FACE_NODES];
            for (n, i) in nodes.iter_mut().zip(&local) {
                *n = conn[*i] + offsets[f.body] as u32;
            }
            if !points.is_empty() {
                out.push(SurfaceFace {
                    nodes,
                    count: local.len(),
                    points,
                    cluster: 0,
                    face: number,
                    of: (f.body, element, face),
                });
            }
        }
    }
    let points = out.iter_mut().flat_map(|f| &mut f.points);
    points.zip(0..).for_each(|(p, n)| p.number = n);
    out
}

/// Calls `visit` with the points of the triangle `t` (in coordinates of the
/// face) inside `zone` and their part of the face.
fn cut(
    own: &Element,
    face: usize,
    t: [V3; 3],
    zone: Option<Zone>,
    cuts: usize,
    visit: &mut dyn FnMut(V3, f64),
) {
    if let Some(z) = &zone {
        let corners = t.map(|c| own.place(&own.on_face(face, c)));
        let all_in = corners.iter().all(|p| z.holds(*p));
        if !all_in {
            let middle = mix(&corners, [1.0 / 3.0; 3]);
            let size = corners.iter().map(|c| norm(sub(*c, middle)));
            // A curved face may bulge a little beyond its corners.
            if z.distance(middle) > 1.2 * size.fold(0.0, f64::max) {
                return;
            }
            if cuts > 0 {
                let [a, b, c] = t;
                let [ab, bc, ca] =
                    [(a, b), (b, c), (c, a)].map(|(p, q)| mix(&[p, q, q], [0.5, 0.5, 0.0]));
                for part in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
                    cut(own, face, part, zone, cuts - 1, visit);
                }
                return;
            }
        }
    }
    let part = 0.25f64.powi((if zone.is_some() { CUTS - cuts } else { 0 }) as i32);
    for (l, w) in TRIANGLE {
        let at = mix(&t, l);
        if zone.is_none_or(|z| z.holds(own.place(&own.on_face(face, at)))) {
            visit(at, w * part);
        }
    }
}

fn mix(t: &[V3; 3], by: V3) -> V3 {
    let mut out = [0.0; 3];
    for (c, w) in t.iter().zip(by) {
        add(&mut out, w, *c);
    }
    out
}

impl Zone {
    /// How far `p` is outside; not above zero inside.
    fn distance(&self, p: V3) -> f64 {
        let mut d = sub(p, self.point);
        let along = dot(d, self.axis);
        add(&mut d, -along, self.axis);
        (norm(d) - self.radius).max(along.abs() - self.reach)
    }

    fn holds(&self, p: V3) -> bool {
        self.distance(p) <= 0.0
    }
}
