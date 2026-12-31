// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::check::check_solid;
use crate::geom::{Frame, Plane};
use crate::surface::Cylinder;
use std::f64::consts::TAU;

/// A mesh being built, with shared vertices.
#[derive(Default)]
struct Mesh {
    pos: Vec<DVec3>,
    tris: Vec<[u32; 3]>,
    regions: Vec<u32>,
    index: HashMap<[i64; 3], u32>,
}

impl Mesh {
    fn v(&mut self, p: DVec3) -> u32 {
        let k = (p * 1e7).round();
        let k = [k.x as i64, k.y as i64, k.z as i64];
        if let Some(&i) = self.index.get(&k) {
            return i;
        }
        self.pos.push(p);
        self.index.insert(k, self.pos.len() as u32 - 1);
        self.pos.len() as u32 - 1
    }

    fn tri(&mut self, a: DVec3, b: DVec3, c: DVec3, region: u32) {
        let t = [self.v(a), self.v(b), self.v(c)];
        self.tris.push(t);
        self.regions.push(region);
    }

    /// A grid of `n × n` quads over `o + u·U + v·V`, facing `U × V`.
    fn quad(&mut self, o: DVec3, u: DVec3, v: DVec3, n: usize, region: u32) {
        let p = |i: usize, j: usize| o + u * (i as f64 / n as f64) + v * (j as f64 / n as f64);
        for i in 0..n {
            for j in 0..n {
                self.tri(p(i, j), p(i + 1, j), p(i + 1, j + 1), region);
                self.tri(p(i, j), p(i + 1, j + 1), p(i, j + 1), region);
            }
        }
    }

    fn run(&self, surfaces: &[Option<Surface>], tolerance: f64, budget: usize) -> MeshSolid {
        let mesh = RegionMesh {
            positions: &self.pos,
            triangles: &self.tris,
            regions: &self.regions,
            surfaces,
        };
        let out = mesh_solid(
            &mesh,
            &MeshSolidSpec {
                tolerance,
                face_budget: budget,
            },
        )
        .expect("a solid");
        check_solid(&out.solid).expect("valid");
        assert_eq!(out.sources.len(), out.solid.faces.len());
        out
    }
}

fn plane(o: DVec3, x: DVec3, y: DVec3) -> Option<Surface> {
    Some(Surface::Plane(Plane { origin: o, x, y }))
}

/// A box `[0, a]×[0, b]×[0, c]`, every side its own region.
fn boxed(a: f64, b: f64, c: f64, n: usize) -> (Mesh, Vec<Option<Surface>>) {
    let mut m = Mesh::default();
    let (x, y, z) = (DVec3::X * a, DVec3::Y * b, DVec3::Z * c);
    m.quad(DVec3::ZERO, y, x, n, 0); // bottom, −z
    m.quad(z, x, y, n, 1); // top, +z
    m.quad(DVec3::ZERO, x, z, n, 2); // front, −y
    m.quad(y, z, x, n, 3); // back, +y
    m.quad(DVec3::ZERO, z, y, n, 4); // left, −x
    m.quad(x, y, z, n, 5); // right, +x
    let s = vec![
        plane(DVec3::ZERO, DVec3::X, DVec3::Y),
        plane(z, DVec3::X, DVec3::Y),
        plane(DVec3::ZERO, DVec3::X, DVec3::Z),
        plane(y, DVec3::X, DVec3::Z),
        plane(DVec3::ZERO, DVec3::Y, DVec3::Z),
        plane(x, DVec3::Y, DVec3::Z),
    ];
    (m, s)
}

/// A cylinder of radius `r`, height `h` about z: side region 0, caps 1, 2.
fn cylinder(r: f64, h: f64, segments: usize, rings: usize) -> (Mesh, Vec<Option<Surface>>) {
    let mut m = Mesh::default();
    let p = |i: usize, z: f64| {
        let a = TAU * (i % segments) as f64 / segments as f64;
        DVec3::new(r * a.cos(), r * a.sin(), z)
    };
    for i in 0..segments {
        for j in 0..rings {
            let (z0, z1) = (
                h * j as f64 / rings as f64,
                h * (j + 1) as f64 / rings as f64,
            );
            m.tri(p(i, z0), p(i + 1, z0), p(i + 1, z1), 0);
            m.tri(p(i, z0), p(i + 1, z1), p(i, z1), 0);
        }
        m.tri(DVec3::new(0.0, 0.0, h), p(i, h), p(i + 1, h), 1);
        m.tri(DVec3::ZERO, p(i + 1, 0.0), p(i, 0.0), 2);
    }
    let s = vec![
        Some(Surface::Cylinder(Cylinder {
            frame: Frame::WORLD,
            radius: r,
        })),
        plane(DVec3::new(0.0, 0.0, h), DVec3::X, DVec3::Y),
        plane(DVec3::ZERO, DVec3::X, DVec3::Y),
    ];
    (m, s)
}

/// A UV sphere of radius `r`, no regions.
fn sphere(r: f64, segments: usize, stacks: usize) -> Mesh {
    let mut m = Mesh::default();
    let p = |i: usize, j: usize| {
        let a = TAU * (i % segments) as f64 / segments as f64;
        let b = std::f64::consts::PI * j as f64 / stacks as f64;
        if j == 0 {
            return DVec3::new(0.0, 0.0, -r);
        }
        if j == stacks {
            return DVec3::new(0.0, 0.0, r);
        }
        DVec3::new(r * b.sin() * a.cos(), r * b.sin() * a.sin(), -r * b.cos())
    };
    for i in 0..segments {
        for j in 0..stacks {
            if j > 0 {
                m.tri(p(i, j), p(i + 1, j), p(i + 1, j + 1), NO_REGION);
            }
            if j + 1 < stacks {
                m.tri(p(i, j), p(i + 1, j + 1), p(i, j + 1), NO_REGION);
            }
        }
    }
    m
}

#[test]
fn a_box_mesh_becomes_six_exact_planes() {
    let (m, s) = boxed(30.0, 20.0, 10.0, 4);
    let out = m.run(&s, 0.1, 1000);
    assert_eq!(out.report.exact_faces, 6);
    assert_eq!(out.report.planar_faces, 0);
    assert_eq!(out.solid.faces.len(), 6);
    assert_eq!(out.solid.edges.len(), 12);
    assert_eq!(out.solid.vertices.len(), 8);
    let mut regions: Vec<u32> = out
        .sources
        .iter()
        .map(|s| match s {
            FaceSource::Exact { region, .. } => *region,
            FaceSource::Facet(_) => panic!("no facets"),
        })
        .collect();
    regions.sort_unstable();
    assert_eq!(regions, vec![0, 1, 2, 3, 4, 5]);
    assert!(out.report.budget_held);
    assert!(out.report.deviation <= 1e-9);
}

#[test]
fn a_cylinder_mesh_keeps_its_exact_cylinder_with_a_seam() {
    let (m, s) = cylinder(5.0, 12.0, 48, 3);
    let out = m.run(&s, 0.05, 1000);
    assert_eq!(out.report.exact_faces, 3, "{:?}", out.report);
    assert_eq!(out.report.planar_faces, 0);
    let side = out
        .solid
        .faces
        .iter()
        .find_map(|f| match &f.surface {
            Surface::Cylinder(c) => Some((c, f)),
            _ => None,
        })
        .expect("a cylinder face");
    assert!((side.0.radius - 5.0).abs() < 1e-12);
    assert!(side.0.frame.z.dot(DVec3::Z).abs() > 1.0 - 1e-12);
    assert!(side.1.loops[0].iter().any(|c| out.solid.edges[c.edge].seam));
    // The rims are circles of radius 5.
    let circles = out
        .solid
        .edges
        .iter()
        .filter(
            |e| matches!(&e.curve, crate::curve::Curve::Circle(c) if (c.radius - 5.0).abs() < 1e-9),
        )
        .count();
    assert!(circles >= 2, "{circles} circle edges");
}

#[test]
fn a_wrong_surface_is_faceted_and_the_rest_kept() {
    let (m, mut s) = boxed(30.0, 20.0, 10.0, 3);
    // The top's surface is 1 above the mesh: its triangles are faceted.
    s[1] = plane(DVec3::new(0.0, 0.0, 11.0), DVec3::X, DVec3::Y);
    let out = m.run(&s, 0.1, 1000);
    assert_eq!(out.report.exact_faces, 5);
    assert_eq!(out.report.planar_faces, 1, "coplanar facets merge");
    assert_eq!(out.report.faceted_regions, vec![1]);
}

#[test]
fn a_faceted_sphere_is_reduced_to_the_budget_within_the_tolerance() {
    let m = sphere(10.0, 64, 32);
    let tri_count = m.tris.len();
    let loose = m.run(&[], 0.5, 400);
    assert!(
        loose.solid.faces.len() <= 400,
        "{}",
        loose.solid.faces.len()
    );
    assert!(loose.report.budget_held);
    assert!(loose.report.deviation <= 0.5, "{}", loose.report.deviation);
    assert!(loose.solid.faces.len() < tri_count);
    // A budget the tolerance cannot meet: reduced only as far as it allows.
    let tight = m.run(&[], 0.01, 50);
    assert!(!tight.report.budget_held);
    assert!(tight.solid.faces.len() > 50);
    assert!(
        tight.report.deviation <= 0.01 + 1e-9,
        "{}",
        tight.report.deviation
    );
}

/// A void of four triangles that is flatter than the tolerance: with one more
/// collapse it would be two triangles on one another, which is no solid.
#[test]
fn a_small_void_stays_a_void_under_a_small_budget() {
    let (mut m, _) = boxed(10.0, 10.0, 10.0, 1);
    let at = |x: f64, y: f64, z: f64| DVec3::new(5.0 + x, 5.0 + y, 5.0 + z);
    let (a, b) = (at(0.0, 0.0, 0.0), at(1.0, 0.0, 0.0));
    let (c, d) = (at(0.5, 1.0, 0.0), at(0.5, 1.0, 0.3));
    for [p, q, r] in [[a, b, c], [a, d, b], [a, c, d], [b, d, c]] {
        m.tri(p, q, r, NO_REGION);
    }
    let out = m.run(&[], 0.4, 14);
    assert_eq!(out.report.attempts, 1);
    assert_eq!(out.solid.faces.len(), 6 + 4);
    assert_eq!(out.solid.lumps[0].shells.len(), 2);
}

#[test]
fn a_box_with_a_cylindrical_bore_mixes_exact_and_faceted() {
    // A cylinder whose side is exact and whose caps are free: the caps are
    // faceted, their facets meeting the cylinder along exact curves.
    let (m, mut s) = cylinder(4.0, 6.0, 40, 2);
    s[1] = None;
    s[2] = None;
    let out = m.run(&s, 0.05, 1000);
    assert_eq!(out.report.exact_faces, 1);
    assert_eq!(out.report.planar_faces, 2, "each cap merges into one plane");
}

/// The same mesh gives the same solid to the last bit and number, however
/// often it is converted.
#[test]
fn a_mesh_gives_the_same_solid_every_time() {
    let (tube, surfaces) = cylinder(5.0, 8.0, 24, 3);
    let ball = sphere(10.0, 24, 12);
    let run = || {
        let exact = tube.run(&surfaces, 0.05, 1000);
        let reduced = ball.run(&[], 0.5, 100);
        format!("{:?} {:?}", exact.solid, reduced.solid)
    };
    let first = run();
    for _ in 0..5 {
        assert!(run() == first, "another numbering or shape");
    }
}

#[test]
fn an_open_mesh_is_refused() {
    let (mut m, s) = boxed(1.0, 1.0, 1.0, 1);
    m.tris.pop();
    m.regions.pop();
    let mesh = RegionMesh {
        positions: &m.pos,
        triangles: &m.tris,
        regions: &m.regions,
        surfaces: &s,
    };
    let spec = MeshSolidSpec {
        tolerance: 0.1,
        face_budget: 10,
    };
    assert!(matches!(
        mesh_solid(&mesh, &spec),
        Err(MeshSolidError::NotClosed { .. })
    ));
    let bad = MeshSolidSpec {
        tolerance: 0.0,
        face_budget: 10,
    };
    assert_eq!(
        mesh_solid(&mesh, &bad).unwrap_err(),
        MeshSolidError::BadValue("tolerance")
    );
}

/// The working mesh of a box with a triangle gone, as noise removal or a
/// collapse could leave one: where the hole touches the border of a face the
/// build says so. (`mesh_solid` checks its input, so the hole is made behind
/// that check.)
#[test]
fn a_mesh_with_a_hole_is_not_built_and_does_not_panic() {
    let (m, surfaces) = boxed(30.0, 20.0, 10.0, 3);
    let mut refused = 0;
    for gone in 0..m.tris.len() {
        let mut tris = m.tris.clone();
        let mut regions = m.regions.clone();
        tris.remove(gone);
        regions.remove(gone);
        for facets in [false, true] {
            let free = vec![facets; tris.len()];
            let mut w = Work::new(&m.pos, &tris, &regions, &surfaces, &free, 1e-3);
            w.find_pieces();
            refused += usize::from(build::build(&w).is_err());
        }
    }
    assert!(refused > m.tris.len(), "{refused}");
}
