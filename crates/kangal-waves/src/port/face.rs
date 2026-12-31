// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of a port: its triangles, the unknowns of the field along it and
//! of a potential on it, and the conductors at its rim.

use crate::matrices::{flat_of, System, GONE};
use crate::model::{Medium, WaveModel};
use crate::surfaces::Surfaces;
use crate::vector::NOTHING;
use crate::WaveError;
use faer::c64;
use kangal_field::edge::{
    triangle_functions, EdgeOrder, FlatTriangle, Potential, MOST_ON_FACE, TRIANGLE_EDGES,
};
use kangal_field::tet::TRIANGLE;
use kangal_field::vec3::{add, dot, norm, sub, V3};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// The most potentials of a triangle: corners, then edges.
pub(super) const POTENTIALS: usize = 6;

pub(super) struct PortTriangle {
    pub flat: FlatTriangle,
    pub nodes: [u32; 3],
    pub medium: Medium,
    /// Places in [`PortFace::fields`]; `None` in metal.
    pub fields: [Option<u32>; MOST_ON_FACE],
    /// Places among the potentials; `None` in metal.
    pub potentials: [Option<u32>; POTENTIALS],
    /// The same for all, metal too.
    pub all_potentials: [Potential; POTENTIALS],
}

/// Values at an integration point of a triangle.
pub(super) struct FacePoint {
    /// Weight times area.
    pub area: f64,
    pub field: [V3; MOST_ON_FACE],
    pub curl: [f64; MOST_ON_FACE],
    pub potential: [f64; POTENTIALS],
    pub slope: [V3; POTENTIALS],
}

pub(super) struct PortFace {
    pub port: usize,
    pub order: EdgeOrder,
    pub triangles: Vec<PortTriangle>,
    /// The unknowns of the system the port has, and the function of each.
    pub fields: Vec<(u32, usize)>,
    pub potentials: usize,
    /// Is there an element on one side only?
    pub is_at_the_end: bool,
    /// The one material behind all of it.
    pub filling: Option<Medium>,
    /// The nodes of each conductor at the rim; that with the shorter rim
    /// comes first.
    pub conductors: Vec<HashSet<u32>>,
    /// Edges of the port that are not in metal: ends and unknown.
    ways: Vec<([u32; 2], u32)>,
    /// mm, across.
    pub size: f64,
    /// Of each function of a port what its gradient is made of.
    pub gradients: HashMap<u32, [Option<(Potential, f64)>; 2]>,
}

fn find(parent: &mut BTreeMap<u32, u32>, v: u32) -> u32 {
    let mut root = v;
    while parent[&root] != root {
        root = parent[&root];
    }
    let mut v = v;
    while v != root {
        v = parent.insert(v, root).unwrap_or(root);
    }
    root
}

impl PortFace {
    pub fn new(
        model: &WaveModel,
        surfaces: &Surfaces,
        system: &System,
        port: usize,
    ) -> Result<PortFace, WaveError> {
        let space = &system.space;
        let order = space.order;
        let mut metal_nodes = HashSet::new();
        for s in surfaces.skins.iter().filter(|s| s.metal.is_some()) {
            metal_nodes.extend(s.nodes);
        }
        let mut number: HashMap<u32, u32> = HashMap::new();
        let mut potential: HashMap<(bool, u32), u32> = HashMap::new();
        let mut out = PortFace {
            port,
            order,
            triangles: Vec::new(),
            fields: Vec::new(),
            potentials: 0,
            is_at_the_end: true,
            filling: None,
            conductors: Vec::new(),
            ways: Vec::new(),
            size: 0.0,
            gradients: HashMap::new(),
        };
        let bad = || WaveError::BadMesh("a face of a port has no area".into());
        // Metal edges, each with the nodes it joins.
        let mut parent: BTreeMap<u32, u32> = BTreeMap::new();
        let mut rim: Vec<[u32; 2]> = Vec::new();
        let mut seen: HashSet<u32> = HashSet::new();
        for s in &surfaces.ports[port] {
            out.is_at_the_end &= s.sides.len() == 1;
            let flat = flat_of(model, s.nodes).ok_or_else(bad)?;
            let ids = space.of_face(s.nodes).ok_or_else(bad)?;
            let own = surfaces.of_mesh[s.sides[0].tet] as usize;
            let medium = *model
                .medium(model.mesh.region[own])
                .ok_or_else(|| WaveError::BadMesh("a port stands on metal".into()))?;
            let mut fields = [None; MOST_ON_FACE];
            for (k, i) in ids.iter().enumerate().take(order.on_face()) {
                let p = system.place[*i];
                if p == GONE {
                    continue;
                }
                let next = number.len() as u32;
                fields[k] = Some(*number.entry(p).or_insert_with(|| {
                    out.fields.push((p, *i));
                    out.gradients.insert(p, space.of_gradient(*i));
                    next
                }));
            }
            let edges = TRIANGLE_EDGES.map(|(a, b)| {
                let ends = [s.nodes[a], s.nodes[b]];
                (ends, space.edge(ends[0], ends[1]).unwrap_or(GONE))
            });
            let mut potentials = [None; POTENTIALS];
            let mut all = [Potential::Node(0); POTENTIALS];
            let mut place = |key: (bool, u32)| {
                let next = potential.len() as u32;
                Some(*potential.entry(key).or_insert(next))
            };
            for k in 0..3 {
                let node = s.nodes[k];
                all[k] = Potential::Node(node);
                if !metal_nodes.contains(&node) {
                    potentials[k] = place((false, node));
                }
                let (ends, e) = edges[k];
                all[3 + k] = Potential::Edge(e);
                let in_metal = system.place[e as usize] == GONE;
                if !in_metal && order == EdgeOrder::SecondWithGradients {
                    potentials[3 + k] = place((true, e));
                }
                if !seen.insert(e) {
                    continue;
                }
                if in_metal {
                    let [a, b] = ends;
                    for v in ends {
                        parent.entry(v).or_insert(v);
                    }
                    let (a, b) = (find(&mut parent, a), find(&mut parent, b));
                    parent.insert(a, b);
                    rim.push(ends);
                } else {
                    out.ways.push((ends, system.place[e as usize]));
                }
            }
            out.triangles.push(PortTriangle {
                flat,
                nodes: s.nodes,
                medium,
                fields,
                potentials,
                all_potentials: all,
            });
        }
        out.potentials = potential.len();
        let first = out.triangles[0].medium;
        let same = out.triangles.iter().all(|t| t.medium == first);
        out.filling = same.then_some(first);
        out.conductors = conductors(model, parent, &rim);
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for v in out.triangles.iter().flat_map(|t| t.nodes) {
            for k in 0..3 {
                lo[k] = lo[k].min(model.mesh.nodes[v as usize][k]);
                hi[k] = hi[k].max(model.mesh.nodes[v as usize][k]);
            }
        }
        out.size = norm(sub(hi, lo));
        Ok(out)
    }

    /// Does a thin sheet end at it? Its modes know nothing of one.
    pub fn meets_a_sheet(&self, surfaces: &Surfaces) -> bool {
        let edges = |f: [u32; 3]| TRIANGLE_EDGES.map(|(a, b)| [f[a].min(f[b]), f[a].max(f[b])]);
        let own: HashSet<[u32; 2]> = self.triangles.iter().flat_map(|t| edges(t.nodes)).collect();
        let mut sheets = surfaces.skins.iter().filter(|s| s.sheet.is_some());
        sheets.any(|s| edges(s.nodes).iter().any(|e| own.contains(e)))
    }

    /// The integration points of a triangle.
    pub fn points<'a>(&self, t: &'a PortTriangle) -> impl Iterator<Item = FacePoint> + 'a {
        let order = self.order;
        TRIANGLE.iter().map(move |(l, w)| {
            let f = triangle_functions(order, t.nodes, &t.flat, l);
            let mut out = FacePoint {
                area: w * t.flat.area,
                field: f.value,
                curl: f.curl,
                potential: [0.0; POTENTIALS],
                slope: [[0.0; 3]; POTENTIALS],
            };
            let g = &t.flat.gradient;
            for (k, (a, b)) in TRIANGLE_EDGES.into_iter().enumerate() {
                (out.potential[k], out.slope[k]) = (l[k], g[k]);
                out.potential[3 + k] = l[a] * l[b];
                add(&mut out.slope[3 + k], l[a], g[b]);
                add(&mut out.slope[3 + k], l[b], g[a]);
            }
            out
        })
    }

    /// The voltage between two conductors, from the first to the second:
    /// what the field adds up to along a way of edges. `None` where there are
    /// not two. `value`: of the unknowns in the order of `fields`.
    pub fn voltage(&self, value: &[c64]) -> Option<c64> {
        let [from, to] = &self.conductors[..] else {
            return None;
        };
        let of: HashMap<u32, c64> = (self.fields.iter().zip(value))
            .map(|(f, v)| (f.0, *v))
            .collect();
        let mut next: HashMap<u32, Vec<(u32, c64)>> = HashMap::new();
        for ([a, b], unknown) in &self.ways {
            // The function of an edge goes from its lower node.
            let v = of.get(unknown).copied().unwrap_or(NOTHING);
            let v = if a < b { v } else { -v };
            next.entry(*a).or_default().push((*b, v));
            next.entry(*b).or_default().push((*a, -v));
        }
        let mut start: Vec<u32> = from.iter().copied().collect();
        start.sort_unstable();
        let mut sum: HashMap<u32, c64> = start.iter().map(|v| (*v, NOTHING)).collect();
        let mut queue: VecDeque<u32> = start.into();
        while let Some(a) = queue.pop_front() {
            let so_far = sum[&a];
            if to.contains(&a) {
                return Some(so_far);
            }
            for (b, v) in next.get(&a).into_iter().flatten() {
                if !sum.contains_key(b) {
                    sum.insert(*b, so_far + *v);
                    queue.push_back(*b);
                }
            }
        }
        None
    }

    /// The largest part of a field in a fixed direction, to give shapes a
    /// sign that does not follow chance.
    pub fn leaning(&self, value: &[c64]) -> c64 {
        const WAY: V3 = [1.0, 0.618, 0.382];
        let mut best = NOTHING;
        for t in &self.triangles {
            let f = triangle_functions(self.order, t.nodes, &t.flat, &[1.0 / 3.0; 3]);
            let own = t.fields.iter().zip(f.value);
            let own = own.filter_map(|(i, v)| Some(value[(*i)? as usize] * dot(WAY, v)));
            let sum: c64 = own.sum();
            // One that is hardly larger is as large: symmetric places.
            if sum.norm() > 1.05 * best.norm() {
                best = sum;
            }
        }
        best
    }
}

/// The metal at the rim, parted into what hangs together there.
fn conductors(
    model: &WaveModel,
    mut parent: BTreeMap<u32, u32>,
    rim: &[[u32; 2]],
) -> Vec<HashSet<u32>> {
    let nodes: Vec<u32> = parent.keys().copied().collect();
    let mut sets: BTreeMap<u32, (f64, HashSet<u32>)> = BTreeMap::new();
    for v in nodes {
        let root = find(&mut parent, v);
        sets.entry(root).or_default().1.insert(v);
    }
    for ends in rim {
        let [a, b] = ends.map(|v| model.mesh.nodes[v as usize]);
        let root = find(&mut parent, ends[0]);
        sets.entry(root).or_default().0 += norm(sub(a, b));
    }
    let mut out: Vec<(f64, HashSet<u32>)> = sets.into_values().collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Two equal rims: that at the higher place comes first.
    if let [(a, first), (b, second)] = &out[..] {
        let mean = |s: &HashSet<u32>| {
            let mut sum = [0.0; 3];
            for v in s {
                add(
                    &mut sum,
                    1.0 / s.len() as f64,
                    model.mesh.nodes[*v as usize],
                );
            }
            dot(sum, [0.618, 0.786, 1.0])
        };
        if (a - b).abs() < 1e-6 * (a + b) && mean(first) < mean(second) {
            out.swap(0, 1);
        }
    }
    out.into_iter().map(|s| s.1).collect()
}
