// SPDX-License-Identifier: AGPL-3.0-or-later
//! One element of any shape with the places of its nodes.

use super::{
    centre, corners, functions, product_rule, stiffness_rule, Local, QuadFace, MOST_NODES,
};
use crate::shape::{control_point, length, solve3, Aabb};
use crate::vec3::{add, cross, dot, sub, V3};
use crate::{ElementType, Mesh};

/// An element with the places of its nodes.
#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub ty: ElementType,
    /// Those after the last node are 0.
    pub x: [V3; MOST_NODES],
}

/// The values at a place in an element.
#[derive(Clone, Copy, Debug)]
pub struct SolidPoint {
    pub n: [f64; MOST_NODES],
    /// The gradients of the shape functions.
    pub gradient: [V3; MOST_NODES],
    /// The gradients of the local coordinates `r`, `s` and `t`.
    pub axes: [V3; 3],
    /// The volume that belongs to a unit of local volume.
    pub det: f64,
}

impl Solid {
    /// The element of type `ty` with the node numbers `conn` of `mesh`.
    pub fn of(mesh: &Mesh, ty: ElementType, conn: &[u32]) -> Solid {
        Solid::new(ty, conn.iter().map(|n| mesh.nodes[*n as usize]))
    }

    /// Of nodes in the order of the type.
    pub fn new(ty: ElementType, nodes: impl IntoIterator<Item = V3>) -> Solid {
        let mut x = [[0.0; 3]; MOST_NODES];
        for (x, node) in x.iter_mut().zip(nodes) {
            *x = node;
        }
        Solid { ty, x }
    }

    pub fn count(&self) -> usize {
        self.ty.node_count()
    }

    /// The same without its middle nodes.
    pub fn linear(&self) -> Solid {
        let corners = &self.x[..self.ty.corner_count()];
        Solid::new(self.ty.linear(), corners.iter().copied())
    }

    /// The place with the shape functions `n`.
    pub(super) fn sum(&self, n: &[f64; MOST_NODES]) -> V3 {
        let mut p = [0.0; 3];
        for (n, x) in n.iter().zip(&self.x).take(self.count()) {
            add(&mut p, *n, *x);
        }
        p
    }

    pub fn place(&self, p: Local) -> V3 {
        self.sum(&functions(self.ty, p).n)
    }

    /// How the place changes along `r`, `s` and `t`.
    pub(crate) fn along(&self, slopes: &[[f64; 3]; MOST_NODES]) -> [V3; 3] {
        let mut out = [[0.0; 3]; 3];
        for (d, x) in slopes.iter().zip(&self.x).take(self.count()) {
            for (o, d) in out.iter_mut().zip(d) {
                add(o, *d, *x);
            }
        }
        out
    }

    /// The volume that belongs to a unit of local volume at `p`; not positive
    /// where the element is flat or folded over.
    pub fn det(&self, p: Local) -> f64 {
        let j = self.along(&functions(self.ty, p).slopes);
        dot(j[0], cross(j[1], j[2]))
    }

    /// `None` where the element is flat or folded over.
    pub fn at(&self, p: Local) -> Option<SolidPoint> {
        let f = functions(self.ty, p);
        let j = self.along(&f.slopes);
        let c = [cross(j[1], j[2]), cross(j[2], j[0]), cross(j[0], j[1])];
        let det = dot(j[0], c[0]);
        if !(det > 0.0 && det.is_finite()) {
            return None;
        }
        let axes = c.map(|c| c.map(|x| x / det));
        let mut gradient = [[0.0; 3]; MOST_NODES];
        for (g, d) in gradient.iter_mut().zip(&f.slopes).take(self.count()) {
            for (d, axis) in d.iter().zip(axes) {
                add(g, *d, axis);
            }
        }
        Some(SolidPoint {
            n: f.n,
            gradient,
            axes,
            det,
        })
    }

    /// Its volume; exact with bent faces too. Below 0 when it is turned
    /// inside out.
    pub fn volume(&self) -> f64 {
        let rule = stiffness_rule(self.ty).into_iter();
        rule.map(|(p, w)| w * self.det(p)).sum()
    }

    /// Places with their share of the volume, for the integral of a field.
    pub fn volume_points(&self) -> Vec<(Local, f64)> {
        let rule = product_rule(self.ty).into_iter();
        rule.map(|(p, w)| (p, w * self.det(p))).collect()
    }

    /// The integral of the product of each two shape functions, row by row: the
    /// mass of the density 1, or the heat stored. `None` where the element is
    /// flat or folded over.
    pub fn products(&self) -> Option<Vec<f64>> {
        let count = self.count();
        let mut out = vec![0.0; count * count];
        for (p, w) in product_rule(self.ty) {
            let at = self.at(p)?;
            let n = &at.n[..count];
            for (row, a) in out.chunks_exact_mut(count).zip(n) {
                for (m, b) in row.iter_mut().zip(n) {
                    *m += w * at.det * a * b;
                }
            }
        }
        Some(out)
    }

    /// Where `p` lies in the element, or outside it with [`super::holds`]
    /// false; `None` when no such place is found.
    pub fn find(&self, p: V3) -> Option<Local> {
        let size = self.bounds().diagonal();
        let middle = centre(self.ty);
        let halfway = |c: &Local| -> Local { [0, 1, 2].map(|k| 0.5 * (c[k] + middle[k])) };
        let mut starts = std::iter::once(middle).chain(corners(self.ty).iter().map(halfway));
        starts.find_map(|start| self.search(p, start, size))
    }

    /// Newton steps from `at` to the place of `p`.
    fn search(&self, p: V3, mut at: Local, size: f64) -> Option<Local> {
        for _ in 0..30 {
            let f = functions(self.ty, at);
            let left = sub(p, self.sum(&f.n));
            if length(left) <= 1e-14 * size {
                return Some(at);
            }
            let step = solve3(&self.along(&f.slopes), left)?;
            let next = [0, 1, 2].map(|k| at[k] + step[k]);
            if next.iter().any(|v| !v.is_finite()) {
                return None;
            }
            let next = near(self.ty, next);
            let moved = (0..3).map(|k| (next[k] - at[k]).abs());
            let still = moved.fold(0.0, crate::larger) <= 1e-14;
            at = next;
            if still {
                break;
            }
        }
        (length(sub(p, self.place(at))) <= 1e-10 * size).then_some(at)
    }

    /// A box that holds the whole element, bent faces included.
    pub(crate) fn bounds(&self) -> Aabb {
        let mut out = Aabb::EMPTY;
        for x in &self.x[..self.ty.corner_count()] {
            out.add(*x);
        }
        if self.ty.is_parabolic() {
            for &(a, b) in self.ty.edges() {
                let middle = self.ty.middle(a, b).expect("a parabolic edge");
                out.add(control_point(self.x[a], self.x[b], self.x[middle]));
            }
            for face in (0..self.ty.faces().len()).filter_map(|f| self.quad(f)) {
                out.join(&face.bounds());
            }
        }
        out
    }

    /// Face `face` when it has four sides.
    fn quad(&self, face: usize) -> Option<QuadFace> {
        quad(self.ty, face, |node| self.x[node])
    }

    /// The same of an element of `mesh`, without reading its other nodes.
    pub(crate) fn face_of(
        mesh: &Mesh,
        ty: ElementType,
        conn: &[u32],
        face: usize,
    ) -> Option<QuadFace> {
        quad(ty, face, |node| mesh.nodes[conn[node] as usize])
    }
}

/// Face `face` when it has four sides, `at` giving the places of the nodes.
fn quad(ty: ElementType, face: usize, at: impl Fn(usize) -> V3) -> Option<QuadFace> {
    let own: [usize; 4] = ty.faces()[face].try_into().ok()?;
    let corners = own.map(&at);
    if !ty.is_parabolic() {
        return Some(QuadFace::flat(corners));
    }
    let mut middles = corners;
    for (i, middle) in middles.iter_mut().enumerate() {
        *middle = at(ty.middle(own[i], own[(i + 1) % 4])?);
    }
    Some(QuadFace::bent(corners, middles))
}

/// `p`, drawn back to where the shape functions are still well behaved.
fn near(ty: ElementType, [r, s, t]: Local) -> Local {
    if ty.linear() == ElementType::Pyramid5 {
        let t = t.clamp(-1.0, 1.0);
        let wide = 2.0 * (1.0 - t);
        return [r.clamp(-wide, wide), s.clamp(-wide, wide), t];
    }
    [r, s, t].map(|v| v.clamp(-3.0, 3.0))
}
