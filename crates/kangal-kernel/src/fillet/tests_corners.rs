// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets that end at concave corners, at corners cut by earlier fillets
//! and on a neighbouring boss (docs/design/fillet-corners.md §6).

use super::tests::*;
use super::*;
use crate::boolean::{subtract, unite};
use std::f64::consts::PI;

/// The part of the corner cell `[0, r]³` outside the ball: a vertex blend.
fn blend(r: f64) -> f64 {
    r * r * r * (1.0 - PI / 6.0)
}

/// The overlap of two perpendicular edge tools at a mitre (fillet.md §6).
fn mitre(r: f64) -> f64 {
    r * r * r * (5.0 / 3.0 - PI / 2.0)
}

/// An open box: block `40 × 30 × 20`, cavity `[5, 35] × [5, 25] × [5, 20]`
/// open at the top.
fn open_box() -> Solid {
    solid_of(subtract(
        &bx([0.0; 3], [40.0, 30.0, 20.0]),
        &bx([5.0, 5.0, 5.0], [30.0, 20.0, 20.0]),
    ))
}

const FLOOR: [[f64; 2]; 4] = [[5.0, 5.0], [35.0, 5.0], [35.0, 25.0], [5.0, 25.0]];

fn floor_edges(s: &Solid) -> Vec<EdgeId> {
    (0..4)
        .map(|k| {
            let (a, b) = (FLOOR[k], FLOOR[(k + 1) % 4]);
            edge(s, [a[0], a[1], 5.0], [b[0], b[1], 5.0])
        })
        .collect()
}

/// The vertical inner edges of the cavity, found by their top ends (their
/// lower ends move when the floor was filleted first).
fn vertical_edges(s: &Solid) -> Vec<EdgeId> {
    FLOOR
        .iter()
        .map(|c| {
            let top = v3([c[0], c[1], 20.0]);
            (0..s.edges.len())
                .find(|&e| {
                    let ed = &s.edges[e];
                    let (p, q) = (s.vertices[ed.start], s.vertices[ed.end]);
                    let vertical = (p - q).cross(DVec3::Z).length() < 1e-9;
                    vertical && ((p - top).length() < 1e-9 || (q - top).length() < 1e-9)
                })
                .expect("a vertical inner edge")
        })
        .collect()
}

/// The cavity's added material with all eight inner edges filleted at
/// radius `f`: the corner section along every edge minus `f` at each end in
/// a vertex blend, and four blends.
fn cavity_added(f: f64) -> f64 {
    let floor = 2.0 * (30.0 - 2.0 * f) + 2.0 * (20.0 - 2.0 * f);
    let vertical = 4.0 * (15.0 - f);
    corner_area(f) * (floor + vertical) + 4.0 * blend(f)
}

#[test]
fn all_inner_edges_of_an_open_box_at_once() {
    let s = open_box();
    let v0 = volume(&s);
    let f = 2.0;
    let mut edges = floor_edges(&s);
    edges.extend(vertical_edges(&s));
    let r = fillet(&s, &edges, f).unwrap();
    close(valid(&s, &r), v0 + cavity_added(f), CURVED);
    assert_eq!(fillets(&r), 8);
    assert_eq!(corners(&r), 4);
    assert_eq!(r.solid.faces.len(), s.faces.len() + 12);
}

#[test]
fn corner_blends_in_walls_thinner_than_twice_the_radius() {
    // Walls and floor 5 thick, radius 3: the corner cell must stay in the
    // material and not reach through the wall.
    let s = open_box();
    let v0 = volume(&s);
    let f = 3.0;
    let mut edges = floor_edges(&s);
    edges.extend(vertical_edges(&s));
    let r = fillet(&s, &edges, f).unwrap();
    close(valid(&s, &r), v0 + cavity_added(f), CURVED);
    assert_eq!(corners(&r), 4);
    // Floor first, then the walls: the same body.
    let floor = fillet(&s, &floor_edges(&s), f).unwrap();
    let s1 = floor.solid;
    let r = fillet(&s1, &vertical_edges(&s1), f).unwrap();
    close(valid(&s1, &r), v0 + cavity_added(f), CURVED);
}

#[test]
fn vertical_edges_after_the_floor_meet_it_in_vertex_blends() {
    let s = open_box();
    let v0 = volume(&s);
    let f = 2.0;
    let floor = fillet(&s, &floor_edges(&s), f).unwrap();
    // Mitred corners first: the two tools overlap in each corner.
    let v1 = valid_with(&s, &floor, false);
    close(
        v1,
        v0 + corner_area(f) * 2.0 * (30.0 + 20.0) - 4.0 * mitre(f),
        CURVED,
    );
    let s1 = floor.solid;
    let vertical = vertical_edges(&s1);
    let r = fillet(&s1, &vertical, f).unwrap();
    // The same solid as all eight at once: each mitre became a sphere patch.
    close(valid(&s1, &r), v0 + cavity_added(f), CURVED);
    assert_eq!(fillets(&r), 4);
    assert_eq!(corners(&r), 4);
    assert_eq!(r.solid.faces.len(), s.faces.len() + 12);
    // The patches are spheres at the balls' centres, named by an end vertex
    // of a filleted edge.
    for sp in surfaces(&r, |x| matches!(x, FilletFace::Corner { .. })) {
        let Surface::Sphere(sp) = sp else {
            panic!("not a sphere: {sp:?}");
        };
        let c = sp.frame.origin;
        assert!((c.z - 5.0 - f).abs() < 1e-9, "{c}");
        assert!((sp.radius - f).abs() < 1e-12);
    }
    for face in &r.faces {
        if let FilletFace::Corner { vertex } = face {
            assert!(vertical
                .iter()
                .any(|&e| [s1.edges[e].start, s1.edges[e].end].contains(vertex)));
        }
    }
}

#[test]
fn floor_edges_after_the_vertical_edges() {
    let s = open_box();
    let v0 = volume(&s);
    let f = 1.5;
    let vertical = fillet(&s, &vertical_edges(&s), f).unwrap();
    close(
        valid(&s, &vertical),
        v0 + corner_area(f) * 4.0 * 15.0,
        CURVED,
    );
    let s1 = vertical.solid;
    // The vertical fillets left quarter arcs of radius f in the floor's
    // corners, tangent to the floor edges: one picked floor edge carries the
    // whole rim along (tangency propagation), whichever it is.
    for k in 0..4 {
        let (a, b) = (FLOOR[k], FLOOR[(k + 1) % 4]);
        let d = DVec3::new(b[0] - a[0], b[1] - a[1], 0.0).normalize() * f;
        let p = DVec3::new(a[0], a[1], 5.0) + d;
        let q = DVec3::new(b[0], b[1], 5.0) - d;
        let e = edge(&s1, p.to_array(), q.to_array());
        let r = fillet(&s1, &[e], f).unwrap();
        assert_eq!(r.edges.len(), 8);
        // The rolling ball's centre lies on each arc's axis: the arc's
        // fillet face is a sphere, the vertex blend of the corner. The
        // solid is the one all eight edges at once give.
        close(valid(&s1, &r), v0 + cavity_added(f), CURVED);
        let spheres = surfaces(&r, |x| matches!(x, FilletFace::Fillet { .. }))
            .into_iter()
            .filter(|x| matches!(x, Surface::Sphere(sp) if (sp.radius - f).abs() < 1e-12))
            .count();
        assert_eq!(spheres, 4, "picked edge {k}");
        assert_eq!(fillets(&r), 8);
        assert_eq!(r.solid.faces.len(), s.faces.len() + 12);
    }
}

#[test]
fn convex_top_edges_then_the_vertical_edges() {
    // The usual order on a block: the top rim, then the vertical edges; the
    // vertical fillets end in vertex blends at the top corners.
    let (a, b, h, f) = (12.0, 9.0, 7.0, 1.5);
    let s = bx([0.0; 3], [a, b, h]);
    let top: Vec<EdgeId> = [[0.0, 0.0], [a, 0.0], [a, b], [0.0, b]]
        .iter()
        .zip([[a, 0.0], [a, b], [0.0, b], [0.0, 0.0]])
        .map(|(p, q)| edge(&s, [p[0], p[1], h], [q[0], q[1], h]))
        .collect();
    let rim = fillet(&s, &top, f).unwrap();
    let s1 = rim.solid;
    let vertical: Vec<EdgeId> = (0..s1.edges.len())
        .filter(|&e| {
            let ed = &s1.edges[e];
            let (p, q) = (s1.vertices[ed.start], s1.vertices[ed.end]);
            (p - q).cross(DVec3::Z).length() < 1e-9 && p.z.min(q.z).abs() < 1e-9
        })
        .collect();
    assert_eq!(vertical.len(), 4);
    let r = fillet(&s1, &vertical, f).unwrap();
    let removed = corner_area(f) * (2.0 * (a + b - 4.0 * f) + 4.0 * (h - f)) + 4.0 * blend(f);
    close(valid(&s1, &r), a * b * h - removed, CURVED);
    assert_eq!(corners(&r), 4);
    assert_eq!(r.solid.euler(), 2);
}

/// The floor at 2, then the vertical edges smaller: the smaller ball rolls
/// down the crease of the larger rounds in each corner.
#[test]
fn a_smaller_radius_ends_on_larger_earlier_fillets() {
    let s = open_box();
    let floor = fillet(&s, &floor_edges(&s), 2.0).unwrap().solid;
    let r = fillet(&floor, &vertical_edges(&floor), 1.0).unwrap();
    valid(&floor, &r);
    assert_eq!((fillets(&r), corners(&r)), (4, 4));
}

/// The floor at 2, then the vertical edges larger: the same body as the
/// other way round, and the floor's rounds keep their faces. Over 4.5 there
/// is a torus between them; over 3 the ball is wider than the way round.
#[test]
fn a_larger_radius_is_laid_over_smaller_earlier_fillets() {
    let s = open_box();
    let floor = fillet(&s, &floor_edges(&s), 2.0).unwrap().solid;
    for (radius, kept) in [(4.5, 4), (3.0, 4)] {
        let upright = fillet(&s, &vertical_edges(&s), radius).unwrap().solid;
        let one = (0..upright.edges.len())
            .find(|&e| {
                let g = &upright.edges[e];
                let ends = [upright.vertices[g.start], upright.vertices[g.end]];
                matches!(g.curve, Curve::Line(_))
                    && ends.iter().all(|p| p.z == 5.0 && p.x > 4.0 && p.x < 36.0)
            })
            .expect("a floor edge");
        let expected = volume(&fillet(&upright, &[one], 2.0).unwrap().solid);
        let r = fillet(&floor, &vertical_edges(&floor), radius).unwrap();
        close(valid(&floor, &r), expected, CURVED);
        assert_eq!(fillets(&r), 4);
        // The floor's earlier rounds are still input faces.
        let named = (0..floor.faces.len())
            .filter(|&f| matches!(floor.faces[f].surface, Surface::Cylinder(_)))
            .filter(|&f| {
                r.faces
                    .iter()
                    .any(|x| matches!(x, FilletFace::Input { face, .. } if *face == f))
            })
            .count();
        assert_eq!(named, kept, "radius {radius}");
    }
}

/// A plate `[-20, 20]² × [0, 5]`, a boss of radius 6 and height 20 at the
/// origin, and a rib `[5, 17] × [-1.5, 1.5] × [0, 10]` against the boss.
fn rib_at_a_boss() -> Solid {
    let s = solid_of(unite(
        &bx([-20.0, -20.0, 0.0], [40.0, 40.0, 5.0]),
        &cyl([0.0, 0.0, 0.0], 6.0, 20.0),
    ));
    solid_of(unite(&s, &bx([5.0, -1.5, 0.0], [12.0, 3.0, 10.0])))
}

/// The rib-root edge on side `y` of the rib (its ends at the boss and at
/// `x = 17`).
fn rib_root(s: &Solid, y: f64) -> EdgeId {
    let x0 = (36.0 - y * y).sqrt();
    edge(s, [x0, y, 5.0], [17.0, y, 5.0])
}

/// Simpson's rule with `n` (even) intervals.
fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let h = (b - a) / n as f64;
    let mut sum = f(a) + f(b);
    for k in 1..n {
        sum += f(a + h * k as f64) * if k % 2 == 1 { 4.0 } else { 2.0 };
    }
    sum * h / 3.0
}

#[test]
fn rib_roots_end_on_the_boss() {
    let s = rib_at_a_boss();
    let v0 = volume(&s);
    let f = 1.0;
    let edges = [rib_root(&s, -1.5), rib_root(&s, 1.5)];
    let r = fillet(&s, &edges, f).unwrap();
    // The added section at distance w from the rib wall has height
    // g(w) = f − √(f² − (f − w)²) and reaches from the boss's cylinder,
    // x = √(36 − (1.5 + w)²), to the rib's end x = 17: the fillet face is
    // trimmed by the boss.
    let g = |w: f64| f - (f * f - (f - w) * (f - w)).max(0.0).sqrt();
    let one = simpson(
        |w| g(w) * (17.0 - (36.0 - (1.5 + w) * (1.5 + w)).sqrt()),
        0.0,
        f,
        4000,
    );
    close(valid(&s, &r), v0 + 2.0 * one, CURVED);
    assert_eq!(fillets(&r), 2);
    // The boss's cylinder is trimmed, not split.
    let boss = s
        .faces
        .iter()
        .position(|x| matches!(x.surface, Surface::Cylinder(_)))
        .unwrap();
    assert!(r.faces.contains(&FilletFace::Input {
        face: boss,
        modified: true
    }));
}

/// The rib's top edges end at the boss too, but on the convex side: the
/// fillet runs out on the boss, trimmed by its cylinder. Removed: the
/// section between the corner and the arc, each point from the boss
/// (`x = sqrt(36 - y²)`) to the rib's end at x = 17.
#[test]
fn a_convex_edge_running_into_a_boss_runs_out_on_it() {
    let s = rib_at_a_boss();
    let x0 = (36.0f64 - 1.5 * 1.5).sqrt();
    let e = edge(&s, [x0, -1.5, 10.0], [17.0, -1.5, 10.0]);
    let f = 0.5;
    let r = fillet(&s, &[e], f).expect("the fillet runs out on the boss");
    valid(&s, &r);
    // u from the rib side (y = -1.5 + u); the arc's depth below the top.
    let removed = simpson(
        |phi| {
            let u = f - f * phi.cos();
            let h = f - f * phi.sin();
            let y = -1.5 + u;
            h * (17.0 - (36.0 - y * y).sqrt()) * f * phi.sin()
        },
        0.0,
        std::f64::consts::FRAC_PI_2,
        400,
    );
    let exact = |s: &Solid| crate::measure::solid_properties(s).unwrap().volume;
    close(exact(&s) - exact(&r.solid), removed, 1e-4);
}

/// A stiffener: a flange of radius 65 up to z = 12, a hub of radius 30 up to z
/// = 45 and a rib 4 thick about the zx plane whose top runs at 45° from the hub
/// at z = 40 down to the flange top at r = 58. The hub's seam lies along `seam`
/// (from its axis).
fn sloped_rib_at_a_hub(seam: DVec3) -> Solid {
    let frame = Frame {
        x: seam,
        y: DVec3::Z.cross(seam),
        ..Frame::WORLD
    };
    let hub = crate::primitive::make_cylinder(&frame, 30.0, 45.0).unwrap();
    let s = solid_of(unite(&cyl([0.0; 3], 65.0, 12.0), &hub));
    // In (z, x), run on into the flange and the hub.
    let profile = [(6.0, 64.0), (44.0, 26.0), (6.0, 26.0)];
    let curves: Vec<_> = (0..3)
        .map(|k| seg(profile[k], profile[(k + 1) % 3]))
        .collect();
    let plane = Plane {
        origin: DVec3::new(0.0, -2.0, 0.0),
        x: DVec3::Z,
        y: DVec3::X,
    };
    let (rib, _) = prism(
        &plane,
        &crate::profile::regions(&crate::profile::find_loops(&curves, 1e-9)),
        0.0,
        4.0,
    );
    solid_of(unite(&s, &rib))
}

/// The rib's top edge, at 45° to the hub's axis, runs out on the hub, where the
/// tool's vertex lies on the bulge of a short ellipse arc (rib top / hub),
/// outside the box of its ends. Removed: the corner section (u from the rib
/// side, v below the top) times its run along the edge, from the hub `x = √(900
/// − (u − 2)²)` to the flange top `x = 58 − √2·v`, `√2` per unit of x.
///
/// With the hub's seam in the rib's middle plane (y = 0), the R2 fillet's
/// contact on the 4 mm rib top ends exactly on the seam line: the hub's
/// pieces on both sides of it join again across the seam.
#[test]
fn a_sloped_rib_top_runs_out_on_the_hub() {
    for (seam, radii) in [(-DVec3::X, &[1.0, 2.0][..]), (DVec3::X, &[2.0][..])] {
        sloped_rib_top_runs_out(seam, radii);
    }
}

fn sloped_rib_top_runs_out(seam: DVec3, radii: &[f64]) {
    let s = sloped_rib_at_a_hub(seam);
    let x0 = (900.0f64 - 4.0).sqrt();
    let e = edge(&s, [x0, -2.0, 70.0 - x0], [58.0, -2.0, 12.0]);
    let exact = |s: &Solid| crate::measure::solid_properties(s).unwrap().volume;
    for &f in radii {
        let r = fillet(&s, &[e], f).expect("the fillet runs out on the hub");
        valid(&s, &r);
        let removed = simpson(
            |phi| {
                let u = f - f * phi.cos();
                let v = f - f * phi.sin();
                let hub = (900.0 - (u - 2.0) * (u - 2.0)).sqrt();
                (2f64.sqrt() * (58.0 - hub) * v - v * v) * f * phi.sin()
            },
            0.0,
            std::f64::consts::FRAC_PI_2,
            400,
        );
        // The volumes of the whole part (about 2.6e5) are integrated to a
        // few parts in 1e9: compare at that scale.
        let (before, after) = (exact(&s), exact(&r.solid));
        assert!(
            (before - after - removed).abs() <= 1e-8 * before,
            "{} vs {removed}",
            before - after
        );
    }
}

/// A plate `40 × 30 × 5` with a block boss `[10, 30] × [10, 20]` up to 15:
/// the foot of the boss is a closed loop of four concave edges turning at
/// the boss's convex vertical edges (vertices of mixed convexity).
fn boss_on_a_plate() -> Solid {
    solid_of(unite(
        &bx([0.0; 3], [40.0, 30.0, 5.0]),
        &bx([10.0, 10.0, 0.0], [20.0, 10.0, 15.0]),
    ))
}

#[test]
fn one_foot_edge_of_a_boss_ends_flush_with_its_side_walls() {
    let s = boss_on_a_plate();
    let v0 = volume(&s);
    let f = 2.0;
    let e = edge(&s, [10.0, 10.0, 5.0], [30.0, 10.0, 5.0]);
    let r = fillet(&s, &[e], f).unwrap();
    close(valid(&s, &r), v0 + corner_area(f) * 20.0, CURVED);
}

#[test]
fn the_foot_loop_of_a_block_boss_turns_around_its_corners() {
    let s = boss_on_a_plate();
    let foot = [
        edge(&s, [10.0, 10.0, 5.0], [30.0, 10.0, 5.0]),
        edge(&s, [30.0, 10.0, 5.0], [30.0, 20.0, 5.0]),
        edge(&s, [30.0, 20.0, 5.0], [10.0, 20.0, 5.0]),
        edge(&s, [10.0, 20.0, 5.0], [10.0, 10.0, 5.0]),
    ];
    let v0 = integrated(&s);
    let radii: &[f64] = if cfg!(feature = "slow-tests") {
        &[2.0, 3.5]
    } else {
        &[2.0]
    };
    for &r in radii {
        // Along the walls the section; at each corner it turns a quarter
        // about the vertical edge: the integral of 2 pi x h(x) / 4 with the
        // arc's height h(x) = r - sqrt(r^2 - (r - x)^2).
        let turned = PI / 2.0 * r.powi(3) * (0.5 - (PI / 4.0 - 1.0 / 3.0));
        let filleted = fillet(&s, &foot, r).unwrap();
        close(
            exact(&s, &filleted),
            v0 + corner_area(r) * 60.0 + 4.0 * turned,
            1e-7,
        );
        assert_eq!((fillets(&filleted), corners(&filleted)), (4, 4));
    }
    // Two of its edges only: the ball would stop halfway round a corner.
    match fillet(&s, &foot[..2], 2.0) {
        Err(FilletError::UnsupportedVertex {
            vertex,
            faces,
            what,
        }) => {
            let p = s.vertices[vertex];
            assert!((p.z - 5.0).abs() < 1e-9 && p.x == 30.0, "{p}");
            assert_eq!(faces.len(), 3);
            assert!(what.contains("sharp edge of the other convexity"), "{what}");
        }
        other => panic!("{other:?}"),
    }
    // Wider than the plate leaves room for: refused with its faces.
    assert!(matches!(
        fillet(&s, &foot, 12.0),
        Err(FilletError::DoesNotFit { .. })
    ));
}

/// The part of the corner section (side x = 0, top z = 0, material x > 0,
/// z < 0, rounded by r) with x > `a`: the cell `[a, r] × [−r, 0]` above
/// the ball's arc.
fn corner_beyond(r: f64, a: f64) -> f64 {
    if a >= r {
        return 0.0;
    }
    let a = a.max(0.0);
    // ∫ (r − √(r² − u²)) du over u = r − x from 0 to r − a.
    let w = r - a;
    r * w - (w / 2.0 * (r * r - w * w).sqrt() + r * r / 2.0 * (w / r).asin())
}

/// A fin's top edge notched by a vertical hole. The hole splits the edge in
/// two. Notched less deeply than the radius, the section never fits inside the
/// hole: filleted together, the first piece's tool runs across the notch and
/// the fillet face is trimmed by the hole wall; one piece alone is refused with
/// what to select. Notched more deeply, each piece's tool runs into the hole's
/// air on its own. Volumes by Simpson's rule over the notch of the exact
/// section beyond the hole wall.
#[test]
fn a_fin_edge_notched_by_a_hole_is_filleted_across_the_notch() {
    // Fin [0, 4] × [0, 40] × [0, 10]; hole Ø3.4 at x = xh, y = 20.
    let (rh, r) = (1.7, 1.0);
    for xh in [-0.8, -0.2] {
        let fin = bx([0.0; 3], [4.0, 40.0, 10.0]);
        let s = solid_of(subtract(&fin, &cyl([xh, 20.0, -1.0], rh, 12.0)));
        let gap = (rh * rh - xh * xh).sqrt();
        let pieces = [
            edge(&s, [0.0, 0.0, 10.0], [0.0, 20.0 - gap, 10.0]),
            edge(&s, [0.0, 20.0 + gap, 10.0], [0.0, 40.0, 10.0]),
        ];
        let f = fillet(&s, &pieces, r).unwrap();
        valid_with(&s, &f, false);
        let exact = |s: &Solid| crate::measure::solid_properties(s).unwrap().volume;
        let removed = exact(&s) - exact(&f.solid);
        // The notch: at y the hole reaches x = xh + √(rh² − (y − 20)²).
        let n = 20000;
        let h = 2.0 * gap / n as f64;
        let mut notch = 0.0;
        for k in 0..=n {
            let y = -gap + h * k as f64;
            let w = if k == 0 || k == n {
                1.0
            } else if k % 2 == 1 {
                4.0
            } else {
                2.0
            };
            notch += w * corner_beyond(r, xh + (rh * rh - y * y).max(0.0).sqrt());
        }
        notch *= h / 3.0;
        let expected = corner_beyond(r, 0.0) * (40.0 - 2.0 * gap) + notch;
        close(removed, expected, 1e-7);
        let one = fillet(&s, &pieces[..1], r);
        if xh + rh < r {
            // One piece alone cannot run across the notch.
            match one {
                Err(FilletError::UnsupportedVertex { what, .. }) => {
                    assert!(what.contains("other side of the hole"), "{what}")
                }
                other => panic!("{other:?}"),
            }
        } else {
            let one = one.unwrap();
            valid_with(&s, &one, false);
        }
    }
}
