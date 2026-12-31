// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::area::{Area, Loop, Side};
use crate::error::LayupError;
use crate::rosette::Rosette;
use crate::sample::Laid;
use crate::skin::Skin;
use crate::solid::{solid, Body};
use crate::test_skins::{
    area, carbon, channel_row, channel_skin, close, cylinder, plate, rectangle, skin, sphere, v,
};
use crate::zones::{plies, LaidPly, RunOut, Zone};
use glam::DVec3;
use kangal_composite::{Layer, Stack};
use kangal_kernel::measure::{sheet_properties, solid_properties};

fn body(s: &Skin, own: &[LaidPly]) -> Result<Body, LayupError> {
    solid(&Laid {
        skin: s,
        plies: own,
        materials: &[carbon()],
        rosette: &Rosette::Direction(DVec3::X),
        cloths: &[],
        thicker_by_shear: false,
        slant: 0.0,
    })
}

fn zones(s: &Skin, zones: &[(Area, &str)]) -> Vec<LaidPly> {
    let own: Vec<Zone> = zones
        .iter()
        .map(|(area, written)| Zone {
            area: area.clone(),
            stack: Stack::read(written, 0).unwrap(),
        })
        .collect();
    plies(s, &own, &[carbon()], &RunOut::default()).unwrap()
}

#[test]
fn a_plate_with_a_pad_has_the_volume_of_its_plies() {
    let s = skin(&plate(200.0, 200.0));
    let outer = rectangle(&s, [0.0, 200.0], [0.0, 200.0]);
    let pad = rectangle(&s, [60.0, 140.0], [80.0, 120.0]);
    let rest = Area::new(&s, vec![outer.loops[0].clone(), pad.loops[0].clone()]).unwrap();
    let own = zones(&s, &[(pad, "[45/-45/0/90]s"), (rest, "[45/-45]s")]);
    let b = body(&s, &own).unwrap();
    let wanted = 0.25 * (4.0 * 40_000.0 + 2.0 * 6_000.0 + 2.0 * 3_200.0);
    close(
        solid_properties(&b.solid).unwrap().volume,
        wanted,
        1e-6 * wanted,
    );
    // Plate, step and pad seen from above cover the plate once.
    assert_eq!(b.top.len(), 3);
    let top = b.top_surface().unwrap();
    close(sheet_properties(&top).unwrap().area, 40_000.0, 1e-3);
}

#[test]
fn a_tube_wall_with_two_zones() {
    let s = skin(&cylinder(50.0, 2.0, 200.0));
    let at = |u: f64, z: f64| v(50.0 * u.cos(), 50.0 * u.sin(), z);
    let part = |low: f64, high: f64| {
        let row = |z: f64| (0..=8).map(move |n| at(0.25 * f64::from(n), z));
        let mut c: Vec<DVec3> = row(low).collect();
        c.extend(row(high).collect::<Vec<_>>().into_iter().rev());
        area(&s, &c)
    };
    let own = zones(
        &s,
        &[
            (part(0.0, 100.0), "[45/-45/0]s"),
            (part(100.0, 200.0), "[45/-45]s"),
        ],
    );
    let b = body(&s, &own).unwrap();
    let ring = |t: f64, height: f64| 0.5 * 2.0 * ((50.0 + t).powi(2) - 2500.0) * height;
    let wanted = ring(1.5, 100.0) + ring(1.0, 100.0);
    close(
        solid_properties(&b.solid).unwrap().volume,
        wanted,
        1e-5 * wanted,
    );
}

/// Web, corners and flanges of a channel, plies over all of it: many faces.
#[test]
fn a_channel_of_whole_plies() {
    let length = 60.0;
    let (s, _) = channel_skin(length);
    let all = Area::whole(&s, 0.01).unwrap();
    let own: Vec<LaidPly> = [45.0, -45.0, -45.0, 45.0]
        .map(|angle| LaidPly {
            layer: Layer::new(0, angle),
            area: all.clone(),
        })
        .to_vec();
    let b = body(&s, &own).unwrap();
    // Laid inside by 1 mm: the corners shrink from radius 5 to 4.
    let corners = 2.0 * 0.25 * std::f64::consts::PI * (25.0 - 16.0);
    let wanted = length * (10.0 + 2.0 * 25.0 + corners);
    let volume = solid_properties(&b.solid).unwrap().volume;
    close(volume, wanted, 1e-5 * wanted);
    let top = sheet_properties(&b.top_surface().unwrap()).unwrap().area;
    let wanted = length * (60.0 + 4.0 * std::f64::consts::PI);
    close(top, wanted, 1e-4 * wanted);
}

#[test]
fn plies_that_cross_are_as_thick_as_both() {
    let s = skin(&plate(200.0, 100.0));
    let ply = |x: [f64; 2], y: [f64; 2]| LaidPly {
        layer: Layer::new(0, 0.0),
        area: rectangle(&s, x, y),
    };
    let cross = [
        ply([0.0, 200.0], [30.0, 60.0]),
        ply([80.0, 120.0], [0.0, 100.0]),
    ];
    let b = body(&s, &cross).unwrap();
    let volume = solid_properties(&b.solid).unwrap().volume;
    close(volume, 0.25 * (200.0 * 30.0 + 40.0 * 100.0), 1e-3);
}

/// A triangle on a ball: bounded by no lines of its parameters.
#[test]
fn a_ply_of_any_shape_on_a_ball() {
    let r = 100.0;
    let round = skin(&sphere(r));
    let on = |p: DVec3| p.normalize() * r;
    let corners = [v(1.0, -0.5, -0.5), v(1.0, 0.5, -0.5), v(1.0, 0.0, 0.6)].map(on);
    // Along great circles, whose angles give the size of the triangle.
    let side = |a: DVec3, b: DVec3| (0..24).map(move |n| on(a.lerp(b, f64::from(n) / 24.0)));
    let [a, b, c] = corners;
    let sides: Vec<Side> = [(a, b), (b, c), (c, a)]
        .map(|(p, q)| Side {
            points: side(p, q).chain([q]).collect(),
        })
        .to_vec();
    let own = LaidPly {
        layer: Layer::new(0, 0.0),
        area: Area::new(&round, vec![Loop::new(sides).unwrap()]).unwrap(),
    };
    let angle = |p: DVec3, q: DVec3, t: DVec3| {
        let flat = |to: DVec3| to.reject_from(p);
        flat(q).angle_between(flat(t))
    };
    let turned = angle(a, b, c) + angle(b, c, a) + angle(c, a, b) - std::f64::consts::PI;
    let outwards = round.at(a, None).normal.dot(a) > 0.0;
    let to = if outwards { r + 0.25 } else { r - 0.25 };
    let wanted = turned * (to.powi(3) - r.powi(3)).abs() / 3.0;
    let made = body(&round, &[own]).unwrap();
    let volume = solid_properties(&made.solid).unwrap().volume;
    close(volume, wanted, 1e-3 * wanted);
    assert_eq!((made.top.len(), made.bottom.len()), (1, 1));
}

/// A strip across web, corners and flanges of a channel.
#[test]
fn a_part_of_a_skin_of_several_faces() {
    let (s, all) = channel_skin(60.0);
    let mut pieces = vec![all.clone()];
    for y in [20.0, 45.0] {
        let each = pieces.iter().map(|p| {
            p.divided(
                &s,
                &Side {
                    points: channel_row(y),
                },
                0.01,
            )
            .unwrap()
        });
        pieces = each.flatten().collect();
    }
    assert_eq!(pieces.len(), 3);
    let strip = pieces
        .into_iter()
        .find(|p| p.loops[0].points().all(|p| p.y > 19.0 && p.y < 46.0));
    let own = LaidPly {
        layer: Layer::new(0, 0.0),
        area: strip.unwrap(),
    };
    let made = body(&s, &[own]).unwrap();
    let corners = 0.5 * std::f64::consts::PI * (25.0 - 4.75f64.powi(2));
    let wanted = 25.0 * (0.25 * (10.0 + 2.0 * 25.0) + corners);
    let volume = solid_properties(&made.solid).unwrap().volume;
    close(volume, wanted, 2e-3 * wanted);
}
