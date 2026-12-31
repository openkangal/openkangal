// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture from its middle to its edge, mounts, the image of a point,
//! laser beams and limits. The triplet is a published one (J. Sasian); its
//! numbers were worked by a separate calculation in another language.

use super::improve::Wish;
use super::tolerance::{within, Errors, Judged};
use super::*;
use crate::glass::LINE_D;

fn close(got: f64, want: f64, by: f64) {
    assert!((got - want).abs() <= by, "{got} instead of {want}");
}

/// Where the picture of the triplet is.
const PICTURE: f64 = 19.615 + 41.2365;

fn triplet() -> System {
    const ROWS: [(f64, f64, &str, f64); 6] = [
        (23.713, 4.831, "1.691", 10.009),
        (7331.288, 5.86, "", 8.9482),
        (-24.456, 0.975, "1.67271", 4.7919),
        (21.896, 4.822, "", 4.7761),
        (86.759, 3.127, "1.691", 8.0217),
        (-20.4942, 41.2365, "", 8.3321),
    ];
    let row = |(r, d, glass, rim): &(f64, f64, &str, f64)| Row::new(*r, *d, glass, 2.0 * rim);
    let row = LensRow {
        rows: ROWS.iter().map(row).collect(),
        stop: 2,
    };
    row.system().unwrap()
}

fn sight(s: &System) -> Sight<'_> {
    Sight::new(s, Beam::parallel(0.0), &[LINE_D]).unwrap()
}

const ANGLES: [f64; 4] = [5.0, 10.0, 14.14, 20.0];

#[test]
fn the_published_triplet_has_its_first_order() {
    let s = triplet();
    let own = Sight::new(&s, Beam::parallel(12.5), &[LINE_D]).unwrap();
    close(own.first.focal, 50.0018, 1e-3);
    close(own.first.back_focus - 19.615, 41.2384, 1e-3);
    close(own.first.entrance, 11.6792, 1e-3);
    let spot = own.bundle(0.0, &even_places(12)).spot(PICTURE).unwrap();
    close(spot.radius, 0.01222, 4e-4);
}

#[test]
fn the_light_falls_off_to_the_edge_of_the_picture() {
    let s = triplet();
    let angles = ANGLES.map(f64::to_radians);
    let got = sight(&s).brightness(&angles, PICTURE);
    for (b, want) in got.iter().zip([0.98111, 0.93783, 0.89193, 0.81364]) {
        close(b.unwrap().open, want, 5e-3);
    }
    // Slanted light loses a little more at the faces.
    assert!(got[3].unwrap().light < 1.01 * got[3].unwrap().open);
}

/// A ring of 9 mm radius 10 mm before the lens.
#[test]
fn a_ring_before_the_lens_takes_light_away() {
    let mut s = triplet();
    let ring = Ring {
        place: -10.0,
        open: 9.0,
        of: 3,
    };
    s.mounts = Arc::new(Mounts::of_rings(vec![ring], f64::NEG_INFINITY, PICTURE));
    let own = sight(&s);
    let got = own.brightness(&ANGLES.map(f64::to_radians), PICTURE);
    for (b, want) in got.iter().zip([0.98111, 0.8755, 0.6843, 0.4032]) {
        close(b.unwrap().open, want, 5e-3);
    }
    let edge = 20f64.to_radians();
    let places = even_places(8);
    let stopped = own.stopped(edge, &places);
    assert!(stopped
        .iter()
        .any(|(why, n)| *why == Lost::Mount(3) && *n > 0));
    let count: usize = stopped.iter().map(|(_, n)| n).sum();
    assert_eq!(own.bundle(edge, &places).ends.len() + count, places.len());
    // A pupil that is cut shows less of fine lines across the cut.
    let sound = triplet();
    let free = sight(&sound).wave(edge, 0, PICTURE, &places).unwrap();
    let cut = own.wave(edge, 0, PICTURE, &places).unwrap();
    assert!(cut.is_open(0.0, 0.0) && !cut.is_open(0.0, -0.95));
    assert!(free.is_open(0.0, 0.0));
}

#[test]
fn the_triplet_draws_straight_lines_nearly_straight() {
    let s = triplet();
    let own = sight(&s);
    // Middle rays through the middle of the stop itself, worked apart.
    for (angle, want) in [(10.0, 0.019_950), (14.14, 0.031_363), (20.0, 0.010_913)] {
        let got = own.distortion(f64::to_radians(angle), PICTURE, Rule::Tangent);
        close(got.unwrap(), want, 1e-5);
    }
    let wide = 20f64.to_radians();
    // Against f·angle the same picture is too large by tan(a)/a.
    let other = own.distortion(wide, PICTURE, Rule::Angle).unwrap();
    close(other, 100.0 * (wide.tan() / wide - 1.0), 0.05);
}

#[test]
fn the_triplet_has_a_curved_picture() {
    let s = triplet();
    let [level, upright] = sight(&s).foci(20f64.to_radians()).unwrap();
    close(level - PICTURE, -0.349, 0.03);
    close(upright - PICTURE, -0.638, 0.03);
    let [a, b] = sight(&s).foci(0.0).unwrap();
    close(a, b, 1e-6);
}

fn thin(radius: f64) -> System {
    let row = LensRow {
        rows: vec![
            Row::new(radius, 0.0, "1.5", 0.0),
            Row::new(-radius, 0.0, "", 0.0),
        ],
        stop: 0,
    };
    row.system().unwrap()
}

#[test]
fn a_laser_beam_gets_its_new_waist() {
    let s = thin(100.0);
    let laser = |quality: f64| Laser {
        nm: 632.8,
        waist: 0.5,
        before: 200.0,
        quality,
    };
    for (quality, place, waist) in [(1.0, 100.644975, 0.0401552), (1.5, 101.439580, 0.0599914)] {
        let got = laser(quality).through(&s).unwrap();
        close(got.place, place, 1e-5);
        close(got.waist, waist, 1e-7);
        close(got.through, 1.0, 1e-15);
    }
    // A rim as wide as the beam lets 1 - e⁻² through.
    let mut narrow = s.clone();
    narrow.surfaces[1].clear = laser(1.0).through(&s).unwrap().radii[1];
    let got = laser(1.0).through(&narrow).unwrap();
    close(got.through, 1.0 - (-2.0f64).exp(), 1e-12);
    assert_eq!(got.narrowest, 1);
    assert!(laser(0.9).through(&s).is_err());
}

#[test]
fn the_f_number_gives_the_beam() {
    let s = thin(50.0);
    close(
        width_for(&s, f64::INFINITY, LINE_D, 8.0).unwrap(),
        6.25,
        1e-9,
    );
    // An object at twice the focal length: the light comes together half as
    // steeply for the same width, which near the axis gives 12.5. Faces that
    // are parts of balls bend the ray at the rim more, so the beam is narrower
    // (a ray through both faces, worked apart).
    let near = width_for(&s, 100.0, LINE_D, 8.0).unwrap();
    close(near, 12.157_505_8, 2e-5);
    assert!(width_for(&s, 100.0, LINE_D, 0.0).is_err());
}

fn flat(tilt: f64) -> Wave {
    let place = |p: &[f64; 2]| [p[0], p[1], tilt * p[1]];
    let places = even_places(8).iter().map(place).collect();
    Wave::of(550.0, places, [100.0; 2]).unwrap()
}

/// 100 lines per mm at the limit: a line of light is 0.01 mm wide. G. Airy's
/// first two dark rings are 1.21967 and 2.23313 of it from the middle.
#[test]
fn the_image_of_a_point_has_its_rings() {
    let image = image_of_point(&[flat(0.0)]).unwrap();
    let within = image.gathered(1000);
    close(within[1000][0], 0.1, 1e-6);
    close(within[122][1], 0.8378, 0.01);
    close(within[223][1], 0.9099, 0.01);
    // Light that comes later from above goes up, by one line for half a wave.
    let up = image_of_point(&[flat(0.5)]).unwrap();
    close(up.at([0, 5]), image.at([0, 0]), 1e-3 * image.at([0, 0]));
}

#[test]
fn the_peak_falls_beside_the_focus() {
    let wave = flat(0.0);
    close(wave.peak_at(0.0), 1.0, 1e-9);
    // A quarter wave at the rim: (sin(π/4)/(π/4))².
    close(wave.peak_at(wave.depth()), 0.81057, 2e-3);
    close(wave.peak_at(-wave.depth()), 0.81057, 2e-3);
}

#[test]
fn a_colour_without_weight_does_not_count() {
    let s = triplet();
    let nm = [LINE_D, 486.0];
    let places = even_places(4);
    let both = Sight::new(&s, Beam::parallel(12.5), &nm).unwrap();
    let one = both.weighted(&[1.0, 0.0]).unwrap();
    let bundle = one.bundle(0.0, &places);
    let alone = sight_of(&s, &places);
    close(bundle.spot(PICTURE).unwrap().radius, alone, 1e-12);
    close(bundle.sent_light, places.len() as f64, 1e-12);
    let again = Sight::new(&s, Beam::parallel(12.5), &nm).unwrap();
    assert!(again.weighted(&[0.0, 0.0]).is_err());
}

fn sight_of(s: &System, places: &[[f64; 2]]) -> f64 {
    let own = Sight::new(s, Beam::parallel(12.5), &[LINE_D]).unwrap();
    own.bundle(0.0, places).spot(PICTURE).unwrap().radius
}

#[test]
fn limits_keep_the_spots_as_small_as_allowed() {
    let s = LensRow::three_lenses().system().unwrap();
    let judged = Judged {
        beam: Beam::parallel(12.5),
        nm: &[LINE_D],
        weights: &[1.0],
        angles: &[0.0, 0.2],
        rings: 3,
        plane: None,
    };
    let usual = Errors {
        distance: 0.05,
        tilt: 0.001,
        ..Errors::default()
    };
    let sound = judged.radius(&s).unwrap();
    assert!(judged.limits(&s, &usual, sound, &|| false).is_err());
    let allowed = 1.5 * sound;
    let limits = judged.limits(&s, &usual, allowed, &|| false).unwrap();
    // Five distances and six tilts.
    assert_eq!(limits.len(), 11);
    assert!(limits.iter().all(|l| l.most >= 0.0));
    let most = |surface: usize, what| {
        let own = limits
            .iter()
            .find(|l| (l.surface, l.what) == (surface, what));
        own.map_or(0.0, |l| l.most)
    };
    let made = judged.trials_by(&s, &most, 100, 1, &|| false).unwrap();
    assert!(within(&made, 0.9).unwrap() < 1.1 * allowed);
}

#[test]
fn other_glasses_never_make_it_worse() {
    let mut row = LensRow::cemented_pair();
    row.rows[1].glass = "N-BAF10".into();
    let wish = |glasses: bool| Wish {
        focal: 100.0,
        beam: Beam::parallel(20.0),
        angle: 0.017,
        nm: vec![LINE_D, 486.1327, 656.2725],
        radii: true,
        distances: false,
        conics: false,
        glasses,
        least_glass: 1.0,
        least_air: 0.1,
        tries: 0,
        seed: 1,
    };
    let of = |glasses| {
        wish(glasses)
            .improve(&row, &mut |_, _| {}, &|| false)
            .unwrap()
    };
    let (same, other) = (of(false), of(true));
    assert_eq!(same.row.rows[1].glass, "N-BAF10");
    assert!(other.after <= same.after * (1.0 + 1e-9));
}
