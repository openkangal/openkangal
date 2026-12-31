// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circular edges on coaxial cones: the rim of a frustum, the foot of a drafted
//! boss, a cone meeting a cylinder. In a meridian plane every face is a
//! straight line, so the rolling ball's section is exact and the fillet face a
//! torus; the volumes are checked by Pappus on that section.

use super::tests::{
    bx, circle, close, corner_area, cyl, edge, fillets, solid_of, surfaces, valid, volume, CURVED,
};
use super::*;
use crate::boolean::unite;
use crate::geom::Frame;
use crate::primitive::make_cone;
use std::f64::consts::PI;

fn at(z: f64) -> Frame {
    Frame {
        origin: DVec3::new(0.0, 0.0, z),
        ..Frame::WORLD
    }
}

/// The volume swept about the z axis by the corner section at the edge
/// point `(rho, z)` whose faces run off along the meridian directions `a`
/// and `b` (`(d rho, d z)`), rounded by a ball of radius `r`: the area
/// between the two lines and the arc, by Pappus (the first moment of a
/// fine polygon about the axis).
pub(super) fn corner_ring(rho: f64, z: f64, a: (f64, f64), b: (f64, f64), r: f64) -> f64 {
    let p = DVec2::new(rho, z);
    let (a, b) = (DVec2::from(a).normalize(), DVec2::from(b).normalize());
    let half = a.angle_to(b).abs() / 2.0;
    let d = r / half.tan();
    let c = p + (a + b).normalize() * (r / half.sin());
    let (ta, tb) = (p + a * d, p + b * d);
    let (sa, sb) = ((ta - c).to_angle(), (tb - c).to_angle());
    // The arc on the side facing p.
    let mut sweep = sb - sa;
    while sweep > PI {
        sweep -= 2.0 * PI;
    }
    while sweep < -PI {
        sweep += 2.0 * PI;
    }
    let mut poly = vec![p, ta];
    let n = 4000;
    for k in 1..n {
        let t = sa + sweep * k as f64 / n as f64;
        poly.push(c + DVec2::from_angle(t) * r);
    }
    poly.push(tb);
    let mut mx = 0.0;
    for i in 0..poly.len() {
        let (u, v) = (poly[i], poly[(i + 1) % poly.len()]);
        let w = u.perp_dot(v);
        mx += (u.x + v.x) * w / 6.0;
    }
    2.0 * PI * mx.abs()
}

fn torus(r: &Filleted) -> crate::surface::Torus {
    let tor = surfaces(r, |f| matches!(f, FilletFace::Fillet { .. }));
    match tor[..] {
        [Surface::Torus(t)] => t,
        _ => panic!("not one torus: {tor:?}"),
    }
}

#[test]
fn the_rims_of_a_frustum_are_tori() {
    let (r0, r1, h, f) = (4.0, 2.0, 5.0, 0.5);
    let k = make_cone(&Frame::WORLD, r0, r1, h).unwrap();
    let v0 = volume(&k);
    // The top rim: the top plane runs to the axis, the cone down and out.
    let top = circle(&k, [0.0, 0.0, h], r1);
    let r = fillet(&k, &[top], f).unwrap();
    let cut_top = corner_ring(r1, h, (-1.0, 0.0), (r0 - r1, -h), f);
    close(valid(&k, &r), v0 - cut_top, CURVED);
    let t = torus(&r);
    assert!((t.minor - f).abs() < 1e-12);
    assert!((t.frame.origin.z - (h - f)).abs() < 1e-9);
    // The bottom rim (acute) too, at the same time.
    let bottom = circle(&k, [0.0, 0.0, 0.0], r0);
    let r = fillet(&k, &[top, bottom], f).unwrap();
    let cut_bottom = corner_ring(r0, 0.0, (-1.0, 0.0), (r1 - r0, h), f);
    close(valid(&k, &r), v0 - cut_top - cut_bottom, CURVED);
    assert_eq!(fillets(&r), 2);
}

#[test]
fn the_foot_of_a_drafted_boss_adds_a_torus() {
    // A conical boss on a plate: the foot is concave, the top convex.
    let (rb, rt, h, f) = (3.0, 1.5, 4.0, 0.8);
    let s = solid_of(unite(
        &bx([-10.0, -10.0, 0.0], [20.0, 20.0, 2.0]),
        &make_cone(&at(2.0), rb, rt, h).unwrap(),
    ));
    let v0 = volume(&s);
    let foot = circle(&s, [0.0, 0.0, 2.0], rb);
    let r = fillet(&s, &[foot], f).unwrap();
    let add = corner_ring(rb, 2.0, (1.0, 0.0), (rt - rb, h), f);
    close(valid(&s, &r), v0 + add, CURVED);
    let top = circle(&s, [0.0, 0.0, 2.0 + h], rt);
    let r = fillet(&s, &[foot, top], f).unwrap();
    let cut = corner_ring(rt, 2.0 + h, (-1.0, 0.0), (rb - rt, -h), f);
    close(valid(&s, &r), v0 + add - cut, CURVED);
}

#[test]
fn a_cone_meeting_a_cylinder() {
    let f = 0.6;
    // Convex: a cylinder with a conical tip.
    let s = solid_of(unite(
        &cyl([0.0; 3], 3.0, 4.0),
        &make_cone(&at(4.0), 3.0, 1.0, 4.0).unwrap(),
    ));
    let v0 = volume(&s);
    let e = circle(&s, [0.0, 0.0, 4.0], 3.0);
    let r = fillet(&s, &[e], f).unwrap();
    let cut = corner_ring(3.0, 4.0, (0.0, -1.0), (-2.0, 4.0), f);
    close(valid(&s, &r), v0 - cut, CURVED);
    torus(&r);
    // Concave: a pin standing in a funnel.
    let s = solid_of(unite(
        &make_cone(&Frame::WORLD, 5.0, 2.0, 3.0).unwrap(),
        &cyl([0.0, 0.0, 3.0], 2.0, 4.0),
    ));
    let v0 = volume(&s);
    let e = circle(&s, [0.0, 0.0, 3.0], 2.0);
    let r = fillet(&s, &[e], f).unwrap();
    let add = corner_ring(2.0, 3.0, (0.0, 1.0), (3.0, -3.0), f);
    close(valid(&s, &r), v0 + add, CURVED);
}

/// A pad of two circles (R22 and R14, 180 apart) joined by their outer
/// tangents, its sides drafted 3 deg about the bottom: the planes and cones
/// meet tangentially along generators. At a joint the generator grazes the
/// round and the round's joint grazes the side; rounding the top rim leaves no
/// stub edge there.
#[test]
fn a_drafted_hull_rim_leaves_no_stub_at_the_tangent_joints() {
    use super::tests::{arc, pad, seg};
    use crate::draft::{draft, DraftSpec};
    let (r1, r2, cc): (f64, f64, f64) = (22.0, 14.0, 180.0);
    let s = (r1 - r2) / cc;
    let c = (1.0 - s * s).sqrt();
    let base = pad(
        &[
            seg((r1 * s, -r1 * c), (cc + r2 * s, -r2 * c)),
            arc((cc, 0.0), (cc + r2 * s, -r2 * c), (cc + r2 * s, r2 * c)),
            seg((cc + r2 * s, r2 * c), (r1 * s, r1 * c)),
            arc((0.0, 0.0), (r1 * s, r1 * c), (r1 * s, -r1 * c)),
        ],
        16.0,
    );
    let sides: Vec<FaceId> = (0..base.faces.len())
        .filter(|&f| {
            base.faces[f]
                .plane()
                .is_none_or(|p| p.normal().z.abs() < 0.5)
        })
        .collect();
    let level = crate::geom::Plane::XY;
    let drafted = draft(&base, &DraftSpec::new(sides, 3f64.to_radians(), level))
        .unwrap()
        .solid;
    let top: Vec<EdgeId> = (0..drafted.edges.len())
        .filter(|&e| {
            let ed = &drafted.edges[e];
            [ed.t0, ed.t1]
                .iter()
                .all(|&t| (ed.eval(t).z - 16.0).abs() < 1e-9)
        })
        .collect();
    assert_eq!(top.len(), 4);
    for radius in [3.2, 4.0, 5.0] {
        let r = fillet(&drafted, &top, radius).unwrap();
        valid(&drafted, &r);
        let shortest = r
            .solid
            .edges
            .iter()
            .map(|e| {
                (0..16)
                    .map(|k| {
                        let t = |k: usize| e.t0 + (e.t1 - e.t0) * k as f64 / 16.0;
                        e.eval(t(k)).distance(e.eval(t(k + 1)))
                    })
                    .sum::<f64>()
            })
            .fold(f64::MAX, f64::min);
        assert!(shortest > 1e-3, "R{radius}: an edge {shortest:e} long");
        // Four fillet faces, the four sides, the top and the bottom.
        assert_eq!(r.solid.faces.len(), 10, "R{radius}");
    }
}

/// The outside of a thin neck on a shoulder (a flask of 2.4 mm steel): the
/// fillet only adds material outside, so the bore behind the wall must not
/// limit its radius.
#[test]
fn the_neck_of_a_thin_flask_takes_a_radius_larger_than_its_wall() {
    let (wall, bore, top) = (21.0, 18.6, 31.0);
    // Outside: a shoulder narrowing from 37 to 21, then the neck.
    let outside = solid_of(unite(
        &make_cone(&Frame::WORLD, 37.0, wall, top).unwrap(),
        &cyl([0.0, 0.0, top], wall, 20.0),
    ));
    let s = solid_of(crate::boolean::subtract(
        &outside,
        &cyl([0.0, 0.0, -5.0], bore, 61.0),
    ));
    let v0 = volume(&s);
    let foot = circle(&s, [0.0, 0.0, top], wall);
    for r in [3.0, 8.0, 20.0] {
        let f = fillet(&s, &[foot], r).unwrap_or_else(|e| panic!("radius {r}: {e}"));
        let add = corner_ring(wall, top, (37.0 - wall, -top), (0.0, 1.0), r);
        close(valid(&s, &f), v0 + add, CURVED);
        torus(&f);
    }
}

/// A slot narrower than the fillet's tool: rounding the edge of one side
/// must leave the other side alone.
#[test]
fn an_edge_beside_a_narrow_slot_takes_a_radius_larger_than_the_slot() {
    let s = solid_of(crate::boolean::subtract(
        &bx([0.0; 3], [40.0, 20.0, 20.0]),
        &bx([19.0, -1.0, -1.0], [2.0, 22.0, 17.0]),
    ));
    let v0 = volume(&s);
    let e = edge(&s, [19.0, 0.0, 0.0], [19.0, 20.0, 0.0]);
    let f = fillet(&s, &[e], 8.0).unwrap();
    close(valid(&s, &f), v0 - corner_area(8.0) * 20.0, CURVED);
}
