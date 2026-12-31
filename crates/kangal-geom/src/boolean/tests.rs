// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boolean tests (docs/design/booleans.md §10).

use super::*;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::tess::tessellate_with;
pub(crate) use crate::testing::{at, bx, cyl, valid};
use glam::DVec3;
use std::f64::consts::PI;

/// A cylinder along X (axis through `o`).
pub(crate) fn cyl_x(o: [f64; 3], r: f64, h: f64) -> Solid {
    let f = Frame::new(DVec3::from(o), DVec3::X, DVec3::Y).unwrap();
    make_cylinder(&f, r, h).unwrap()
}

/// A cylinder along Y.
pub(crate) fn cyl_y(o: [f64; 3], r: f64, h: f64) -> Solid {
    let f = Frame::new(DVec3::from(o), DVec3::Y, DVec3::Z).unwrap();
    make_cylinder(&f, r, h).unwrap()
}

pub(crate) fn volume(s: &Solid) -> f64 {
    tessellate_with(s, 512).volume()
}

/// Relative accuracy of the tessellated volume of curved results.
pub(crate) const CURVED: f64 = 1e-4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Expect {
    volume: f64,
    /// (V, E, F) when known.
    counts: Option<(usize, usize, usize)>,
    lumps: usize,
    voids: usize,
    tol: f64,
}

pub(crate) fn exp(volume: f64, lumps: usize) -> Expect {
    Expect {
        volume,
        counts: None,
        lumps,
        voids: 0,
        tol: 1e-9,
    }
}

impl Expect {
    pub(crate) fn counts(mut self, v: usize, e: usize, f: usize) -> Expect {
        self.counts = Some((v, e, f));
        self
    }
    pub(crate) fn voids(mut self, n: usize) -> Expect {
        self.voids = n;
        self
    }
    pub(crate) fn curved(mut self) -> Expect {
        self.tol = CURVED;
        self
    }
}

pub(crate) fn run(
    name: &str,
    op: Operation,
    a: &Solid,
    b: &Solid,
    e: Option<Expect>,
) -> Option<Solid> {
    let r = boolean(op, a, b).unwrap_or_else(|err| panic!("{name}: {err} ({err:?})"));
    let s = valid(&r, a, b);
    match (e, &s) {
        (None, None) => {}
        (None, Some(_)) => panic!("{name}: expected an empty result"),
        (Some(_), None) => panic!("{name}: unexpected empty result"),
        (Some(e), Some(s)) => {
            let v = volume(s);
            assert!(
                (v - e.volume).abs() <= e.tol * e.volume.abs().max(1.0),
                "{name}: volume {v}, expected {}",
                e.volume
            );
            if let Some((nv, ne, nf)) = e.counts {
                assert_eq!(
                    (s.vertices.len(), s.edges.len(), s.faces.len()),
                    (nv, ne, nf),
                    "{name}: V, E, F"
                );
            }
            assert_eq!(s.lumps.len(), e.lumps, "{name}: lumps");
            let voids: usize = s.lumps.iter().map(|l| l.shells.len() - 1).sum();
            assert_eq!(voids, e.voids, "{name}: voids");
        }
    }
    s
}

use Operation::{Intersect as I, Subtract as S, Unite as U};

#[test]
fn boxes_general_position() {
    let a = bx([0.0; 3], [2.0; 3]);
    let b = bx([1.0; 3], [2.0; 3]);
    run("u", U, &a, &b, Some(exp(15.0, 1).counts(20, 30, 12)));
    run("s", S, &a, &b, Some(exp(7.0, 1).counts(14, 21, 9)));
    run("i", I, &a, &b, Some(exp(1.0, 1).counts(8, 12, 6)));
    run("u'", U, &b, &a, Some(exp(15.0, 1).counts(20, 30, 12)));
    run("i'", I, &b, &a, Some(exp(1.0, 1).counts(8, 12, 6)));
}

#[test]
fn boxes_sharing_a_face() {
    let a = bx([0.0; 3], [1.0, 1.0, 1.0]);
    let b = bx([1.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    run("u", U, &a, &b, Some(exp(2.0, 1).counts(8, 12, 6)));
    run("s", S, &a, &b, Some(exp(1.0, 1).counts(8, 12, 6)));
    run("i", I, &a, &b, None);
}

#[test]
fn boxes_sharing_part_of_a_face() {
    let a = bx([0.0; 3], [1.0, 1.0, 1.0]);
    let b = bx([1.0, 0.5, 0.25], [1.0, 1.0, 0.5]);
    run("u", U, &a, &b, Some(exp(1.5, 1)));
    run("s", S, &a, &b, Some(exp(1.0, 1).counts(8, 12, 6)));
    run("i", I, &a, &b, None);
    // Flush on the top: the united top faces are one face.
    let c = bx([1.0, 0.25, 0.0], [1.0, 0.5, 1.0]);
    run("u flush", U, &a, &c, Some(exp(1.5, 1).counts(16, 24, 10)));
}

#[test]
fn boxes_corner_overlap_and_pocket() {
    let a = bx([0.0; 3], [4.0, 4.0, 2.0]);
    // A pocket from the top, flush with the top face.
    let b = bx([1.0, 1.0, 1.0], [2.0, 2.0, 1.0]);
    run("pocket", S, &a, &b, Some(exp(28.0, 1).counts(16, 24, 11)));
    run("pocket i", I, &a, &b, Some(exp(4.0, 1).counts(8, 12, 6)));
    run("pocket u", U, &a, &b, Some(exp(32.0, 1).counts(8, 12, 6)));
    // A through slot.
    let c = bx([1.0, -1.0, 1.0], [2.0, 6.0, 1.0]);
    run("slot", S, &a, &c, Some(exp(24.0, 1).counts(16, 24, 10)));
}

#[test]
fn boxes_inside_identical_disjoint() {
    let a = bx([0.0; 3], [3.0; 3]);
    let b = bx([1.0; 3], [1.0; 3]);
    run(
        "void",
        S,
        &a,
        &b,
        Some(exp(26.0, 1).voids(1).counts(16, 24, 12)),
    );
    run("outer", U, &a, &b, Some(exp(27.0, 1).counts(8, 12, 6)));
    run("inner", I, &a, &b, Some(exp(1.0, 1).counts(8, 12, 6)));
    run("b - a", S, &b, &a, None);
    run("same u", U, &a, &a, Some(exp(27.0, 1).counts(8, 12, 6)));
    run("same i", I, &a, &a, Some(exp(27.0, 1).counts(8, 12, 6)));
    run("same s", S, &a, &a, None);
    let c = bx([5.0; 3], [1.0; 3]);
    run("disjoint u", U, &a, &c, Some(exp(28.0, 2)));
    run("disjoint s", S, &a, &c, Some(exp(27.0, 1)));
    run("disjoint i", I, &a, &c, None);
}

#[test]
fn boxes_touching_at_an_edge_or_a_vertex() {
    let a = bx([0.0; 3], [1.0; 3]);
    let e = bx([1.0, 1.0, 0.0], [1.0; 3]);
    run("edge u", U, &a, &e, Some(exp(2.0, 2).counts(16, 24, 12)));
    run("edge s", S, &a, &e, Some(exp(1.0, 1)));
    run("edge i", I, &a, &e, None);
    let v = bx([1.0; 3], [1.0; 3]);
    run("vertex u", U, &a, &v, Some(exp(2.0, 2).counts(16, 24, 12)));
    run("vertex s", S, &a, &v, Some(exp(1.0, 1)));
    run("vertex i", I, &a, &v, None);
}

#[test]
fn plate_and_cylinders() {
    let plate = bx([-5.0, -5.0, 0.0], [10.0, 10.0, 2.0]);
    let r: f64 = 1.5;
    let disk = PI * r * r;
    let through = cyl([0.5, 0.3, -1.0], r, 4.0);
    run(
        "hole",
        S,
        &plate,
        &through,
        Some(exp(200.0 - 2.0 * disk, 1).curved()),
    );
    run(
        "core",
        I,
        &plate,
        &through,
        Some(exp(2.0 * disk, 1).curved()),
    );
    run(
        "hole u",
        U,
        &plate,
        &through,
        Some(exp(200.0 + 2.0 * disk, 1).curved()),
    );
    let blind = cyl([0.5, 0.3, 1.0], r, 4.0);
    run(
        "blind",
        S,
        &plate,
        &blind,
        Some(exp(200.0 - disk, 1).curved()),
    );
    let boss = cyl([0.5, 0.3, 2.0], r, 3.0);
    run(
        "boss",
        U,
        &plate,
        &boss,
        Some(exp(200.0 + 3.0 * disk, 1).curved()),
    );
    // A cylinder across an edge of the plate (partial overlap).
    let side = cyl([5.0, 0.0, -1.0], r, 4.0);
    run(
        "notch",
        S,
        &plate,
        &side,
        Some(exp(200.0 - disk, 1).curved()),
    );
    run("notch i", I, &plate, &side, Some(exp(disk, 1).curved()));
    // A horizontal cylinder through the plate thickness (lines and ellipses
    // are not needed: plane ∥ axis gives lines).
    let bar = cyl_x([-6.0, 0.0, 1.0], 0.5, 12.0);
    run(
        "tunnel",
        S,
        &plate,
        &bar,
        Some(exp(200.0 - PI * 0.25 * 10.0, 1).curved()),
    );
}

#[test]
fn crossing_cylinders_equal_radii() {
    let r = 1.0;
    let a = cyl_x([-3.0, 0.0, 0.0], r, 6.0);
    let b = cyl_y([0.0, -3.0, 0.0], r, 6.0);
    // Steinmetz solid: 16 r³ / 3.
    let steinmetz = 16.0 * r * r * r / 3.0;
    let va = PI * r * r * 6.0;
    run("i", I, &a, &b, Some(exp(steinmetz, 1).curved()));
    run("u", U, &a, &b, Some(exp(2.0 * va - steinmetz, 1).curved()));
    run("s", S, &a, &b, Some(exp(va - steinmetz, 2).curved()));
}

#[test]
fn sphere_and_box() {
    let r = 2.0;
    let sp = make_sphere(&at(0.1, 0.2, 0.3), r).unwrap();
    let vs = 4.0 / 3.0 * PI * r * r * r;
    // Cut off a cap: the plane z = 1.3 is 1.0 above the centre.
    let h = r - 1.0;
    let cap = PI * h * h * (3.0 * r - h) / 3.0;
    let top = bx([-5.0, -5.0, 1.3], [10.0, 10.0, 10.0]);
    run(
        "sphere - box",
        S,
        &sp,
        &top,
        Some(exp(vs - cap, 1).curved()),
    );
    run("sphere ∩ box", I, &sp, &top, Some(exp(cap, 1).curved()));
    run(
        "sphere ∪ box",
        U,
        &sp,
        &top,
        Some(exp(1000.0 + vs - cap, 1).curved()),
    );
    let small = bx([-0.4, -0.3, -0.2], [1.0, 1.0, 1.0]);
    run("box - sphere", S, &small, &sp, None);
    run(
        "sphere - inner box",
        S,
        &sp,
        &small,
        Some(exp(vs - 1.0, 1).voids(1).curved()),
    );
}

/// Area of the mesh triangles whose normal points against the face's outward
/// normal, relative to the whole mesh area (folds of the tessellation).
pub(crate) fn folded_area(s: &Solid, segments: usize) -> f64 {
    let samples = crate::uv::edge_samples(s, segments);
    let (mut bad, mut all) = (0.0, 0.0);
    for (f, tris) in crate::tess::face_triangles(s, &samples, segments)
        .into_iter()
        .enumerate()
    {
        let face = &s.faces[f];
        for &q in tris.expect("faces map to their parameter plane").iter() {
            let n = (q[1] - q[0]).cross(q[2] - q[0]);
            let c = (q[0] + q[1] + q[2]) / 3.0;
            let area = n.length() / 2.0;
            all += area;
            if n.dot(face.normal(face.surface.project(c))) < 0.0 {
                bad += area;
            }
        }
    }
    bad / all
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn pole_faces_with_a_notch_across_the_seam() {
    // The lens of two spheres of radii r, q at distance d: a sphere face whose
    // loop runs through both poles with a notch across the seam (at +X) is not
    // folded near the poles (booleans.md §11, fuzz seed 11 case 0).
    let lens = |r: f64, q: f64, d: f64| {
        PI * (r + q - d).powi(2)
            * (d * d + 2.0 * d * q - 3.0 * q * q + 2.0 * d * r - 3.0 * r * r + 6.0 * r * q)
            / (12.0 * d)
    };
    let check = |name: &str, s: &Solid, expected: f64| {
        for segments in [64, 128] {
            let folded = folded_area(s, segments);
            assert!(folded < 1e-6, "{name} at {segments}: folded {folded}");
            let v = tessellate_with(s, segments).volume();
            let bound = 4.0 * (1.0 - (PI / segments as f64).cos()) * expected;
            assert!(
                (v - expected).abs() <= bound,
                "{name} at {segments}: {v} vs {expected}"
            );
        }
    };
    // The configuration of the fuzz case in the sphere's frame: the notch
    // at 42° latitude just below the seam.
    for (r, c, q) in [
        (1.3704, DVec3::new(1.487, -0.122, 1.352), 0.78447),
        (1.0, DVec3::new(1.0, 0.0, 0.0), 0.5),
        (1.0, DVec3::new(0.6, -0.05, -0.75), 0.4),
    ] {
        let sp = make_sphere(&at(0.0, 0.0, 0.0), r).unwrap();
        let b = make_sphere(&at(c.x, c.y, c.z), q).unwrap();
        let vs = 4.0 / 3.0 * PI * r * r * r;
        let vl = lens(r, q, c.length());
        let s = run("a − b", S, &sp, &b, Some(exp(vs - vl, 1).curved())).unwrap();
        check("a − b", &s, vs - vl);
        let u = run(
            "a ∪ b",
            U,
            &sp,
            &b,
            Some(exp(vs + 4.0 / 3.0 * PI * q * q * q - vl, 1).curved()),
        )
        .unwrap();
        check("a ∪ b", &u, vs + 4.0 / 3.0 * PI * q * q * q - vl);
    }
    // A cap x > 0.8 cut off by a box.
    let sp = make_sphere(&at(0.0, 0.0, 0.0), 1.0).unwrap();
    let h = 0.2;
    let cap = PI * h * h * (3.0 - h) / 3.0;
    let c = bx([1.0 - h, -2.0, -2.0], [2.0, 4.0, 4.0]);
    let s = run(
        "cap",
        S,
        &sp,
        &c,
        Some(exp(4.0 / 3.0 * PI - cap, 1).curved()),
    )
    .unwrap();
    check("cap", &s, 4.0 / 3.0 * PI - cap);
}

#[test]
fn box_minus_sphere_corner() {
    let a = bx([0.0; 3], [4.0; 3]);
    let sp = make_sphere(&at(4.0, 4.0, 4.0), 1.0).unwrap();
    let eighth = 4.0 / 3.0 * PI / 8.0;
    run("corner", S, &a, &sp, Some(exp(64.0 - eighth, 1).curved()));
    run("corner i", I, &a, &sp, Some(exp(eighth, 1).curved()));
}

#[test]
fn cone_and_torus_cases() {
    // Truncated cone cut by a plane ⟂ axis.
    let k = make_cone(&at(0.0, 0.0, 0.0), 2.0, 1.0, 3.0).unwrap();
    let frustum = |r0: f64, r1: f64, h: f64| PI * h * (r0 * r0 + r0 * r1 + r1 * r1) / 3.0;
    let half = bx([-5.0, -5.0, 1.5], [10.0, 10.0, 10.0]);
    run(
        "cone - top",
        S,
        &k,
        &half,
        Some(exp(frustum(2.0, 1.5, 1.5), 1).curved()),
    );
    run(
        "cone ∩ top",
        I,
        &k,
        &half,
        Some(exp(frustum(1.5, 1.0, 1.5), 1).curved()),
    );
    // Torus cut in half by its equatorial plane.
    let (big, small) = (3.0, 1.0);
    let t = make_torus(&at(0.0, 0.0, 0.0), big, small).unwrap();
    let vt = 2.0 * PI * PI * big * small * small;
    let upper = bx([-5.0, -5.0, 0.0], [10.0, 10.0, 5.0]);
    run(
        "torus - upper",
        S,
        &t,
        &upper,
        Some(exp(vt / 2.0, 1).curved()),
    );
    run(
        "torus ∩ upper",
        I,
        &t,
        &upper,
        Some(exp(vt / 2.0, 1).curved()),
    );
    // A plane through the axis splits the torus into two pieces... and a
    // plane cutting the tube ⟂ the axis above the equator.
    let half_space = bx([0.0, -5.0, -5.0], [5.0, 10.0, 10.0]);
    run(
        "torus - x>0",
        S,
        &t,
        &half_space,
        Some(exp(vt / 2.0, 1).curved()),
    );
    let slab = bx([-5.0, -5.0, 0.5], [10.0, 10.0, 5.0]);
    // Volume of the torus above z = 0.5: segment of the tube's disc times
    // the path of its centroid (Pappus).
    let d: f64 = 0.5;
    let theta = 2.0 * (d / small).acos();
    let seg_area = 0.5 * small * small * (theta - theta.sin());
    run(
        "torus ∩ slab",
        I,
        &t,
        &slab,
        Some(exp(2.0 * PI * big * seg_area, 1).curved()),
    );
}

#[test]
fn chains_are_valid_inputs() {
    let a = bx([0.0; 3], [6.0, 4.0, 2.0]);
    let b = cyl([1.5, 2.0, -1.0], 1.0, 4.0);
    let c = bx([3.0, 1.0, 1.0], [2.0, 2.0, 2.0]);
    let d = cyl([4.0, 2.0, 1.0], 0.5, 2.0);
    let ab = run("a-b", S, &a, &b, Some(exp(48.0 - 2.0 * PI, 1).curved())).unwrap();
    let abc = run(
        "(a-b)-c",
        S,
        &ab,
        &c,
        Some(exp(48.0 - 2.0 * PI - 4.0, 1).curved()),
    )
    .unwrap();
    run(
        "((a-b)-c)∪d",
        U,
        &abc,
        &d,
        Some(exp(48.0 - 2.0 * PI - 4.0 + PI * 0.25 * 2.0, 1).curved()),
    );
}

/// A slab of thickness `t` centred on `c`, tilted by `theta` about X.
fn slab(c: DVec3, t: f64, theta: f64) -> Solid {
    let (s, co) = theta.sin_cos();
    let (y, z) = (DVec3::new(0.0, co, s), DVec3::new(0.0, -s, co));
    let f = Frame {
        origin: c - DVec3::X * 10.0 - y * 10.0 - z * (t / 2.0),
        x: DVec3::X,
        y,
        z,
    };
    make_box(&f, 20.0, 20.0, t).unwrap()
}

#[test]
fn oblique_planes_give_ellipses() {
    let c = cyl([0.0, 0.0, 0.0], 1.0, 6.0);
    let vc = PI * 6.0;
    for theta in [0.3, 0.7] {
        let sl = slab(DVec3::new(0.0, 0.0, 3.0), 1.0, theta);
        let inside = PI / theta.cos();
        run("cyl ∩ slab", I, &c, &sl, Some(exp(inside, 1).curved()));
        run("cyl − slab", S, &c, &sl, Some(exp(vc - inside, 2).curved()));
        let vs = 400.0;
        run("slab − cyl", S, &sl, &c, Some(exp(vs - inside, 1).curved()));
    }
    // An oblique cut of a truncated cone (ellipse): the parts add up.
    let k = make_cone(&at(0.0, 0.0, 0.0), 2.0, 1.0, 3.0).unwrap();
    let vk = PI * 3.0 * (4.0 + 2.0 + 1.0) / 3.0;
    let sl = slab(DVec3::new(0.0, 0.0, 1.5), 1.0, 0.4);
    let i = intersect(&k, &sl).unwrap();
    let s = subtract(&k, &sl).unwrap();
    let (vi, vs) = (
        volume(&valid(&i, &k, &sl).unwrap()),
        volume(&valid(&s, &k, &sl).unwrap()),
    );
    assert!((vi + vs - vk).abs() <= CURVED * vk, "{vi} + {vs} vs {vk}");
    assert_eq!(s.solid().unwrap().lumps.len(), 2);
}

#[test]
fn cone_through_its_apex_and_coaxial_cases() {
    let k = make_cone(&at(0.0, 0.0, 0.0), 2.0, 0.0, 3.0).unwrap();
    let vk = PI * 4.0 * 3.0 / 3.0;
    // The plane x = 0 contains the axis and the apex: two rays meeting at
    // the apex vertex.
    let half = bx([0.0, -5.0, -1.0], [5.0, 10.0, 5.0]);
    run("cone ∩ x>0", I, &k, &half, Some(exp(vk / 2.0, 1).curved()));
    run("cone − x>0", S, &k, &half, Some(exp(vk / 2.0, 1).curved()));
    // Sphere ∩ coaxial cylinder: circles of latitude.
    let sp = make_sphere(&at(0.0, 0.0, 0.0), 2.0).unwrap();
    let c = cyl([0.0, 0.0, -3.0], 1.0, 6.0);
    let both = 4.0 * PI * (8.0 - 3.0 * 3f64.sqrt()) / 3.0;
    run("sphere ∩ cyl", I, &sp, &c, Some(exp(both, 1).curved()));
    run(
        "sphere − cyl",
        S,
        &sp,
        &c,
        Some(exp(32.0 * PI / 3.0 - both, 1).curved()),
    );
    run(
        "cyl − sphere",
        S,
        &c,
        &sp,
        Some(exp(6.0 * PI - both, 2).curved()),
    );
}

#[test]
fn history_of_a_pocket() {
    let a = bx([0.0; 3], [4.0, 4.0, 2.0]);
    let b = bx([1.0, 1.0, 1.0], [2.0, 2.0, 1.0]);
    let BooleanResult::Solid { solid, history } = subtract(&a, &b).unwrap() else {
        panic!("empty");
    };
    // A's six faces survive (the top one with a hole), B's bottom and four
    // sides line the pocket, flipped; B's top (on A's top) is gone.
    let from_a: Vec<_> = history
        .faces
        .iter()
        .filter(|h| h.source.operand == Operand::A)
        .collect();
    let from_b: Vec<_> = history
        .faces
        .iter()
        .filter(|h| h.source.operand == Operand::B)
        .collect();
    assert_eq!((from_a.len(), from_b.len()), (6, 5));
    assert!(from_b.iter().all(|h| h.flipped && !h.split));
    assert!(from_a.iter().all(|h| !h.flipped));
    let top = a
        .faces
        .iter()
        .position(|f| f.plane().is_some_and(|p| p.normal().z > 0.5))
        .unwrap();
    let top_h = from_a.iter().find(|h| h.source.face == top).unwrap();
    assert!(top_h.split, "the top face was cut by the pocket outline");
    // Edges: A's 12 edges whole, the 4 pocket rim edges are B's top edges
    // (they lie in A's top face), B's 4 vertical and 4 bottom edges whole.
    let copied = history
        .edges
        .iter()
        .filter(|h| matches!(h, EdgeOrigin::Copied(_)))
        .count();
    assert_eq!(copied, solid.edges.len());
    // Unite of two boxes sharing a face: one box, merged faces name the
    // faces of A first.
    let c = bx([4.0, 0.0, 0.0], [2.0, 4.0, 2.0]);
    let BooleanResult::Solid { solid, history } = unite(&a, &c).unwrap() else {
        panic!("empty");
    };
    assert_eq!(solid.faces.len(), 6);
    let merged: Vec<_> = history
        .faces
        .iter()
        .filter(|h| !h.merged.is_empty())
        .collect();
    assert_eq!(merged.len(), 4);
    assert!(merged.iter().all(
        |h| h.source.operand == Operand::A && h.merged.iter().all(|m| m.operand == Operand::B)
    ));
    assert!(history
        .edges
        .iter()
        .any(|h| matches!(h, EdgeOrigin::Merged(v) if v.len() == 2)));
}

/// `point_in_solid` on a box with a through hole: inside the wall, in the
/// hole, outside the box.
#[test]
fn a_point_is_classified_against_a_drilled_box() {
    let drilled = subtract(
        &bx([0.0; 3], [20.0, 20.0, 10.0]),
        &cyl([10.0, 10.0, -1.0], 4.0, 12.0),
    )
    .unwrap()
    .solid()
    .unwrap()
    .clone();
    assert_eq!(
        point_in_solid(&drilled, DVec3::new(2.0, 2.0, 5.0)),
        Some(true)
    );
    assert_eq!(
        point_in_solid(&drilled, DVec3::new(10.0, 10.0, 5.0)),
        Some(false)
    );
    assert_eq!(
        point_in_solid(&drilled, DVec3::new(14.5, 10.0, 5.0)),
        Some(true)
    );
    assert_eq!(
        point_in_solid(&drilled, DVec3::new(13.5, 10.0, 5.0)),
        Some(false)
    );
    assert_eq!(
        point_in_solid(&drilled, DVec3::new(30.0, 2.0, 5.0)),
        Some(false)
    );
}

/// An Ø8 hole at r = 26 in the floor of an annular recess r 22..30 touches both
/// walls: its circle is tangent to both circles that bound the floor, so the
/// halves leaving a tangent node cannot be ordered by the angle of their first
/// chord. Blind to the floor, through it, and through the whole disc.
#[test]
fn a_hole_tangent_to_both_walls_of_a_recess() {
    let disc = cyl([0.0, 0.0, 0.0], 40.0, 20.0);
    let ring = subtract(
        &cyl([0.0, 0.0, 15.0], 30.0, 6.0),
        &cyl([0.0, 0.0, 14.0], 22.0, 8.0),
    )
    .unwrap()
    .solid()
    .unwrap()
    .clone();
    let body = subtract(&disc, &ring).unwrap().solid().unwrap().clone();
    let recess = PI * (30.0f64.powi(2) - 22.0f64.powi(2)) * 5.0;
    let base = PI * 1600.0 * 20.0 - recess;
    let hole = |depth: f64| PI * 16.0 * depth;
    for (name, z0, h, cut) in [
        ("blind to the floor", 5.0, 10.0, 10.0),
        ("blind through the floor", 5.0, 16.0, 10.0),
        ("through the disc", -1.0, 22.0, 15.0),
    ] {
        let tool = cyl([26.0, 0.0, z0], 4.0, h);
        run(
            name,
            S,
            &body,
            &tool,
            Some(exp(base - hole(cut), 1).curved()),
        );
    }
}

/// On the recess floor also a hole touching only the outer circle, one touching
/// only the inner one, and a slot whose straight side touches the inner circle.
#[test]
fn cuts_in_a_recess_floor_tangent_to_one_circle() {
    let disc = cyl([0.0, 0.0, 0.0], 40.0, 20.0);
    let ring = subtract(
        &cyl([0.0, 0.0, 15.0], 30.0, 6.0),
        &cyl([0.0, 0.0, 14.0], 22.0, 8.0),
    )
    .unwrap()
    .solid()
    .unwrap()
    .clone();
    let body = subtract(&disc, &ring).unwrap().solid().unwrap().clone();
    let base = PI * 1600.0 * 20.0 - PI * (900.0 - 484.0) * 5.0;
    for (name, x) in [("outer", 27.0), ("inner", 25.0)] {
        let tool = cyl([x, 0.0, 5.0], 3.0, 10.0);
        run(
            name,
            S,
            &body,
            &tool,
            Some(exp(base - PI * 9.0 * 10.0, 1).curved()),
        );
    }
    let slot = bx([22.0, -2.0, 10.0], [4.0, 4.0, 5.0]);
    run("slot", S, &body, &slot, Some(exp(base - 80.0, 1).curved()));
}

/// A hole inside a boss touching its wall along a line would leave a wall
/// of no thickness: the kernel refuses it (a non-manifold result), as a
/// failed feature with the reason, not a broken solid.
#[test]
fn a_hole_touching_a_boss_wall_from_inside_is_refused() {
    let plate = bx([-30.0, -30.0, 0.0], [60.0, 60.0, 10.0]);
    let boss = unite(&plate, &cyl([0.0, 0.0, 10.0], 10.0, 5.0))
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let tool = cyl([6.0, 0.0, 6.0], 4.0, 10.0);
    assert!(subtract(&boss, &tool).is_err());
}

/// A hole beside a bore, their walls touching along a segment inside the
/// material, would leave a wall of no thickness: refused like the boss case
/// above (booleans.md §15), not returned with faces meeting in their interiors.
#[test]
fn a_hole_whose_wall_touches_a_bore_along_a_line() {
    let plate = bx([-30.0, -30.0, 0.0], [60.0, 60.0, 10.0]);
    let bored = subtract(&plate, &cyl([0.0, 0.0, -1.0], 5.0, 12.0))
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let tool = cyl([8.0, 0.0, 4.0], 3.0, 6.0);
    assert!(matches!(
        subtract(&bored, &tool),
        Err(BooleanError::Touching { .. })
    ));
}

/// A shell whose volume is NaN is neither outer (`> 0`) nor void (`< 0`), and
/// an infinite one is no valid outer shell: both are errors.
#[test]
fn shell_volume_that_is_not_finite_is_an_error() {
    use super::assemble::shell_volumes_usable;
    assert!(shell_volumes_usable(&[1.0, -0.5]).is_ok());
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0] {
        assert!(
            matches!(
                shell_volumes_usable(&[1.0, bad]),
                Err(BooleanError::Assembly { .. })
            ),
            "{bad}"
        );
    }
}
