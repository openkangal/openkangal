// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elements between the layers, their middle nodes on the exact edges
//! and faces, and the sets by face and edge.

use super::carry::Layers;
use super::links::Grid;
use super::section::Section;
use super::way::Way;
use super::Unswept;
use crate::quality::{angles, element_quality};
use crate::skin::ekey;
use crate::{HashMap, MeshError, MeshOptions, MeshStats, NodeOn, Order, VolumeMesh};
use glam::DVec3;
use kangal_field::{ElementBlock, ElementType, Mesh};
use kangal_geom::brep::{EdgeId, FaceId, Solid};
use std::collections::{BTreeMap, BTreeSet};

/// The scaled Jacobian an element of a finished mesh is above.
const FOLDED: f64 = 0.02;
/// Below it the mesh is made, and said to be poor.
const POOR: f64 = 0.2;
/// The largest turn of a corner from a right angle at which a brick with 8
/// nodes still bends as it should, degrees. Its inner modes lose with the
/// square of the tilt: 6 degrees leave 85 % of the movement, 1 degree less
/// than half a percent.
const BOX_TILT: f64 = 1.0;

/// A piece of an exact edge between two nodes: the edge and the parameters
/// at both ends, the lower node first.
type Pieces = HashMap<(u32, u32), (EdgeId, [f64; 2])>;

struct Numbers {
    /// Points of the section.
    count: usize,
}

impl Numbers {
    fn at(&self, layer: usize, point: u32) -> u32 {
        (layer * self.count) as u32 + point
    }
}

pub(crate) fn build(
    solid: &Solid,
    opts: &MeshOptions,
    way: &Way,
    section: &Section,
    grids: &[Vec<Grid>],
    layers: Layers,
) -> Result<VolumeMesh, Unswept> {
    let numbers = Numbers {
        count: section.points.len(),
    };
    let top = layers.len() - 1;
    let mut node_on = vec![NodeOn::Interior; layers.len() * numbers.count];
    let mut pieces = Pieces::default();
    place_on(
        solid,
        way,
        section,
        grids,
        &numbers,
        top,
        &mut node_on,
        &mut pieces,
    );
    let mut mesh = elements(way, section, &numbers, top);
    mesh.nodes = (layers.iter().flatten()).map(|p| p.to_array()).collect();
    opts.check_stop()?;
    sound(&mesh)?;
    let mut notes = Vec::new();
    let linear = opts.order == Order::Linear && {
        let boxes = are_boxes(&mesh);
        if !boxes {
            notes.push(
                "the elements have middle nodes: without them only bricks with right angles bend \
                 as they should"
                    .to_owned(),
            );
        }
        boxes
    };
    if !linear {
        let straight = mesh.to_parabolic();
        let back = curve(solid, &mut mesh, straight, &mut node_on, &pieces);
        opts.check_stop()?;
        if back > 0 {
            notes.push(format!(
                "{back} middle nodes lie beside the exact geometry to keep their elements valid"
            ));
        }
    }
    let quality = element_quality(&mesh).map_err(|e| Unswept::Because(e.to_string()))?;
    let worst = quality.iter().filter_map(|q| q.scaled_jacobian);
    let worst = worst.fold(1.0, f64::min);
    if worst.is_nan() || worst <= FOLDED {
        return super::because("an element would be turned over");
    }
    if worst < POOR {
        notes.push(format!(
            "the worst element of the swept mesh is poor (scaled Jacobian {worst:.2}): look at \
             Mesh Quality"
        ));
    }
    named_sets(solid, opts, &mut mesh, &pieces);
    notes.push(told(way, &mesh, top, opts));
    let (min_dihedral, max_dihedral, max_radius_edge, below_10_deg) = angles(&mesh);
    let stats = MeshStats {
        nodes: mesh.nodes.len(),
        tets: mesh.element_count(),
        boundary_triangles: mesh.side_sets.values().map(Vec::len).sum(),
        min_dihedral,
        max_dihedral,
        max_radius_edge,
        below_10_deg,
        min_jacobian_ratio: worst,
        seconds: [0.0; 5],
        notes,
    };
    Ok(VolumeMesh {
        mesh,
        node_on,
        proximity: None,
        stats,
    })
}

fn told(way: &Way, mesh: &Mesh, layers: usize, opts: &MeshOptions) -> String {
    let [from, to] = [way.from, way.to].map(|f| opts.face_name(f));
    let count = |brick: bool| -> usize {
        let is = |b: &&ElementBlock| (b.ty.linear() == ElementType::Hex8) == brick;
        mesh.blocks.iter().filter(is).map(ElementBlock::len).sum()
    };
    format!(
        "swept from {from} to {to} in {layers} layers: {} bricks, {} wedges",
        count(true),
        count(false)
    )
}

/// Tells for each node on the outside where it is, and each piece of an edge.
#[allow(clippy::too_many_arguments)]
fn place_on(
    solid: &Solid,
    way: &Way,
    section: &Section,
    grids: &[Vec<Grid>],
    numbers: &Numbers,
    top: usize,
    node_on: &mut [NodeOn],
    pieces: &mut Pieces,
) {
    for p in 0..numbers.count as u32 {
        node_on[numbers.at(0, p) as usize] = NodeOn::Face(way.from);
        node_on[numbers.at(top, p) as usize] = NodeOn::Face(way.to);
    }
    let links = way.loops.iter().flatten();
    let rims = section.rims.iter().flatten();
    let mut piece = |edge: EdgeId, [a, b]: [u32; 2], [s, t]: [f64; 2]| {
        let ends = if a < b { [s, t] } else { [t, s] };
        pieces.insert(ekey(a, b), (edge, ends));
    };
    let all: Vec<_> = links.zip(rims).zip(grids.iter().flatten()).collect();
    for ((link, rim), grid) in &all {
        for k in 1..top {
            for p in &rim.nodes {
                node_on[numbers.at(k, *p) as usize] = NodeOn::Face(link.face);
            }
        }
        for (layer, edge, params) in [
            (0, link.low.edge, &grid.along[0]),
            (top, link.high.edge, &grid.along[1]),
        ] {
            for (w, t) in rim.nodes.windows(2).zip(params.windows(2)) {
                let ends = [w[0], w[1]].map(|p| numbers.at(layer, p));
                piece(edge, ends, [t[0], t[1]]);
            }
            for p in &rim.nodes {
                node_on[numbers.at(layer, *p) as usize] = NodeOn::Edge(edge);
            }
        }
    }
    // After the faces, for the corners belong to the edges.
    for ((link, rim), grid) in &all {
        let ends = [rim.nodes[0], rim.nodes[rim.nodes.len() - 1]];
        for ((p, up), params) in ends.into_iter().zip(link.ups).zip(&grid.up) {
            for (k, t) in params.windows(2).enumerate() {
                let ends = [k, k + 1].map(|k| numbers.at(k, p));
                piece(up.edge, ends, [t[0], t[1]]);
            }
            for k in 1..top {
                node_on[numbers.at(k, p) as usize] = NodeOn::Edge(up.edge);
            }
            for k in [0, top] {
                let n = numbers.at(k, p) as usize;
                let edge = &solid.edges[up.edge];
                let vertex = match (k == 0) == up.reversed {
                    true => edge.end,
                    false => edge.start,
                };
                node_on[n] = NodeOn::Vertex(vertex);
            }
        }
    }
}

/// The local number of the face of `ty` with these corners.
fn face_with(ty: ElementType, corners: &[usize]) -> u8 {
    let has = |f: &&[usize]| f.len() == corners.len() && corners.iter().all(|c| f.contains(c));
    let at = ty.faces().iter().position(|f| has(&&**f));
    at.expect("the sides of the section are faces of its elements") as u8
}

/// The bricks and wedges with their sides on the faces of the solid.
fn elements(way: &Way, section: &Section, numbers: &Numbers, top: usize) -> Mesh {
    let mut rim_of: HashMap<(u32, u32), FaceId> = HashMap::default();
    let links = way.loops.iter().flatten();
    for (link, rim) in links.zip(section.rims.iter().flatten()) {
        for w in rim.nodes.windows(2) {
            rim_of.insert((w[0], w[1]), link.face);
        }
    }
    let mut mesh = Mesh::default();
    let mut sides: BTreeMap<FaceId, Vec<(u32, u8)>> = BTreeMap::new();
    let mut first = 0u32;
    for (ty, corners) in [(ElementType::Hex8, 4), (ElementType::Wedge6, 3)] {
        let own = || section.cells.iter().filter(move |c| c.len() == corners);
        let count = own().count();
        if count == 0 {
            continue;
        }
        let lower: Vec<usize> = (0..corners).collect();
        let upper: Vec<usize> = (corners..2 * corners).collect();
        let ends = [face_with(ty, &lower), face_with(ty, &upper)];
        let mut conn = Vec::with_capacity(2 * corners * count * top);
        for k in 0..top {
            for cell in own() {
                let e = first + (conn.len() / (2 * corners)) as u32;
                // Seen from outside the start its points run anticlockwise;
                // the layers go the other way, so they are turned round.
                let turned: Vec<u32> = cell.iter().rev().copied().collect();
                conn.extend(turned.iter().map(|p| numbers.at(k, *p)));
                conn.extend(turned.iter().map(|p| numbers.at(k + 1, *p)));
                if k == 0 {
                    sides.entry(way.from).or_default().push((e, ends[0]));
                }
                if k + 1 == top {
                    sides.entry(way.to).or_default().push((e, ends[1]));
                }
                for i in 0..corners {
                    let next = (i + 1) % corners;
                    // Turned round, the loop runs from the next to this one.
                    if let Some(face) = rim_of.get(&(turned[next], turned[i])) {
                        let side = face_with(ty, &[i, next, next + corners, i + corners]);
                        sides.entry(*face).or_default().push((e, side));
                    }
                }
            }
        }
        first += (count * top) as u32;
        mesh.blocks.push(ElementBlock { ty, conn });
    }
    // By number until the middle nodes are there.
    for (face, own) in sides {
        mesh.side_sets.insert(face.to_string(), own);
    }
    mesh
}

/// No element is turned over, with straight sides.
fn sound(mesh: &Mesh) -> Result<(), Unswept> {
    let quality = element_quality(mesh).map_err(|e| Unswept::Because(e.to_string()))?;
    let bad = |q: &crate::quality::ElementQuality| q.scaled_jacobian.is_none_or(|j| j <= FOLDED);
    let Some(e) = quality.iter().position(bad) else {
        return Ok(());
    };
    let touches = |(face, own): (&String, &Vec<(u32, u8)>)| {
        let here = own.iter().any(|(n, _)| *n as usize == e);
        here.then(|| face.clone())
    };
    let near = mesh.side_sets.iter().find_map(touches);
    let near = near.map_or_else(String::new, |f| format!(" at face {f}"));
    super::because(format!("an element would be turned over{near}"))
}

/// Is every element a brick with right angles?
fn are_boxes(mesh: &Mesh) -> bool {
    let least = BOX_TILT.to_radians().sin();
    mesh.elements().all(|(_, ty, conn)| {
        let at = |i: usize| DVec3::from(mesh.nodes[conn[i] as usize]);
        ty == ElementType::Hex8
            && (0..8).all(|c| {
                let ends = ty.edges().iter().filter_map(|&(a, b)| match c {
                    c if c == a => Some(at(b) - at(a)),
                    c if c == b => Some(at(a) - at(b)),
                    _ => None,
                });
                let ways: Vec<DVec3> = ends.map(DVec3::normalize_or_zero).collect();
                let pairs = [[0, 1], [1, 2], [2, 0]];
                ways.len() == 3
                    && pairs
                        .iter()
                        .all(|[a, b]| ways[*a].dot(ways[*b]).abs() <= least)
            })
    })
}

/// Puts `straight`, the mesh with middle nodes, in place of `mesh` and moves
/// the middle nodes of the outside onto it. Those of elements that would be
/// turned over go back; how many.
fn curve(
    solid: &Solid,
    mesh: &mut Mesh,
    straight: Mesh,
    node_on: &mut Vec<NodeOn>,
    pieces: &Pieces,
) -> usize {
    let first = mesh.nodes.len();
    *mesh = straight;
    node_on.resize(mesh.nodes.len(), NodeOn::Interior);
    let before = mesh.nodes.clone();
    let mut moved = vec![false; mesh.nodes.len()];
    let mut places: Vec<(usize, DVec3)> = Vec::new();
    for (name, own) in &mesh.side_sets {
        let Ok(face) = name.parse::<FaceId>() else {
            continue;
        };
        for &(e, side) in own {
            let (ty, conn) = (mesh.element_type(e as usize), mesh.element(e as usize));
            let ring = ty.faces()[side as usize];
            for (k, a) in ring.iter().enumerate() {
                let b = ring[(k + 1) % ring.len()];
                let Some(m) = ty.middle(*a, b).map(|m| conn[m] as usize) else {
                    continue;
                };
                if std::mem::replace(&mut moved[m], true) {
                    continue;
                }
                let (at, on) = match pieces.get(&ekey(conn[*a], conn[b])) {
                    Some((edge, [s, t])) => {
                        let at = solid.edges[*edge].eval(0.5 * (s + t));
                        (at, NodeOn::Edge(*edge))
                    }
                    None => {
                        let surface = &solid.faces[face].surface;
                        let at = surface.closest(DVec3::from(before[m])).1;
                        (at, NodeOn::Face(face))
                    }
                };
                node_on[m] = on;
                places.push((m, at));
            }
        }
    }
    for (m, at) in places {
        mesh.nodes[m] = at.to_array();
    }
    let mut back = BTreeSet::new();
    // Each round at least one more goes back; few are ever needed.
    loop {
        let Ok(quality) = element_quality(mesh) else {
            return back.len();
        };
        let ends = quality.iter().enumerate();
        let bad = ends.filter(|(_, q)| q.scaled_jacobian.is_none_or(|j| j <= FOLDED));
        let wanted: BTreeSet<usize> = bad
            .flat_map(|(e, _)| mesh.element(e))
            .map(|n| *n as usize)
            .filter(|n| *n >= first && moved[*n] && !back.contains(n))
            .collect();
        if wanted.is_empty() {
            return back.len();
        }
        for n in wanted {
            mesh.nodes[n] = before[n];
            back.insert(n);
        }
    }
}

/// The sets of nodes, elements and sides by the names of faces and edges.
fn named_sets(solid: &Solid, opts: &MeshOptions, mesh: &mut Mesh, pieces: &Pieces) {
    let by_number = std::mem::take(&mut mesh.side_sets);
    for (number, sides) in by_number {
        let name = number.parse().map_or(number, |f: FaceId| opts.face_name(f));
        let nodes = sides
            .iter()
            .filter_map(|&(e, k)| mesh.face_nodes(e as usize, k as usize));
        let nodes: BTreeSet<u32> = nodes.flatten().collect();
        let own: BTreeSet<u32> = sides.iter().map(|s| s.0).collect();
        (mesh.node_sets).insert(name.clone(), nodes.into_iter().collect());
        (mesh.element_sets).insert(name.clone(), own.into_iter().collect());
        mesh.side_sets.insert(name, sides);
    }
    let mut by_edge: BTreeMap<EdgeId, [BTreeSet<u32>; 2]> = BTreeMap::new();
    for (e, ty, conn) in mesh.elements() {
        for &(a, b) in ty.edges() {
            let Some((edge, _)) = pieces.get(&ekey(conn[a], conn[b])) else {
                continue;
            };
            if solid.edges[*edge].seam {
                continue;
            }
            let [nodes, elements] = by_edge.entry(*edge).or_default();
            nodes.extend([conn[a], conn[b]]);
            nodes.extend(ty.middle(a, b).map(|m| conn[m]));
            elements.insert(e as u32);
        }
    }
    for (edge, [nodes, elements]) in by_edge {
        let name = opts.edge_name(edge);
        (mesh.node_sets).insert(name.clone(), nodes.into_iter().collect());
        (mesh.element_sets).insert(name, elements.into_iter().collect());
    }
}

impl From<Unswept> for MeshError {
    fn from(e: Unswept) -> MeshError {
        match e {
            Unswept::Because(why) => MeshError::NotSwept(why),
            Unswept::Failed(e) => e,
        }
    }
}
