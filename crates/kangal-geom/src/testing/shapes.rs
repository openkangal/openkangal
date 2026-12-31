// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts the tests share, with their exact volumes and areas.

use crate::brep::{CoEdge, Solid};
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::geom::{Frame, Plane};
use crate::surface::{Cylinder, Sphere, Surface};
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// A cylinder of radius `r` on z = 0 cut by the plane z = h + k·x: the top
/// edge is an ellipse and the cylindrical face is not a parameter
/// rectangle. Volume π r² h (the slope integrates to zero).
pub fn cut_cylinder(r: f64, h: f64, k: f64) -> (Solid, f64, f64) {
    let s_ = (1.0 + k * k).sqrt();
    let x2 = DVec3::new(1.0, 0.0, k) / s_;
    let mut s = Solid::default();
    let v0 = s.add_vertex(DVec3::new(r, 0.0, 0.0));
    let v1 = s.add_vertex(DVec3::new(r, 0.0, h + k * r));
    let bottom = Curve::Circle(Circle {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        radius: r,
    });
    let top = Curve::Ellipse(Ellipse {
        center: DVec3::Z * h,
        x: x2,
        y: DVec3::Y,
        a: r * s_,
        b: r,
    });
    let e0 = s.add_edge(bottom, [0.0, TAU], v0, v0, false);
    let e1 = s.add_edge(top, [0.0, TAU], v1, v1, false);
    let (p0, p1) = (s.vertices[v0], s.vertices[v1]);
    let e2 = s.add_edge(
        Curve::Line(Line::through(p0, p1)),
        [0.0, p0.distance(p1)],
        v0,
        v1,
        true,
    );
    let (fwd, rev) = (CoEdge::fwd, CoEdge::rev);
    let faces = vec![
        s.add_face(
            Surface::Plane(Plane {
                origin: DVec3::ZERO,
                x: DVec3::Y,
                y: DVec3::X,
            }),
            false,
            vec![vec![rev(e0)]],
        ),
        s.add_face(
            Surface::Plane(Plane {
                origin: DVec3::Z * h,
                x: x2,
                y: DVec3::Y,
            }),
            false,
            vec![vec![fwd(e1)]],
        ),
        s.add_face(
            Surface::Cylinder(Cylinder {
                frame: Frame::WORLD,
                radius: r,
            }),
            false,
            vec![vec![fwd(e0), fwd(e2), rev(e1), rev(e2)]],
        ),
    ];
    s.add_lump(faces);
    let area = PI * r * r * (1.0 + s_) + TAU * r * h;
    (s, PI * r * r * h, area)
}

/// A sphere of radius `big_r` cut by the plane with normal
/// (sin β, 0, cos β) at distance `d` from the centre; `upper` keeps the
/// part containing the north pole, otherwise the part with the south pole.
pub fn sphere_cut(big_r: f64, d: f64, beta: f64, upper: bool) -> (Solid, f64, f64) {
    let n = DVec3::new(beta.sin(), 0.0, beta.cos());
    let x2 = DVec3::new(beta.cos(), 0.0, -beta.sin());
    let rho = (big_r * big_r - d * d).sqrt();
    let c = n * d;
    let mut s = Solid::default();
    let v1 = s.add_vertex(c + x2 * rho);
    let pole = s.add_vertex(DVec3::Z * if upper { big_r } else { -big_r });
    let circle = Curve::Circle(Circle {
        center: c,
        x: x2,
        y: DVec3::Y,
        radius: rho,
    });
    let ec = s.add_edge(circle, [0.0, TAU], v1, v1, false);
    let p1 = s.vertices[v1];
    let phi = p1.z.atan2(p1.x);
    let meridian = Curve::Circle(Circle {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
        radius: big_r,
    });
    let sphere = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: big_r,
    });
    let (fwd, rev) = (CoEdge::fwd, CoEdge::rev);
    let h = big_r - d;
    let cap = PI * h * h * (3.0 * big_r - h) / 3.0;
    let cap_area = TAU * big_r * h;
    let disc = PI * rho * rho;
    let faces = if upper {
        let seam = s.add_edge(meridian, [phi, FRAC_PI_2], v1, pole, true);
        vec![
            s.add_face(sphere, false, vec![vec![fwd(ec), fwd(seam), rev(seam)]]),
            s.add_face(
                Surface::Plane(Plane {
                    origin: c,
                    x: DVec3::Y,
                    y: x2,
                }),
                false,
                vec![vec![rev(ec)]],
            ),
        ]
    } else {
        let seam = s.add_edge(meridian, [-FRAC_PI_2, phi], pole, v1, true);
        vec![
            s.add_face(sphere, false, vec![vec![fwd(seam), rev(ec), rev(seam)]]),
            s.add_face(
                Surface::Plane(Plane {
                    origin: c,
                    x: x2,
                    y: DVec3::Y,
                }),
                false,
                vec![vec![fwd(ec)]],
            ),
        ]
    };
    s.add_lump(faces);
    if upper {
        (s, cap, cap_area + disc)
    } else {
        let all = 4.0 / 3.0 * PI * big_r.powi(3);
        (s, all - cap, 2.0 * TAU * big_r * big_r - cap_area + disc)
    }
}

/// A sphere of radius `r` about the origin as IGES and STEP files carry
/// it: one rational B-spline surface of degree 2 × 2, periodic in `u`
/// (the nine-point circle in its full periodic form, ten rows), clamped
/// in `v` (south pole to north pole), its first and last `v` rows
/// collapsed to the poles. The face is bounded by the seam (the half
/// meridian in the +X half-plane) as a native sphere's is.
pub fn spline_sphere(r: f64) -> Solid {
    use crate::bspline::BsplineSurface;
    let h = std::f64::consts::FRAC_1_SQRT_2;
    // The unit circle's control points and weights, a quarter per span.
    let ring = [
        (1.0, 0.0, 1.0),
        (1.0, 1.0, h),
        (0.0, 1.0, 1.0),
        (-1.0, 1.0, h),
        (-1.0, 0.0, 1.0),
        (-1.0, -1.0, h),
        (0.0, -1.0, 1.0),
        (1.0, -1.0, h),
    ];
    // The meridian (ρ, z, w) from the south pole to the north pole.
    let meridian = [
        (0.0, -r, 1.0),
        (r, -r, h),
        (r, 0.0, 1.0),
        (r, r, h),
        (0.0, r, 1.0),
    ];
    let (mut points, mut weights) = (Vec::new(), Vec::new());
    for i in 0..10 {
        let (x, y, wu) = ring[i % 8];
        for &(rho, z, wv) in &meridian {
            points.push(DVec3::new(rho * x, rho * y, z));
            weights.push(wu * wv);
        }
    }
    let ku = vec![
        -1.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 5.0, 5.0,
    ];
    let kv = vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0];
    let b = BsplineSurface::new_periodic(
        [2, 2],
        [ku, kv],
        [10, 5],
        points,
        Some(weights),
        [true, false],
    )
    .expect("a valid periodic NURBS sphere");
    let mut s = crate::primitive::make_sphere(&Frame::WORLD, r).unwrap();
    s.faces[0].surface = Surface::Bspline(std::sync::Arc::new(b));
    s
}

/// Edge from vertex `a` to vertex `b` along the straight line.
fn line(s: &mut Solid, a: usize, b: usize) -> usize {
    let (pa, pb) = (s.vertices[a], s.vertices[b]);
    let len = pa.distance(pb);
    s.add_edge(
        Curve::Line(Line {
            origin: pa,
            dir: (pb - pa) / len,
        }),
        [0.0, len],
        a,
        b,
        false,
    )
}

/// A box over `x × y` from `z0` up to a biquadratic Bézier top through
/// heights `h[i][j]` (control points on the uniform 3 × 3 grid, `i` along
/// `x`); every height above `z0`. Volume `Δx·Δy·(mean h − z0)`.
pub fn nurbs_block(x: [f64; 2], y: [f64; 2], z0: f64, h: [[f64; 3]; 3]) -> Solid {
    let mut pts = Vec::new();
    for (i, row) in h.iter().enumerate() {
        for (j, &z) in row.iter().enumerate() {
            pts.push(DVec3::new(
                x[0] + (x[1] - x[0]) * i as f64 / 2.0,
                y[0] + (y[1] - y[0]) * j as f64 / 2.0,
                z,
            ));
        }
    }
    let k = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let top = BsplineSurface::new([2, 2], [k.clone(), k], [3, 3], pts, None).unwrap();
    let mut s = Solid::default();
    let b00 = s.add_vertex(DVec3::new(x[0], y[0], z0));
    let b10 = s.add_vertex(DVec3::new(x[1], y[0], z0));
    let b11 = s.add_vertex(DVec3::new(x[1], y[1], z0));
    let b01 = s.add_vertex(DVec3::new(x[0], y[1], z0));
    let t00 = s.add_vertex(top.eval(DVec2::new(0.0, 0.0)));
    let t10 = s.add_vertex(top.eval(DVec2::new(1.0, 0.0)));
    let t11 = s.add_vertex(top.eval(DVec2::new(1.0, 1.0)));
    let t01 = s.add_vertex(top.eval(DVec2::new(0.0, 1.0)));
    let eb0 = line(&mut s, b00, b10);
    let eb1 = line(&mut s, b10, b11);
    let eb2 = line(&mut s, b11, b01);
    let eb3 = line(&mut s, b01, b00);
    let v00 = line(&mut s, b00, t00);
    let v10 = line(&mut s, b10, t10);
    let v11 = line(&mut s, b11, t11);
    let v01 = line(&mut s, b01, t01);
    let iso = |s: &mut Solid, dir: usize, t: f64, a: usize, b: usize| {
        let c = top.iso(dir, t).unwrap();
        s.add_edge(Curve::Bspline(Arc::new(c)), [0.0, 1.0], a, b, false)
    };
    let front = iso(&mut s, 1, 0.0, t00, t10);
    let right = iso(&mut s, 0, 1.0, t10, t11);
    let back = iso(&mut s, 1, 1.0, t01, t11);
    let left = iso(&mut s, 0, 0.0, t00, t01);
    let f = CoEdge::fwd;
    let r = |e| CoEdge {
        edge: e,
        reversed: true,
    };
    let plane = |o: usize, px: DVec3, py: DVec3, s: &Solid| {
        Surface::Plane(Plane {
            origin: s.vertices[o],
            x: px,
            y: py,
        })
    };
    let mut faces = Vec::new();
    let sf = plane(b00, DVec3::X, DVec3::Y, &s);
    faces.push(s.add_face(sf, true, vec![vec![r(eb3), r(eb2), r(eb1), r(eb0)]]));
    let sf = plane(b00, DVec3::X, DVec3::Z, &s);
    faces.push(s.add_face(sf, false, vec![vec![f(eb0), f(v10), r(front), r(v00)]]));
    let sf = plane(b10, DVec3::Y, DVec3::Z, &s);
    faces.push(s.add_face(sf, false, vec![vec![f(eb1), f(v11), r(right), r(v10)]]));
    let sf = plane(b11, -DVec3::X, DVec3::Z, &s);
    faces.push(s.add_face(sf, false, vec![vec![f(eb2), f(v01), f(back), r(v11)]]));
    let sf = plane(b01, -DVec3::Y, DVec3::Z, &s);
    faces.push(s.add_face(sf, false, vec![vec![f(eb3), f(v00), f(left), r(v01)]]));
    faces.push(s.add_face(
        Surface::Bspline(Arc::new(top)),
        false,
        vec![vec![f(front), f(right), r(back), r(left)]],
    ));
    s.add_lump(faces);
    s
}

/// The block used across the kernel tests: 20 × 16 over the origin, from
/// `z = 0` to a dome-and-saddle top between 6 and 11.
pub fn sample_block() -> Solid {
    nurbs_block(
        [0.0, 20.0],
        [0.0, 16.0],
        0.0,
        [[6.0, 8.0, 7.0], [8.0, 11.0, 6.5], [7.0, 9.0, 8.0]],
    )
}

/// The exact volume of [`sample_block`].
pub const SAMPLE_BLOCK_VOLUME: f64 =
    20.0 * 16.0 * (6.0 + 8.0 + 7.0 + 8.0 + 11.0 + 6.5 + 7.0 + 9.0 + 8.0) / 9.0;

/// A closed tube: periodic quadratic in `u` around the `Z` axis (a wobbly
/// section), linear in `v` from `z = 0` to `z = 10`.
pub fn tube() -> BsplineSurface {
    let section: Vec<DVec3> = (0..8)
        .map(|k| {
            let a = k as f64 * TAU / 8.0;
            let r = 6.0 + if k % 2 == 0 { 0.8 } else { -0.5 };
            DVec3::new(a.cos() * r, a.sin() * r, 0.0)
        })
        .collect();
    let knots: Vec<f64> = (0..=8).map(|k| k as f64).collect();
    let c = BsplineCurve::periodic(2, &knots, section, None).unwrap();
    let nu = c.points().len();
    let mut pts = Vec::new();
    for p in c.points() {
        pts.push(*p);
        pts.push(*p + DVec3::Z * 10.0);
    }
    BsplineSurface::new_periodic(
        [2, 1],
        [c.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
        [nu, 2],
        pts,
        None,
        [true, false],
    )
    .unwrap()
}

/// A closed solid from [`tube`]: the periodic face with its seam and two
/// planar caps bounded by its periodic edges.
pub fn tube_solid() -> Solid {
    let t = tube();
    let period = t.period(0).unwrap();
    let mut s = Solid::default();
    let a = s.add_vertex(t.eval(DVec2::new(0.0, 0.0)));
    let b = s.add_vertex(t.eval(DVec2::new(0.0, 1.0)));
    let bot = Curve::Bspline(Arc::new(t.iso(1, 0.0).unwrap()));
    let top = Curve::Bspline(Arc::new(t.iso(1, 1.0).unwrap()));
    let seam = Curve::Bspline(Arc::new(t.iso(0, 0.0).unwrap()));
    let eb = s.add_edge(bot, [0.0, period], a, a, false);
    let et = s.add_edge(top, [0.0, period], b, b, false);
    let es = s.add_edge(seam, [0.0, 1.0], a, b, true);
    let f = CoEdge::fwd;
    let r = |e| CoEdge {
        edge: e,
        reversed: true,
    };
    let side = s.add_face(
        Surface::Bspline(Arc::new(t)),
        false,
        vec![vec![f(eb), f(es), r(et), r(es)]],
    );
    let cap = |z: f64| {
        Surface::Plane(Plane {
            origin: DVec3::Z * z,
            x: DVec3::X,
            y: DVec3::Y,
        })
    };
    let lo = s.add_face(cap(0.0), true, vec![vec![r(eb)]]);
    let hi = s.add_face(cap(10.0), false, vec![vec![f(et)]]);
    s.add_lump(vec![side, lo, hi]);
    s
}

/// Area enclosed by the tube's section (Green's theorem, dense samples).
pub fn tube_section_area() -> f64 {
    let c = tube().iso(1, 0.0).unwrap();
    let [a, b] = c.domain();
    let n = 20_000;
    (0..n)
        .map(|k| {
            let t = a + (b - a) * (k as f64 + 0.5) / n as f64;
            let (p, d) = (c.eval(t), c.d1(t));
            0.5 * (p.x * d.y - p.y * d.x) * (b - a) / n as f64
        })
        .sum()
}

/// A clamped bicubic-by-quadratic surface with inner knots, wavy heights
/// and (when `rational`) uneven weights.
pub fn wavy(rational: bool) -> BsplineSurface {
    let (nu, nv) = (6, 5);
    let ku = vec![0.0, 0.0, 0.0, 0.0, 0.4, 0.7, 1.0, 1.0, 1.0, 1.0];
    let kv = vec![0.0, 0.0, 0.0, 0.3, 0.6, 1.0, 1.0, 1.0];
    let mut pts = Vec::new();
    let mut w = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let (x, y) = (i as f64 * 4.0, j as f64 * 5.0);
            let z = 3.0 * ((i as f64) * 1.3).sin() + 2.0 * ((j as f64) * 0.9).cos();
            pts.push(DVec3::new(x + 0.3 * j as f64, y, z));
            w.push(1.0 + 0.4 * (((i * 7 + j * 3) % 5) as f64) / 4.0);
        }
    }
    BsplineSurface::new([3, 2], [ku, kv], [nu, nv], pts, rational.then_some(w)).unwrap()
}
