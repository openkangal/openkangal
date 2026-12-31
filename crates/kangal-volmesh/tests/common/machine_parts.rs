// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ten machine parts built from kernel features, as a user would draw them:
//! what the mesher must be able to mesh (docs/design/mesher-robustness.md).

use crate::common::{polyline, subtract};
use glam::{DVec2, DVec3};
use kangal_geom::brep::{CoEdge, Curve, Solid, Surface};
use kangal_geom::bspline::BsplineSurface;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::profile::{find_loops, regions, Curve2};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn p2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> Curve2 {
    Curve2::Line { a, b }
}

fn arc(center: DVec2, start: DVec2, end: DVec2) -> Curve2 {
    Curve2::Arc { center, start, end }
}

fn circle(center: DVec2, radius: f64) -> Curve2 {
    Curve2::Circle { center, radius }
}

/// The curves closed into regions and extruded from `h0` to `h1` along the
/// normal of the plane through `origin` spanned by `x` and `y`.
fn pad(curves: &[Curve2], origin: DVec3, x: DVec3, y: DVec3, h0: f64, h1: f64) -> Solid {
    let regs = regions(&find_loops(curves, 1e-9));
    assert!(!regs.is_empty(), "the profile is not closed");
    kangal_geom::prism::prism(&Plane { origin, x, y }, &regs, h0, h1).0
}

fn pad_z(curves: &[Curve2], z0: f64, z1: f64) -> Solid {
    pad(curves, DVec3::ZERO, DVec3::X, DVec3::Y, z0, z1)
}

fn unite(a: &Solid, b: &Solid) -> Solid {
    kangal_geom::boolean::unite(a, b)
        .unwrap_or_else(|e| panic!("unite: {e:?}"))
        .solid()
        .expect("unite: empty result")
        .clone()
}

fn cylinder(origin: [f64; 3], axis: DVec3, r: f64, h: f64) -> Solid {
    let f = Frame::new(DVec3::from(origin), axis, axis.any_orthonormal_vector()).unwrap();
    kangal_geom::primitive::make_cylinder(&f, r, h).unwrap()
}

/// `s` with cylindrical holes `(start, axis, radius, depth)`.
fn drill(mut s: Solid, holes: &[([f64; 3], DVec3, f64, f64)]) -> Solid {
    for &(o, axis, r, h) in holes {
        s = subtract(&s, &cylinder(o, axis, r, h));
    }
    s
}

/// A rectangle with corners rounded by `r`.
fn rounded(x: [f64; 2], y: [f64; 2], r: f64) -> Vec<Curve2> {
    let c = [
        p2(x[1] - r, y[0] + r),
        p2(x[1] - r, y[1] - r),
        p2(x[0] + r, y[1] - r),
        p2(x[0] + r, y[0] + r),
    ];
    let dirs = [-DVec2::Y, DVec2::X, DVec2::Y, -DVec2::X];
    let mut out = Vec::new();
    for i in 0..4 {
        let n = (i + 1) % 4;
        out.push(arc(c[i], c[i] + dirs[i] * r, c[i] + dirs[n] * r));
        out.push(line(c[i] + dirs[n] * r, c[n] + dirs[n] * r));
    }
    out
}

/// A profile in the x (axis) and y (radius) plane turned about x.
fn turn(curves: &[Curve2]) -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let regs = regions(&find_loops(curves, 1e-9));
    assert!(!regs.is_empty(), "the profile is not closed");
    kangal_kernel::revolve::revolve(&plane, &regs, DVec2::ZERO, DVec2::X, TAU)
        .unwrap_or_else(|e| panic!("revolve: {e:?}"))
        .0
}

/// L bracket 80 × 50 with a wall 60 high, two triangular ribs 5 thick and
/// four holes.
pub fn ribbed_bracket() -> Solid {
    let l = polyline(&[
        [0.0, 0.0],
        [80.0, 0.0],
        [80.0, 8.0],
        [8.0, 8.0],
        [8.0, 60.0],
        [0.0, 60.0],
    ]);
    // Normal of the x-z plane is -y: the body goes from y = 0 to y = -50.
    let mut s = pad(&l, DVec3::ZERO, DVec3::X, DVec3::Z, 0.0, 50.0);
    for y in [10.0, 35.0] {
        let rib = polyline(&[
            [6.0, 6.0],
            [47.0, 6.0],
            [47.0, 8.0],
            [8.0, 47.0],
            [6.0, 47.0],
        ]);
        s = unite(&s, &pad(&rib, DVec3::ZERO, DVec3::X, DVec3::Z, y, y + 5.0));
    }
    drill(
        s,
        &[
            ([62.0, -10.0, -1.0], DVec3::Z, 4.5, 10.0),
            ([62.0, -40.0, -1.0], DVec3::Z, 4.5, 10.0),
            ([-1.0, -25.0, 45.0], DVec3::X, 6.0, 10.0),
            ([30.0, -25.0, -1.0], DVec3::Z, 3.0, 10.0),
        ],
    )
}

/// Flange 100 across and 12 thick with a hub, a fillet of 4 between them, a
/// bore and six bolt holes.
pub fn flange() -> Solid {
    let mut s = turn(&[
        line(p2(0.0, 15.0), p2(40.0, 15.0)),
        line(p2(40.0, 15.0), p2(40.0, 25.0)),
        line(p2(40.0, 25.0), p2(16.0, 25.0)),
        arc(p2(16.0, 29.0), p2(12.0, 29.0), p2(16.0, 25.0)),
        line(p2(12.0, 29.0), p2(12.0, 50.0)),
        line(p2(12.0, 50.0), p2(0.0, 50.0)),
        line(p2(0.0, 50.0), p2(0.0, 15.0)),
    ]);
    for k in 0..6 {
        let a = PI / 6.0 + k as f64 * PI / 3.0;
        let o = [-1.0, 39.0 * a.cos(), 39.0 * a.sin()];
        s = subtract(&s, &cylinder(o, DVec3::X, 4.5, 14.0));
    }
    s
}

/// Housing 100 × 70 × 40 with two rounded pockets either side of a 5 mm
/// wall, a hole through that wall and four blind screw holes.
pub fn housing() -> Solid {
    let mut s = pad_z(&rounded([0.0, 100.0], [0.0, 70.0], 8.0), 0.0, 40.0);
    for x in [[6.0, 47.0], [52.0, 94.0]] {
        s = subtract(&s, &pad_z(&rounded(x, [14.0, 56.0], 6.0), 8.0, 41.0));
    }
    drill(
        s,
        &[
            ([40.0, 35.0, 24.0], DVec3::X, 7.0, 20.0),
            ([30.0, 7.0, 25.0], DVec3::Z, 2.5, 16.0),
            ([70.0, 7.0, 25.0], DVec3::Z, 2.5, 16.0),
            ([30.0, 63.0, 25.0], DVec3::Z, 2.5, 16.0),
            ([70.0, 63.0, 25.0], DVec3::Z, 2.5, 16.0),
        ],
    )
}

/// Stepped shaft with a round-ended keyway 6 wide and 3.5 deep.
pub fn keyway_shaft() -> Solid {
    let s = turn(&polyline(&[
        [0.0, 0.0],
        [110.0, 0.0],
        [110.0, 8.0],
        [80.0, 8.0],
        [80.0, 11.0],
        [30.0, 11.0],
        [30.0, 9.0],
        [0.0, 9.0],
    ]));
    let slot = [
        line(p2(42.0, -3.0), p2(66.0, -3.0)),
        arc(p2(66.0, 0.0), p2(66.0, -3.0), p2(66.0, 3.0)),
        line(p2(66.0, 3.0), p2(42.0, 3.0)),
        arc(p2(42.0, 0.0), p2(42.0, 3.0), p2(42.0, -3.0)),
    ];
    subtract(&s, &pad_z(&slot, 7.5, 13.0))
}

/// Pin with two shoulders, both with fillets of 1.5 and a chamfered end.
pub fn stepped_pin() -> Solid {
    let r = 1.5;
    turn(&[
        line(p2(0.0, 0.0), p2(60.0, 0.0)),
        line(p2(60.0, 0.0), p2(60.0, 4.0)),
        line(p2(60.0, 4.0), p2(59.0, 5.0)),
        line(p2(59.0, 5.0), p2(40.0 + r, 5.0)),
        arc(p2(40.0 + r, 5.0 + r), p2(40.0, 5.0 + r), p2(40.0 + r, 5.0)),
        line(p2(40.0, 5.0 + r), p2(40.0, 8.0)),
        line(p2(40.0, 8.0), p2(18.0 + r, 8.0)),
        arc(p2(18.0 + r, 8.0 + r), p2(18.0, 8.0 + r), p2(18.0 + r, 8.0)),
        line(p2(18.0, 8.0 + r), p2(18.0, 13.0)),
        line(p2(18.0, 13.0), p2(0.0, 13.0)),
        line(p2(0.0, 13.0), p2(0.0, 0.0)),
    ])
}

/// Cover 90 × 60 × 14 with a wall of 2, open below, rounded corners and
/// two holes in its top.
pub fn thin_cover() -> Solid {
    let outer = pad_z(&rounded([0.0, 90.0], [0.0, 60.0], 9.0), 0.0, 14.0);
    let inner = pad_z(&rounded([2.0, 88.0], [2.0, 58.0], 7.0), -1.0, 12.0);
    drill(
        subtract(&outer, &inner),
        &[
            ([25.0, 30.0, 11.0], DVec3::Z, 5.0, 4.0),
            ([62.0, 30.0, 11.0], DVec3::Z, 9.0, 4.0),
        ],
    )
}

/// Two pipes of different size joined at a right angle, hollow inside.
pub fn pipe_tee() -> Solid {
    let run = cylinder([-45.0, 0.0, 0.0], DVec3::X, 20.0, 90.0);
    let branch = cylinder([0.0, 0.0, 0.0], DVec3::Z, 15.0, 45.0);
    drill(
        unite(&run, &branch),
        &[
            ([-46.0, 0.0, 0.0], DVec3::X, 16.0, 92.0),
            ([0.0, 0.0, 0.0], DVec3::Z, 11.0, 46.0),
        ],
    )
}

/// Lever: two eyes joined by a web whose sides are tangent to both, a boss
/// on the larger eye, a hole in each.
pub fn lever() -> Solid {
    let (r0, r1, l) = (16.0, 9.0, 80.0);
    // Direction of the tangent points: cos a = (r0 - r1) / l.
    let c = (r0 - r1) / l;
    let n = p2(c, (1.0 - c * c).sqrt());
    let m = p2(n.x, -n.y);
    let (o, e) = (DVec2::ZERO, p2(l, 0.0));
    let web = [
        arc(o, n * r0, m * r0),
        line(m * r0, e + m * r1),
        arc(e, e + m * r1, e + n * r1),
        line(e + n * r1, n * r0),
    ];
    let s = unite(
        &pad_z(&web, 0.0, 10.0),
        &pad_z(&[circle(o, 13.0)], 9.0, 24.0),
    );
    drill(
        s,
        &[
            ([0.0, 0.0, -1.0], DVec3::Z, 8.0, 26.0),
            ([l, 0.0, -1.0], DVec3::Z, 4.5, 12.0),
        ],
    )
}

/// Shaft clamp: a ring with two ears, split between them, a bolt through
/// the ears.
pub fn clamp() -> Solid {
    let ring = pad_z(&[circle(DVec2::ZERO, 22.0)], 0.0, 18.0);
    let ears = pad_z(
        &polyline(&[[10.0, -11.0], [40.0, -11.0], [40.0, 11.0], [10.0, 11.0]]),
        0.0,
        18.0,
    );
    let s = drill(
        unite(&ring, &ears),
        &[([0.0, 0.0, -1.0], DVec3::Z, 14.0, 20.0)],
    );
    let split = polyline(&[[5.0, -1.5], [41.0, -1.5], [41.0, 1.5], [5.0, 1.5]]);
    drill(
        subtract(&s, &pad_z(&split, -1.0, 19.0)),
        &[([31.0, -12.0, 9.0], DVec3::Y, 3.5, 24.0)],
    )
}

/// A block 60 × 48 whose top is one free-form patch (dome and saddle), with
/// two holes that end in it.
pub fn free_form() -> Solid {
    let (lx, ly) = (60.0, 48.0);
    let z = [[18.0, 24.0, 20.0], [24.0, 34.0, 19.0], [21.0, 27.0, 25.0]];
    let mut pts = Vec::new();
    for (i, row) in z.iter().enumerate() {
        for (j, &h) in row.iter().enumerate() {
            pts.push(DVec3::new(lx * i as f64 / 2.0, ly * j as f64 / 2.0, h));
        }
    }
    let k = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let top = BsplineSurface::new([2, 2], [k.clone(), k], [3, 3], pts, None).unwrap();
    let mut s = Solid::default();
    let corners = [p2(0.0, 0.0), p2(1.0, 0.0), p2(1.0, 1.0), p2(0.0, 1.0)];
    let low = corners.map(|c| s.add_vertex(DVec3::new(c.x * lx, c.y * ly, 0.0)));
    let high = corners.map(|c| s.add_vertex(top.eval(c)));
    let mut straight = |a: usize, b: usize| {
        let (pa, pb) = (s.vertices[a], s.vertices[b]);
        let l = Curve::Line(kangal_geom::curve::Line {
            origin: pa,
            dir: (pb - pa).normalize(),
        });
        s.add_edge(l, [0.0, pa.distance(pb)], a, b, false)
    };
    let bottom = [0, 1, 2, 3].map(|i| straight(low[i], low[(i + 1) % 4]));
    let up = [0, 1, 2, 3].map(|i| straight(low[i], high[i]));
    // Rim edges run along the patch parameters: 0-1, 1-2, 3-2, 0-3.
    let rim = [
        (1, 0.0, 0, 1),
        (0, 1.0, 1, 2),
        (1, 1.0, 3, 2),
        (0, 0.0, 0, 3),
    ]
    .map(|(dir, t, a, b)| {
        let c = Curve::Bspline(Arc::new(top.iso(dir, t).unwrap()));
        s.add_edge(c, [0.0, 1.0], high[a], high[b], false)
    });
    let f = CoEdge::fwd;
    let r = CoEdge::rev;
    let plane = |origin: DVec3, x: DVec3, y: DVec3| Surface::Plane(Plane { origin, x, y });
    let mut faces = vec![s.add_face(
        plane(DVec3::ZERO, DVec3::X, DVec3::Y),
        true,
        vec![vec![r(bottom[3]), r(bottom[2]), r(bottom[1]), r(bottom[0])]],
    )];
    let dirs = [DVec3::X, DVec3::Y, -DVec3::X, -DVec3::Y];
    let tops = [r(rim[0]), r(rim[1]), f(rim[2]), f(rim[3])];
    for i in 0..4 {
        let sf = plane(s.vertices[low[i]], dirs[i], DVec3::Z);
        let ring = vec![f(bottom[i]), f(up[(i + 1) % 4]), tops[i], r(up[i])];
        faces.push(s.add_face(sf, false, vec![ring]));
    }
    faces.push(s.add_face(
        Surface::Bspline(Arc::new(top)),
        false,
        vec![vec![f(rim[0]), f(rim[1]), r(rim[2]), r(rim[3])]],
    ));
    s.add_lump(faces);
    kangal_geom::check::check_solid(&s).unwrap_or_else(|e| panic!("free-form block: {e:?}"));
    drill(
        s,
        &[
            ([20.0, 24.0, -1.0], DVec3::Z, 7.0, 45.0),
            ([44.0, 14.0, 8.0], DVec3::Z, 4.0, 40.0),
        ],
    )
}
