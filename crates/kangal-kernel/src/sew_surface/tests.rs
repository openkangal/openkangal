// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sew Surface on realistic parts: a dome sewn on a housing's lid, a
//! dent sewn into it, a boss sewn on a shaft (a boundary on a curved
//! face), a shaft flattened by a sheet whose boundary runs round it.

use super::*;
use crate::body::extract_faces;
use crate::geom::{Frame, Plane};
use crate::primitive::{make_box, make_cylinder, make_sphere};
use crate::profile::{Path, Seg};
use crate::revolve::revolve_sheet;
use crate::surface::Surface;
use crate::tess::tessellate_with;
use std::f64::consts::{PI, TAU};

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

fn vol(s: &Solid) -> f64 {
    tessellate_with(s, 512).volume()
}

/// A housing 40 x 40 x 20 with its lid at z = 20.
fn housing() -> Solid {
    make_box(&at(-20.0, -20.0, 0.0), 40.0, 40.0, 20.0).unwrap()
}

/// A spherical cap of radius 12.5 over the circle of radius 10 at z = 20
/// (height 5): up when `up`, else down into the housing.
fn cap(up: bool) -> Solid {
    let s = if up { 1.0 } else { -1.0 };
    // In the XZ plane: the arc from (10, 20) to the pole (0, 20 ± 5),
    // centre (0, 20 ∓ 7.5).
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let path = Path {
        points: vec![DVec2::new(10.0, 20.0), DVec2::new(0.0, 20.0 + 5.0 * s)],
        segs: vec![Seg::Arc {
            center: DVec2::new(0.0, 20.0 - 7.5 * s),
            radius: 12.5,
            ccw: up,
        }],
        src: vec![0],
        closed: false,
    };
    let (sheet, _) =
        revolve_sheet(&plane, &[path], DVec2::ZERO, DVec2::new(0.0, 1.0), TAU).unwrap();
    sheet
}

/// The cap's volume: π h² (3R - h) / 3.
fn cap_volume() -> f64 {
    PI * 25.0 * (3.0 * 12.5 - 5.0) / 3.0
}

fn sheet_of(solid: &Solid, keep: impl Fn(&Surface) -> bool) -> Solid {
    let faces: Vec<FaceId> = (0..solid.faces.len())
        .filter(|&f| keep(&solid.faces[f].surface))
        .collect();
    extract_faces(solid, &faces).unwrap().sheet
}

#[test]
fn a_dome_sewn_on_a_housing_lid_adds_the_cap() {
    let body = housing();
    let made = sew_surface(&body, &cap(true), Keep::Front).unwrap();
    assert!(made.added);
    let grown = vol(&made.solid) - vol(&body);
    assert!(
        (grown - cap_volume()).abs() < 5e-3 * cap_volume(),
        "{grown} against {}",
        cap_volume()
    );
    // The dome is a face of the result, the lid is split by it.
    let faces = &made.history.faces;
    assert!(faces.iter().any(|o| o.source.operand == Operand::B));
    assert!(faces
        .iter()
        .any(|o| o.source.operand == Operand::A && o.split));
    assert_eq!(faces.len(), made.solid.faces.len());
}

#[test]
fn a_dent_sewn_into_a_housing_lid_removes_the_cap() {
    let body = housing();
    let made = sew_surface(&body, &cap(false), Keep::Front).unwrap();
    assert!(!made.added);
    let lost = vol(&body) - vol(&made.solid);
    assert!((lost - cap_volume()).abs() < 5e-3 * cap_volume(), "{lost}");
}

/// A shaft of radius 20 and a ball of radius 8 centred on its skin.
fn shaft_and_ball() -> (Solid, Solid) {
    (
        make_cylinder(&at(0.0, 0.0, 0.0), 20.0, 40.0).unwrap(),
        make_sphere(&at(20.0, 0.0, 20.0), 8.0).unwrap(),
    )
}

/// The part of the ball's skin outside (or inside) the shaft: a sheet
/// whose boundary lies on the shaft's cylinder.
fn ball_part(outside: bool) -> Solid {
    let (_, ball) = shaft_and_ball();
    let skin = sheet_of(&ball, |_| true);
    let long = make_cylinder(&at(0.0, 0.0, -10.0), 20.0, 60.0).unwrap();
    let wall = sheet_of(&long, |s| matches!(s, Surface::Cylinder(_)));
    let keep = if outside { Keep::Front } else { Keep::Back };
    split(&skin, &wall, keep).unwrap().body
}

#[test]
fn a_boss_sewn_on_a_shaft_adds_the_ball_outside_it() {
    let (shaft, ball) = shaft_and_ball();
    let made = sew_surface(&shaft, &ball_part(true), Keep::Front).unwrap();
    assert!(made.added);
    let united = boolean::unite(&shaft, &ball).unwrap();
    let want = vol(united.solid().unwrap());
    let got = vol(&made.solid);
    assert!(
        (got - want).abs() < 5e-3 * (want - vol(&shaft)),
        "{got} {want}"
    );
}

#[test]
fn a_pocket_sewn_into_a_shaft_removes_the_ball_inside_it() {
    let (shaft, ball) = shaft_and_ball();
    let made = sew_surface(&shaft, &ball_part(false), Keep::Front).unwrap();
    assert!(!made.added);
    let cut = boolean::subtract(&shaft, &ball).unwrap();
    let want = vol(cut.solid().unwrap());
    let got = vol(&made.solid);
    assert!(
        (got - want).abs() < 5e-3 * (vol(&shaft) - want),
        "{got} {want}"
    );
}

#[test]
fn a_sheet_through_the_housing_keeps_one_side() {
    let body = housing();
    // A plate at z = 8 larger than the housing, normal up.
    let plate = crate::body::surface_patch(
        &Surface::Plane(Plane {
            origin: DVec3::new(0.0, 0.0, 8.0),
            x: DVec3::X,
            y: DVec3::Y,
        }),
        [-30.0, 30.0],
        [-30.0, 30.0],
    )
    .unwrap();
    let up = sew_surface(&body, &plate, Keep::Front).unwrap();
    assert!((vol(&up.solid) - 40.0 * 40.0 * 12.0).abs() < 1e-3 * 19200.0);
    let down = sew_surface(&body, &plate, Keep::Back).unwrap();
    assert!((vol(&down.solid) - 40.0 * 40.0 * 8.0).abs() < 1e-3 * 12800.0);
}

#[test]
fn a_flat_cut_whose_boundary_runs_round_the_shaft_splits_it() {
    let (shaft, _) = shaft_and_ball();
    // The plane x = 15 inside the shaft: its boundary lies on the
    // cylinder and on both end faces.
    let h = (400.0f64 - 225.0).sqrt();
    let plate = crate::body::surface_patch(
        &Surface::Plane(Plane {
            origin: DVec3::new(15.0, 0.0, 0.0),
            x: DVec3::Y,
            y: DVec3::Z,
        }),
        [-h, h],
        [0.0, 40.0],
    )
    .unwrap();
    // The plate's normal is +X (Y × Z): Front would keep the small
    // segment beyond x = 15, Back keeps the rest.
    let made = sew_surface(&shaft, &plate, Keep::Back).unwrap();
    let theta = (15.0f64 / 20.0).acos();
    let segment = 400.0 * (theta - theta.sin() * theta.cos()) * 40.0;
    let want = vol(&shaft) - segment;
    assert!(
        (vol(&made.solid) - want).abs() < 2e-3 * want,
        "{}",
        vol(&made.solid)
    );
}

#[test]
fn a_boundary_floating_inside_the_body_is_refused() {
    let body = housing();
    // A cap lowered by 3: its boundary circle is inside the housing.
    let sunk = cap(true).transformed(&crate::transform::Transform::translation(DVec3::new(
        0.0, 0.0, -3.0,
    )));
    assert_eq!(
        sew_surface(&body, &sunk, Keep::Front).unwrap_err(),
        SewError::Inside
    );
}

#[test]
fn a_solid_as_surface_is_refused() {
    let body = housing();
    assert_eq!(
        sew_surface(&body, &housing(), Keep::Front).unwrap_err(),
        SewError::Kind
    );
}

/// The boss of the notes: radius 10 square to a shaft of radius 30, its flat
/// top 40 from the axis.
#[test]
fn a_round_boss_with_a_flat_top_is_sewn_on_a_shaft() {
    let shaft = make_cylinder(&at(0.0, 0.0, -50.0), 30.0, 100.0).unwrap();
    let across = Frame {
        origin: DVec3::new(5.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let boss = make_cylinder(&across, 10.0, 35.0).unwrap();
    let cut = |s: &Solid| {
        let wall = sheet_of(&shaft, |s| matches!(s, Surface::Cylinder(_)));
        split(s, &wall, Keep::Front).unwrap().body
    };
    // Its wall outside the shaft and its top, one sheet.
    let far = |s: &Solid| -> Solid {
        let kept: Vec<FaceId> = (0..s.faces.len())
            .filter(|&f| s.faces[f].plane().is_none_or(|p| p.origin.x > 20.0))
            .collect();
        extract_faces(s, &kept).unwrap().sheet
    };
    let sheet = cut(&far(&boss));
    let made = sew_surface(&shaft, &sheet, Keep::Front).unwrap();
    assert!(made.added);
    let volume = |s: &Solid| crate::measure::solid_properties(s).unwrap().volume;
    let grown = volume(&made.solid) - volume(&shaft);
    assert!((grown - 3274.3768).abs() < 0.04, "{grown}");
    let border: f64 = (sheet.free_edges().iter())
        .map(|&e| {
            let e = &sheet.edges[e];
            crate::wireframe::length(&e.curve, e.t0, e.t1)
        })
        .sum();
    assert!((border - 63.2917).abs() < 1e-3, "{border}");
}

/// A bowl beside a hump, one sheet with its border on the lid: material comes
/// in one place and goes in the other.
#[test]
fn a_sheet_over_and_under_the_lid_adds_and_removes() {
    use crate::bspline::{BsplineSurface, FitTarget, KnotSpace};
    let body = housing();
    let half = 15.0;
    let point = |uv: DVec2| {
        let (x, y) = (uv.x, uv.y);
        // Nothing at the border, up on one side and down on the other.
        let rim = (1.0 - (x / half).powi(2)) * (1.0 - (y / half).powi(2));
        DVec3::new(x, y, 20.0 + (4.0 * x / half + 1.0) * rim)
    };
    let space = || KnotSpace::uniform(3, -half, half, 1, false).unwrap();
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    let fit = BsplineSurface::approximate(&target, space(), space(), 1e-7).unwrap();
    let sheet = crate::body::surface_patch(
        &Surface::Bspline(std::sync::Arc::new(fit.surface)),
        [-half, half],
        [-half, half],
    )
    .unwrap();
    let made = sew_surface(&body, &sheet, Keep::Front).unwrap();
    let volume = |s: &Solid| crate::measure::solid_properties(s).unwrap().volume;
    // The odd part gives nothing, the even one (2 * 15 * 2/3)^2.
    let change = volume(&made.solid) - volume(&body);
    assert!((change - 400.0).abs() < 1e-2, "{change}");
}
