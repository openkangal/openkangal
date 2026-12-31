// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elements with middle nodes cut into linear ones on the same nodes, for
//! computations over time. The parabola of an element with middle nodes cannot
//! follow a sudden change inside it: temperatures below the coldest appear
//! beside the surface. Linear elements with their heat at the nodes do not do
//! that, and with the middle nodes they are half as large.
//!
//! A tetrahedron needs no new nodes. The other shapes get one in the middle of
//! each face with four sides, which neighbours share, and a brick one inside;
//! they come after the nodes of the body.
//! Design: `docs/design/heat.md`, "Over time".

use crate::error::HeatError;
use crate::model::{HeatBody, HeatModel};
use crate::vec3::{cross, dot, norm, sub, V3};
use kangal_field::solid::{centre, corners, functions, node_place, stiffness_rule, Solid};
use kangal_field::{edge_node, ElementBlock, ElementType, Mesh};
use std::borrow::Cow;
use std::collections::HashMap;

/// The pieces at the corners: a corner and the middles of its edges.
const CORNERS: [[usize; 4]; 4] = [[0, 4, 6, 7], [4, 1, 5, 8], [6, 5, 2, 9], [7, 8, 9, 3]];
/// What is left is cut along one of three lines between opposite middles;
/// the other four middles go round it.
const INNER: [([usize; 2], [usize; 4]); 3] = [
    ([4, 9], [5, 6, 7, 8]),
    ([5, 7], [4, 6, 9, 8]),
    ([6, 8], [4, 5, 9, 7]),
];

/// A new node as a sum over those of its body.
type Mix = Vec<(u32, f64)>;

/// A mesh of linear elements made of another: its nodes and, where the shapes need
/// them, new ones after these.
#[derive(Clone, Debug)]
pub struct LinearPieces {
    pub mesh: Mesh,
    added: Vec<Mix>,
}

impl LinearPieces {
    /// How many nodes are new.
    pub fn added(&self) -> usize {
        self.added.len()
    }

    /// The values `of` at the nodes of the mesh it was made of, and at the new ones.
    pub fn widened(&self, of: &[f64]) -> Vec<f64> {
        widened(&self.added, of)
    }

    /// `share` of node `n` as shares of the nodes of the mesh it was made of.
    pub fn told(&self, n: u32, share: f64) -> Vec<(u32, f64)> {
        let own = self.mesh.nodes.len() - self.added.len();
        match (n as usize).checked_sub(own) {
            None => vec![(n, share)],
            Some(k) => self.added[k].iter().map(|(n, w)| (*n, w * share)).collect(),
        }
    }
}

fn widened(added: &[Mix], of: &[f64]) -> Vec<f64> {
    let mix = |m: &Mix| m.iter().map(|(n, w)| w * of[*n as usize]).sum();
    of.iter().copied().chain(added.iter().map(mix)).collect()
}

pub(crate) struct Pieces<'a> {
    /// The model with linear elements only.
    pub model: HeatModel<'a>,
    /// For each body its new nodes.
    pub added: Vec<Vec<Mix>>,
}

impl Pieces<'_> {
    /// The values `of` at the nodes of body `b` and at its new ones.
    pub fn widened(&self, b: usize, of: &[f64]) -> Vec<f64> {
        widened(&self.added[b], of)
    }
}

/// `model` with linear elements only.
pub(crate) fn in_pieces<'a>(model: &'a HeatModel) -> Result<Pieces<'a>, HeatError> {
    let bodies: Result<Vec<_>, HeatError> = model.bodies.iter().map(body).collect();
    let (bodies, added) = bodies?.into_iter().unzip();
    Ok(Pieces {
        model: HeatModel {
            bodies,
            conditions: model.conditions.clone(),
            sources: model.sources.clone(),
            contacts: model.contacts.clone(),
            rods: model.rods.clone(),
            frictions: model.frictions.clone(),
            enclosures: model.enclosures.clone(),
            coats: model.coats.clone(),
            switches: model.switches.clone(),
        },
        added,
    })
}

fn body<'a>(b: &'a HeatBody) -> Result<(HeatBody<'a>, Vec<Mix>), HeatError> {
    let bent = b.mesh.blocks.iter().any(|b| b.ty.is_parabolic());
    let (mesh, added) = match bent {
        true => {
            let cut = linear_pieces(&b.mesh).map_err(|element| HeatError::BadElement {
                body: b.name.clone(),
                element,
            })?;
            (Cow::Owned(cut.mesh), cut.added)
        }
        false => (Cow::Borrowed(&*b.mesh), Vec::new()),
    };
    let body = HeatBody {
        name: b.name.clone(),
        mesh,
        material: b.material.clone(),
    };
    Ok((body, added))
}

/// The pieces of one element: the type and the nodes of each.
type Parts = Vec<(ElementType, Vec<u32>)>;

/// The elements with middle nodes of `mesh` as the linear ones a course over time is
/// computed on: between the nodes its temperatures are to be read in them. Linear
/// elements stay as they are.
///
/// # Errors
/// The number of an element that is turned inside out.
pub fn linear_pieces(mesh: &Mesh) -> Result<LinearPieces, usize> {
    let mut nodes = mesh.nodes.clone();
    let mut added = Vec::new();
    let mut centres = HashMap::new();
    let mut parts: Vec<Parts> = Vec::with_capacity(mesh.element_count());
    for (element, ty, conn) in mesh.elements() {
        let own = if ty == ElementType::Tet10 {
            of_tetrahedron(mesh, conn).map(|all| {
                let one = |t: &[usize; 4]| (ElementType::Tet4, t.map(|i| conn[i]).to_vec());
                all.iter().map(one).collect()
            })
        } else if ty.is_parabolic() {
            let wide = with_centres(mesh, ty, conn, &mut nodes, &mut added, &mut centres);
            let all = of_other(ty).into_iter();
            let all: Parts = all
                .map(|(ty, own)| (ty, own.iter().map(|i| wide[*i]).collect()))
                .collect();
            all.iter().all(|p| is_sound(&nodes, p)).then_some(all)
        } else {
            Some(vec![(ty, conn.to_vec())])
        };
        parts.push(own.ok_or(element)?);
    }
    // Where the pieces of each element stand when they are put into blocks of
    // one type.
    let mut blocks: Vec<ElementBlock> = Vec::new();
    let mut found: Vec<Vec<(usize, u32)>> = Vec::with_capacity(parts.len());
    for own in &parts {
        let mut places = Vec::with_capacity(own.len());
        for (ty, conn) in own {
            let block = blocks.iter().position(|b| b.ty == *ty).unwrap_or_else(|| {
                blocks.push(ElementBlock {
                    ty: *ty,
                    conn: Vec::new(),
                });
                blocks.len() - 1
            });
            places.push((block, blocks[block].len() as u32));
            blocks[block].conn.extend(conn);
        }
        found.push(places);
    }
    let first: Vec<u32> = (blocks.iter())
        .scan(0, |sum, b| {
            let first = *sum;
            *sum += b.len() as u32;
            Some(first)
        })
        .collect();
    let mut out = Mesh {
        nodes,
        blocks,
        ..Mesh::default()
    };
    for (name, sides) in &mesh.side_sets {
        let small = sides.iter().flat_map(|&(e, f)| {
            let e = e as usize;
            let of = {
                let (found, first) = (&found[e], &first);
                move |(piece, face): (usize, u8)| {
                    let (block, at): (usize, u32) = found[piece];
                    (first[block] + at, face)
                }
            };
            of_face(mesh, e, f as usize, &parts[e], &centres)
                .into_iter()
                .map(of)
        });
        let small = small.collect();
        out.side_sets.insert(name.clone(), small);
    }
    Ok(LinearPieces { mesh: out, added })
}

/// Is a piece nowhere flat or folded over?
fn is_sound(nodes: &[V3], (ty, conn): &(ElementType, Vec<u32>)) -> bool {
    let solid = Solid::new(*ty, conn.iter().map(|n| nodes[*n as usize]));
    stiffness_rule(*ty).iter().all(|(p, _)| solid.det(*p) > 0.0)
}

/// The corners of a face as one key, the same from both sides.
fn key(ty: ElementType, conn: &[u32], face: usize) -> Vec<u32> {
    let mut key: Vec<u32> = ty.faces()[face].iter().map(|c| conn[*c]).collect();
    key.sort_unstable();
    key
}

/// The nodes of an element that is no tetrahedron, then those in the middles
/// of its faces with four sides, then that inside a brick. New ones are made.
fn with_centres(
    mesh: &Mesh,
    ty: ElementType,
    conn: &[u32],
    nodes: &mut Vec<V3>,
    added: &mut Vec<Mix>,
    centres: &mut HashMap<Vec<u32>, u32>,
) -> Vec<u32> {
    let solid = Solid::of(mesh, ty, conn);
    let mut make = |at: V3| {
        let shapes = functions(ty, at).n;
        let mix = conn.iter().copied().zip(shapes);
        added.push(mix.filter(|(_, w)| *w != 0.0).collect());
        nodes.push(solid.place(at));
        nodes.len() as u32 - 1
    };
    let mut out = conn.to_vec();
    for (face, at) in square_middles(ty) {
        let known = centres.entry(key(ty, conn, face));
        out.push(*known.or_insert_with(|| make(at)));
    }
    if ty == ElementType::Hex20 {
        out.push(make(centre(ty)));
    }
    out
}

/// The faces with four sides and their middles in local coordinates.
fn square_middles(ty: ElementType) -> impl Iterator<Item = (usize, V3)> {
    let faces = ty.faces().iter().enumerate().filter(|f| f.1.len() == 4);
    faces.map(move |(face, own)| {
        let sum = |k: usize| own.iter().map(|c| corners(ty)[*c][k]).sum::<f64>();
        (face, [0, 1, 2].map(|k| 0.25 * sum(k)))
    })
}

/// The pieces of an element that is no tetrahedron, as places in the list of
/// [`with_centres`]: each a smaller element at some place in it.
fn of_other(ty: ElementType) -> Vec<(ElementType, Vec<usize>)> {
    let mut known: Vec<V3> = (0..ty.node_count()).map(|n| node_place(ty, n)).collect();
    known.extend(square_middles(ty).map(|m| m.1));
    if ty == ElementType::Hex20 {
        known.push(centre(ty));
    }
    let at = |p: V3| {
        let near = |k: &V3| norm(sub(*k, p)) < 1e-9;
        (known.iter().position(near)).expect("a node where the pieces have a corner")
    };
    let whole = ty.linear();
    let half = |from: V3, turned: V3| -> (ElementType, Vec<usize>) {
        let corner = |c: &V3| at([0, 1, 2].map(|k| from[k] + 0.5 * turned[k] * c[k]));
        (whole, corners(ty).iter().map(corner).collect())
    };
    let signs = [-0.5, 0.5];
    match whole {
        ElementType::Hex8 => (signs.into_iter())
            .flat_map(|r| signs.map(|s| (r, s)))
            .flat_map(|(r, s)| signs.map(|t| half([r, s, t], [1.0; 3])))
            .collect(),
        ElementType::Wedge6 => (signs.into_iter())
            .flat_map(|t| {
                [
                    half([0.0, 0.0, t], [1.0; 3]),
                    half([0.5, 0.0, t], [1.0; 3]),
                    half([0.0, 0.5, t], [1.0; 3]),
                    // Between them, turned half round.
                    half([0.5, 0.5, t], [-1.0, -1.0, 1.0]),
                ]
            })
            .collect(),
        _ => {
            let mut out: Vec<_> = (signs.into_iter())
                .flat_map(|r| signs.map(|s| half([r, s, 0.0], [1.0; 3])))
                .collect();
            out.push(half([0.0, 0.0, 0.5], [1.0; 3]));
            // Its top at the middle of the base.
            out.push(half([0.0, 0.0, 0.5], [1.0, -1.0, -1.0]));
            let (own, middle) = (corners(ty), at([0.0; 3]));
            let between = |a: usize, b: usize| at([0, 1, 2].map(|k| 0.5 * (own[a][k] + own[b][k])));
            for a in 0..4 {
                let b = (a + 1) % 4;
                let t = [between(a, b), between(a, 4), between(b, 4), middle];
                out.push((ElementType::Tet4, t.to_vec()));
            }
            out
        }
    }
}

/// The eight pieces of a tetrahedron, all the right way round, the inner ones
/// along the shortest line that allows it.
fn of_tetrahedron(mesh: &Mesh, nodes: &[u32]) -> Option<[[usize; 4]; 8]> {
    let at = |i: usize| mesh.nodes[nodes[i] as usize];
    let volume = |t: &[usize; 4]| {
        let from = at(t[0]);
        let [a, b, c] = [1, 2, 3].map(|k| sub(at(t[k]), from));
        dot(a, cross(b, c))
    };
    let mut lines = INNER;
    let length = |line: &[usize; 2]| norm(sub(at(line[0]), at(line[1])));
    lines.sort_by(|a, b| length(&a.0).total_cmp(&length(&b.0)));
    lines.iter().find_map(|([p, q], round)| {
        let mut out = [[0; 4]; 8];
        out[..4].copy_from_slice(&CORNERS);
        for k in 0..4 {
            let mut t = [*p, *q, round[k], round[(k + 1) % 4]];
            if volume(&t) < 0.0 {
                t.swap(2, 3);
            }
            out[4 + k] = t;
        }
        let whole: f64 = volume(&[0, 1, 2, 3]);
        let sum: f64 = out.iter().map(volume).sum();
        let good = out.iter().all(|t| volume(t) > 0.0);
        // Turned pieces that overlap would have more volume than there is.
        (good && sum < 2.0 * whole.abs()).then_some(out)
    })
}

/// The faces of the pieces that make up face `f` of element `e`, as piece
/// and face.
fn of_face(
    mesh: &Mesh,
    e: usize,
    f: usize,
    parts: &Parts,
    centres: &HashMap<Vec<u32>, u32>,
) -> Vec<(usize, u8)> {
    let (ty, conn) = (mesh.element_type(e), mesh.element(e));
    let mut on: Vec<u32> = match ty {
        ElementType::Tet10 => {
            let own = ty.faces()[f];
            let [a, b, c] = [own[0], own[1], own[2]];
            [a, b, c, edge_node(a, b), edge_node(b, c), edge_node(c, a)]
                .map(|i| conn[i])
                .to_vec()
        }
        _ => ty.face_nodes(f).iter().map(|i| conn[*i]).collect(),
    };
    on.extend(centres.get(&key(ty, conn, f)));
    let mut found = Vec::with_capacity(4);
    for (piece, (ty, conn)) in parts.iter().enumerate() {
        for (k, face) in ty.faces().iter().enumerate() {
            if face.iter().all(|i| on.contains(&conn[*i])) {
                found.push((piece, k as u8));
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "pieces_tests.rs"]
mod tests;
