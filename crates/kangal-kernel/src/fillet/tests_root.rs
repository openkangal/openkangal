// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dress-ups at the roots of a hub: bore arcs that end on keyway walls, and the
//! root loop of a blade on the hub cylinder. Every removed or added volume is
//! checked against an independent integration over the exact geometry.

use super::tests::{bx, close, cyl, fillets, solid_of, valid};
use super::*;
use crate::boolean::{subtract, unite};
use crate::brep::Face;
use crate::bspline::query::integrate;
use crate::chamfer::{chamfer, ChamferError, ChamferSpec, Chamfered};
use crate::check::check_solid_deep;
use crate::geom::Plane;
use crate::measure::solid_properties;
use crate::profile::{find_loops, regions, Curve2};
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use std::f64::consts::TAU;

pub(super) fn exact_volume(s: &Solid) -> f64 {
    solid_properties(s).expect("measurable").volume
}

/// Hub Ø60 x 40 along z with a Ø20 bore.
fn hub() -> Solid {
    let hub = cyl([0.0, 0.0, 0.0], 30.0, 40.0);
    let bore = cyl([0.0, 0.0, -1.0], 10.0, 42.0);
    solid_of(subtract(&hub, &bore))
}

/// The hub with a keyway 6 wide cut to 12.8 from the axis (along +x).
fn keyed_hub() -> Solid {
    let key = bx([0.0, -3.0, -1.0], [12.8, 6.0, 42.0]);
    solid_of(subtract(&hub(), &key))
}

/// The bore arcs of the keyed hub: they end on the keyway walls y = ±3,
/// planes that do not contain the bore axis.
fn bore_arcs(s: &Solid) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| matches!(s.edges[e].curve, Curve::Circle(c) if (c.radius - 10.0).abs() < 1e-9))
        .collect()
}

/// The volume taken off both bore ends when the section at radius ρ loses
/// height `h(ρ)` for ρ in [10, 10 + w], over the angle the keyway leaves.
fn bore_ends_removed(w: f64, h: &dyn Fn(f64) -> f64) -> f64 {
    let f = |rho: f64| h(rho) * (TAU - 2.0 * (3.0 / rho).asin()) * rho;
    2.0 * integrate(&f, 10.0, 10.0 + w, 1e-12)
}

/// Every property a chamfered solid must have.
fn chamfer_valid(r: &Chamfered) {
    let s = &r.solid;
    assert_eq!(check_solid(s), Ok(()));
    if let Err(d) = check_solid_deep(s) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(r.faces.len(), s.faces.len());
    assert!(s.is_closed());
    assert_watertight(&tessellate_with(s, 128));
}

#[test]
fn bore_arcs_ending_on_keyway_walls_are_filleted() {
    let s = keyed_hub();
    let arcs = bore_arcs(&s);
    assert_eq!(arcs.len(), 2);
    let before = exact_volume(&s);
    for r in [0.5, 1.5] {
        let f = fillet(&s, &arcs, r).expect("fillet");
        valid(&s, &f);
        let removed = before - exact_volume(&f.solid);
        let h = |rho: f64| {
            let d = 10.0 + r - rho;
            r - (r * r - d * d).max(0.0).sqrt()
        };
        close(removed, bore_ends_removed(r, &h), 1e-6);
    }
}

#[test]
fn bore_arcs_ending_on_keyway_walls_are_chamfered() {
    let s = keyed_hub();
    let arcs = bore_arcs(&s);
    let before = exact_volume(&s);
    for d in [0.5, 2.0] {
        let c = chamfer(&s, &arcs, &ChamferSpec::symmetric(d)).expect("chamfer");
        chamfer_valid(&c);
        let removed = before - exact_volume(&c.solid);
        close(removed, bore_ends_removed(d, &|rho| d - (rho - 10.0)), 1e-6);
    }
}

fn p2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// The hub with one blade: arcs R60 / R63 on planes x = const, the chord turned
/// `angle` degrees from the hub axis, padded from inside the hub out to x =
/// 100.
fn hub_with_blade(angle: f64) -> Solid {
    let a = angle.to_radians();
    let n = p2(a.cos(), -a.sin());
    let c = p2(0.0, 20.0) + n * 61.5;
    let th0 = (-n).y.atan2((-n).x);
    let half = (16.0f64 / 61.5).asin();
    let at = |r: f64, th: f64| c + p2(th.cos(), th.sin()) * r;
    let (t0, t1) = (th0 - half, th0 + half);
    let curves = vec![
        Curve2::Arc {
            center: c,
            start: at(63.0, t0),
            end: at(63.0, t1),
        },
        Curve2::Line {
            a: at(63.0, t1),
            b: at(60.0, t1),
        },
        Curve2::Arc {
            center: c,
            start: at(60.0, t0),
            end: at(60.0, t1),
        },
        Curve2::Line {
            a: at(60.0, t0),
            b: at(63.0, t0),
        },
    ];
    let regs = regions(&find_loops(&curves, 1e-9));
    assert_eq!(regs.len(), 1);
    let plane = Plane {
        origin: DVec3::new(20.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let (blade, _) = crate::prism::prism(&plane, &regs, 0.0, 80.0);
    solid_of(unite(&hub(), &blade))
}

/// The root edges of the blade: on the hub cylinder, outside x = 25.
fn root_edges(s: &Solid) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| {
            let ed = &s.edges[e];
            !ed.seam
                && (0..=8).all(|k| {
                    let p = ed.eval(ed.t0 + (ed.t1 - ed.t0) * k as f64 / 8.0);
                    (p.x.hypot(p.y) - 30.0).abs() < 1e-6 && p.x > 25.0
                })
        })
        .collect()
}

/// The volume the rolling ball adds along `e` (between its faces `a` and
/// `b`) for edge parameters `[ta, tb]`: the section in the plane normal to
/// the edge (the ball's arc and the two face curves from the edge to the
/// contacts) swept along the edge, `dV = A·(q'·t − (g − q)·t')` with `g`
/// the section's centre of area. Simpson in the edge parameter.
pub(super) fn ball_volume(
    s: &Solid,
    e: EdgeId,
    a: FaceId,
    b: FaceId,
    r: f64,
    ta: f64,
    tb: f64,
) -> f64 {
    let (fa, fb) = (&s.faces[a], &s.faces[b]);
    let edge = &s.edges[e];
    let frame = |t: f64| {
        let q = edge.eval(t);
        let d = edge.curve.d1(t);
        (q, d, d.normalize())
    };
    // Area and centre of area of the section at `t`.
    let section = |t: f64| -> (f64, DVec3) {
        let (q, _, tan) = frame(t);
        let sec = super::general::ball(fa, fb, q, tan, r, false).expect("a ball section");
        let in_plane = |f: &Face, x: DVec3| {
            let mut x = x;
            for _ in 0..50 {
                let (p, n) = super::general::foot(f, x);
                let n = n - tan * n.dot(tan);
                x -= n * ((x - p).dot(n) / n.length_squared());
            }
            x
        };
        let mut poly = vec![q];
        for k in 1..64 {
            poly.push(in_plane(fa, q.lerp(sec.pts[0], k as f64 / 64.0)));
        }
        for k in 0..=64 {
            let v = k as f64 / 64.0;
            let bs = [(1.0 - v) * (1.0 - v), 2.0 * v * (1.0 - v) * sec.w, v * v];
            poly.push(
                (sec.pts[0] * bs[0] + sec.pts[1] * bs[1] + sec.pts[2] * bs[2])
                    / (bs[0] + bs[1] + bs[2]),
            );
        }
        for k in 1..64 {
            poly.push(in_plane(fb, sec.pts[2].lerp(q, k as f64 / 64.0)));
        }
        // Area vector and centre of a planar polygon.
        let mut area = DVec3::ZERO;
        let mut moment = DVec3::ZERO;
        for i in 0..poly.len() {
            let (p0, p1) = (poly[i] - q, poly[(i + 1) % poly.len()] - q);
            let c = p0.cross(p1) / 2.0;
            area += c;
            moment += (p0 + p1) / 3.0 * c.dot(tan);
        }
        let a = area.dot(tan);
        (a.abs(), q + moment / a)
    };
    let n = 200;
    let h = (tb - ta) / n as f64;
    let rate = |t: f64| {
        let (q, d, tan) = frame(t);
        let dt = 1e-5 * (tb - ta);
        let tp = (frame(t + dt).2 - frame(t - dt).2) / (2.0 * dt);
        let (area, g) = section(t);
        area * (d.dot(tan) - (g - q).dot(tp))
    };
    let mut sum = rate(ta) + rate(tb);
    for i in 1..n {
        sum += rate(ta + h * i as f64) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    (sum * h / 3.0).abs()
}

/// Along every edge between the fillet face and an input face, except the
/// pieces of blade edges the fillet climbs, the two faces are tangent.
pub(super) fn assert_root_tangent(f: &Filleted, climbs: usize) {
    let s = &f.solid;
    let fillet = s.faces.len() - 1;
    let mut sharp = 0;
    for (e, edge) in s.edges.iter().enumerate() {
        let faces = s.edge_faces(e);
        if !faces.contains(&fillet) || edge.seam || faces.iter().all(|&x| x == fillet) {
            continue;
        }
        let other = *faces.iter().find(|&&x| x != fillet).unwrap();
        let worst = (1..8)
            .map(|k| {
                let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 8.0);
                let (_, n0) = super::general::foot(&s.faces[fillet], p);
                let (_, n1) = super::general::foot(&s.faces[other], p);
                n0.angle_between(n1)
            })
            .fold(0.0, f64::max);
        if worst > 1e-5 {
            sharp += 1;
            // A climb: a straight piece of a blade edge.
            let (a, b) = (edge.eval(edge.t0), edge.eval(edge.t1));
            let dir = (b - a).normalize();
            let m = edge.eval(0.5 * (edge.t0 + edge.t1)) - a;
            assert!((m - dir * m.dot(dir)).length() < 1e-7, "edge {e}: {worst}");
        }
    }
    assert_eq!(sharp, climbs);
}

/// The root of a blade (two arcs, two radial ends) on the hub cylinder is one
/// loop whose blade face changes at four convex corners. The fillet runs around
/// all of it; it is tangent to the hub and to the blade, and climbs each blade
/// edge between the contacts of its two faces. Volume: the exact ball volume
/// along the middle of the two long sides (everything else adds more) bounds it
/// from below; the rest, eight stretches of at most 2r by the largest section
/// plus the two short sides and the corners, from above.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn blade_root_loop_is_filleted_around_its_corners() {
    let s = hub_with_blade(25.0);
    let root = root_edges(&s);
    assert_eq!(root.len(), 6);
    let r = 1.5;
    let f = fillet(&s, &root, r).expect("fillet");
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
    // No sharp root edge is left: the hub meets only the fillet there.
    let fillet_face = sol.faces.len() - 1;
    let on_hub = root_edges(sol);
    assert!(!on_hub.is_empty());
    assert!(on_hub
        .iter()
        .all(|&e| sol.edge_faces(e).contains(&fillet_face)));

    let added = exact_volume(sol) - exact_volume(&s);
    let hub_face = s.edge_faces(root[0]).into_iter().find(|&x| matches!(s.faces[x].surface, Surface::Cylinder(c) if (c.radius - 30.0).abs() < 1e-9)).expect("the hub face");
    // The long sides: the arc faces of the blade (each root edge there is
    // split by the hub's seam).
    let mut lower = 0.0;
    let mut short = 0.0;
    let mut amax: f64 = 0.0;
    for &e in &root {
        let a = s
            .edge_faces(e)
            .into_iter()
            .find(|&x| x != hub_face)
            .unwrap();
        let edge = &s.edges[e];
        let len = edge.eval(edge.t0).distance(edge.eval(edge.t1));
        let at_corner = |v: VertexId| {
            (0..s.edges.len()).any(|g| {
                let x = &s.edges[g];
                (x.start == v || x.end == v) && !x.seam && !root.contains(&g)
            })
        };
        if len < 5.0 {
            short += ball_volume(&s, e, a, hub_face, r, edge.t0, edge.t1);
            continue;
        }
        let m = 2.0 * r / len * (edge.t1 - edge.t0);
        let ta = if at_corner(edge.start) {
            edge.t0 + m
        } else {
            edge.t0
        };
        let tb = if at_corner(edge.end) {
            edge.t1 - m
        } else {
            edge.t1
        };
        lower += ball_volume(&s, e, a, hub_face, r, ta, tb);
        // The largest section: the ball volume over a short stretch.
        let d = 1e-3 * (edge.t1 - edge.t0);
        for t in [ta, 0.5 * (ta + tb), tb - d] {
            let len = edge.eval(t).distance(edge.eval(t + d));
            amax = amax.max(ball_volume(&s, e, a, hub_face, r, t, t + d) / len);
        }
    }
    let corners = 4.0 * (2.0 * (2.0 * r) * amax * 1.5 + amax * r * std::f64::consts::PI);
    let upper = lower + 1.5 * short + corners;
    assert!(
        added > lower && added < upper,
        "{lower} < {added} < {upper}"
    );
}

/// A port boss R31 on the face of a 70 cube. A root fillet R4 reaches the four
/// side faces; the refusal names those, not the faces the fillet runs on. R3
/// fits (checked by `valid`).
#[test]
fn port_root_fillet_that_does_not_fit_names_the_faces_it_would_cut() {
    let cube = bx([-35.0, -35.0, -35.0], [70.0, 70.0, 70.0]);
    let s = solid_of(unite(&cube, &cyl([0.0, 0.0, 35.0], 31.0, 30.0)));
    let e = super::tests::circle(&s, [0.0, 0.0, 35.0], 31.0);
    let sides: Vec<FaceId> = (0..s.faces.len())
        .filter(|&f| match s.faces[f].surface {
            Surface::Plane(p) => p.normal().z.abs() < 1e-9,
            _ => false,
        })
        .collect();
    assert_eq!(sides.len(), 4);
    for r in [4.0, 5.0] {
        match fillet(&s, &[e], r) {
            Err(FilletError::DoesNotFit { faces }) => assert_eq!(faces, sides, "R{r}"),
            other => panic!("R{r}: {other:?}"),
        }
    }
    let f = fillet(&s, &[e], 3.0).expect("R3 fits");
    valid(&s, &f);
}

/// The blade root loop: one edge alone is refused, naming the loop; a
/// radius the loop cannot take names the faces of the edge it fails at; a
/// chamfer says it cannot go round the loop yet.
#[test]
fn blade_root_loop_refusals_say_why() {
    let s = hub_with_blade(25.0);
    let root = root_edges(&s);
    match fillet(&s, &root[..1], 1.5) {
        Err(FilletError::Unsupported { edge, what, .. }) => {
            assert_eq!(edge, root[0]);
            assert!(what.contains("select every edge of the loop"), "{what}");
        }
        other => panic!("{other:?}"),
    }
    match fillet(&s, &root, 6.0) {
        Err(FilletError::DoesNotFit { faces }) => {
            // The hub and the blade face of one root edge.
            let mut faces = faces;
            faces.sort_unstable();
            assert!(
                root.iter().any(|&e| {
                    let mut f = s.edge_faces(e);
                    f.sort_unstable();
                    f == faces
                }),
                "{faces:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    match chamfer(&s, &root, &ChamferSpec::symmetric(0.5)) {
        Err(ChamferError::Unsupported { what, .. }) => {
            assert!(what.contains("Edge Fillet can"), "{what}");
        }
        other => panic!("{other:?}"),
    }
}
