// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lenses whose answers are known: from closed forms, and from a separate
//! calculation in another language for the lenses the program offers.

use super::improve::Wish;
use super::third_order::total;
use super::tolerance::{expected, within, Errors, Judged, Off};
use super::wave::{best_contrast, contrast};
use super::*;
use crate::glass::{LINE_C, LINE_D, LINE_F};

const NM: [f64; 3] = [LINE_D, LINE_F, LINE_C];

fn close(got: f64, want: f64, by: f64) {
    assert!((got - want).abs() <= by, "{got} instead of {want}");
}

fn plain(radii: &[f64], distances: &[f64], glasses: &[&str]) -> System {
    let rows = radii.iter().zip(distances).zip(glasses);
    let row = LensRow {
        rows: rows.map(|((r, d), g)| Row::new(*r, *d, g, 0.0)).collect(),
        stop: 0,
    };
    row.system().unwrap()
}

/// The lens maker's formula with the thickness, and the principal planes that
/// go with it (E. Hecht, Optics, 6.1).
#[test]
fn a_thick_lens_has_its_focal_length_and_planes() {
    let (r1, r2, t, n) = (50.0, -80.0, 9.0, 1.5);
    let s = plain(&[r1, r2], &[t, 0.0], &["1.5", ""]);
    let c = s.colour(LINE_D).unwrap();
    let f = s.first_order(&Beam::parallel(10.0), &c).unwrap();
    let power = (n - 1.0) * (1.0 / r1 - 1.0 / r2 + (n - 1.0) * t / (n * r1 * r2));
    close(f.focal, 1.0 / power, 1e-10);
    close(
        f.front_principal,
        -f.focal * (n - 1.0) * t / (r2 * n),
        1e-10,
    );
    close(
        f.back_principal - t,
        -f.focal * (n - 1.0) * t / (r1 * n),
        1e-10,
    );
    close(f.back_focus, f.back_principal + f.focal, 1e-10);
    close(f.image, f.back_focus, 1e-9);
    close(f.f_number, f.focal / 10.0, 1e-10);
}

/// An object at twice the focal length is imaged at twice the focal length.
#[test]
fn an_object_near_by_is_imaged_where_the_formula_says() {
    let s = plain(&[60.0, -60.0], &[0.0, 0.0], &["1.6", ""]);
    let beam = Beam {
        width: 2.0,
        distance: 100.0,
    };
    let c = s.colour(LINE_D).unwrap();
    let f = s.first_order(&beam, &c).unwrap();
    close(f.focal, 50.0, 1e-10);
    close(f.image, 100.0, 1e-9);
    let sight = Sight::new(&s, beam, &[LINE_D]).unwrap();
    let up = 0.01f64;
    let end = sight.bundle(up, &even_places(2)).spot(100.0).unwrap();
    // Upside down and of the same size: the object stands at -tan·100.
    close(end.middle[1], up.tan() * 100.0, 1e-3);
}

/// A mirror has half its radius as focal length, a parabola no spherical
/// aberration at all (Hecht, 5.4.1).
#[test]
fn mirrors() {
    let mirror = |conic: f64| {
        let mut m = Surface::new(0.0, Profile::conic(-200.0, conic), f64::INFINITY);
        m.mirror = true;
        System::new(vec![m], vec![Medium::air(); 2], 0).unwrap()
    };
    let beam = Beam::parallel(60.0);
    for (conic, exact) in [(-1.0, true), (0.0, false)] {
        let s = mirror(conic);
        let sight = Sight::new(&s, beam, &[550.0]).unwrap();
        close(sight.first.focal, 100.0, 1e-10);
        close(sight.first.back_focus, -100.0, 1e-10);
        let spot = sight.bundle(0.0, &even_places(4)).spot(-100.0).unwrap();
        assert_eq!(spot.radius < 1e-9, exact, "{conic} {}", spot.radius);
        let c = s.colour(550.0).unwrap();
        let sums = third_order(&s, &sight.first, &beam, 0.0, [550.0; 3]).unwrap();
        assert_eq!(sums[0][0].abs() < 1e-12, exact);
        assert_eq!(c.indices, vec![1.0; 2]);
    }
}

/// An ellipsoid with the conic constant -1/n² brings parallel light to one
/// point within the glass (R. Descartes 1637).
#[test]
fn the_ellipsoid_of_descartes_has_no_error() {
    let n = 1.5f64;
    let shape = Profile::conic(20.0, -1.0 / (n * n));
    let s = System::new(
        vec![Surface::new(0.0, shape, f64::INFINITY)],
        vec![Medium::air(), Medium::constant("glass", n)],
        0,
    )
    .unwrap();
    let sight = Sight::new(&s, Beam::parallel(20.0), &[500.0]).unwrap();
    // n·R/(n - 1).
    close(sight.first.back_focus, 60.0, 1e-10);
    let places = even_places(5);
    let spot = sight.bundle(0.0, &places).spot(60.0).unwrap();
    assert!(spot.radius < 1e-9, "{}", spot.radius);
    let wave = sight.wave(0.0, 0, 60.0, &places).unwrap();
    assert!(wave.error < 1e-6, "{}", wave.error);
    close(wave.peak, 1.0, 1e-9);
}

/// The numbers of a separate calculation of the lens the program offers.
#[test]
fn the_three_lenses_give_the_numbers_worked_elsewhere() {
    let s = LensRow::three_lenses().system().unwrap();
    let beam = Beam::parallel(12.5);
    let sight = Sight::new(&s, beam, &NM).unwrap();
    let last = s.surfaces[5].place;
    close(sight.first.focal, 50.007393, 1e-5);
    close(sight.first.back_focus - last, 44.577432, 1e-5);
    close(sight.first.entrance, 10.191793, 1e-5);
    close(sight.first.front_principal, 10.936801, 1e-5);
    let angle = 16f64.to_radians();
    let sums = third_order(&s, &sight.first, &beam, angle, NM).unwrap();
    let want = [
        1.850018e-2,
        2.250017e-3,
        -7.485418e-3,
        2.438300e-2,
        2.241623e-2,
        1.802407e-3,
        -3.411245e-4,
    ];
    for (got, want) in total(&sums).into_iter().zip(want) {
        close(got, want, 2e-7);
    }
    // Real rays: a little of the light at the rim of the field is cut off.
    let bundles = [0.0, 11.0, 16.0].map(|a: f64| sight.bundle(a.to_radians(), &even_places(4)));
    let z = best_focus(&bundles).unwrap();
    let radii = bundles.each_ref().map(|b| b.spot(z).unwrap().radius);
    assert!(radii.iter().all(|r| *r < 0.025), "{radii:?}");
    assert!(radii[0] < 0.008, "{radii:?}");
}

/// The error of real rays grows as the third-order sums say when the beam is
/// narrow.
#[test]
fn real_rays_follow_the_sums_of_the_third_order() {
    let mut s = LensRow::cemented_pair().system().unwrap();
    // Aspheric, so that its part is held against the rays too.
    s.surfaces[0].shape.conic = -0.8;
    s.surfaces[2].shape.terms = vec![4e-7];
    let beam = Beam::parallel(6.0);
    let sight = Sight::new(&s, beam, &NM).unwrap();
    let c = s.colour(LINE_D).unwrap();
    let sums = total(&third_order(&s, &sight.first, &beam, 0.02, NM).unwrap());
    let z = sight.first.back_focus;
    // The slope of the rim ray at the image.
    let u = -sight.first.pupil / sight.first.focal;
    let y = |angle: f64, p: [f64; 2]| {
        let ray = sight.ray(angle, p, &c).unwrap();
        let path = s.trace(&ray, &c).unwrap();
        let last = path.points[2];
        last + path.along * ((z - last.z) / path.along.z)
    };
    let spherical = y(0.0, [0.0, 1.0]).y;
    close(spherical, sums[0] / (2.0 * u), 0.03 * spherical.abs());
    let (up, down, mid) = (
        y(0.02, [0.0, 1.0]).y,
        y(0.02, [0.0, -1.0]).y,
        y(0.02, [0.0, 0.0]).y,
    );
    let coma = 0.5 * (up + down) - mid;
    close(coma, 3.0 * sums[1] / (2.0 * u), 0.05 * coma.abs() + 1e-7);
    let astigmatism = 0.5 * (up - down) - spherical;
    let want = (3.0 * sums[2] + sums[3]) / (2.0 * u);
    close(astigmatism, want, 0.03 * astigmatism.abs());
}

/// The shape of a thin lens with the least spherical aberration has the shape
/// factor 2·(n² - 1)/(n + 2) for light from far away (Hecht, 6.3.1).
#[test]
fn the_single_lens_is_bent_the_best_way() {
    let own = LensRow::single();
    let (r1, r2) = (own.rows[0].radius, own.rows[1].radius);
    let factor = (r2 + r1) / (r2 - r1);
    let n = medium("N-BK7").unwrap().index(LINE_D).unwrap();
    close(factor, 2.0 * (n * n - 1.0) / (n + 2.0), 0.02);
    let s = own.system().unwrap();
    let c = s.colour(LINE_D).unwrap();
    let f = s.first_order(&Beam::parallel(10.0), &c).unwrap();
    close(f.focal, 100.0, 0.01);
}

#[test]
fn the_contrast_without_errors_is_that_of_the_pupil() {
    close(best_contrast(0.5), 0.391002, 1e-6);
    let places: Vec<_> = even_places(8).iter().map(|p| [p[0], p[1], 0.0]).collect();
    let wave = Wave::of(550.0, places, [100.0, 80.0]).unwrap();
    for part in [0.1, 0.4, 0.8] {
        close(wave.contrast(100.0 * part, 0), best_contrast(part), 6e-3);
        close(wave.contrast(80.0 * part, 1), best_contrast(part), 6e-3);
    }
    assert_eq!(wave.contrast(120.0, 0), 0.0);
    assert!(!wave.is_coarse());
}

/// A small error of w wavelengths leaves the peak at about exp(-(2πw)²)
/// (V. Mahajan 1982), and its parts are told by their names.
#[test]
fn a_known_error_of_the_wave_is_read_back() {
    let w = 0.05;
    let place = |p: &[f64; 2]| [p[0], p[1], w * zernike(11, *p) + 0.4 * p[1]];
    let places: Vec<_> = even_places(10).iter().map(place).collect();
    let wave = Wave::of(500.0, places, [500.0; 2]).unwrap();
    close(wave.error, w, 1e-3);
    close(
        wave.peak,
        (-(std::f64::consts::TAU * w).powi(2)).exp(),
        3e-3,
    );
    let parts = wave.parts().unwrap();
    close(parts[10], w, 1e-9);
    // A tilt of 0.4 at the rim is 0.2 of the function 2·y.
    close(parts[2], 0.2, 1e-9);
    assert!(wave.contrast(200.0, 0) < best_contrast(0.4));
}

/// The wave and the rays agree on a pattern much coarser than the limit.
#[test]
fn rays_and_waves_tell_the_same_contrast() {
    let s = LensRow::three_lenses().system().unwrap();
    let sight = Sight::new(&s, Beam::parallel(12.5), &[LINE_D]).unwrap();
    let places = even_places(8);
    let bundle = sight.bundle(0.0, &places);
    let z = best_focus(std::slice::from_ref(&bundle)).unwrap();
    let wave = sight.wave(0.0, 0, z, &places).unwrap();
    assert!(!wave.is_coarse());
    let by_wave = contrast(std::slice::from_ref(&wave), &bundle, z, 10.0, 0);
    let by_rays = bundle.contrast(z, 10.0, 0) * best_contrast(10.0 / wave.limits[0]);
    close(by_wave, by_rays, 0.03);
    // 2·n·sin/λ at f/4: 425 lines per mm.
    close(wave.limits[0], 1e6 / (LINE_D * 4.0), 12.0);
}

#[test]
fn light_that_no_surface_lets_through_is_told() {
    let s = plain(&[10.0, 0.0], &[5.0, 0.0], &["1.5", ""]);
    let c = s.colour(LINE_D).unwrap();
    let from = |y: f64| Ray::new(DVec3::new(0.0, y, -5.0), DVec3::Z);
    assert_eq!(s.trace(&from(11.0), &c), Err(Lost::Past(0)));
    let mut narrow = s.clone();
    narrow.surfaces[1].clear = 1.0;
    assert_eq!(narrow.trace(&from(5.0), &c), Err(Lost::Rim(1)));
    let back = plain(&[0.0], &[0.0], &[""]);
    let glass = Medium::constant("glass", 1.5);
    let out = System::new(back.surfaces, vec![glass, Medium::air()], 0).unwrap();
    let steep = Ray::new(DVec3::NEG_Z, DVec3::new(0.0, 1.0, 1.0));
    let c = out.colour(500.0).unwrap();
    assert_eq!(out.trace(&steep, &c), Err(Lost::Reflected(0)));
}

/// A pane keeps 1 - R at each face, and its glass takes its part.
#[test]
fn a_ray_loses_light_on_its_way() {
    let mut s = plain(&[0.0, 0.0], &[10.0, 0.0], &["1.5", ""]);
    s.media[1].loss = 0.01;
    let c = s.colour(500.0).unwrap();
    let path = s.trace(&Ray::new(DVec3::NEG_Z, DVec3::Z), &c).unwrap();
    close(path.light, 0.96 * 0.96 * (-0.1f64).exp(), 1e-12);
    close(path.length, 1.0 + 15.0, 1e-12);
}

#[test]
fn a_lens_is_read_as_its_pieces_of_glass() {
    let pieces = LensRow::three_lenses().elements();
    assert_eq!(pieces.len(), 3);
    close(pieces[1].place, 9.28, 1e-12);
    assert_eq!(pieces[2].glass, "N-LAK22");
    assert!(pieces.iter().all(|p| p.at_rim().unwrap() > 0.5));
    assert_eq!(LensRow::cemented_pair().elements().len(), 2);
}

#[test]
fn glasses_are_read_from_names_and_numbers() {
    assert!(medium(" Air ").unwrap().is_air());
    close(
        medium("1.62 / 36").unwrap().index(LINE_D).unwrap(),
        1.62,
        1e-12,
    );
    close(medium("1.7").unwrap().index(400.0).unwrap(), 1.7, 1e-12);
    for wrong in ["glas", "0.5", "1.5/x", "1.5/60/3", "1.5/0"] {
        let refused = medium(wrong).unwrap_err();
        assert_eq!(refused, OpticsError::Glass(wrong.into()));
    }
}

fn judged<'a>(angles: &'a [f64], plane: Option<f64>) -> Judged<'a> {
    Judged {
        beam: Beam::parallel(12.5),
        nm: &NM,
        weights: &[1.0; 3],
        angles,
        rings: 3,
        plane,
    }
}

#[test]
fn errors_of_making_spoil_the_spots() {
    let s = LensRow::three_lenses().system().unwrap();
    let judged = judged(&[0.0, 0.2], None);
    let sound = judged.radius(&s).unwrap();
    let errors = Errors {
        radius: 0.002,
        distance: 0.05,
        shift: 0.05,
        tilt: 0.001,
        ..Errors::default()
    };
    let effects = judged.effects(&s, &errors).unwrap();
    // Four kinds on six surfaces, but no distance behind the last.
    assert_eq!(effects.len(), 23);
    assert!(effects.iter().all(|e| e.what != Off::Index));
    // On the axis a lens beside it is as bad to either side.
    let ahead = self::judged(&[0.0], None).effects(&s, &errors).unwrap();
    let shift = ahead.iter().find(|e| e.what == Off::Shift).unwrap();
    close(shift.radii[0], shift.radii[1], 1e-6 * shift.radii[0]);
    let likely = expected(sound, &effects);
    assert!(likely > sound);
    let made = judged.trials(&s, &errors, 40, 1, &|| false).unwrap();
    let again = judged.trials(&s, &errors, 40, 1, &|| false).unwrap();
    assert_eq!(made, again);
    let median = within(&made, 0.5).unwrap();
    assert!(median > 0.9 * sound && median < 2.0 * likely, "{median}");
    assert!(made.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn a_bent_and_a_heated_surface_turn_light() {
    // An index that grows across a flat pane bends light like a prism.
    let mut s = plain(&[0.0, 0.0], &[5.0, 0.0], &["1.5", ""]);
    s.surfaces[0].moved.path = Bend::new(1.0, vec![0.0, 0.0, 1e-4]);
    let c = s.colour(500.0).unwrap();
    let ray = Ray::new(DVec3::NEG_Z, DVec3::Z);
    let bent = s.trace(&ray, &c).unwrap().along;
    close(bent.y, 1e-4, 1e-9);
    // A wedge of 1e-3 in front: (n - 1)·a, to the thick side.
    s.surfaces[0].moved.path = None;
    s.surfaces[0].moved.bend = Bend::new(1.0, vec![0.0, 0.0, 1e-3]);
    let bent = s.trace(&ray, &c).unwrap().along;
    close(bent.y, -0.5e-3, 1e-8);
    // The same as a tilt.
    s.surfaces[0].moved.bend = None;
    s.surfaces[0].moved.tilt = [1e-3, 0.0];
    let turned = s.trace(&ray, &c).unwrap().along;
    close(turned.y, -0.5e-3, 1e-8);
}

/// From a poor pair the search finds one whose spots are small, with the
/// focal length kept.
#[test]
fn a_poor_lens_gets_better() {
    let mut row = LensRow::cemented_pair();
    row.rows[0].radius = 80.0;
    row.rows[1].radius = -70.0;
    let wish = Wish {
        focal: 100.0,
        beam: Beam::parallel(20.0),
        angle: 0.017,
        nm: NM.to_vec(),
        radii: true,
        distances: false,
        conics: false,
        glasses: false,
        least_glass: 1.0,
        least_air: 0.1,
        tries: 30,
        seed: 1,
    };
    let mut told = Vec::new();
    let better = wish
        .improve(&row, &mut |part, best| told.push((part, best)), &|| false)
        .unwrap();
    assert!(better.after < 0.25 * better.before, "{better:?}");
    assert!(better.after < 0.008, "{}", better.after);
    assert_eq!(told.last().unwrap().0, 1.0);
    let s = better.row.system().unwrap();
    let c = s.colour(LINE_D).unwrap();
    let f = s.first_order(&wish.beam, &c).unwrap();
    close(f.focal, 100.0, 1e-6);
    // Its faces let the whole beam through.
    let sight = Sight::new(&s, wish.beam, &[LINE_D]).unwrap();
    let all = sight.bundle(wish.angle, &even_places(3));
    assert_eq!(all.ends.len(), all.sent);
}
