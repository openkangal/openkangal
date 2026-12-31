// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces and edges joined for the mesh only (docs/design/mesh-joined-faces.md).

mod common;

use common::*;
use glam::DVec3;
use kangal_fe::{solve, Material, Problem};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::curve::Curve;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::primitive::make_cylinder;
use kangal_geom::profile::{find_loops, regions};
use kangal_volmesh::{details, mesh_solid, Detail, DetailLength, Joined, MeshOptions, VolumeMesh};

/// Where the strip begins and ends.
const FROM: f64 = 30.0;
const TO: f64 = 31.0;

/// `outline` in the plane of x and z, 40 deep along y from -40 to 0.
fn drawn(outline: &[[f64; 2]]) -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let loops = find_loops(&polyline(outline), 1e-9);
    kangal_geom::prism::prism(&plane, &regions(&loops), 0.0, 40.0).0
}

/// A plate 60 by 40 by 20 whose top is cut into three: a strip 1 wide between
/// two wide faces.
fn cut_top() -> (Solid, [FaceId; 3]) {
    let s = drawn(&[
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 20.0],
        [TO, 20.0],
        [FROM, 20.0],
        [0.0, 20.0],
    ]);
    assert_eq!(s.faces.len(), 8);
    let up = |f: &FaceId| {
        let plane = s.faces[*f].plane().unwrap();
        plane.x.cross(plane.y).z > 0.5
    };
    let middle = |f: FaceId| {
        let edges = s.faces[f].loops.iter().flatten();
        let ends = edges.map(|c| s.vertices[s.edges[c.edge].start].x);
        let all: Vec<f64> = ends.collect();
        all.iter().sum::<f64>() / all.len() as f64
    };
    let mut top: Vec<FaceId> = (0..s.faces.len()).filter(up).collect();
    top.sort_by(|a, b| middle(*a).total_cmp(&middle(*b)));
    let top = [top[0], top[1], top[2]];
    (s, top)
}

fn meshed(s: &Solid, joined: Joined) -> VolumeMesh {
    let mut o = MeshOptions::new(5.0);
    o.joined = joined;
    let vm = mesh_solid(s, &o).unwrap_or_else(|e| panic!("{e}"));
    report("joined", s, &vm);
    println!("{:?}", vm.stats.notes);
    vm
}

fn by_rule() -> Joined {
    Joined {
        by_rule: true,
        ..Joined::default()
    }
}

/// The area of the elements on `faces`; `None` when one has no set.
fn area(vm: &VolumeMesh, faces: &[FaceId]) -> Option<f64> {
    let m = &vm.mesh;
    let mut sum = 0.0;
    for f in faces {
        for (e, side) in m.side_sets.get(&format!("face:{f}"))? {
            let c = m.blocks[0].element(*e as usize);
            let on = kangal_field::TET_FACES[*side as usize];
            let [p, q, r] = on.map(|n| DVec3::from(m.nodes[c[n as usize] as usize]));
            sum += 0.5 * (q - p).cross(r - p).length();
        }
    }
    Some(sum)
}

fn near(a: Option<f64>, b: f64) {
    assert!(a.is_some_and(|a| rel(a, b) < 1e-9), "{a:?} is not {b}");
}

#[test]
fn a_strip_between_two_flat_faces_goes_by_the_rule() {
    let (s, top) = cut_top();
    let plain = meshed(&s, Joined::default());
    near(area(&plain, &[top[1]]), 40.0);
    let vm = meshed(&s, by_rule());
    assert_eq!(area(&vm, &[top[1]]), None);
    near(area(&vm, &[top[0], top[2]]), 60.0 * 40.0);
    assert!(
        rel(
            kangal_volmesh::quality::volume(&vm.mesh),
            60.0 * 40.0 * 20.0
        ) < 1e-9
    );
    assert!(vm.stats.tets < plain.stats.tets);
}

#[test]
fn what_goes_is_told_beforehand() {
    let (s, top) = cut_top();
    let mut o = MeshOptions::new(5.0);
    assert!(details(&s, &o).unwrap().gone.is_empty());
    let (shortest, _) = details(&s, &o).unwrap().shortest.unwrap();
    assert!((shortest - 1.0).abs() < 1e-9);
    o.joined = by_rule();
    let told = details(&s, &o).unwrap();
    assert_eq!(told.gone.len(), 1, "{told:?}");
    let gone = told.gone[0];
    assert_eq!(gone.what, Detail::Face(top[1]));
    // Twice 40 over an outline of 82.
    assert!((gone.size - 80.0 / 82.0).abs() < 1e-9);
    assert!((gone.at.x - 30.5).abs() < 1e-9 && (gone.at.z - 20.0).abs() < 1e-9);
    // With smaller elements the strip is no sliver.
    o.size = 1.0;
    assert!(details(&s, &o).unwrap().gone.is_empty());
}

/// A load on the strip alone keeps it to the last bit; one on the strip and the
/// face beside it lets it go, and acts on the same area.
#[test]
fn loads_stay_on_the_area_they_were_put_on() {
    let (s, top) = cut_top();
    let alone = Joined {
        conditions: vec![vec![top[1]]],
        ..by_rule()
    };
    near(area(&meshed(&s, alone), &[top[1]]), 40.0);
    let with_left = Joined {
        conditions: vec![vec![top[0], top[1]]],
        ..by_rule()
    };
    let vm = meshed(&s, with_left);
    near(area(&vm, &[top[0], top[1]]), TO * 40.0);
    near(area(&vm, &[top[2]]), (60.0 - TO) * 40.0);
    assert!(vm.mesh.side_sets[&format!("face:{}", top[1])].is_empty());
}

/// A chamfer is no sliver: the rule leaves it, a hand takes it, and the mesh says
/// what that costs. A place where every detail stays wins over both.
#[test]
fn a_chamfer_goes_only_by_hand() {
    let s = drawn(&[
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 19.5],
        [59.5, 20.0],
        [0.0, 20.0],
    ]);
    let slanted = |f: &FaceId| {
        let p = s.faces[*f].plane().unwrap();
        let n = p.x.cross(p.y);
        n.x > 0.1 && n.z > 0.1
    };
    let chamfer = (0..s.faces.len()).find(slanted).unwrap();
    near(
        area(&meshed(&s, by_rule()), &[chamfer]),
        40.0 * 0.5f64.hypot(0.5),
    );
    let by_hand = Joined {
        faces: vec![vec![chamfer]],
        ..Joined::default()
    };
    let vm = meshed(&s, by_hand.clone());
    assert_eq!(area(&vm, &[chamfer]), None);
    let off = rel(kangal_volmesh::quality::volume(&vm.mesh), brep_volume(&s));
    assert!(off < 0.02, "{off}");
    let kept = Joined {
        lengths: vec![DetailLength {
            faces: vec![chamfer],
            edges: Vec::new(),
            length: 0.0,
        }],
        ..by_hand
    };
    near(
        area(&meshed(&s, kept), &[chamfer]),
        40.0 * 0.5f64.hypot(0.5),
    );
}

/// The two halves of a small bore joined by hand do not close it.
#[test]
fn a_bore_stays_open_whatever_is_joined() {
    let at = Frame::new(DVec3::new(20.0, 20.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    let hole = make_cylinder(&at, 2.0, 22.0).unwrap();
    let s = subtract(&block(60.0, 40.0, 20.0), &hole);
    let joined = Joined {
        faces: vec![cylinder_faces(&s, 2.0)],
        ..by_rule()
    };
    let vm = meshed(&s, joined);
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    assert!(rel(v, brep_volume(&s)) < 3e-3, "{v}");
}

/// Faces that carry no sliver, no short edge and no thin end get the mesh they have
/// without the rule.
#[test]
fn a_part_without_slivers_is_not_touched_by_the_rule() {
    let s = bracket();
    let [plain, ruled] = [Joined::default(), by_rule()].map(|j| meshed(&s, j));
    assert_eq!(plain.mesh.side_sets.len(), ruled.mesh.side_sets.len());
    let v = kangal_volmesh::quality::volume(&ruled.mesh);
    assert!(rel(v, brep_volume(&s)) < 1e-3, "{v}");
    assert_eq!(plain.mesh.nodes, ruled.mesh.nodes);
}

/// The end of a rib is narrow between two sharp sides: that is no sliver, and the rib
/// is not cut off at its root.
#[test]
fn a_thin_rib_stays_whole() {
    let s = drawn(&[
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 5.0],
        [31.5, 5.0],
        [31.5, 30.0],
        [30.0, 30.0],
        [30.0, 5.0],
        [0.0, 5.0],
    ]);
    let v = |joined| {
        let mut o = MeshOptions::new(10.0);
        o.joined = joined;
        kangal_volmesh::quality::volume(&mesh_solid(&s, &o).unwrap().mesh)
    };
    near(Some(v(Joined::default())), brep_volume(&s));
    near(Some(v(by_rule())), brep_volume(&s));
}

/// A plate held at one end and pulled at the strip and its neighbours, against the
/// one whose top is whole: the same mean movement of the top.
#[test]
fn a_cut_face_gives_the_result_of_the_whole_one() {
    let (cut, top) = cut_top();
    let whole = block(60.0, 40.0, 20.0);
    let moved = |s: &Solid, vm: &VolumeMesh, low: FaceId, top: &[FaceId]| {
        let mesh = &vm.mesh;
        let mut p = Problem::new(Material {
            e: 210_000.0,
            nu: 0.3,
        });
        p.restrain_set(mesh, &format!("face:{low}"), [true; 3], 0.0)
            .unwrap();
        for f in top {
            let set = format!("face:{f}");
            p.traction_on_side_set(mesh, &set, [0.0, 0.0, 100.0])
                .unwrap();
        }
        let u = solve(mesh, &p).unwrap().displacement;
        let nodes = (0..mesh.nodes.len()).filter(|n| (mesh.nodes[*n][2] - 20.0).abs() < 1e-9);
        let most = nodes.map(|n| u[3 * n + 2]).fold(0.0, f64::max);
        println!("{} faces: {most:.6e}", s.faces.len());
        most
    };
    let all = Joined {
        conditions: vec![top.to_vec()],
        ..by_rule()
    };
    let down = [0.0, 0.0, -1.0];
    let a = meshed(&cut, all);
    let low = plane_face(&cut, [5.0, -5.0, 0.0], down);
    let a = moved(&cut, &a, low, &top);
    let b = meshed(&whole, Joined::default());
    let low = plane_face(&whole, [5.0, 5.0, 0.0], down);
    let high = plane_face(&whole, [5.0, 5.0, 20.0], [0.0, 0.0, 1.0]);
    let b = moved(&whole, &b, low, &[high]);
    assert!(rel(a, b) < 0.01, "{a} and {b}");
}

/// An import whose edges lie 0.1 beside a cylinder of 10, meshed with a sag of
/// 0.05: no chord from such an edge ever lies within the sag, so
/// splitting by the sag alone would go on to the smallest size.
#[test]
fn an_edge_with_a_gap_is_not_split_without_end() {
    let at = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let exact = make_cylinder(&at, 10.0, 30.0).unwrap();
    let mut loose = exact.clone();
    for e in &mut loose.edges {
        if let Curve::Circle(c) = &mut e.curve {
            c.radius += 0.1;
            e.gap = 0.15;
        }
    }
    for p in &mut loose.vertices {
        let out = DVec3::new(p.x, p.y, 0.0).normalize();
        *p += 0.1 * out;
    }
    let count = |s: &Solid| {
        let mut o = MeshOptions::new(5.0);
        o.sag = Some(0.05);
        let vm = mesh_solid(s, &o).unwrap_or_else(|e| panic!("{e}"));
        report("gap", s, &vm);
        vm.stats.tets
    };
    let (a, b) = (count(&exact), count(&loose));
    assert!(b < a * 3 / 2, "{b} elements, and {a} without the gap");
}
