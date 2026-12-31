// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size controls measured on finished meshes: edge lengths, sizes in
//! regions, growth between neighbours, divisions and bias, and that the
//! mesh stays valid. Rules: `docs/design/mesh-sizing.md`.

mod common;

use common::*;
use glam::DVec3;
use kangal_geom::brep::{EdgeId, Solid, VertexId};
use kangal_geom::curve::Curve;
use kangal_geom::geom::Frame;
use kangal_volmesh::{
    mesh_solid, Bias, BodySize, BodySkin, EdgeDivisions, Influence, MeshError, MeshOptions, NodeOn,
    Order, Region, SizePoint, VolumeMesh,
};
use std::collections::BTreeSet;
use std::sync::Arc;

const COARSE: f64 = 5.0;

/// The part of most tests: 40 x 20 x 10.
fn part() -> Solid {
    block(40.0, 20.0, 10.0)
}

fn options(size: f64) -> MeshOptions {
    let mut o = MeshOptions::new(size);
    o.order = Order::Linear;
    o
}

fn mesh(s: &Solid, o: &MeshOptions) -> VolumeMesh {
    let vm = mesh_solid(s, o).unwrap();
    check_mesh(s, &vm);
    vm
}

fn node(vm: &VolumeMesh, n: u32) -> DVec3 {
    DVec3::from(vm.mesh.nodes[n as usize])
}

/// Every element edge of a Tet4 mesh once.
fn element_edges(vm: &VolumeMesh) -> Vec<(DVec3, DVec3)> {
    let mut all = BTreeSet::new();
    for t in vm.mesh.blocks[0].conn.chunks(4) {
        for &(a, b) in &kangal_field::TET_EDGES {
            all.insert((t[a].min(t[b]), t[a].max(t[b])));
        }
    }
    all.into_iter()
        .map(|(a, b)| (node(vm, a), node(vm, b)))
        .collect()
}

fn mean(x: &[f64]) -> f64 {
    assert!(!x.is_empty(), "nothing to measure");
    x.iter().sum::<f64>() / x.len() as f64
}

fn largest(x: &[f64]) -> f64 {
    x.iter().copied().fold(0.0, f64::max)
}

/// Mean length of the element edges with both ends in `inside`.
fn mean_edge(vm: &VolumeMesh, inside: impl Fn(DVec3) -> bool) -> f64 {
    let l: Vec<f64> = element_edges(vm)
        .into_iter()
        .filter(|&(a, b)| inside(a) && inside(b))
        .map(|(a, b)| a.distance(b))
        .collect();
    mean(&l)
}

fn vertex_at(s: &Solid, p: [f64; 3]) -> VertexId {
    s.vertices
        .iter()
        .position(|v| v.distance(DVec3::from(p)) < 1e-9)
        .unwrap_or_else(|| panic!("no vertex at {p:?}"))
}

/// The straight edge between two points, and whether it runs from `a`.
fn edge_between(s: &Solid, a: [f64; 3], b: [f64; 3]) -> (EdgeId, bool) {
    let (a, b) = (vertex_at(s, a), vertex_at(s, b));
    s.edges
        .iter()
        .enumerate()
        .find_map(|(i, e)| {
            let ends = (e.start, e.end);
            (ends == (a, b))
                .then_some((i, true))
                .or((ends == (b, a)).then_some((i, false)))
        })
        .expect("no edge between the points")
}

/// The lengths of the pieces of a straight edge, from its end `from`.
fn straight_pieces(vm: &VolumeMesh, edge: EdgeId, from: [f64; 3]) -> Vec<f64> {
    let mut at: Vec<f64> = vm.mesh.node_sets[&format!("edge:{edge}")]
        .iter()
        .map(|&n| node(vm, n).distance(DVec3::from(from)))
        .collect();
    at.sort_by(f64::total_cmp);
    at.windows(2).map(|w| w[1] - w[0]).collect()
}

/// The full circle of radius `r` at height `z`.
fn rim(s: &Solid, z: f64) -> EdgeId {
    s.edges
        .iter()
        .position(|e| {
            e.is_closed() && !matches!(e.curve, Curve::Line(_)) && (e.eval(e.t0).z - z).abs() < 1e-9
        })
        .expect("a rim")
}

#[test]
fn a_size_on_an_edge_is_the_length_of_its_elements() {
    let s = part();
    let (near, far) = ([0.0, 0.0, 0.0], [0.0, 20.0, 10.0]);
    let (e, _) = edge_between(&s, near, [40.0, 0.0, 0.0]);
    let (other, _) = edge_between(&s, far, [40.0, 20.0, 10.0]);
    let h = 1.25;
    let mut o = options(COARSE);
    o.edge_sizes.push((e, h));
    let vm = mesh(&s, &o);
    let l = straight_pieces(&vm, e, near);
    println!("sized edge: {} pieces, mean {}: {l:?}", l.len(), mean(&l));
    assert!((l.iter().sum::<f64>() - 40.0).abs() < 1e-9);
    assert!(largest(&l) <= 1.3 * h + 1e-9);
    assert!(mean(&l) > 0.5 * h && mean(&l) < 1.05 * h);
    let m = straight_pieces(&vm, other, far);
    assert!(mean(&m) > 2.0 * h, "the far edge has {}", mean(&m));
}

#[test]
fn a_size_at_a_vertex_is_the_length_of_the_first_element() {
    let s = part();
    let corner = [0.0; 3];
    let mut o = options(COARSE);
    o.vertex_sizes.push((vertex_at(&s, corner), 0.5));
    let vm = mesh(&s, &o);
    for end in [[40.0, 0.0, 0.0], [0.0, 20.0, 0.0], [0.0, 0.0, 10.0]] {
        let l = straight_pieces(&vm, edge_between(&s, corner, end).0, corner);
        assert!(l[0] > 0.2 && l[0] <= 0.65 + 1e-9, "first element {}", l[0]);
        assert!(largest(&l) > 3.0 * l[0], "the sizes grow: {l:?}");
    }
}

#[test]
fn regions_of_influence_hold_their_size() {
    let s = part();
    let h = 1.25;
    let c = DVec3::new(20.0, 10.0, 5.0);
    let frame = |origin| Frame {
        origin,
        ..Frame::WORLD
    };
    let sphere = Region::Sphere {
        center: c,
        radius: 3.0,
    };
    let half = DVec3::new(3.0, 2.5, 2.0);
    let cuboid = Region::Box {
        frame: frame(c - half),
        size: 2.0 * half,
    };
    let rod = Region::Cylinder {
        frame: frame(c - DVec3::Z * 5.0),
        radius: 2.0,
        height: 10.0,
    };
    let in_sphere = |p: DVec3| p.distance(c) <= 3.0;
    let in_box = |p: DVec3| (p - c).abs().cmple(half).all();
    let in_rod = |p: DVec3| (p - c).truncate().length() <= 2.0;
    let cases: [(&str, Region, &dyn Fn(DVec3) -> bool); 3] = [
        ("sphere", sphere, &in_sphere),
        ("box", cuboid, &in_box),
        ("cylinder", rod, &in_rod),
    ];
    for (name, region, inside) in cases {
        let mut o = options(COARSE);
        o.influences.push(Influence { region, size: h });
        let vm = mesh(&s, &o);
        let near = mean_edge(&vm, inside);
        let away = mean_edge(&vm, |p| (p.x - 20.0).abs() > 14.0);
        println!("{name}: {near} inside, {away} away");
        assert!(near > 0.5 * h && near < 1.3 * h, "{name}: {near}");
        assert!(away > 2.0 * h, "{name}: {away} away");
    }
}

/// Another body says where the elements are small: here one with eight sides,
/// its corners 5 from the middle.
#[test]
fn another_body_holds_a_size() {
    let s = part();
    let c = DVec3::new(20.0, 10.0, 5.0);
    let mut sides = Vec::new();
    for [x, y, z] in [
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
    ] {
        let [a, b, d] = [DVec3::X * x, DVec3::Y * y, DVec3::Z * z].map(|p| c + p * 5.0);
        // Seen from outside the other way round where an odd number is turned.
        sides.push(if x * y * z > 0.0 {
            [a, b, d]
        } else {
            [a, d, b]
        });
    }
    let mut o = options(COARSE);
    o.bodies.push(BodySize {
        skin: Arc::new(BodySkin::new(sides).unwrap()),
        beyond: 0.0,
        size: 1.25,
    });
    let vm = mesh(&s, &o);
    let near = mean_edge(&vm, |p| {
        let d = (p - c).abs();
        d.x + d.y + d.z <= 5.0
    });
    let away = mean_edge(&vm, |p| (p.x - 20.0).abs() > 14.0);
    assert!(near > 0.6 && near < 1.7, "{near}");
    assert!(away > 2.5, "{away} away");
    o.bodies[0].size = 0.0;
    assert!(matches!(mesh_solid(&s, &o), Err(MeshError::BadInput(_))));
}

#[test]
fn sizes_at_points_refine_around_each() {
    let s = part();
    let places = [
        DVec3::new(8.0, 6.0, 5.0),
        DVec3::new(21.3, 13.1, 4.2),
        DVec3::new(33.0, 7.0, 6.1),
    ];
    // Longest edge of the element around each place.
    let around = |vm: &VolumeMesh| {
        places.map(|p| {
            let t = vm.mesh.blocks[0]
                .conn
                .chunks(4)
                .map(|t| [0, 1, 2, 3].map(|i| node(vm, t[i])))
                .find(|t| {
                    kangal_field::TET_FACES.iter().all(|f| {
                        let [a, b, c] = f.map(|i| t[i]);
                        (b - a).cross(c - a).dot(p - a) <= 1e-9
                    })
                })
                .expect("the place is in the part");
            let l = kangal_field::TET_EDGES.map(|(a, b)| t[a].distance(t[b]));
            largest(&l)
        })
    };
    let plain = around(&mesh(&s, &options(COARSE)));
    let mut o = options(COARSE);
    o.points = places
        .map(|at| SizePoint {
            at,
            radius: 0.0,
            size: 0.6,
        })
        .to_vec();
    let fine = around(&mesh(&s, &o));
    println!("around the points: {plain:?} before, {fine:?} after");
    for (a, b) in plain.iter().zip(fine) {
        assert!(b < 2.4 && b < 0.6 * a, "{b} after {a}");
    }
    // A point with a radius is a sphere of influence.
    let mut a = options(COARSE);
    a.points.push(SizePoint {
        at: places[1],
        radius: 2.0,
        size: 1.5,
    });
    let mut b = options(COARSE);
    b.influences.push(Influence {
        region: Region::Sphere {
            center: places[1],
            radius: 2.0,
        },
        size: 1.5,
    });
    assert_eq!(mesh(&s, &a).mesh.nodes, mesh(&s, &b).mesh.nodes);
}

#[test]
fn sizes_grow_at_the_growth_rate() {
    let s = part();
    let c = DVec3::new(20.0, 10.0, 5.0);
    let run = |growth: f64| {
        let mut o = options(COARSE);
        o.growth = growth;
        o.points.push(SizePoint {
            at: c,
            radius: 1.0,
            size: 1.0,
        });
        let vm = mesh(&s, &o);
        // Mean and largest edge of each element, and its centroid.
        let sizes: Vec<(f64, f64, DVec3)> = vm.mesh.blocks[0]
            .conn
            .chunks(4)
            .map(|t| {
                let p = [0, 1, 2, 3].map(|i| node(&vm, t[i]));
                let l = kangal_field::TET_EDGES.map(|(a, b)| p[a].distance(p[b]));
                let centroid = (p[0] + p[1] + p[2] + p[3]) / 4.0;
                (mean(&l), largest(&l), centroid)
            })
            .collect();
        // The circumradius is below 0.8 of the size asked for, so an edge is
        // below 1.6 of it; smoothing moves a few.
        let over = sizes
            .iter()
            .filter(|(_, l, p)| {
                let d = (p.distance(c) - 1.0).max(0.0);
                *l > 1.6 * (1.0 + (growth - 1.0) * d).min(COARSE)
            })
            .count();
        assert!(
            over * 20 < sizes.len(),
            "growth {growth}: {over} of {} elements are too large",
            sizes.len()
        );
        // Neighbours across a face.
        let mut open = std::collections::BTreeMap::new();
        let mut ratios = Vec::new();
        for (e, t) in vm.mesh.blocks[0].conn.chunks(4).enumerate() {
            for f in kangal_field::TET_FACES {
                let mut key = f.map(|i| t[i]);
                key.sort_unstable();
                if let Some(o) = open.insert(key, e) {
                    let (a, b): (f64, f64) = (sizes[o].0, sizes[e].0);
                    ratios.push(a.max(b) / a.min(b));
                }
            }
        }
        ratios.sort_by(f64::total_cmp);
        let most = ratios[ratios.len() * 95 / 100];
        println!(
            "growth {growth}: {} elements, 95 % of neighbours within {most}",
            sizes.len()
        );
        (sizes.len(), most)
    };
    let (slow, fast) = (run(1.2), run(1.6));
    assert!(slow.1 < 1.6, "neighbours differ by {}", slow.1);
    assert!(slow.0 as f64 > 1.3 * fast.0 as f64);
}

#[test]
fn an_edge_gets_its_number_of_divisions() {
    let s = part();
    let (a, b) = ([0.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    let (edge, forward) = edge_between(&s, a, b);
    let start = if forward { a } else { b };
    // Lengths of 5 pieces, 1 2 4 2 1 of 10; 4 pieces 1 2 4 8 of 15; and
    // fewer pieces than the global size would give.
    let tenth = 40.0 / 10.0;
    let part_of_15 = 40.0 / 15.0;
    let cases: [(Bias, Vec<f64>); 5] = [
        (Bias::Even, vec![40.0 / 13.0; 13]),
        (Bias::Even, vec![10.0; 4]),
        (
            Bias::BothEnds(4.0),
            [1.0, 2.0, 4.0, 2.0, 1.0].map(|x| x * tenth).to_vec(),
        ),
        (
            Bias::Start(8.0),
            [1.0, 2.0, 4.0, 8.0].map(|x| x * part_of_15).to_vec(),
        ),
        (
            Bias::End(8.0),
            [8.0, 4.0, 2.0, 1.0].map(|x| x * part_of_15).to_vec(),
        ),
    ];
    for (bias, expected) in cases {
        let mut o = options(COARSE);
        o.divisions.push(EdgeDivisions {
            edge,
            count: expected.len(),
            bias,
        });
        let vm = mesh(&s, &o);
        let l = straight_pieces(&vm, edge, start);
        let got = vm.pieces_on_edges(&[edge]);
        assert_eq!(got, [expected.len()], "{bias:?}: {l:?}");
        for (x, y) in l.iter().zip(&expected) {
            assert!((x - y).abs() < 1e-6, "{bias:?}: {l:?} is not {expected:?}");
        }
        let v = kangal_volmesh::quality::volume(&vm.mesh);
        assert!(rel(v, 8000.0) < 1e-12, "{bias:?}: volume {v}");
    }
}

#[test]
fn circles_get_their_number_of_elements() {
    let s = kangal_geom::primitive::make_cylinder(&Frame::WORLD, 5.0, 10.0).unwrap();
    let (bottom, top) = (rim(&s, 0.0), rim(&s, 10.0));
    // Elements per circle, on both rims; the sag allows them.
    let mut o = options(COARSE);
    o.per_circle = Some(16);
    for n in mesh(&s, &o).pieces_on_edges(&[bottom, top]) {
        assert!((16..=32).contains(&n), "{n} pieces for 16 per circle");
    }
    // The smallest size keeps a high number from being reached.
    o.per_circle = Some(48);
    o.min_size = Some(1.5);
    let vm = mesh(&s, &o);
    // At the sizes asked for: a finer attempt would hide a failure.
    let again = vm.stats.notes.iter().any(|n| n.starts_with("meshed with"));
    assert!(!again, "{:?}", vm.stats.notes);
    for n in vm.pieces_on_edges(&[bottom, top]) {
        assert!((16..48).contains(&n), "{n} pieces of at least 1.5");
    }
    // Ten divisions on one rim, fewer than curvature asks for.
    let mut o = options(2.5);
    o.divisions.push(EdgeDivisions {
        edge: top,
        count: 10,
        bias: Bias::Even,
    });
    let vm = mesh(&s, &o);
    assert_eq!(vm.pieces_on_edges(&[top]), [10]);
    // Too few to follow the circle.
    o.divisions[0].count = 2;
    assert!(matches!(mesh_solid(&s, &o), Err(MeshError::BadInput(_))));
}

#[test]
fn the_largest_size_lets_the_inside_grow() {
    let s = block(24.0, 24.0, 24.0);
    let size = 4.0;
    let plain = mesh(&s, &options(size));
    let mut o = options(size);
    o.max_size = Some(8.0);
    let vm = mesh(&s, &o);
    println!(
        "{} elements, {} with a larger inside",
        plain.stats.tets, vm.stats.tets
    );
    assert!(vm.stats.tets < plain.stats.tets);
    // The skin keeps the global size.
    for (a, b) in element_edges(&vm) {
        let skin = (0..3).any(|k| a[k] == b[k] && (a[k] == 0.0 || a[k] == 24.0));
        assert!(!skin || a.distance(b) < 1.6 * size, "{a} {b}");
    }
    // Below the global size it takes its place.
    let mut small = options(COARSE);
    small.max_size = Some(3.0);
    small.min_size = Some(0.1);
    let mut global = options(3.0);
    global.min_size = Some(0.1);
    let s = part();
    assert_eq!(mesh(&s, &small).mesh.nodes, mesh(&s, &global).mesh.nodes);
}

#[test]
fn controls_that_ask_for_nothing_change_nothing() {
    let s = bracket();
    let old = options(8.0);
    let mut new = old.clone();
    new.max_size = Some(8.0);
    new.edge_sizes.push((0, 8.0));
    new.vertex_sizes.push((0, 9.0));
    new.influences.push(Influence {
        region: Region::Sphere {
            center: DVec3::ZERO,
            radius: 30.0,
        },
        size: 12.0,
    });
    let (a, b) = (mesh(&s, &old), mesh(&s, &new));
    assert_eq!(a.mesh.nodes, b.mesh.nodes);
    assert_eq!(a.mesh.blocks[0].conn, b.mesh.blocks[0].conn);
}

#[test]
fn a_bracket_with_every_control_stays_a_valid_mesh() {
    let s = bracket();
    let top = [[0.0, -40.0, 48.0], [0.0, 0.0, 48.0]];
    let (divided, _) = edge_between(&s, top[0], top[1]);
    let hole = cylinder_faces(&s, 5.0)[0];
    let mut o = MeshOptions::new(8.0);
    o.growth = 1.6;
    o.per_circle = Some(12);
    o.local_sizes.push((hole, 2.5));
    // The rims of the holes through the plate, on its upper side.
    for (i, e) in s.edges.iter().enumerate() {
        let p = e.eval(0.5 * (e.t0 + e.t1));
        if !matches!(e.curve, Curve::Line(_)) && (p.z - 8.0).abs() < 1e-9 && p.x > 20.0 {
            o.edge_sizes.push((i, 2.0));
        }
    }
    assert!(!o.edge_sizes.is_empty());
    o.vertex_sizes.push((vertex_at(&s, [60.0, 0.0, 0.0]), 1.5));
    o.divisions.push(EdgeDivisions {
        edge: divided,
        count: 10,
        bias: Bias::BothEnds(3.0),
    });
    o.influences.push(Influence {
        region: Region::Cylinder {
            frame: Frame {
                origin: DVec3::new(9.5, -30.0, 9.5),
                x: DVec3::Z,
                y: DVec3::X,
                z: DVec3::Y,
            },
            radius: 2.0,
            height: 20.0,
        },
        size: 2.0,
    });
    let vm = mesh_solid(&s, &o).unwrap();
    report("bracket with controls", &s, &vm);
    check_mesh(&s, &vm);
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, brep_volume(&s)) < 5e-3, "volume {v}");
    assert_eq!(vm.mesh.side_sets.len(), s.faces.len());
    for (i, e) in s.edges.iter().enumerate() {
        let set = vm.mesh.node_sets.get(&format!("edge:{i}"));
        assert!(e.seam || set.is_some_and(|n| n.len() >= 2), "edge {i}");
    }
    assert_eq!(vm.node_on.len(), vm.mesh.nodes.len());
    for (p, on) in vm.mesh.nodes.iter().zip(&vm.node_on) {
        if let NodeOn::Vertex(v) = on {
            assert_eq!(DVec3::from(*p), s.vertices[*v]);
        }
    }
    assert!(vm.pieces_on_edges(&[divided])[0] >= 10);
}
