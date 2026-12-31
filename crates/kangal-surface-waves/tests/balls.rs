// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small antenna beside a ball of metal, and the ball's own currents, against
//! their series of spherical waves.

use kangal_surface_waves::{
    alone, currents, heard, held_out, own_shapes, Around, Case, Ground, Skin, SkinError,
    SmallAntenna,
};
use std::collections::HashMap;
use std::f64::consts::PI;

type V3 = [f64; 3];

fn norm(v: V3) -> f64 {
    v.iter().map(|c| c * c).sum::<f64>().sqrt()
}

/// An icosahedron cut `times` over and blown up to the area of a ball of radius 1.
fn ball(times: usize) -> (Vec<V3>, Vec<[u32; 3]>) {
    let g = 0.5 * (1.0 + 5f64.sqrt());
    let mut points: Vec<V3> = vec![
        [-1.0, g, 0.0],
        [1.0, g, 0.0],
        [-1.0, -g, 0.0],
        [1.0, -g, 0.0],
        [0.0, -1.0, g],
        [0.0, 1.0, g],
        [0.0, -1.0, -g],
        [0.0, 1.0, -g],
        [g, 0.0, -1.0],
        [g, 0.0, 1.0],
        [-g, 0.0, -1.0],
        [-g, 0.0, 1.0],
    ];
    let mut triangles: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    let unit = |v: V3| v.map(|c| c / norm(v));
    points.iter_mut().for_each(|p| *p = unit(*p));
    for _ in 0..times {
        let mut middles: HashMap<[u32; 2], u32> = HashMap::new();
        let mut next = Vec::with_capacity(4 * triangles.len());
        for [a, b, c] in triangles {
            let mut middle = |a: u32, b: u32| {
                *middles.entry([a.min(b), a.max(b)]).or_insert_with(|| {
                    let (p, q) = (points[a as usize], points[b as usize]);
                    points.push(unit([0, 1, 2].map(|k| p[k] + q[k])));
                    points.len() as u32 - 1
                })
            };
            let (x, y, z) = (middle(a, b), middle(b, c), middle(c, a));
            next.extend([[a, x, z], [b, y, x], [c, z, y], [x, y, z]]);
        }
        triangles = next;
    }
    let skin = Skin::of(&points, &triangles).unwrap();
    let area: f64 = skin.triangles.iter().map(|t| t.area).sum();
    let by = (4.0 * PI / area).sqrt();
    points.iter_mut().for_each(|p| *p = p.map(|c| c * by));
    (points, triangles)
}

fn skin(times: usize) -> Skin {
    let (points, triangles) = ball(times);
    Skin::of(&points, &triangles).unwrap()
}

fn never() -> bool {
    false
}

fn outwards(far: f64) -> SmallAntenna {
    SmallAntenna::of([0.0, 0.0, far], [0.0, 0.0, 1.0]).unwrap()
}

/// The power against that of the antenna alone, and the directivity at 30, 60, ... 150°.
fn told(around: &Around) -> (f64, [f64; 5]) {
    let sent = around.sent();
    let at = |deg: f64| {
        let t = deg.to_radians();
        sent.over_even(around.intensity([t.sin(), 0.0, t.cos()]))
    };
    let power = sent.power / alone(around.wave_number);
    (power, [30.0, 60.0, 90.0, 120.0, 150.0].map(at))
}

/// `k a = 2`, `b = 1.25 a`.
const POWER: f64 = 2.359493;
const TOWARDS: [f64; 5] = [0.24755, 0.99808, 0.92669, 1.42149, 1.37163];

#[test]
fn an_antenna_beside_a_ball_sends_what_the_series_says() {
    let skin = skin(3);
    assert_eq!(skin.edges, 1920);
    let mixed = Case::of(&skin, 2.0, None).unwrap();
    assert_eq!(mixed.electric, 0.5);
    let electric = Case {
        electric: 1.0,
        ..mixed
    };
    for (case, off) in [(mixed, 0.015), (electric, 0.005)] {
        let found = currents(&case, &[outwards(1.25)], &never).unwrap();
        let (power, towards) = told(&found[0]);
        assert!((power / POWER - 1.0).abs() < off, "{power}");
        for (one, known) in towards.iter().zip(TOWARDS) {
            assert!((one - known).abs() < 0.02, "{towards:?}");
        }
    }
}

/// Four times the triangles, a third of the error; and the numbers of the script
/// the method was tried with. Triangles whose edges are more than twice as long as
/// the antenna is away are refused.
#[test]
fn finer_triangles_come_nearer() {
    let coarse = skin(1);
    let case = Case::of(&coarse, 2.0, None).unwrap();
    let why = currents(&case, &[outwards(1.25)], &never).err();
    assert!(matches!(why, Some(SkinError::BadValue(_))), "{why:?}");
    let errors = [2, 3].map(|times| {
        let skin = skin(times);
        let case = Case::of(&skin, 2.0, None).unwrap();
        let found = currents(&case, &[outwards(1.25)], &never).unwrap();
        POWER - told(&found[0]).0
    });
    assert!((errors[0] - (POWER - 2.28562)).abs() < 2e-3, "{errors:?}");
    assert!((errors[1] - (POWER - 2.33624)).abs() < 2e-3, "{errors:?}");
}

/// The first resonance inside a ball is at `k a = 2.7437`: the electric equation
/// alone would fail there.
#[test]
fn there_is_no_field_inside() {
    let skin = skin(2);
    for k in [1.0, 2.0, 2.7437] {
        let case = Case::of(&skin, k, None).unwrap();
        let antenna = outwards(1.25);
        let found = currents(&case, &[antenna], &never).unwrap();
        let left = held_out(&skin, &found[0], &Around::alone(k, None, &antenna)).unwrap();
        assert!(left < 0.05, "{k}: {left}");
    }
}

/// The field of one antenna at a second one; both stand square on the ball.
#[test]
fn a_second_antenna_hears_the_first() {
    let skin = skin(3);
    let case = Case::of(&skin, 2.0, None).unwrap();
    for (angle, re, im, share) in [
        (90f64, 47.455624, -11.921706, 0.022989),
        (120.0, 3.264951, -28.777408, 0.0080544),
    ] {
        let t = angle.to_radians();
        let way = [t.sin(), 0.0, t.cos()];
        let second = SmallAntenna::of(way.map(|v| 1.4 * v), way).unwrap();
        let found = currents(&case, &[outwards(1.25), second], &never).unwrap();
        let field = found[0].field(second.at).0;
        let along = field[0] * way[0] + field[2] * way[2];
        let off = (along.re - re).hypot(along.im - im) / re.hypot(im);
        assert!(off < 0.035, "{angle}: {along}");
        let sent = [0, 1].map(|i| found[i].sent().power);
        let there = heard(field, way, sent);
        assert!((there / share - 1.0).abs() < 0.06, "{angle}: {there}");
        // The other way round it is the same.
        let back = found[1].field([0.0, 0.0, 1.25]).0;
        let back = heard(back, [0.0, 0.0, 1.0], sent);
        assert!((back / there - 1.0).abs() < 0.02, "{angle}: {back} {there}");
    }
}

/// Two antennas side by side far from each other: `(3 λ / 8π d)²`.
#[test]
fn far_apart_in_the_open_it_is_the_spread_of_the_wave() {
    let (k, far) = (0.02, 3e4);
    let one = SmallAntenna::of([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
    let field = Around::alone(k, None, &one).field([far, 0.0, 0.0]).0;
    let there = heard(field, [0.0, 0.0, 1.0], [alone(k); 2]);
    let known = (3.0 / (4.0 * k * far)).powi(2);
    assert!((there / known - 1.0).abs() < 1e-4, "{there} {known}");
}

/// Above a plane of metal, standing: `1 - 3 (cos x / x² - sin x / x³)` with `x = 2kh`.
#[test]
fn a_standing_antenna_above_the_ground() {
    let ground = Ground::of([0.0, 0.0, 3.0], [0.0, 0.0, 2.0]).unwrap();
    for height in [0.1, 0.7, 2.5] {
        let a = outwards(3.0 + height);
        let sent = Around::alone(1.0, Some(ground), &a).sent();
        let x: f64 = 2.0 * height;
        let known = 1.0 - 3.0 * (x.cos() / (x * x) - x.sin() / x.powi(3));
        let found = sent.power / alone(1.0);
        assert!((found / known - 1.0).abs() < 1e-9, "{found} {known}");
    }
}

/// The ground does what a second ball with a second antenna behind it does.
#[test]
fn the_ground_is_an_image() {
    let (points, triangles) = ball(1);
    let raised: Vec<V3> = points.iter().map(|p| [p[0], p[1], p[2] + 1.5]).collect();
    let skin = Skin::of(&raised, &triangles).unwrap();
    let ground = Ground::of([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
    let case = Case::of(&skin, 1.0, Some(ground)).unwrap();
    // Slanted: a part along the plane, one across it.
    let antenna = SmallAntenna::of([0.0, 0.0, 3.5], [0.6, 0.0, 0.8]).unwrap();
    let found = &currents(&case, &[antenna], &never).unwrap()[0];

    let count = raised.len() as u32;
    let mut both = raised.clone();
    both.extend(raised.iter().map(|p| [p[0], p[1], -p[2]]));
    let mut faces = triangles.clone();
    faces.extend(
        triangles
            .iter()
            .map(|t| [t[0], t[2], t[1]].map(|i| i + count)),
    );
    let two = Skin::of(&both, &faces).unwrap();
    let free = Case::of(&two, 1.0, None).unwrap();
    let image = SmallAntenna::of([0.0, 0.0, -3.5], [-0.6, 0.0, 0.8]).unwrap();
    let pair = currents(&free, &[antenna, image], &never).unwrap();
    for p in [[4.0, 1.0, 2.0], [-1.0, 3.0, 5.0]] {
        let e = found.field(p).0;
        let [a, b] = [0, 1].map(|i| pair[i].field(p).0);
        for k in 0..3 {
            let off = (e[k] - a[k] - b[k]).norm();
            assert!(off < 1e-8 * norm(e.map(|v| v.norm())), "{off}");
        }
    }
    assert_eq!(found.intensity([0.0, 0.0, -1.0]), 0.0);
}

/// Each value comes as often as there are directions of its wave.
#[test]
fn the_own_shapes_of_a_ball() {
    let skin = skin(2);
    for (k, known) in [
        (
            1.0,
            [(-1.55741, 3), (4.58804, 3), (-32.9097, 5), (58.1126, 5)],
        ),
        (
            2.0,
            [(0.80527, 3), (-1.61798, 3), (-1.61798, 5), (3.69866, 5)],
        ),
    ] {
        let case = Case::of(&skin, k, None).unwrap();
        let found = own_shapes(&case, 16, &never).unwrap();
        let mut at = 0;
        for (value, times) in known {
            for one in &found[at..at + times] {
                assert!(
                    (one.value / value - 1.0).abs() < 0.02,
                    "{} {value}",
                    one.value
                );
            }
            at += times;
        }
        assert_eq!(found[0].density.len(), skin.triangles.len());
        assert!((found[0].share() - 1.0 / found[0].value.hypot(1.0)).abs() < 1e-12);
    }
}

#[test]
fn what_cannot_be_computed_is_told() {
    let (points, triangles) = ball(1);
    let skin = Skin::of(&points, &triangles).unwrap();
    let case = Case::of(&skin, 1.0, None).unwrap();
    for at in [[0.0; 3], [0.0, 0.0, 1.05]] {
        let a = SmallAntenna::of(at, [0.0, 0.0, 1.0]).unwrap();
        let refused = currents(&case, &[a], &never);
        assert!(matches!(refused, Err(SkinError::BadValue(_))));
    }
    assert!(matches!(
        Case::of(&skin, 1e-6, None),
        Err(SkinError::TooFine(_))
    ));
    let low = Ground::of([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
    assert!(Case::of(&skin, 1.0, Some(low)).is_err());
    let inwards: Vec<[u32; 3]> = triangles.iter().map(|t| [t[0], t[2], t[1]]).collect();
    assert!(Skin::of(&points, &inwards).is_err());
    let stopped = currents(&case, &[outwards(2.0)], &|| true);
    assert!(matches!(stopped, Err(SkinError::Stopped)));
}

/// The skin of a hollow inside is no skin for the waves outside.
#[test]
fn a_hollow_does_not_count() {
    let (mut points, mut triangles) = ball(1);
    let count = points.len() as u32;
    let whole = triangles.len();
    points.extend(points.clone().iter().map(|p| p.map(|c| 0.5 * c)));
    let inner: Vec<[u32; 3]> = triangles
        .iter()
        .map(|t| [t[0], t[2], t[1]].map(|i| i + count))
        .collect();
    triangles.splice(0..0, inner);
    let skin = Skin::of(&points, &triangles).unwrap();
    assert_eq!(skin.triangles.len(), whole);
    assert_eq!(skin.given[0] as usize, whole);
}

/// A sheet with a rim takes the electric equation alone.
#[test]
fn an_open_skin_has_a_rim() {
    let points = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let skin = Skin::of(&points, &[[0, 1, 2], [0, 2, 3]]).unwrap();
    assert_eq!((skin.edges, skin.closed), (1, false));
    assert_eq!(Case::of(&skin, 0.5, None).unwrap().electric, 1.0);
}
