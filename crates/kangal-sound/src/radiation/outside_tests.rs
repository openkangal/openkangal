// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::hand::on_axis;
use crate::radiation::{ball, disc};
use kangal_linsolve::never;

fn unit() -> Medium {
    Medium::new(1.0, 1.0)
}

fn even(skin: &Skin) -> Vec<c64> {
    vec![c64::new(1.0, 0.0); skin.pieces.len()]
}

fn breathes(skin: &Skin, ka: f64) -> Radiator<'_> {
    Radiator::of(skin, unit(), even(skin), ka / TAU, &never).unwrap()
}

/// `p = p(a) a/r e^(-jk(r-a))`, and the power through any ball around it.
#[test]
fn the_sound_of_a_ball_falls_with_the_distance() {
    let ka = 2.0;
    let off = |skin: &Skin| {
        let area: f64 = skin.pieces.iter().map(|p| p.area).sum();
        let known = 0.5 * ka * ka / (1.0 + ka * ka) * area;
        breathes(skin, ka).power() / known - 1.0
    };
    let skin = Skin::of(&ball([0.0; 3], 1.0, 2), Around::Free).unwrap();
    // Flat triangles with one value each: the error goes with their size. The
    // same equations put together outside this program give 6.2 % for 80 of
    // them, 3.4 % for 320 and 1.8 % for 1280.
    let finer = Skin::of(&ball([0.0; 3], 1.0, 3), Around::Free).unwrap();
    let (coarse, fine) = (off(&skin), off(&finer));
    assert!(fine.abs() < 0.02, "{fine}");
    assert!(fine.abs() < 0.6 * coarse.abs(), "{coarse} {fine}");
    let r = breathes(&skin, ka);
    let near = r.at(&[[1.5, 0.0, 0.0]])[0] * 1.5 * c64::from_polar(1.0, ka * 0.5);
    let far = r.at(&[[0.0, 0.0, 40.0]])[0] * 40.0 * c64::from_polar(1.0, ka * 39.0);
    assert!((near - far).norm() < 0.01 * far.norm());
    let limit = r.far(&[[0.0, 0.0, 1.0]])[0] * c64::from_polar(1.0, -ka);
    assert!((limit - far).norm() < 0.01 * far.norm());
    // The power as it goes through the far ball.
    let around = ball([0.0; 3], 1.0, 2);
    let mut through = 0.0;
    let mut whole = 0.0;
    let pieces: Vec<_> = around.pieces().collect();
    let directions: Vec<V3> = pieces
        .iter()
        .map(|p| p.centre.map(|v| v / dot(p.centre, p.centre).sqrt()))
        .collect();
    for (p, piece) in r.far(&directions).iter().zip(&pieces) {
        through += 0.5 * p.norm_sqr() * piece.area;
        whole += piece.area;
    }
    let through = through * 4.0 * PI / whole;
    assert!((through / r.power() - 1.0).abs() < 0.02);
}

/// The upper half of a ball on a hard floor is as loud as the whole ball.
#[test]
fn a_floor_is_a_mirror() {
    let whole = ball([0.0; 3], 1.0, 2);
    let free = Skin::of(&whole, Around::Free).unwrap();
    let mut half = whole.clone();
    // What was below is pressed flat onto the floor and drops out.
    for p in &mut half.points {
        p[2] = p[2].max(0.0);
    }
    let floor = Around::Plane {
        point: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        hard: true,
    };
    let half = Skin::of(&half, floor).unwrap();
    let at = [[2.0, 0.5, 1.0], [0.3, 0.0, 3.0]];
    let (a, b) = (breathes(&free, 1.3).at(&at), breathes(&half, 1.3));
    for (a, b) in a.iter().zip(b.at(&at)) {
        assert!((a - b).norm() < 0.06 * a.norm(), "{a} {b}");
    }
    let up = [[0.6, 0.0, 0.8]];
    let far = b.at(&[[600.0, 0.0, 800.0]])[0] * 1000.0;
    // Only the size: the middle of the half is not that of the floor.
    assert!((far.norm() / b.far(&up)[0].norm() - 1.0).abs() < 0.01);
}

#[test]
fn a_piston_has_its_pressure_on_the_axis() {
    let skin = Skin::of(&disc(1.0, 12), Around::InWall).unwrap();
    let ka = 5.0;
    let r = breathes(&skin, ka);
    for z in [0.5, 1.0, 2.0, 6.0] {
        let got = r.at(&[[0.0, 0.0, z]])[0].norm();
        let known = on_axis(ka, 1.0, z);
        assert!((got - known).abs() < 0.02, "{z}: {got} for {known}");
    }
    // Along the wall it is quieter than straight ahead.
    let far = r.far(&[[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]);
    assert!(far[1].norm() < 0.3 * far[0].norm());
}

#[test]
fn points_inside_are_found() {
    let skin = Skin::of(&ball([0.0; 3], 1.0, 1), Around::Free).unwrap();
    let points = [[0.0, 0.1, 0.5], [0.0, 0.0, 1.2], [3.0, 0.0, 0.0]];
    assert_eq!(inside(&skin, &points), [true, false, false]);
    let wall = Skin::of(&disc(1.0, 2), Around::InWall).unwrap();
    assert_eq!(
        inside(&wall, &[[0.0, 0.0, -1.0], [0.0, 0.0, 1.0]]),
        [true, false]
    );
}
