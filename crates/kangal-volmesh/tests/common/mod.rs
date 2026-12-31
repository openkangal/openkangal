// SPDX-License-Identifier: AGPL-3.0-or-later
//! Realistic test parts built with the kernel, and mesh checks.
#![allow(dead_code)]

use glam::{DVec2, DVec3};
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::curve::Curve;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_geom::surface::Surface;
use kangal_volmesh::VolumeMesh;

fn line(a: [f64; 2], b: [f64; 2]) -> Curve2 {
    Curve2::Line {
        a: DVec2::from(a),
        b: DVec2::from(b),
    }
}

pub fn polyline(pts: &[[f64; 2]]) -> Vec<Curve2> {
    (0..pts.len())
        .map(|i| line(pts[i], pts[(i + 1) % pts.len()]))
        .collect()
}

pub fn subtract(a: &Solid, b: &Solid) -> Solid {
    kangal_geom::boolean::subtract(a, b)
        .unwrap_or_else(|e| panic!("subtract: {e:?}"))
        .solid()
        .expect("subtract: empty result")
        .clone()
}

/// An L bracket: a base plate 60 long (x), 40 wide (y from -40 to 0), 8
/// thick (z), and a wall 8 thick (x from 0 to 8) up to z = 48. The inner
/// corner is filleted with radius 5; two vertical holes of radius 4 go
/// through the plate at x = 40, and one horizontal hole of radius 5 through
/// the wall at z = 32.
pub fn bracket() -> Solid {
    // Profile in the plane spanned by x (u) and z (v); its normal is -y.
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let curves = polyline(&[
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 8.0],
        [8.0, 8.0],
        [8.0, 48.0],
        [0.0, 48.0],
    ]);
    let (prism, _) =
        kangal_geom::prism::prism(&plane, &regions(&find_loops(&curves, 1e-9)), 0.0, 40.0);
    // The concave edge along y at x = 8, z = 8.
    let edge = prism
        .edges
        .iter()
        .position(|e| {
            let (a, b) = (prism.vertices[e.start], prism.vertices[e.end]);
            matches!(e.curve, Curve::Line(_))
                && [a, b]
                    .iter()
                    .all(|p| (p.x - 8.0).abs() < 1e-9 && (p.z - 8.0).abs() < 1e-9)
        })
        .expect("inner corner edge");
    let filleted = kangal_kernel::fillet::fillet(&prism, &[edge], 5.0)
        .unwrap_or_else(|e| panic!("fillet: {e:?}"))
        .solid;
    let mut s = filleted;
    for y in [-10.0, -30.0] {
        let f = Frame::new(DVec3::new(40.0, y, -1.0), DVec3::Z, DVec3::X).unwrap();
        let hole = kangal_geom::primitive::make_cylinder(&f, 4.0, 10.0).unwrap();
        s = subtract(&s, &hole);
    }
    let f = Frame::new(DVec3::new(-1.0, -20.0, 32.0), DVec3::X, DVec3::Y).unwrap();
    let hole = kangal_geom::primitive::make_cylinder(&f, 5.0, 10.0).unwrap();
    subtract(&s, &hole)
}

/// A shaft along x from 0 to 100: radius 12 up to x = 40, then radius 10,
/// with a round-bottomed groove of radius 2 centred at x = 70 on the
/// radius-10 part (a torus face), and a rectangular groove 3 wide, 1.5
/// deep at x = 20.
pub fn shaft() -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let mut c = vec![
        line([0.0, 0.0], [100.0, 0.0]),
        line([100.0, 0.0], [100.0, 10.0]),
        line([100.0, 10.0], [72.0, 10.0]),
        Curve2::Arc {
            center: DVec2::new(70.0, 10.0),
            start: DVec2::new(68.0, 10.0),
            end: DVec2::new(72.0, 10.0),
        },
        line([68.0, 10.0], [40.0, 10.0]),
        line([40.0, 10.0], [40.0, 12.0]),
        line([40.0, 12.0], [21.5, 12.0]),
        line([21.5, 12.0], [21.5, 10.5]),
        line([21.5, 10.5], [18.5, 10.5]),
        line([18.5, 10.5], [18.5, 12.0]),
        line([18.5, 12.0], [0.0, 12.0]),
        line([0.0, 12.0], [0.0, 0.0]),
    ];
    c.shrink_to_fit();
    let regs = regions(&find_loops(&c, 1e-9));
    let (s, _) = kangal_kernel::revolve::revolve(
        &plane,
        &regs,
        DVec2::ZERO,
        DVec2::X,
        std::f64::consts::TAU,
    )
    .unwrap_or_else(|e| panic!("revolve: {e:?}"));
    s
}

/// A box `[0, l] x [0, w] x [0, h]`.
pub fn block(l: f64, w: f64, h: f64) -> Solid {
    kangal_geom::primitive::make_box(&Frame::WORLD, l, w, h).unwrap()
}

/// The face of `s` whose surface passes through `p` with outward normal
/// along `n` (planes), or the cylinder of radius `r` through `p`.
pub fn plane_face(s: &Solid, p: [f64; 3], n: [f64; 3]) -> FaceId {
    let (p, n) = (DVec3::from(p), DVec3::from(n));
    (0..s.faces.len())
        .find(|&f| {
            let face = &s.faces[f];
            let uv = face.surface.project(p);
            matches!(face.surface, Surface::Plane(_))
                && face.normal(uv).dot(n) > 1.0 - 1e-9
                && face.surface.eval(uv).distance(p) < 1e-9
        })
        .unwrap_or_else(|| panic!("no face at {p} along {n}"))
}

/// The cylindrical faces of radius `r`.
pub fn cylinder_faces(s: &Solid, r: f64) -> Vec<FaceId> {
    (0..s.faces.len())
        .filter(
            |&f| matches!(&s.faces[f].surface, Surface::Cylinder(c) if (c.radius - r).abs() < 1e-9),
        )
        .collect()
}

/// Relative difference of `a` from `b`.
pub fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

/// Exact B-rep volume.
pub fn brep_volume(s: &Solid) -> f64 {
    kangal_geom::measure::solid_properties(s)
        .expect("measurable")
        .volume
}

/// Every element positive, the boundary closed, nodes of face sets on
/// their surface; returns the smallest corner-tet volume.
pub fn check_mesh(s: &Solid, vm: &VolumeMesh) -> f64 {
    let m = &vm.mesh;
    let blk = &m.blocks[0];
    let mut vmin = f64::INFINITY;
    for e in 0..blk.len() {
        let c = blk.element(e);
        let v = m.tet_volume([c[0], c[1], c[2], c[3]]);
        vmin = vmin.min(v);
    }
    assert!(vmin > 0.0, "an element is inverted or flat: {vmin:e}");
    // Boundary faces of the mesh are exactly the side-set faces.
    let boundary = m.boundary_faces(0).len();
    let sides: usize = m.side_sets.values().map(Vec::len).sum();
    assert_eq!(
        boundary, sides,
        "mesh boundary differs from the B-rep faces"
    );
    // Corner nodes on faces lie on the exact surface (mid nodes too, unless
    // pulled back to the chord to keep an element valid).
    let nn = blk.ty.node_count();
    let mut corner = vec![false; m.nodes.len()];
    for e in 0..blk.len() {
        for &n in &blk.conn[e * nn..e * nn + 4] {
            corner[n as usize] = true;
        }
    }
    for (f, face) in s.faces.iter().enumerate() {
        let name = format!("face:{f}");
        let Some(nodes) = m.node_sets.get(&name) else {
            panic!("face {f} has no nodes");
        };
        for &n in nodes.iter().filter(|&&n| corner[n as usize]) {
            let p = DVec3::from(m.nodes[n as usize]);
            let q = face.surface.eval(face.surface.project(p));
            assert!(
                q.distance(p) < 1e-6,
                "node {n} of face {f} is {:e} off its surface",
                q.distance(p)
            );
        }
    }
    vmin
}

pub fn report(name: &str, s: &Solid, vm: &VolumeMesh) {
    let st = &vm.stats;
    let v = kangal_volmesh::quality::volume(&vm.mesh);
    let vb = brep_volume(s);
    println!(
        "{name}: {} nodes, {} tets, {} boundary triangles; dihedral {:.2}..{:.2} deg, \
         {} below 10 deg, max radius-edge {:.2}, min Jacobian ratio {:.3}; \
         volume {v:.4} vs B-rep {vb:.4} (rel {:.2e}); seconds {:?}",
        st.nodes,
        st.tets,
        st.boundary_triangles,
        st.min_dihedral,
        st.max_dihedral,
        st.below_10_deg,
        st.max_radius_edge,
        st.min_jacobian_ratio,
        (v - vb).abs() / vb,
        st.seconds.map(|x| (x * 1000.0).round() / 1000.0),
    );
}
