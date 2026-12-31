// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::area::{Area, Loop};
use crate::draft::Draft;
use crate::error::LayupError;
use crate::hand::angle_on_sphere;
use crate::net::{Drape, Net};
use crate::rosette::Rosette;
use crate::skin::Skin;
use crate::test_blade::{arch, band, nosed, on, side_of};
use crate::test_skins::{
    area, channel_skin, close, cone, cylinder, plate, rectangle, skin, sphere, v,
};
use glam::{DVec2, DVec3};
use kangal_kernel::body::surface_patch;
use kangal_kernel::curve::{Curve, Line};
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::sheet_properties;
use kangal_kernel::surface::{Sphere, Surface};

fn drape(s: &Skin, a: &Area, seed: DVec3, along: DVec3, mesh: f64) -> Net {
    Net::drape(s, a, &Drape { seed, along, mesh }).unwrap()
}

#[test]
fn flat_and_rolled_surfaces_take_no_shear() {
    let s = skin(&plate(200.0, 100.0));
    let a = rectangle(&s, [0.0, 200.0], [0.0, 100.0]);
    let n = drape(&s, &a, v(70.0, 40.0, 0.0), v(2.0, 1.0, 0.0), 10.0);
    assert!(n.locked.is_empty());
    close(n.largest_shear(&a).unwrap().0, 0.0, 1e-9);

    // Straight threads leave the round surface by the square of the mesh.
    let s = skin(&cylinder(50.0, 2.5, 100.0));
    let at = |u: f64, z: f64| v(50.0 * u.cos(), 50.0 * u.sin(), z);
    let corners = [at(0.1, 5.0), at(0.8, 5.0), at(1.6, 5.0), at(2.4, 5.0)];
    let mut around = corners.to_vec();
    around.extend(corners.iter().rev().map(|p| *p + v(0.0, 0.0, 90.0)));
    let a = area(&s, &around);
    for along in [v(0.0, 0.0, 1.0), v(-1.0, 0.5, 1.0), v(-0.3, 0.2, 1.0)] {
        let n = drape(&s, &a, at(1.2, 50.0), along, 2.0);
        assert!(n.locked.is_empty());
        close(n.largest_shear(&a).unwrap().0, 0.0, 0.05);
    }

    let s = skin(&cone());
    let slope = 0.4f64.tan();
    let at = |u: f64, z: f64| {
        let r = 60.0 + z * slope;
        v(r * u.cos(), r * u.sin(), z)
    };
    let a = area(
        &s,
        &[
            at(0.2, 5.0),
            at(1.0, 5.0),
            at(1.8, 5.0),
            at(1.8, 110.0),
            at(1.0, 110.0),
            at(0.2, 110.0),
        ],
    );
    let n = drape(&s, &a, at(1.0, 50.0), v(0.3, 0.2, 1.0), 2.0);
    close(n.largest_shear(&a).unwrap().0, 0.0, 0.05);
}

#[test]
fn a_channel_is_laid_like_a_flat_sheet() {
    let (s, all) = channel_skin(60.0);
    // Beyond its end the channel goes on as a channel.
    for (p, normal) in [
        (v(5.0 + 3.0, 62.0, 1.0), v(-0.6, 0.0, 0.8)),
        (v(10.0, 62.0, 8.0), v(-1.0, 0.0, 0.0)),
        (v(1.0, 62.0, 0.0), v(0.0, 0.0, 1.0)),
    ] {
        for last in 0..5 {
            let spot = s.at(p, Some(last));
            close(spot.point.distance(p), 0.0, 1e-9);
            close(spot.normal.distance(normal), 0.0, 1e-9);
        }
    }
    let n = drape(&s, &all, v(0.0, 30.0, 0.0), v(1.0, 1.0, 0.0), 1.0);
    println!("sheared by {:?}", n.largest_shear(&all));
    assert!(n.locked.is_empty(), "{:?}", n.locked);
    close(n.largest_shear(&all).unwrap().0, 0.0, 0.5);
}

/// The published length at which the threads lie on each other: 1.3644².
#[test]
fn the_known_angle_ends_at_the_published_length() {
    let end = 1.3644f64.powi(2);
    assert!(angle_on_sphere(0.999 * end) > 0.0);
    assert!(angle_on_sphere(1.001 * end) < 0.0);
}

fn on_sphere(radius: f64, y: f64, z: f64) -> DVec3 {
    v((radius * radius - y * y - z * z).sqrt(), y, z)
}

/// The largest difference in degrees from the known angles.
fn off_the_known(mesh: f64) -> f64 {
    let r = 100.0;
    let s = skin(&sphere(r));
    let corner = |y: f64, z: f64| on_sphere(r, y, z);
    let a = area(
        &s,
        &[
            corner(-65.0, -65.0),
            corner(65.0, -65.0),
            corner(65.0, 65.0),
            corner(-65.0, 65.0),
        ],
    );
    let n = drape(&s, &a, v(r, 0.0, 0.0), DVec3::Y, mesh);
    let mut largest = 0.0f64;
    let mut sheared = 0.0f64;
    for c in n.cells() {
        if !a.contains(c.middle(), c.corners[0].normal) {
            continue;
        }
        let [u, w] = c.at.map(|i| (f64::from(i) + 0.5) * mesh / r);
        // Beside the threads of the seed it opens or closes by the quarter.
        let known = angle_on_sphere((u * w).abs()).to_degrees() - 90.0;
        let known = if u * w > 0.0 { known } else { -known };
        largest = largest.max((c.shear - known).abs());
        sheared = sheared.max(c.shear.abs());
    }
    assert!(sheared > 25.0, "{sheared}");
    largest
}

#[test]
fn a_sphere_shears_as_known() {
    let (coarse, fine) = (off_the_known(8.0), off_the_known(4.0));
    println!("off by {coarse} and {fine} degrees");
    assert!(fine < 0.5, "{fine}");
    assert!(coarse / fine > 3.0, "{coarse} {fine}");
}

/// A piece of a sphere between two longitudes and up to 75 degrees north and
/// south, in degrees from the seed in the middle.
fn belt(s: &Skin, r: f64, lon: i32) -> Area {
    let at = |lon: i32, lat: f64| {
        let (sl, cl) = f64::from(lon).to_radians().sin_cos();
        let (sb, cb) = lat.to_radians().sin_cos();
        v(r * cb * cl, r * cb * sl, r * sb)
    };
    let steps = lon / 10;
    let mut corners: Vec<DVec3> = (-steps..=steps).map(|n| at(10 * n, -75.0)).collect();
    corners.extend((-14..=14).map(|n| at(lon, 5.0 * f64::from(n))));
    corners.extend((-steps..=steps).rev().map(|n| at(10 * n, 75.0)));
    corners.extend((-14..=14).rev().map(|n| at(-lon, 5.0 * f64::from(n))));
    area(s, &corners)
}

#[test]
fn a_cloth_covers_half_a_sphere_from_its_top() {
    let r = 100.0;
    let s = skin(&sphere(r));
    let a = belt(&s, r, 80);
    let n = drape(&s, &a, v(r, 0.0, 0.0), v(0.0, 1.0, 1.0), 5.0);
    assert!(n.locked.is_empty(), "{:?}", n.locked);
    let shear = n.largest_shear(&a).unwrap().0;
    assert!(shear > 40.0 && shear < 90.0, "{shear}");
}

/// Farther round the threads close. Halfway between them that is at
/// `2 ∫ cos(w/2) du` up to u = 1.3644, which is 133.2 degrees.
#[test]
fn the_cloth_locks_behind_the_sphere() {
    let r = 100.0;
    let whole = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: r,
    });
    let s = skin(&surface_patch(&whole, [-2.8, 2.8], [-1.4, 1.4]).unwrap());
    let a = belt(&s, r, 150);
    let n = drape(&s, &a, v(r, 0.0, 0.0), v(0.0, 1.0, 1.0), 4.0);
    let round = |p: &DVec3| p.y.atan2(p.x).to_degrees().abs();
    let first = n
        .locked
        .iter()
        .map(|s| round(&s.point))
        .fold(f64::INFINITY, f64::min);
    println!("{} places locked, the first at {first}", n.locked.len());
    close(first, 133.2, 1.0);

    // Every point of the outline is found, on the cloth of one side or the
    // other: only the places tell that the pattern is not to be cut. At 140 the
    // outline jumps past the lock without a mesh missing in it.
    for lon in [140, 150] {
        let a = belt(&s, r, lon);
        let n = drape(&s, &a, v(r, 0.0, 0.0), v(0.0, 1.0, 1.0), 4.0);
        let refused = n.pattern(&a).and_then(Draft::to_cut).unwrap_err();
        println!("{lon}: {refused}");
        let LayupError::Locked { places } = refused else {
            panic!("{refused}");
        };
        assert!(places.iter().all(|p| round(p) > 125.0), "{places:?}");
    }
    // Before the lock it can be cut.
    let a = belt(&s, r, 120);
    let n = drape(&s, &a, v(r, 0.0, 0.0), v(0.0, 1.0, 1.0), 4.0);
    let cut = n.pattern(&a).and_then(Draft::to_cut).unwrap();
    // Between two circles of latitude, 240 of 360 degrees.
    let shown = 2.0 * r * r * 75f64.to_radians().sin() * 240f64.to_radians();
    let cloth = n.cloth(&cut).unwrap().area;
    println!("120: cloth {cloth} for {shown}");
    assert!(cloth > shown);
}

/// A lock that a hole takes out does not matter any more.
#[test]
fn a_hole_takes_the_missing_cloth_out() {
    let s = skin(&plate(100.0, 100.0));
    let all = rectangle(&s, [0.0, 100.0], [0.0, 100.0]);
    let mut n = drape(&s, &all, v(20.0, 20.0, 0.0), DVec3::X, 5.0);
    n.forget([5, 5]);
    n.locked.push(s.at(v(45.0, 45.0, 0.0), None));
    let refused = n.pattern(&all).unwrap();
    assert!(!refused.preview().is_empty());
    let middle = v(45.0, 45.0, 0.0);
    assert_eq!(refused.places()[0], middle);
    assert!(refused.places().iter().all(|p| p.distance(middle) < 10.0));
    let ring = |[a, b]: [f64; 2]| {
        let c = [v(a, a, 0.0), v(b, a, 0.0), v(b, b, 0.0), v(a, b, 0.0)];
        Loop::through(&s, &c, 5.0).unwrap()
    };
    let holed = Area::new(&s, vec![ring([0.0, 100.0]), ring([32.0, 58.0])]).unwrap();
    let cut = n.pattern(&holed).unwrap().to_cut().unwrap();
    close(
        n.cloth(&cut).unwrap().area,
        100.0 * 100.0 - 26.0 * 26.0,
        1e-6,
    );
}

#[test]
fn fibres_leave_the_rosette_on_a_sphere_only() {
    let r = 100.0;
    let s = skin(&sphere(r));
    let corner = |y: f64, z: f64| on_sphere(r, y, z);
    let a = area(
        &s,
        &[
            corner(-60.0, -60.0),
            corner(60.0, -60.0),
            corner(60.0, 60.0),
            corner(-60.0, 60.0),
        ],
    );
    let rosette = Rosette::Direction(DVec3::Y);
    let seed = s.on(v(r, 0.0, 0.0)).unwrap();
    let across = rosette.direction(&seed, 90.0).unwrap();
    close(across.dot(DVec3::Z), 1.0, 1e-12);
    let along = rosette.direction(&seed, 0.0).unwrap();
    let n = drape(&s, &a, seed.point, along, 1.0);
    let off = |y: f64, z: f64| {
        let spot = s.on(corner(y, z)).unwrap();
        let wanted = rosette.direction(&spot, 0.0).unwrap();
        n.deviation(&spot, wanted).unwrap()
    };
    // Along the first thread nothing turns; at the corner it does, mirrored.
    // The value there is that of a separate script.
    close(off(50.0, 0.0), 0.0, 1e-6);
    close(off(50.0, 50.0), 17.79, 0.3);
    close(off(50.0, 50.0), -off(-50.0, 50.0), 1e-3);
}

#[test]
fn a_rosette_follows_a_curve() {
    let s = skin(&cylinder(50.0, 2.0, 100.0));
    let axis = Curve::Line(Line::through(DVec3::ZERO, DVec3::Z));
    let along = Rosette::Along(vec![(axis, [100.0, 0.0])]);
    let spot = s.on(v(50.0, 0.0, 50.0)).unwrap();
    close(along.zero(&spot).unwrap().z, -1.0, 1e-12);
    // Out of the surface there is no direction.
    let square = Rosette::Direction(DVec3::X);
    assert!(square.zero(&spot).is_err());
}

#[test]
fn what_cannot_be_laid_is_refused() {
    let s = skin(&plate(100.0, 100.0));
    let a = rectangle(&s, [10.0, 50.0], [10.0, 50.0]);
    let how = Drape {
        seed: v(80.0, 80.0, 0.0),
        along: DVec3::X,
        mesh: 5.0,
    };
    let refused = |how: Drape| Net::drape(&s, &a, &how).unwrap_err();
    assert_eq!(refused(how), LayupError::SeedOutside);
    let seed = v(30.0, 30.0, 0.0);
    assert!(matches!(
        refused(Drape {
            seed,
            mesh: 0.0,
            ..how
        }),
        LayupError::Value(_)
    ));
    assert!(matches!(
        refused(Drape {
            seed,
            along: DVec3::Z,
            ..how
        }),
        LayupError::Value(_)
    ));
    assert_eq!(
        refused(Drape {
            seed,
            mesh: 0.01,
            ..how
        }),
        LayupError::TooFine
    );
}

/// A cloth hangs over the edges of a free-form skin, where the formula of the
/// surface curls up: it goes on flat there, and nothing locks beside the ply.
#[test]
fn a_cloth_hangs_flat_over_the_edge_of_a_loft() {
    let own = arch();
    for upper in [true, false] {
        let s = side_of(&own, upper);
        let a = Area::whole(&s, 0.01).unwrap();
        let seed = on(&s, 0.5, 0.5);
        let size = sheet_properties(s.sheet()).unwrap().area;
        for along in [DVec3::Y, v(1.0, 1.0, 0.0), v(1.0, -0.3, 0.0)] {
            let n = drape(&s, &a, seed, along, 5.0);
            let pattern = n.pattern(&a).unwrap().to_cut().unwrap();
            close(pattern.area(), size, 5e-3 * size);
            assert!(n.largest_shear(&a).unwrap().0 < 3.0);
        }
    }
}

/// The nearest crossing is found in the cubes around a place as it is among all.
#[test]
fn places_are_found_on_a_wide_net() {
    let s = side_of(&arch(), true);
    let a = Area::whole(&s, 0.01).unwrap();
    let n = drape(&s, &a, on(&s, 0.5, 0.5), DVec3::Y, 5.0);
    for (at, spot) in n.crossings().filter(|(_, spot)| spot.inside).take(200) {
        let (_, flat) = n.flat(spot.point).unwrap();
        let wanted = DVec2::new(f64::from(at[0]), f64::from(at[1])) * 5.0;
        assert!(flat.distance(wanted) < 1e-6, "{at:?}: {flat}");
    }
}

#[test]
fn the_tightest_bend_is_that_of_the_nose() {
    let s = side_of(&nosed(), true);
    let all = Area::whole(&s, 0.01).unwrap();
    let bend = s.tightest(&[&all]).unwrap();
    assert!((1.0..2.0).contains(&bend.radius), "{bend:?}");
    assert!(bend.at.x < 2.0);
    // Behind the nose the skin is all but flat.
    let behind = band(&s, 0.6, 0.12);
    assert!(s.tightest(&[&behind]).is_none_or(|b| b.radius > 50.0));
    let flat = skin(&plate(10.0, 10.0));
    let all = Area::whole(&flat, 0.01).unwrap();
    assert_eq!(flat.tightest(&[&all]), None);
}
