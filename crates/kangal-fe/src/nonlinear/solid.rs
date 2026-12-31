// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body cut into elements of any shape: the integration points and over what
//! the change of volume is shared, so that plastic flow and rubber, which keep
//! the volume, do not lock the elements. Design: `docs/design/nonlinear.md`,
//! "Elements".

use super::kind::Kind;
use super::tensor::{det, M3, UNIT};
use super::uneven::Unlike;
use super::Law;
use crate::element::gradients;
use crate::elements::{solids, Points};
use crate::volume::HARDLY_CHANGES;
use crate::FeError;
use kangal_field::solid::MOST_NODES;
use kangal_field::{ElementType, Mesh};
use std::ops::Range;

/// The displacements of the nodes of an element; 0 after the last one.
pub(super) type Moved = [[f64; 3]; MOST_NODES];

/// An integration point: the gradients of the shape functions on the
/// undeformed body, one for each node, and its volume.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place<'a> {
    pub slopes: &'a [[f64; 3]],
    pub volume: f64,
}

/// The pieces of a body that each have one change of volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sharing {
    /// Every point its own: elastic bodies, but for those that hardly change
    /// their volume, and laws that answer to the change of volume themselves.
    Point,
    /// All points of an element: elements with middle nodes, and all linear
    /// ones but the tetrahedron. See `apart.rs` for what a metal keeps beside it.
    Element,
    /// All elements at a node, each giving it a quarter: four nodes.
    Node,
}

/// The piece of an element, by its number in the list of all pieces.
#[derive(Clone, Copy, Debug)]
enum Piece {
    /// That of its first point; the others follow.
    Points(u32),
    Whole(u32),
    /// Those of its nodes, which have the numbers of the nodes.
    Nodes,
}

pub(super) struct Solid {
    /// The number of its first node over all bodies.
    pub first: usize,
    /// Nodes and blocks only.
    pub mesh: Mesh,
    pub law: Law,
    kinds: Vec<Kind>,
    /// The kind of each element.
    kind: Vec<u8>,
    /// The first point of each element, and one after the last.
    starts: Vec<u32>,
    /// The first slope of each element.
    slope_starts: Vec<usize>,
    /// For each point one after the other a slope for each node.
    slopes: Vec<[f64; 3]>,
    /// The undeformed volume of each point.
    pub of_points: Vec<f64>,
    pieces: Vec<Piece>,
    /// The volume each point had when it was made over that without load; empty:
    /// all were without load. So it is where the elements were put right in a
    /// strained body.
    pub ratios: Vec<f64>,
    /// The volume without load of each sharing piece. Where elements share at
    /// the nodes those come first, one for every node.
    pub volumes: Vec<f64>,
    /// The displacements of its nodes when it came; empty: it was there from
    /// the beginning. Strain counts from there.
    pub from: Vec<f64>,
    /// It is not there.
    pub asleep: bool,
    /// Where its elements are not all as its law says.
    pub(super) unlike: Option<Unlike>,
}

/// Over what an element of type `ty` shares its change of volume.
fn sharing(law: &Law, ty: ElementType) -> Sharing {
    let free = law.bulk() < HARDLY_CHANGES * law.shear();
    match (law.at_once(), ty) {
        (Law::Own(own), _) if !own.about().shares_volume => Sharing::Point,
        // The linear ones lock in bending already.
        (_, ElementType::Hex8 | ElementType::Wedge6 | ElementType::Pyramid5) => Sharing::Element,
        (Law::Elastic { .. }, _) if free => Sharing::Point,
        (_, ElementType::Tet4) => Sharing::Node,
        _ => Sharing::Element,
    }
}

impl Solid {
    /// The edge of a cube as large as element `e` undeformed, mm.
    pub fn size(&self, e: usize) -> f64 {
        self.of_points[self.points(e)].iter().sum::<f64>().cbrt()
    }

    pub fn new(first: usize, mesh: &Mesh, law: Law) -> Result<Solid, FeError> {
        Solid::with(first, mesh, law, false)
    }

    /// `whole`: every brick with 20 nodes takes all its points, not only one
    /// without neighbours.
    pub fn with(first: usize, mesh: &Mesh, law: Law, whole: bool) -> Result<Solid, FeError> {
        let elements = solids(mesh)?;
        let points = Points::of(mesh);
        let of_types = |ty| sharing(&law, ty);
        let at_nodes = mesh.blocks.iter().any(|b| of_types(b.ty) == Sharing::Node);
        let mut out = Solid {
            first,
            mesh: Mesh {
                nodes: mesh.nodes.clone(),
                blocks: mesh.blocks.clone(),
                ..Mesh::default()
            },
            kinds: Vec::new(),
            kind: Vec::with_capacity(elements.len()),
            starts: vec![0],
            slope_starts: Vec::with_capacity(elements.len()),
            slopes: Vec::new(),
            of_points: Vec::new(),
            pieces: Vec::with_capacity(elements.len()),
            ratios: Vec::new(),
            volumes: Vec::new(),
            from: Vec::new(),
            asleep: false,
            unlike: None,
            law: law.clone(),
        };
        let mut pieces = if at_nodes { mesh.nodes.len() } else { 0 };
        for (e, ty, conn) in elements.all() {
            let whole = ty == ElementType::Hex20 && (whole || points.alone(e));
            let known = |k: &Kind| k.ty == ty && k.whole == whole;
            let at = out.kinds.iter().position(known).unwrap_or_else(|| {
                out.kinds.push(Kind::new(ty, whole));
                out.kinds.len() - 1
            });
            out.kind.push(at as u8);
            out.slope_starts.push(out.slopes.len());
            for (p, w) in &out.kinds[at].rule {
                let (_, slopes, det) =
                    gradients(ty, &mesh.nodes, conn, *p).ok_or(FeError::BadElement(e))?;
                out.slopes.extend_from_slice(&slopes[..conn.len()]);
                out.of_points.push(w * det);
            }
            out.starts.push(out.of_points.len() as u32);
            let (piece, more) = match of_types(ty) {
                Sharing::Point => (Piece::Points(pieces as u32), out.kinds[at].rule.len()),
                Sharing::Element => (Piece::Whole(pieces as u32), 1),
                Sharing::Node => (Piece::Nodes, 0),
            };
            out.pieces.push(piece);
            pieces += more;
        }
        out.volumes = vec![0.0; pieces];
        out.volumes = out.shared(&out.of_points);
        Ok(out)
    }

    /// The body was made in a strained state: `ratios` has the volume of each
    /// point over that without load.
    pub fn made_strained(&mut self, ratios: &[f64]) {
        self.ratios = ratios.to_vec();
        let free = (0..self.count()).map(|i| self.volume_without_load(i));
        self.volumes = self.shared(&free.collect::<Vec<_>>());
    }

    /// See [`Solid::ratios`].
    pub fn swollen(&self, point: usize) -> f64 {
        self.ratios.get(point).copied().unwrap_or(1.0)
    }

    pub fn volume_without_load(&self, point: usize) -> f64 {
        self.of_points[point] / self.swollen(point)
    }

    /// Takes the sharing off: every point keeps its own change of volume.
    #[cfg(test)]
    pub fn share_nothing(&mut self) {
        let first = self.starts[..self.elements()].iter();
        self.pieces = first.map(|s| Piece::Points(*s)).collect();
        self.volumes = self.of_points.clone();
    }

    pub fn elements(&self) -> usize {
        self.kind.len()
    }

    pub fn element(&self, e: usize) -> &[u32] {
        self.mesh.element(e)
    }

    pub fn kind(&self, e: usize) -> &Kind {
        &self.kinds[self.kind[e] as usize]
    }

    /// The points of element `e` among those of the body.
    pub fn points(&self, e: usize) -> Range<usize> {
        self.starts[e] as usize..self.starts[e + 1] as usize
    }

    /// How many points the body has.
    pub fn count(&self) -> usize {
        self.of_points.len()
    }

    /// Point `p` of element `e`.
    pub fn place(&self, e: usize, p: usize) -> Place<'_> {
        let nodes = self.kind(e).ty.node_count();
        Place {
            slopes: &self.slopes[self.slope_starts[e] + p * nodes..][..nodes],
            volume: self.of_points[self.starts[e] as usize + p],
        }
    }

    pub fn sharing(&self, e: usize) -> Sharing {
        match self.pieces[e] {
            Piece::Points(_) => Sharing::Point,
            Piece::Whole(_) => Sharing::Element,
            Piece::Nodes => Sharing::Node,
        }
    }

    /// Does an element share its change of volume in this way?
    pub fn any_shares(&self, how: Sharing) -> bool {
        (0..self.elements()).any(|e| self.sharing(e) == how)
    }

    /// The piece of point `p` of element `e`; `None` where it has those of its
    /// nodes.
    pub fn piece(&self, e: usize, p: usize) -> Option<usize> {
        match self.pieces[e] {
            Piece::Points(first) => Some(first as usize + p),
            Piece::Whole(at) => Some(at as usize),
            Piece::Nodes => None,
        }
    }

    /// The sums over the sharing pieces of a value of each point.
    pub fn shared(&self, of_points: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.volumes.len()];
        for e in 0..self.elements() {
            for (p, v) in of_points[self.points(e)].iter().enumerate() {
                match self.piece(e, p) {
                    Some(at) => out[at] += v,
                    None => {
                        for &n in self.element(e) {
                            out[n as usize] += 0.25 * v;
                        }
                    }
                }
            }
        }
        out
    }

    /// The value at point `p` of element `e` of what the pieces have.
    pub fn read(&self, of_pieces: &[f64], e: usize, p: usize) -> f64 {
        match self.piece(e, p) {
            Some(at) => of_pieces[at],
            None => {
                let nodes = self.element(e).iter();
                nodes.map(|&n| of_pieces[n as usize]).sum::<f64>() / 4.0
            }
        }
    }

    /// The displacements of the nodes of element `e` since the body came, from
    /// those of all bodies.
    pub fn moved(&self, u: &[f64], e: usize) -> Moved {
        let mut out = [[0.0; 3]; MOST_NODES];
        for (o, &n) in out.iter_mut().zip(self.element(e)) {
            let at = 3 * (self.first + n as usize);
            o.copy_from_slice(&u[at..at + 3]);
            if let Some(from) = self.from.get(3 * n as usize..3 * n as usize + 3) {
                o.iter_mut().zip(from).for_each(|(o, f)| *o -= f);
            }
        }
        out
    }

    /// The middle of element `e` on the undeformed body.
    pub fn middle(&self, e: usize) -> [f64; 3] {
        let c = &self.element(e)[..self.kind(e).ty.corner_count()];
        let along = |k: usize| {
            c.iter()
                .map(|&n| self.mesh.nodes[n as usize][k])
                .sum::<f64>()
        };
        [0, 1, 2].map(|k| along(k) / c.len() as f64)
    }

    /// The volume of a point against its undeformed one.
    pub fn swelling(f: &M3, large: bool) -> f64 {
        if large {
            det(f)
        } else {
            f[0][0] + f[1][1] + f[2][2] - 2.0
        }
    }
}

impl Place<'_> {
    /// The gradient of the displacement here, plus the unit tensor.
    pub fn gradient(&self, moved: &Moved) -> M3 {
        let mut f = UNIT;
        for (u, g) in moved.iter().zip(self.slopes) {
            for i in 0..3 {
                for j in 0..3 {
                    f[i][j] += u[i] * g[j];
                }
            }
        }
        f
    }
}
