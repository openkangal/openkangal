// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the corners on the surface to pieces of its faces.
//!
//! A face that moves by `h` along its normal takes its nodes with it. A node
//! on an edge goes so that the other face there stays in its own plane: with
//! the normals `n_i` it moves by `sum h_i d_i`, where `d_i · n_j` is 1 for
//! `i = j` and 0 else. So what a node says splits into one part per face.
//!
//! A middle node goes by the mean of its two corners along its own normal, not
//! along theirs: else a round wall that grows would get a dent in each element,
//! and the stress on it is told by these. Along the face it stays in the middle.

use super::carry::{left_free, middles_to_corners, to_held};
use crate::conditions::vector::{add, cross, dot, norm, scale, solve3, sub, V3};
use crate::conditions::{tets, ConditionError, Side};
use crate::FeError;
use kangal_field::{ElementBlock, ElementType, Mesh, WallPiece, TET_EDGES, TET_FACES};
use std::collections::BTreeMap;

/// The sides of the elements on each face of the part, by its number.
pub type FaceSides = BTreeMap<u32, Vec<Side>>;

/// Normals closer than this (cosine) are of one surface that goes on.
const SMOOTH: f64 = 0.9;
/// Keeps the split of a node sound where normals nearly depend on each other.
const LEAST: f64 = 1e-5;

/// What meets at a node: the faces of one smooth surface.
struct Meeting {
    faces: Vec<u32>,
    /// A third of the area vectors of its triangles there.
    area: V3,
    size: f64,
}

impl Meeting {
    fn normal(&self) -> V3 {
        scale(self.area, 1.0 / norm(self.area).max(f64::MIN_POSITIVE))
    }
}

/// `(sum n_i n_iᵀ)⁻¹ v` over the normals that meet. It has a solution, unless
/// something in it is no number.
fn through_normals(normals: &[V3], v: V3) -> V3 {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = LEAST;
        for n in normals {
            *row = add(*row, scale(*n, n[i]));
        }
    }
    solve3(&m, v).unwrap_or([f64::NAN; 3])
}

/// The part of `change` that goes with each meeting moving along its normal.
fn split(change: V3, on: &[Meeting]) -> Vec<f64> {
    let normals: Vec<V3> = on.iter().map(Meeting::normal).collect();
    // The matrix is symmetric: `change · (m⁻¹ n)` is `(m⁻¹ change) · n`.
    let solved = through_normals(&normals, change);
    normals.iter().map(|n| dot(solved, *n)).collect()
}

type Meetings = BTreeMap<u32, Vec<Meeting>>;

/// What meets at each node of `faces`; `nodes`: those of a side.
fn meet<const N: usize>(
    faces: &FaceSides,
    nodes: impl Fn(&Side) -> Option<[u32; N]>,
    area: impl Fn(&Side) -> V3,
) -> Meetings {
    let mut meetings = Meetings::new();
    for (&face, sides) in faces {
        // Whole faces first: their normals at each node.
        let mut own: BTreeMap<u32, (V3, f64)> = BTreeMap::new();
        for side in sides {
            let third = scale(area(side), 1.0 / 3.0);
            for n in nodes(side).into_iter().flatten() {
                let sum = own.entry(n).or_insert(([0.0; 3], 0.0));
                *sum = (add(sum.0, third), sum.1 + norm(third));
            }
        }
        for (n, (third, size)) in own {
            let all = meetings.entry(n).or_default();
            let near = |m: &&mut Meeting| dot(m.area, third) > SMOOTH * norm(m.area) * norm(third);
            match all.iter_mut().find(near) {
                Some(m) => {
                    m.faces.push(face);
                    m.area = add(m.area, third);
                    m.size += size;
                }
                None => all.push(Meeting {
                    faces: vec![face],
                    area: third,
                    size,
                }),
            }
        }
    }
    meetings
}

/// Whether sides and lists are of `mesh`, before anything is looked up by
/// them.
fn check(
    mesh: &Mesh,
    by_place: &[[f64; 3]],
    faces: &FaceSides,
    still: &[u32],
) -> Result<(), ConditionError> {
    let (block, count) = (tets(mesh)?, mesh.nodes.len());
    if by_place.len() != count {
        return Err(ConditionError::WrongLength {
            expected: count,
            got: by_place.len(),
        });
    }
    let is_side = |&(e, f): &Side| (e as usize) < block.len() && usize::from(f) < TET_FACES.len();
    let sides = faces.values().flatten().all(is_side);
    let nodes = still.iter().chain(&block.conn);
    let mut nodes = nodes.map(|n| *n as usize);
    match sides && nodes.all(|n| n < count) {
        true => Ok(()),
        false => Err(FeError::BadReference.into()),
    }
}

/// Where a face, or several of one smooth surface, come to a corner of the
/// mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    pub node: u32,
    pub faces: Vec<u32>,
    /// Out of the part there.
    pub normal: V3,
    /// How the corner goes when these faces move outward by 1 mm and the
    /// others that meet there stay in their planes.
    pub way: V3,
    /// The change of the result with that; middle nodes go along.
    pub change: f64,
    /// A third of the triangles of these faces there, mm².
    pub area: f64,
}

fn corners_of(block: &ElementBlock, &(e, f): &Side) -> [u32; 3] {
    let conn = block.element(e as usize);
    TET_FACES[f as usize].map(|k| conn[k])
}

fn area_of(mesh: &Mesh, t: [u32; 3]) -> V3 {
    let [a, b, c] = t.map(|n| mesh.nodes[n as usize]);
    scale(cross(sub(b, a), sub(c, a)), 0.5)
}

/// What the corners on `faces` say, from what each node of `mesh` says. The
/// nodes in `still` do not go along the surface: they stand for a place.
pub fn on_corners(
    mesh: &Mesh,
    mut by_place: Vec<[f64; 3]>,
    faces: &FaceSides,
    still: &[u32],
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Corner>, ConditionError> {
    check(mesh, &by_place, faces, still)?;
    let block = tets(mesh)?;
    let corners = |side: &Side| corners_of(block, side);
    // The middle nodes of a side, each with the corners it is between.
    let edges = |&(e, f): &Side| {
        let conn = block.element(e as usize);
        let on = TET_FACES[f as usize];
        let own = |&(k, (a, b)): &(usize, (usize, usize))| {
            (on.contains(&a) && on.contains(&b)).then(|| (conn[4 + k], [conn[a], conn[b]]))
        };
        let all = TET_EDGES.iter().copied().enumerate();
        all.filter_map(|edge| own(&edge)).collect::<Vec<_>>()
    };
    let parabolic = block.ty == ElementType::Tet10;
    let middles = |side: &Side| {
        let all = parabolic.then(|| edges(side))?;
        <[u32; 3]>::try_from(all.iter().map(|m| m.0).collect::<Vec<_>>()).ok()
    };
    let area = |t: [u32; 3]| area_of(mesh, t);
    let mut on_surface = vec![false; mesh.nodes.len()];
    let mut ends: BTreeMap<u32, [u32; 2]> = BTreeMap::new();
    for (e, f) in mesh.boundary_faces(0) {
        let side = (e as u32, f as u8);
        for n in corners(&side) {
            on_surface[n as usize] = true;
        }
        if parabolic {
            ends.extend(edges(&side));
        }
    }
    ends.keys().for_each(|n| on_surface[*n as usize] = true);
    middles_to_corners(mesh, &mut by_place, &on_surface)?;
    // What the middle nodes say of the faces, by corner and face.
    let mut from_middles: BTreeMap<(u32, u32), f64> = BTreeMap::new();
    let between = meet(faces, middles, |s| area(corners(s)));
    for (&n, ends) in &ends {
        let mut rest = std::mem::take(&mut by_place[n as usize]);
        let all = between.get(&n).map_or(&[][..], Vec::as_slice);
        for (m, part) in all.iter().zip(split(rest, all)) {
            rest = sub(rest, scale(m.normal(), part));
            for face in &m.faces {
                for end in ends {
                    let to = from_middles.entry((*end, *face)).or_default();
                    *to += 0.5 * part / m.faces.len() as f64;
                }
            }
        }
        if still.contains(&n) {
            continue;
        }
        for end in ends {
            let to = &mut by_place[*end as usize];
            *to = add(*to, scale(rest, 0.5));
        }
    }
    let meetings = meet(faces, |s| Some(corners(s)), |s| area(corners(s)));
    let mut free: Vec<Vec<V3>> = vec![Vec::new(); mesh.nodes.len()];
    for e in 0..block.len() {
        for &n in &block.element(e)[..4] {
            if !on_surface[n as usize] {
                free[n as usize] = left_free(&[]);
            }
        }
    }
    for (n, all) in &meetings {
        // Between two faces of one smooth surface it would shift their border.
        if all.iter().all(|m| m.faces.len() == 1) {
            let normals: Vec<V3> = all.iter().map(Meeting::normal).collect();
            free[*n as usize] = left_free(&normals);
        }
    }
    still.iter().for_each(|n| free[*n as usize].clear());
    to_held(mesh, &mut by_place, &free, stopped)?;
    let mut out = Vec::new();
    for (&node, all) in &meetings {
        let normals: Vec<V3> = all.iter().map(Meeting::normal).collect();
        let parts = split(by_place[node as usize], all);
        for ((m, normal), part) in all.iter().zip(&normals).zip(parts) {
            let more = m.faces.iter().filter_map(|f| from_middles.get(&(node, *f)));
            out.push(Corner {
                node,
                faces: m.faces.clone(),
                normal: *normal,
                way: through_normals(&normals, *normal),
                change: part + more.sum::<f64>(),
                area: m.size,
            });
        }
    }
    Ok(out)
}

/// The pieces of `faces` with the change for 1 mm outward and 1 mm² of each.
/// `by_place`: what each node of `mesh` says. The faces in `held` do not
/// move square to themselves; along them their rim goes with the faces next
/// to them. The nodes in `still` do not go along the surface: they stand for
/// a place. Pieces are of body 0.
pub fn on_skin(
    mesh: &Mesh,
    by_place: Vec<[f64; 3]>,
    faces: &FaceSides,
    held: &[u32],
    still: &[u32],
    stopped: &dyn Fn() -> bool,
) -> Result<(Vec<WallPiece>, Vec<f64>), ConditionError> {
    // Of each corner on each face the change for 1 mm and 1 mm².
    let mut raw: BTreeMap<(u32, u32), f64> = BTreeMap::new();
    for c in on_corners(mesh, by_place, faces, still, stopped)? {
        for face in &c.faces {
            let own = match held.contains(face) {
                true => 0.0,
                false => c.change / c.area.max(f64::MIN_POSITIVE),
            };
            raw.insert((c.node, *face), own);
        }
    }
    let block = tets(mesh)?;
    let (mut pieces, mut values) = (Vec::new(), Vec::new());
    for (&face, sides) in faces {
        for t in sides.iter().map(|s| corners_of(block, s)) {
            let quarter = scale(area_of(mesh, t), 0.25);
            let x = t.map(|n| mesh.nodes[n as usize]);
            let at = t.map(|n| raw[&(n, face)]);
            // Four even parts: three at the corners and the one between.
            const SHARES: [[f64; 3]; 4] = [
                [4.0, 1.0, 1.0],
                [1.0, 4.0, 1.0],
                [1.0, 1.0, 4.0],
                [2.0, 2.0, 2.0],
            ];
            for share in SHARES {
                let share = share.map(|s| s / 6.0);
                let mut centre = [0.0; 3];
                for (x, s) in x.iter().zip(share) {
                    centre = add(centre, scale(*x, s));
                }
                pieces.push(WallPiece {
                    body: 0,
                    face,
                    centre,
                    area: quarter,
                });
                values.push(dot(at, share));
            }
        }
    }
    Ok((pieces, values))
}
