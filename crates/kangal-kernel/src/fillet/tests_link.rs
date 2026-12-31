// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dress-ups where the web of a link meets a cylindrical boss whose axis
//! crosses the web: the root loop on the boss (two lines on the web's top and
//! bottom, two arcs on its sides, convex corners between) and the convex flange
//! edges that end on the boss.

use super::tests::{bx, close, fillets, solid_of, valid, volume, CURVED};
use super::tests_root::{assert_root_tangent, ball_volume, exact_volume};
use super::*;
use crate::boolean::unite;
use crate::check::check_solid_deep;
use crate::geom::Frame;
use crate::primitive::make_cylinder;
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use std::f64::consts::FRAC_PI_2;

/// Boss centre on the x axis.
const XB: f64 = 100.0;

/// Boss 2 of the link: a Ø50 cylinder 44 long, centred on (XB, 0, 0), its
/// axis in the yz plane turned `angle` degrees about x from z (90: along
/// y); its seam on the side `seam` (a unit vector ⟂ the axis). The web
/// 30 x 40 (y ±15, z ±20) runs from x = 0 into the boss.
fn link_end(angle: f64, seam: DVec3) -> Solid {
    link_end_long(angle, seam, 44.0)
}

/// [`link_end`] with a boss `len` long.
fn link_end_long(angle: f64, seam: DVec3, len: f64) -> Solid {
    let a = angle.to_radians();
    let z = DVec3::new(0.0, a.sin(), a.cos());
    let x = (seam - z * seam.dot(z)).normalize();
    let frame = Frame {
        origin: DVec3::new(XB, 0.0, 0.0) - z * (len / 2.0),
        x,
        y: z.cross(x),
        z,
    };
    let boss = make_cylinder(&frame, 25.0, len).unwrap();
    let web = bx([0.0, -15.0, -20.0], [XB, 30.0, 40.0]);
    solid_of(unite(&web, &boss))
}

/// The boss cylinder face.
fn boss_face(s: &Solid) -> FaceId {
    (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Cylinder(c) if (c.radius - 25.0).abs() < 1e-9))
        .expect("the boss face")
}

/// The root edges: between the boss cylinder and a web face.
fn root_edges(s: &Solid) -> Vec<EdgeId> {
    let b = boss_face(s);
    (0..s.edges.len())
        .filter(|&e| {
            let f = s.edge_faces(e);
            !s.edges[e].seam && f.contains(&b) && f.iter().any(|&g| g != b)
        })
        .filter(|&e| {
            let ed = &s.edges[e];
            (0..=8).all(|k| {
                let p = ed.eval(ed.t0 + (ed.t1 - ed.t0) * k as f64 / 8.0);
                p.y.abs() <= 15.0 + 1e-6 && p.z.abs() <= 20.0 + 1e-6
            })
        })
        .collect()
}

/// The four flange edges along x (web corners y = ±15, z = ±20).
fn flange_edges(s: &Solid) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| {
            let ed = &s.edges[e];
            let (p, q) = (s.vertices[ed.start], s.vertices[ed.end]);
            matches!(ed.curve, Curve::Line(_))
                && (p.y.abs() - 15.0).abs() < 1e-9
                && (p.z.abs() - 20.0).abs() < 1e-9
                && (q - p).normalize().x.abs() > 1.0 - 1e-12
        })
        .collect()
}

/// Simpson's rule with `n` (even) intervals.
fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let h = (b - a) / n as f64;
    let mut sum = f(a) + f(b);
    for i in 1..n {
        sum += f(a + h * i as f64) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    sum * h / 3.0
}

/// Fillets the root loop of `s` (`n` edges) R`r` and checks the result: valid
/// (deep check, closed, watertight), one fillet face tangent to the boss and
/// to the web except where it climbs the four corner edges, no sharp root
/// edge left, and the added volume between the exact ball volume along the
/// runs, each kept 2r clear of the corners, and that plus a corner bound
/// (eight stretches of at most 2r by the largest section, plus the turns).
/// The display mesh agrees with the exact volume. Returns the added volume.
fn root_loop_added(s: &Solid, n: usize, r: f64) -> f64 {
    let root = root_edges(s);
    assert_eq!(root.len(), n);
    let f = fillet(s, &root, r).expect("the root loop is filleted");
    let sol = &f.solid;
    assert_eq!(check_solid(sol), Ok(()));
    if let Err(d) = check_solid_deep(sol) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(f.faces.len(), sol.faces.len());
    assert!(sol.is_closed());
    assert_watertight(&tessellate_with(sol, 64));
    assert_eq!(fillets(&f), 1);
    assert_root_tangent(&f, 4);
    // No sharp root edge is left: the boss meets only the fillet and its
    // own end faces.
    let fillet_face = sol.faces.len() - 1;
    let b = boss_face(sol);
    let Surface::Cylinder(cy) = sol.faces[b].surface else {
        unreachable!("the boss face is a cylinder")
    };
    for e in (0..sol.edges.len()).filter(|&e| !sol.edges[e].seam) {
        let fs = sol.edge_faces(e);
        if let Some(&o) = fs.iter().find(|&&x| x != b).filter(|_| fs.contains(&b)) {
            let end = matches!(sol.faces[o].surface, Surface::Plane(p) if p.normal().dot(cy.frame.z).abs() > 1.0 - 1e-9);
            assert!(
                o == fillet_face || end,
                "edge {e} between the boss and face {o}"
            );
        }
    }

    let exact = exact_volume(sol);
    let add = exact - exact_volume(s);
    let b = boss_face(s);
    let mut lower = 0.0;
    let mut amax: f64 = 0.0;
    for &e in &root {
        let a = s.edge_faces(e).into_iter().find(|&x| x != b).unwrap();
        let edge = &s.edges[e];
        let len = edge.eval(edge.t0).distance(edge.eval(edge.t1));
        let at_corner = |v: VertexId| {
            (0..s.edges.len()).any(|g| {
                let x = &s.edges[g];
                (x.start == v || x.end == v) && !x.seam && !root.contains(&g)
            })
        };
        let m = 2.0 * r / len * (edge.t1 - edge.t0);
        let ta = edge.t0 + if at_corner(edge.start) { m } else { 0.0 };
        let tb = edge.t1 - if at_corner(edge.end) { m } else { 0.0 };
        lower += ball_volume(s, e, a, b, r, ta, tb);
        let d = 1e-3 * (edge.t1 - edge.t0);
        for t in [ta, 0.5 * (ta + tb), tb - d] {
            let l = edge.eval(t).distance(edge.eval(t + d));
            amax = amax.max(ball_volume(s, e, a, b, r, t, t + d) / l);
        }
    }
    let corners = 4.0 * (2.0 * (2.0 * r) * amax * 1.5 + amax * r * std::f64::consts::PI);
    assert!(
        add > lower && add < lower + corners,
        "{lower} < {add} < {}",
        lower + corners
    );
    close(volume(sol), exact, CURVED);
    add
}

/// The root loop of the web on boss 2, square to the web (lines on the web's
/// top and bottom, arcs on its sides, four convex corners where the web's edges
/// along x reach the boss) is filleted R3 all round, whichever side the boss's
/// seam lies on (the seam splits the side arcs: six edges, or four). The fillet
/// is tangent to the boss and to the web and climbs each corner edge; no sharp
/// root edge is left; the volume lies within the bounds of [`root_loop_added`].
/// Both seams give the same volume.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn root_loop_on_a_square_boss_is_filleted_around_its_corners() {
    let a = root_loop_added(&link_end(90.0, -DVec3::X), 6, 3.0);
    let b = root_loop_added(&link_end(90.0, DVec3::Z), 4, 3.0);
    close(a, b, 1e-6);
}

/// The boss at 75 deg, 60 long: at two corners the rolling ball's contact on
/// the corner edge runs back down it (the fillet would fold); those corners are
/// blended with sections held to a contact that keeps climbing
/// (`CornerMode::Hull`). The same checks and volume bounds as at 90 deg.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn root_loop_on_a_tilted_boss_is_filleted_around_its_corners() {
    let add = root_loop_added(&link_end_long(75.0, -DVec3::X, 60.0), 6, 3.0);
    assert!(add > 0.0);
}

/// A partial pick of the root loop is told to select every edge of it, at
/// any angle (a whole pick never is).
#[test]
fn partial_root_loop_pick_asks_for_the_whole_loop() {
    for s in [
        link_end_long(75.0, -DVec3::X, 60.0),
        link_end(90.0, -DVec3::X),
    ] {
        let root = root_edges(&s);
        match fillet(&s, &root[..2], 3.0) {
            Err(FilletError::Unsupported { what, .. }) => {
                assert!(what.contains("select every edge of the loop"), "{what}");
            }
            other => panic!("{other:?}"),
        }
    }
}

/// The volume a convex fillet R`r` removes along the flange edge at
/// (y, z) = (15 sy, 20 sz) from x = 0 to the boss of `angle`: the section
/// between the corner and the arc, each point taken from x = 0 to the boss
/// cylinder, `x = XB - sqrt(25² - d²)` with `d` its distance from the axis.
fn flange_removed(angle: f64, r: f64, sy: f64, sz: f64) -> f64 {
    let a = angle.to_radians();
    let axis = DVec3::new(0.0, a.sin(), a.cos());
    let depth = |y: f64, z: f64| {
        let p = DVec3::new(0.0, y, z);
        let d2 = p.length_squared() - p.dot(axis).powi(2);
        XB - (625.0 - d2).sqrt()
    };
    // The arc: u = r - r cos φ from the side face, h = r - r sin φ from
    // the top face at that u.
    simpson(
        |phi| {
            let u = r - r * phi.cos();
            let h = r - r * phi.sin();
            let inner = simpson(|v| depth(sy * (15.0 - u), sz * (20.0 - v)), 0.0, h, 200);
            inner * r * phi.sin()
        },
        0.0,
        FRAC_PI_2,
        200,
    )
}

/// The convex flange edges along x end on boss 2; their fillets run out on the
/// boss, trimmed by its cylinder (the run-out), at 90, 80 and 75 deg. The
/// removed volume is the exact integral of the fillet section from x = 0 to the
/// boss. At 90 deg the web's sides are square to the boss axis, so the run-out
/// curve touches the side's circle on the boss tangentially, which is no shared
/// piece of the two curves (see `curve_curve::numeric`).
#[test]
fn flange_edges_run_out_on_the_boss() {
    for (angle, r, len) in [
        (90.0, 2.0, 44.0),
        (90.0, 1.0, 44.0),
        (90.0, 0.5, 44.0),
        (80.0, 1.0, 44.0),
        (75.0, 1.0, 60.0),
    ] {
        let s = link_end_long(angle, -DVec3::X, len);
        let fl = flange_edges(&s);
        assert_eq!(fl.len(), 4);
        let f = fillet(&s, &fl, r).unwrap_or_else(|e| panic!("{angle} deg: {e:?}"));
        valid(&s, &f);
        assert_eq!(fillets(&f), 4);
        let removed = exact_volume(&s) - exact_volume(&f.solid);
        let expect: f64 = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .iter()
            .map(|&(sy, sz)| flange_removed(angle, r, sy, sz))
            .sum();
        // The exact measure of the trimmed faces agrees to about 1e-5.
        close(removed, expect, 1e-4);
    }
}

#[test]
fn root_loop_after_flange_fillets_is_refused_clearly() {
    // The flanges filleted first: the loop's faces meet smoothly at its
    // corners, so there is no corner line to pivot the ball about.
    let s = link_end(90.0, -DVec3::X);
    let s = fillet(&s, &flange_edges(&s), 1.0).unwrap().solid;
    let root = root_edges(&s);
    let err = fillet(&s, &root, 3.0).unwrap_err();
    assert!(
        format!("{err:?}").contains("meet smoothly at a corner"),
        "{err:?}"
    );
}
