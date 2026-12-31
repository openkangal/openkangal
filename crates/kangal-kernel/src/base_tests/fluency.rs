// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long the operations take that a user waits for
//! (docs/design/long-operations.md, "Times"), on parts of ordinary size. By
//! hand, one at a time:
//! `cargo test -p kangal-kernel --lib time_of -- --ignored --nocapture
//! --test-threads 1`
//! (that of the grooves stands beside its shapes, `rib/tests_grooves.rs`).

use crate::boolean::split::{split, Keep};
use crate::boolean::{subtract, unite, BooleanResult};
use crate::brep::{EdgeId, Solid};
use crate::bspline::{coons, BsplineCurve, Coupling, Interpolation};
use crate::check::check_solid;
use crate::curve::Curve;
use crate::fillet::fillet;
use crate::geom::Frame;
use crate::gsd_surface::grid_sheet;
use crate::loft::{loft, LoftSection, LoftSpec};
use crate::measure::solid_properties;
use crate::shell::{shell, ShellSpec};
use crate::surface_solid::thicken;
use crate::tess::tessellate;
use crate::testing::{bx, cyl, sample_block};
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::time::Instant;

fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let made = f();
    println!("on {what}: {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    made
}

fn one(r: Result<BooleanResult, crate::boolean::BooleanError>) -> Solid {
    match r {
        Ok(BooleanResult::Solid { solid, .. }) => solid,
        other => panic!("{other:?}"),
    }
}

pub(super) fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

fn edges_where(s: &Solid, pick: impl Fn(DVec3, DVec3) -> bool) -> Vec<EdgeId> {
    (0..s.edges.len())
        .filter(|&e| {
            let edge = &s.edges[e];
            pick(edge.eval(edge.t0), edge.eval(edge.t1))
        })
        .collect()
}

/// The case of a hand-held device: rounded corners and top rim, 40 round
/// openings and four slots in the top, eight bosses inside its floor.
fn device_case() -> Solid {
    let mut s = bx([0.0; 3], [150.0, 100.0, 36.0]);
    let upright = edges_where(&s, |a, b| (a.z - b.z).abs() > 1.0);
    s = fillet(&s, &upright, 22.0).unwrap().solid;
    let rim = edges_where(&s, |a, b| a.z > 35.9 && b.z > 35.9);
    s = fillet(&s, &rim, 6.0).unwrap().solid;
    let mut tools = Vec::new();
    for i in 0..8 {
        for j in 0..5 {
            let at = [40.0 + 10.0 * i as f64, 30.0 + 10.0 * j as f64, -1.0];
            tools.push(cyl(at, 1.5, 40.0));
        }
    }
    for j in 0..4 {
        tools.push(bx([22.0, 25.0 + 14.0 * j as f64, -1.0], [8.0, 5.0, 40.0]));
    }
    one(subtract(
        &s,
        &Solid::side_by_side(&tools.iter().collect::<Vec<_>>()),
    ))
}

#[test]
#[ignore = "a measurement"]
fn time_of_a_shell_with_many_faces() {
    let s = timed("case", device_case);
    let floor = (0..s.faces.len())
        .find(|&f| {
            s.faces[f]
                .plane()
                .is_some_and(|p| s.faces[f].normal(DVec2::ZERO).z < -0.9 && p.origin.z.abs() < 1e-9)
        })
        .unwrap();
    let spec = ShellSpec::new(1.5, 0.0).with_removed(vec![floor]);
    let r = timed("shell", || shell(&s, &spec).unwrap());
    println!(
        "on shell: {} faces, volume {:.9}",
        r.solid.faces.len(),
        volume(&r.solid)
    );
    timed("shell again, thicker", || {
        shell(
            &s,
            &ShellSpec::new(1.6, 0.0).with_removed(spec.remove.clone()),
        )
        .unwrap()
    });
}

/// A blade standing out along +x from `r0` to `r1`, twisted and swept.
fn blade(r0: f64, r1: f64) -> Solid {
    let section = |k: usize| {
        let t = k as f64 / 3.0;
        let (x, turn, chord) = (r0 + (r1 - r0) * t, 0.5 + 0.5 * t, 14.0 - 4.0 * t);
        let at = |c: f64, h: f64| {
            let (s, co) = turn.sin_cos();
            DVec3::new(
                x,
                chord * (c * s - h * co),
                15.0 + chord * (c * co + h * s) + 3.0 * t * t,
            )
        };
        let side = |up: f64| {
            let pts: Vec<DVec3> = (0..=6)
                .map(|i| {
                    let c = i as f64 / 6.0;
                    let c = if up > 0.0 { c } else { 1.0 - c };
                    let camber = 0.12 * 4.0 * c * (1.0 - c);
                    at(c - 0.5, camber + up * (0.02 + 0.16 * c * (1.0 - c)))
                })
                .collect();
            BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap()
        };
        let (top, bottom) = (side(1.0), side(-1.0));
        let nose = BsplineCurve::line_segment(top.end(), bottom.start(), 0.0, 1.0).unwrap();
        let tail = BsplineCurve::line_segment(bottom.end(), top.start(), 0.0, 1.0).unwrap();
        LoftSection::new(vec![top, nose, bottom, tail])
    };
    let sections: Vec<LoftSection> = (0..4).map(section).collect();
    loft(&sections, &LoftSpec::new(Coupling::Ratio))
        .unwrap()
        .solid
}

fn wheel(blades: usize) -> (Solid, Vec<Solid>) {
    let hub = cyl([0.0; 3], 24.0, 30.0);
    let first = blade(20.0, 60.0);
    let copies = (0..blades)
        .map(|k| {
            let turn = TAU * k as f64 / blades as f64;
            first.transformed(&Transform::rotation(DVec3::ZERO, DVec3::Z, turn).unwrap())
        })
        .collect();
    (hub, copies)
}

/// The hub crosses the narrow edges of the blade between two of the lines
/// they are solved along.
#[test]
fn a_twisted_blade_joins_its_hub() {
    let (hub, blades) = wheel(1);
    let s = one(unite(&hub, &blades[0]));
    let apart = volume(&hub) + volume(&blades[0]);
    assert!(volume(&s) > volume(&hub) && volume(&s) < apart);
}

#[test]
#[ignore = "a measurement"]
fn time_of_a_wheel_of_blades_and_its_holes() {
    let (hub, blades) = timed("blades", || wheel(14));
    let together = timed("wheel, blades together", || {
        one(unite(
            &hub,
            &Solid::side_by_side(&blades.iter().collect::<Vec<_>>()),
        ))
    });
    let mut s = hub.clone();
    timed("wheel, one blade after the other", || {
        for b in &blades {
            s = one(unite(&s, b));
        }
    });
    println!(
        "on wheel: {} faces, volumes {:.9} {:.9}",
        s.faces.len(),
        volume(&together),
        volume(&s)
    );
    let bore = timed("bore", || {
        one(subtract(&s, &cyl([0.0, 0.0, -1.0], 8.0, 40.0)))
    });
    let mut holed = bore;
    timed("six small holes, one by one", || {
        for k in 0..6 {
            let a = TAU * k as f64 / 6.0;
            let at = [14.0 * a.cos(), 14.0 * a.sin(), -1.0];
            holed = one(subtract(&holed, &cyl(at, 2.0, 40.0)));
        }
    });
    timed("check", || check_solid(&holed).unwrap());
    println!("on holed: volume {:.9}", volume(&holed));
}

/// A free-form sheet of `size`, bulging by `h` and waved along x.
pub(super) fn sheet(size: DVec2, h: f64, lift: f64) -> Solid {
    let at = |u: f64, v: f64| {
        DVec3::new(
            size.x * (u - 0.5),
            size.y * (v - 0.5),
            lift + h * (1.0 - (2.0 * v - 1.0).powi(2)) + 0.3 * h * (TAU * u).sin(),
        )
    };
    let curve = |p: &dyn Fn(f64) -> DVec3| {
        let pts: Vec<DVec3> = (0..=8).map(|k| p(k as f64 / 8.0)).collect();
        BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap()
    };
    let patch = coons(
        &curve(&|t| at(t, 0.0)),
        &curve(&|t| at(t, 1.0)),
        &curve(&|t| at(0.0, t)),
        &curve(&|t| at(1.0, t)),
    )
    .unwrap();
    grid_sheet(&[vec![patch]], false, false).unwrap()
}

/// A free-form cutter standing across the sheet.
fn cutter_across() -> Solid {
    let turn = Transform::rotation(DVec3::ZERO, DVec3::Y, 1.45).unwrap();
    sheet(DVec2::new(120.0, 140.0), 20.0, 0.0).transformed(&turn)
}

/// The edge of the cut is a traced curve, which its wall follows.
#[test]
fn a_sheet_trimmed_by_a_free_form_one_is_thickened() {
    let s = sheet(DVec2::new(240.0, 90.0), 14.0, 0.0);
    let part = split(&s, &cutter_across(), Keep::Front).unwrap().body;
    let t = thicken(&part, 1.0, 1.0).unwrap();
    let area = crate::measure::face_properties(&part, 0).unwrap().area;
    let v = volume(&t.solid);
    assert!((v / (2.0 * area) - 1.0).abs() < 1e-3, "{v} over {area}");
}

#[test]
#[ignore = "a measurement"]
fn time_of_free_form_sheets() {
    let s = sheet(DVec2::new(240.0, 90.0), 14.0, 0.0);
    let t = timed("thicken", || thicken(&s, 1.5, 0.5).unwrap());
    println!("on thick: volume {:.9}", volume(&t.solid));
    let cutter = cutter_across();
    let half = timed("split by a free-form sheet", || {
        split(&s, &cutter, Keep::Front).unwrap().body
    });
    let plane = crate::boolean::split::plane_cutter(DVec3::Y * 21.0, DVec3::Y, &half).unwrap();
    let part = timed("split by a plane", || {
        split(&half, &plane, Keep::Back).unwrap().body
    });
    let t = timed("thicken the trimmed sheet", || thicken(&part, 1.0, 1.0));
    match t {
        Ok(t) => println!("on trimmed: volume {:.9}", volume(&t.solid)),
        Err(e) => println!("on trimmed: {e}"),
    }
}

#[test]
#[ignore = "a measurement"]
fn time_of_the_triangles_of_a_fuselage() {
    let ring = |x: f64, a: f64, b: f64| {
        let c = Curve::Ellipse(crate::curve::Ellipse {
            center: DVec3::new(x, 0.0, 0.1 * b),
            x: DVec3::Y,
            y: DVec3::Z,
            a,
            b,
        });
        LoftSection::new(vec![
            crate::gsd_surface::to_bspline(&(c, [0.0, TAU])).unwrap()
        ])
    };
    let sections = [
        ring(0.0, 60.0, 50.0),
        ring(300.0, 160.0, 150.0),
        ring(700.0, 230.0, 210.0),
        ring(1200.0, 235.0, 220.0),
        ring(1800.0, 200.0, 190.0),
        ring(2500.0, 60.0, 90.0),
    ];
    let s = timed("fuselage", || {
        loft(&sections, &LoftSpec::new(Coupling::Ratio))
            .unwrap()
            .solid
    });
    let m = timed("its triangles", || tessellate(&s));
    println!("on fuselage: {} triangles", m.tris.len());
    let frame = Frame::new(DVec3::new(900.0, 0.0, 0.0), DVec3::Z, DVec3::X).unwrap();
    let hatch = crate::primitive::make_cylinder(&frame, 70.0, 400.0).unwrap();
    let open = timed("a hatch cut into it", || one(subtract(&s, &hatch)));
    let m = timed("the triangles with the hatch", || tessellate(&open));
    println!("on hatch: {} triangles", m.tris.len());
}

/// The skin of a wing 240 long and 90 deep: from the tail over the top, round
/// the nose and back, twisted and tapered, its tail edge left open.
pub(super) fn wing_skin() -> Solid {
    let section = |k: usize| {
        let t = k as f64 / 4.0;
        let (chord, turn) = (90.0 - 35.0 * t, 0.06 - 0.1 * t);
        let points: Vec<DVec3> = (0..=32)
            .map(|i| {
                let a = std::f64::consts::PI * (i as f64 / 16.0 - 1.0);
                let x = 0.5 * (1.0 - a.cos());
                let half = 0.6
                    * (0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                        - 0.1015 * x.powi(4));
                let z = 0.08 * x * (1.0 - x) + if a < 0.0 { half } else { -half };
                let p = DVec2::from_angle(turn).rotate(DVec2::new(x, z)) * chord;
                DVec3::new(p.x + 20.0 * t, 240.0 * t, p.y + 12.0 * t * t)
            })
            .collect();
        let outline = BsplineCurve::interpolate(&points, &Interpolation::default()).unwrap();
        let tail = BsplineCurve::line_segment(outline.end(), outline.start(), 0.0, 1.0).unwrap();
        LoftSection::new(vec![outline, tail])
    };
    let sections: Vec<LoftSection> = (0..5).map(section).collect();
    let wing = loft(&sections, &LoftSpec::new(Coupling::Ratio))
        .unwrap()
        .solid;
    let skin = (0..wing.faces.len())
        .max_by(|&a, &b| {
            let size = |f: usize| crate::measure::face_properties(&wing, f).map_or(0.0, |p| p.area);
            size(a).total_cmp(&size(b))
        })
        .unwrap();
    crate::body::extract_faces(&wing, &[skin]).unwrap().sheet
}

#[test]
#[ignore = "a measurement"]
fn time_of_the_skin_of_a_wing() {
    let s = timed("wing skin", wing_skin);
    for (front, back) in [(1.0, 0.0), (0.0, 0.5)] {
        match timed("thicken the skin", || thicken(&s, front, back)) {
            Ok(t) => println!("on thick skin: volume {:.9}", volume(&t.solid)),
            Err(e) => println!("on thick skin: {e}"),
        }
    }
    let y = crate::boolean::split::plane_cutter(DVec3::Y * 150.0, DVec3::new(0.2, 1.0, 0.0), &s);
    let cut = timed("split the skin", || {
        split(&s, &y.unwrap(), Keep::Back).unwrap().body
    });
    match timed("thicken the cut skin", || thicken(&cut, 1.0, 0.0)) {
        Ok(t) => println!("on cut skin: volume {:.9}", volume(&t.solid)),
        Err(e) => println!("on cut skin: {e}"),
    }
}

/// A ball cut into the free-form top, cold (every crossing of two surfaces
/// traced) and warm (found in the cache).
#[test]
#[ignore = "a measurement"]
fn time_of_a_cut_through_a_free_form_face() {
    let block = sample_block();
    for k in 0..3 {
        // A new ball each round (a new key), then the same one again.
        let at = crate::testing::at(9.0 + 0.1 * k as f64, 8.0, 9.0);
        let ball = crate::primitive::make_sphere(&at, 3.5).unwrap();
        timed("a ball, cold", || one(subtract(&block, &ball)));
        timed("the same, warm", || one(subtract(&block, &ball)));
    }
}
