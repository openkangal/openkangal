// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::area::{Area, Loop};
use crate::net::{Drape, Net};
use crate::test_skins::{area, channel_skin, close, cylinder, plate, skin, sphere, v};
use glam::DVec3;
use std::f64::consts::FRAC_PI_2;

#[test]
fn a_flat_ply_is_its_own_pattern() {
    let s = skin(&plate(200.0, 100.0));
    let around = |c: &[[f64; 2]]| {
        let c: Vec<DVec3> = c.iter().map(|[x, y]| v(*x, *y, 0.0)).collect();
        Loop::through(&s, &c, 7.0).unwrap()
    };
    let outer = around(&[[0.0, 0.0], [120.0, 0.0], [120.0, 60.0], [0.0, 60.0]]);
    let hole = around(&[[80.0, 20.0], [100.0, 20.0], [100.0, 40.0], [80.0, 40.0]]);
    let a = Area::new(&s, vec![outer, hole]).unwrap();
    let how = Drape {
        seed: v(20.0, 30.0, 0.0),
        along: v(0.0, 1.0, 0.0),
        mesh: 9.0,
    };
    let n = Net::drape(&s, &a, &how).unwrap();
    let p = n.pattern(&a).unwrap().to_cut().unwrap();
    close(p.area(), 7200.0 - 400.0, 1e-6);
    // The warp runs along y of the plate.
    let [low, high] = p.bounds();
    close(high.x - low.x, 60.0, 1e-8);
    close(high.y - low.y, 120.0, 1e-8);
    assert!(p.fits(120.001) && !p.fits(119.0));
    let c = n.cloth(&p).unwrap();
    close(c.area, 6800.0, 1e-6);
    // By hand: the hole taken out of the rectangle.
    close(c.centre.x, (7200.0 * 60.0 - 400.0 * 90.0) / 6800.0, 1e-6);
    close(c.centre.y, 30.0, 1e-6);
    // There and back.
    let (_, at) = n.flat(v(50.0, 10.0, 0.0)).unwrap();
    assert!(n.lifted(at).unwrap().distance(v(50.0, 10.0, 0.0)) < 1e-9);
}

#[test]
fn a_rolled_ply_keeps_its_area() {
    let s = skin(&cylinder(50.0, 2.5, 100.0));
    let at = |u: f64, z: f64| v(50.0 * u.cos(), 50.0 * u.sin(), z);
    let mut around: Vec<DVec3> = (0..=10)
        .map(|n| at(0.2 + 0.2 * f64::from(n), 10.0))
        .collect();
    around.extend((0..=10).rev().map(|n| at(0.2 + 0.2 * f64::from(n), 90.0)));
    let a = area(&s, &around);
    let how = Drape {
        seed: at(1.0, 40.0),
        along: v(-1.0, 0.0, 1.0),
        mesh: 2.0,
    };
    let n = Net::drape(&s, &a, &how).unwrap();
    let p = n.pattern(&a).unwrap().to_cut().unwrap();
    let wanted = 50.0 * 2.0 * 80.0;
    close(p.area() / wanted, 1.0, 1e-3);
    close(n.cloth(&p).unwrap().area / wanted, 1.0, 1e-3);

    let (s, all) = channel_skin(60.0);
    let how = Drape {
        seed: v(0.0, 30.0, 0.0),
        along: DVec3::Y,
        mesh: 1.0,
    };
    let n = Net::drape(&s, &all, &how).unwrap();
    let wanted = 60.0 * (10.0 + 2.0 * 25.0 + 10.0 * FRAC_PI_2);
    close(
        n.pattern(&all).unwrap().to_cut().unwrap().area() / wanted,
        1.0,
        5e-3,
    );
}

/// Sheared cloth covers less than it is: mesh by mesh the cosine of the shear.
#[test]
fn a_sphere_needs_more_cloth_than_it_shows() {
    let r = 100.0;
    let s = skin(&sphere(r));
    let corner = |y: f64, z: f64| v((r * r - y * y - z * z).sqrt(), y, z);
    let a = area(
        &s,
        &[
            corner(-55.0, -55.0),
            corner(55.0, -55.0),
            corner(55.0, 55.0),
            corner(-55.0, 55.0),
        ],
    );
    let how = Drape {
        seed: v(r, 0.0, 0.0),
        along: DVec3::Y,
        mesh: 2.5,
    };
    let n = Net::drape(&s, &a, &how).unwrap();
    let cloth = n
        .cloth(&n.pattern(&a).unwrap().to_cut().unwrap())
        .unwrap()
        .area;
    let shown: f64 = n
        .cells()
        .iter()
        .filter(|c| a.contains(c.middle(), c.corners[0].normal))
        .map(|c| 2.5 * 2.5 * c.shear.to_radians().cos())
        .sum();
    // The sides are straight ahead on the sphere: great circles, which leave the
    // square seen from the front. A pyramid from the centre through them cuts
    // out four times the arc sine of t² / (1 + t²), t its slope.
    let slope = 55.0f64.powi(2) / (r * r - 2.0 * 55.0f64.powi(2));
    let wanted = 4.0 * r * r * (slope / (1.0 + slope)).asin();
    println!("skin {wanted}, shown {shown}, cloth {cloth}");
    close(shown / wanted, 1.0, 0.02);
    // The ratio is that of a separate script, the same with a mesh of 2.5 and 1.
    close(cloth / wanted, 1.0085, 1e-3);
}
