// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two bodies that touch, meshed at once so that the faces they share have the same
//! nodes and triangles. For the mesher they are one solid of two lumps, the second set
//! aside; the faces are two sides that a shift brings onto each other ([`crate::Turned`]),
//! so what one body asks for at them the other gets too.
//!
//! Design: `docs/design/mesh-shared.md`.

use crate::stop::triangles_of;
use crate::turned::is_copy;
use crate::{
    mesh_solid, Influence, MeshError, MeshOptions, MeshStats, NodeOn, Region, Turned, VolumeMesh,
};
use glam::{DVec2, DVec3};
use kangal_field::{ElementBlock, Mesh};
use kangal_geom::brep::{FaceId, Lump, Shell, Solid};
use kangal_geom::geom::Frame;
use kangal_geom::transform::Transform;
use std::collections::BTreeMap;

/// Points this near, as a part of the element size, are in the same place.
const NEAR: f64 = 1e-5;
/// Outward normals of faces that lie on each other are opposite to this.
const OPPOSITE: f64 = 1e-3;

/// Of the `faces` of two solids those that lie on each other with the same outline, the
/// one of the first before the one of the second; `size`: of the elements.
pub fn same_faces(solids: [&Solid; 2], faces: [&[FaceId]; 2], size: f64) -> Vec<[FaceId; 2]> {
    let near = NEAR * size;
    let mut free: Vec<FaceId> = faces[1].to_vec();
    let mut out = Vec::new();
    for &f in faces[0] {
        let Some(k) = free
            .iter()
            .position(|&g| lie_together(solids, [f, g], near))
        else {
            continue;
        };
        out.push([f, free.remove(k)]);
    }
    out
}

fn lie_together(solids: [&Solid; 2], [f, g]: [FaceId; 2], near: f64) -> bool {
    let faces = [solids[0].faces.get(f), solids[1].faces.get(g)];
    let [Some(own), Some(other)] = faces else {
        return false;
    };
    let edges = [own, other].map(|face| {
        let mut all: Vec<usize> = face.loops.iter().flatten().map(|c| c.edge).collect();
        all.sort_unstable();
        all.dedup();
        all
    });
    let stay = shifted_by(DVec3::ZERO, Vec::new());
    let met = |a: &usize| {
        let mut there = edges[1].iter();
        there.any(|b| is_copy(solids, &stay, *a, *b, near))
    };
    if edges[0].is_empty() || edges[0].len() != edges[1].len() || !edges[0].iter().all(met) {
        return false;
    }
    let rim = edges[0].iter().map(|e| {
        let e = &solids[0].edges[*e];
        own.surface.project(e.eval(0.5 * (e.t0 + e.t1)))
    });
    let middle = rim.sum::<DVec2>() / edges[0].len() as f64;
    let p = own.surface.eval(middle);
    let there = other.surface.project(p);
    other.surface.eval(there).distance(p) <= near
        && (own.normal(middle) + other.normal(there)).length() <= OPPOSITE
}

fn shifted_by(shift: DVec3, faces: Vec<[FaceId; 2]>) -> Turned {
    Turned {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        angle: 0.0,
        shift,
        faces,
    }
}

/// Meshes two bodies at once; `faces`: as [`same_faces`] gives them. Refused with a reason
/// when one of them asks for what is done to a single body only. When the faces could not
/// be kept alike the notes of both say so.
pub fn mesh_pair(
    solids: [&Solid; 2],
    opts: [&MeshOptions; 2],
    faces: &[[FaceId; 2]],
) -> Result<[VolumeMesh; 2], MeshError> {
    if faces.is_empty() {
        return refused("no face of the one lies on a face of the other with the same outline");
    }
    for o in opts {
        check(o)?;
    }
    if opts[0].order != opts[1].order {
        return refused("only one of them has nodes in the middle of the edges");
    }
    let mut ends = [[DVec3::ZERO; 2]; 2];
    for i in 0..2 {
        let shown = triangles_of(solids[i], opts[i])?;
        let (low, high) = (shown.bounds()).ok_or_else(|| surface("a body has no faces"))?;
        let room = DVec3::splat(opts[i].size);
        ends[i] = [low - room, high + room];
    }
    // Beside the first by as much as both are long.
    let long = ends.map(|[low, high]| (high - low).length());
    let shift = DVec3::X * (ends[0][1].x - ends[1][0].x + long[0] + long[1]);
    let border = ends[0][1].x + 0.5 * (long[0] + long[1]);
    let count = [solids[0].faces.len(), solids[0].edges.len()];
    let both = beside(solids, shift);
    let sides = faces.iter().map(|[f, g]| [*f, g + count[0]]).collect();
    let mut one = joined(opts, count, solids[0].vertices.len(), ends, shift);
    one.turned = Some(shifted_by(shift, sides));
    let mesh = mesh_solid(&both, &one)?;
    Ok(split(&mesh, border, shift, [solids[0], solids[1]], opts))
}

fn refused<T>(why: &str) -> Result<T, MeshError> {
    Err(MeshError::BadInput(why.into()))
}

fn surface(why: &str) -> MeshError {
    MeshError::Surface(why.into())
}

/// What is only done to a body by itself.
fn check(o: &MeshOptions) -> Result<(), MeshError> {
    let single = [
        (o.method.sweep().is_some(), "one of them is to be swept"),
        (!o.layers.is_empty(), "one of them has thin layers"),
        (!o.rings.is_empty(), "one of them has rings round holes"),
        (
            o.turned.is_some(),
            "one of them has cuts that are meshed alike",
        ),
        (
            o.elements_across.is_some(),
            "one of them asks for elements across walls",
        ),
        (o.leave_out.is_some(), "one of them leaves out details"),
        (
            o.joined.is_set(),
            "one of them has faces joined for the mesh",
        ),
        (
            !o.bodies.is_empty(),
            "one of them has a size inside another body",
        ),
    ];
    match single.iter().find(|s| s.0) {
        Some((_, why)) => refused(why),
        None => Ok(()),
    }
}

/// Both as one solid of two or more lumps, the second shifted; its numbers follow those of
/// the first.
fn beside([a, b]: [&Solid; 2], shift: DVec3) -> Solid {
    let mut out = a.clone();
    let b = b.transformed(&Transform::translation(shift));
    let [vertices, edges, faces, shells] = [
        a.vertices.len(),
        a.edges.len(),
        a.faces.len(),
        a.shells.len(),
    ];
    out.vertices.extend(&b.vertices);
    out.edges.extend(b.edges.into_iter().map(|mut e| {
        e.start += vertices;
        e.end += vertices;
        e
    }));
    out.faces.extend(b.faces.into_iter().map(|mut f| {
        for used in f.loops.iter_mut().flatten() {
            used.edge += edges;
        }
        f
    }));
    out.shells.extend(b.shells.iter().map(|s| Shell {
        faces: s.faces.iter().map(|f| f + faces).collect(),
    }));
    out.lumps.extend(b.lumps.iter().map(|l| Lump {
        shells: l.shells.iter().map(|s| s + shells).collect(),
    }));
    out
}

/// The settings of both: what is said of the whole body is the finer of the two, but for
/// the size, which holds in a box round each.
fn joined(
    [a, b]: [&MeshOptions; 2],
    [faces, edges]: [usize; 2],
    vertices: usize,
    ends: [[DVec3; 2]; 2],
    shift: DVec3,
) -> MeshOptions {
    let least = |x: Option<f64>, y: Option<f64>, else_x: f64, else_y: f64| {
        Some(x.unwrap_or(else_x).min(y.unwrap_or(else_y)))
    };
    let mut o = a.clone();
    o.size = a.size.max(b.size);
    o.min_size = least(a.min_size, b.min_size, a.size / 50.0, b.size / 50.0);
    o.max_size = None;
    o.sag = least(a.sag, b.sag, a.size / 20.0, b.size / 20.0);
    o.max_turn = a.max_turn.min(b.max_turn);
    o.per_circle = a.per_circle.max(b.per_circle);
    o.growth = a.growth.min(b.growth);
    let add = |list: &[(usize, f64)], from: usize| -> Vec<(usize, f64)> {
        list.iter().map(|(i, size)| (i + from, *size)).collect()
    };
    o.local_sizes.extend(add(&b.local_sizes, faces));
    o.edge_sizes.extend(add(&b.edge_sizes, edges));
    o.vertex_sizes.extend(add(&b.vertex_sizes, vertices));
    o.divisions.extend(b.divisions.iter().cloned().map(|mut d| {
        d.edge += edges;
        d
    }));
    o.influences.extend(b.influences.iter().map(|i| Influence {
        region: moved(i.region, shift),
        ..*i
    }));
    o.points.extend(b.points.iter().cloned().map(|mut p| {
        p.at += shift;
        p
    }));
    for (own, [low, high], by) in [(a, ends[0], DVec3::ZERO), (b, ends[1], shift)] {
        if own.size < o.size {
            let frame = Frame {
                origin: low + by,
                ..Frame::WORLD
            };
            o.influences.push(Influence {
                region: Region::Box {
                    frame,
                    size: high - low,
                },
                size: own.size,
            });
        }
    }
    // The sets are told apart by the numbers in their names.
    o.face_names.clear();
    o.edge_names.clear();
    // A mesh that follows the part only nearly has no sides to keep alike.
    o.in_any_case = None;
    o.max_nodes = a.max_nodes.saturating_add(b.max_nodes);
    o
}

fn moved(region: Region, shift: DVec3) -> Region {
    let at = |frame: Frame| Frame {
        origin: frame.origin + shift,
        ..frame
    };
    match region {
        Region::Sphere { center, radius } => Region::Sphere {
            center: center + shift,
            radius,
        },
        Region::Box { frame, size } => Region::Box {
            frame: at(frame),
            size,
        },
        Region::Cylinder {
            frame,
            radius,
            height,
        } => Region::Cylinder {
            frame: at(frame),
            radius,
            height,
        },
    }
}

/// The mesh of each body, back in its place. What is left of `border` is of the first.
fn split(
    both: &VolumeMesh,
    border: f64,
    shift: DVec3,
    solids: [&Solid; 2],
    opts: [&MeshOptions; 2],
) -> [VolumeMesh; 2] {
    [0, 1].map(|side| {
        let own = |n: usize| usize::from(both.mesh.nodes[n][0] > border) == side;
        let kept: Vec<usize> = (0..both.mesh.nodes.len()).filter(|n| own(*n)).collect();
        let mut node = vec![None; both.mesh.nodes.len()];
        for (i, n) in kept.iter().enumerate() {
            node[*n] = Some(i as u32);
        }
        let back = [DVec3::ZERO, -shift][side];
        let place = |n: &usize| (DVec3::from(both.mesh.nodes[*n]) + back).to_array();
        let mut mesh = Mesh {
            nodes: kept.iter().map(place).collect(),
            ..Mesh::default()
        };
        let mut element = vec![None; both.mesh.element_count()];
        let mut count = 0;
        for block in &both.mesh.blocks {
            mesh.blocks.push(ElementBlock {
                ty: block.ty,
                conn: Vec::new(),
            });
        }
        let mut first = 0;
        for (block, to) in both.mesh.blocks.iter().zip(&mut mesh.blocks) {
            for e in 0..block.len() {
                let conn = block.element(e);
                if own(conn[0] as usize) {
                    to.conn
                        .extend(conn.iter().filter_map(|n| node[*n as usize]));
                    element[first + e] = Some(count);
                    count += 1;
                }
            }
            first += block.len();
        }
        // Faces and edges of the second follow those of the first.
        let from = [[0, 0], [solids[0].faces.len(), solids[0].edges.len()]][side];
        let size = [solids[side].faces.len(), solids[side].edges.len()];
        let name = |of: &str| -> Option<String> {
            let (kind, number) = of.split_once(':')?;
            let kind = ["face", "edge"].iter().position(|k| *k == kind)?;
            let number = number.parse::<usize>().ok()?.checked_sub(from[kind])?;
            (number < size[kind]).then(|| match kind {
                0 => opts[side].face_name(number),
                _ => opts[side].edge_name(number),
            })
        };
        let sets = |all: &BTreeMap<String, Vec<u32>>, new: &[Option<u32>]| {
            let of = |(k, v): (&String, &Vec<u32>)| {
                let own = v.iter().filter_map(|i| new[*i as usize]).collect();
                Some((name(k)?, own))
            };
            all.iter().filter_map(of).collect()
        };
        mesh.node_sets = sets(&both.mesh.node_sets, &node);
        mesh.element_sets = sets(&both.mesh.element_sets, &element);
        mesh.side_sets = (both.mesh.side_sets.iter())
            .filter_map(|(k, v)| {
                let own = v
                    .iter()
                    .filter_map(|(e, f)| Some((element[*e as usize]?, *f)));
                Some((name(k)?, own.collect()))
            })
            .collect();
        let vertices = [0, solids[0].vertices.len()][side];
        let on = |n: &usize| match both.node_on[*n] {
            NodeOn::Vertex(v) => NodeOn::Vertex(v - vertices),
            NodeOn::Edge(e) => NodeOn::Edge(e - from[1]),
            NodeOn::Face(f) => NodeOn::Face(f - from[0]),
            NodeOn::Interior => NodeOn::Interior,
        };
        let (min_dihedral, max_dihedral, max_radius_edge, below_10_deg) =
            crate::quality::angles(&mesh);
        let stats = MeshStats {
            nodes: mesh.nodes.len(),
            tets: mesh.element_count(),
            boundary_triangles: mesh.side_sets.values().map(Vec::len).sum(),
            min_dihedral,
            max_dihedral,
            max_radius_edge,
            below_10_deg,
            // The rest is not told by body.
            min_jacobian_ratio: both.stats.min_jacobian_ratio,
            seconds: both.stats.seconds.map(|s| 0.5 * s),
            notes: both.stats.notes.clone(),
        };
        VolumeMesh {
            node_on: kept.iter().map(on).collect(),
            mesh,
            proximity: None,
            stats,
        }
    })
}
