// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known patches come back from noisy points on them.

use super::*;

const SIDES: DVec2 = DVec2::new(80.0, 60.0);
const NOISE: f64 = 0.02;

/// 8 by 8 control points of degree 3 over 80 by 60 mm, bent both ways.
fn known() -> BsplineSurface {
    let space = KnotSpace::uniform(3, 0.0, 1.0, 5, false).unwrap();
    let at = space.greville();
    let point = |a: f64, b: f64| {
        let height = 45.0 * (3.0 * a).sin() * (1.2 * b).cos() + 3.0 * a * a;
        DVec3::new(SIDES.x * a + 2.0 * (3.0 * b).sin(), SIDES.y * b, height)
    };
    let net = at.iter().flat_map(|a| at.iter().map(|b| point(*a, *b)));
    let knots = [space.knots(), space.knots()];
    BsplineSurface::new([3, 3], knots, [8, 8], net.collect(), None).unwrap()
}

/// Always the same numbers in `0..1`.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> f64 {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005))
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1u64 << 31) as f64
    }

    /// Normally spread, deviation 1.
    fn spread(&mut self) -> f64 {
        let (a, b) = (self.next().max(1e-12), self.next());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

/// 2500 noisy points of the patch and where on it they were taken.
fn taken(s: &BsplineSurface) -> (Vec<DVec3>, Vec<DVec2>) {
    let mut dice = Dice(4);
    let (mut points, mut params) = (Vec::new(), Vec::new());
    for _ in 0..2500 {
        let t = DVec2::new(0.04 + 0.92 * dice.next(), 0.04 + 0.92 * dice.next());
        let off = DVec3::new(dice.spread(), dice.spread(), dice.spread());
        points.push(s.eval(t) + NOISE * off);
        params.push(t);
    }
    (points, params)
}

/// The same points with a first map that is wrong by up to a tenth, but smooth.
fn cloud(s: &BsplineSurface) -> (Vec<DVec3>, FlatMap) {
    let (points, _) = taken(s);
    let first = |p: &DVec3| {
        let u = 0.05 + 0.85 * (p.x / SIDES.x).clamp(0.0, 1.0);
        let v = 0.05 + 0.9 * (p.y / SIDES.y).clamp(0.0, 1.0);
        let bent = 0.05 * (std::f64::consts::PI * u).sin();
        DVec2::new(u + bent, v)
    };
    let map = FlatMap {
        params: points.iter().map(first).collect(),
        sides: SIDES,
        normal: DVec3::Z,
    };
    (points, map)
}

const OPTIONS: ScatterOptions = ScatterOptions {
    degree: 3,
    spans: [5, 5],
    smooth: 1e-5,
    noise: NOISE,
    tolerance: 0.0,
    refine: false,
};

/// How far `found` lies from `s` over the middle: root mean square, largest.
fn off(found: &BsplineSurface, s: &BsplineSurface) -> [f64; 2] {
    let (mut sum, mut largest) = (0.0, 0.0_f64);
    for k in 0..400 {
        let t = 0.1 + 0.8 * DVec2::new((k / 20) as f64, (k % 20) as f64) / 19.0;
        let p = found.eval(t);
        let first = DVec2::new(p.x / SIDES.x, p.y / SIDES.y).clamp(DVec2::ZERO, DVec2::ONE);
        let near = foot(s, p, foot(s, p, foot(s, p, first)));
        let d = s.eval(near).distance(p);
        sum += d * d;
        largest = largest.max(d);
    }
    [(sum / 400.0).sqrt(), largest]
}

/// Least squares leave noise * sqrt(64 / 2500) = 0.0032 of the noise in the
/// patch and noise * sqrt(1 - 64 / 2500) = 0.0197 across it in the points.
#[test]
fn a_known_patch_comes_back_from_noisy_points() {
    let s = known();
    let (points, params) = taken(&s);
    let (_, crooked) = cloud(&s);
    let own = FlatMap {
        params,
        ..crooked.clone()
    };
    // Over the crooked map 8 by 8 control points do not hold this shape: without any noise
    // they stay 0.0129 off it, worked out apart, and with the noise 0.0133.
    let crooked_off = 0.0129_f64.hypot(0.0032);
    for (map, most) in [(own, 0.0032), (crooked, 1.05 * crooked_off)] {
        let found = fit_scattered(&points, &map, &OPTIONS).unwrap();
        let [rms, _] = off(&found.surface, &s);
        assert!(rms < most, "{rms} of {most}");
        assert!((0.017..0.023).contains(&found.rms), "{}", found.rms);
        assert_eq!(found.open, 0);
    }
}

/// From one span each way the patch finds the spans it needs.
#[test]
fn spans_are_added_where_the_points_ask_for_them() {
    let s = known();
    let (points, map) = cloud(&s);
    let coarse = ScatterOptions {
        spans: [1, 1],
        ..OPTIONS
    };
    let stiff = fit_scattered(&points, &map, &coarse).unwrap();
    assert!(stiff.open > 0 && stiff.rms > 2.0 * NOISE, "{}", stiff.rms);
    let refine = ScatterOptions {
        refine: true,
        ..coarse
    };
    let found = fit_scattered(&points, &map, &refine).unwrap();
    assert!(found.rms < 1.5 * NOISE, "{}", found.rms);
    assert!(off(&found.surface, &s)[0] < NOISE);
}

/// Over a round gap of 28 mm without points the patch goes on smoothly.
#[test]
fn a_gap_is_crossed_by_the_least_bending() {
    let s = known();
    let (points, map) = cloud(&s);
    let middle = DVec2::new(40.0, 30.0);
    let kept = |k: &usize| points[*k].truncate().distance(middle) > 14.0;
    let own: Vec<usize> = (0..points.len()).filter(kept).collect();
    let part = FlatMap {
        params: own.iter().map(|k| map.params[*k]).collect(),
        ..map
    };
    let points: Vec<DVec3> = own.iter().map(|k| points[*k]).collect();
    let found = fit_scattered(&points, &part, &OPTIONS).unwrap();
    assert!(off(&found.surface, &s)[1] < 0.1);
}

#[test]
fn a_plane_lies_in_its_smallest_rectangle() {
    let along = DVec2::from_angle(0.7);
    let mut points = Vec::new();
    for i in 0..=20 {
        for j in 0..=8 {
            let p = 2.0 * f64::from(i) * along + 2.0 * f64::from(j) * along.perp();
            points.push(p.extend(5.0));
        }
    }
    let map = FlatMap::new(&points, &vec![DVec3::Z; points.len()]).unwrap();
    // 40 by 16, tried in steps of one degree.
    let sides = 0.94 * map.sides;
    assert!((sides - DVec2::new(40.0, 16.0)).abs().max_element() < 0.8);
    let options = ScatterOptions {
        spans: [1, 1],
        noise: 0.0,
        ..OPTIONS
    };
    let found = fit_scattered(&points, &map, &options).unwrap();
    assert!(found.largest < 1e-9, "{}", found.largest);
    assert!(found.surface.normal(DVec2::splat(0.5)).z > 0.0);
    // Round a corner no plane holds them.
    let mut normals = vec![DVec3::Z; points.len()];
    normals[0] = DVec3::X;
    assert_eq!(FlatMap::new(&points, &normals), None);
}

#[test]
fn too_few_points_are_refused() {
    let s = known();
    let (points, map) = cloud(&s);
    let part = FlatMap {
        params: map.params[..100].to_vec(),
        ..map
    };
    let found = fit_scattered(&points[..100], &part, &OPTIONS);
    assert!(matches!(found, Err(ScatterError::TooFew { .. })));
}

const PULL: PullOptions = PullOptions {
    spans: 5,
    held: [0; 4],
    most: 0.0,
    smooth: 1e-4,
};

fn lifted(s: &BsplineSurface) -> BsplineSurface {
    s.map(|p| p + DVec3::Z, false)
}

/// Clean points of the known patch.
fn clean(s: &BsplineSurface) -> Vec<DVec3> {
    let mut dice = Dice(9);
    let mut at = || 0.04 + 0.92 * dice.next();
    (0..2500).map(|_| s.eval(DVec2::new(at(), at()))).collect()
}

#[test]
fn a_patch_one_millimetre_off_comes_back() {
    let s = known();
    let found = pull_to_points(&lifted(&s), &clean(&s), &PULL).unwrap();
    assert!(found.before[0] > 0.4, "{:?}", found.before);
    assert!(found.after[0] < 0.002, "{:?}", found.after);
    assert!(found.after[1] < 0.01, "{:?}", found.after);
}

/// With the outer row held the border stays where it was; with two its tangent
/// planes too; the middle still comes.
#[test]
fn a_held_border_stays() {
    let s = known();
    let high = lifted(&s);
    for (rows, most) in [(1, 0.05), (2, 0.1)] {
        let options = PullOptions {
            held: [rows; 4],
            ..PULL
        };
        let found = pull_to_points(&high, &clean(&s), &options).unwrap();
        for k in 0..=10 {
            let t = f64::from(k) / 10.0;
            for at in [DVec2::new(t, 0.0), DVec2::new(1.0, t)] {
                assert!(found.surface.eval(at).distance(high.eval(at)) < 1e-9);
                if rows == 2 {
                    let turned = found.surface.normal(at).dot(high.normal(at));
                    assert!(turned > 1.0 - 1e-9, "{turned}");
                }
            }
        }
        let middle = found.surface.eval(DVec2::splat(0.5));
        let near = foot(&s, middle, DVec2::splat(0.5));
        let off = s.eval(near).distance(middle);
        assert!(off < most, "{rows}: {off}");
    }
}

/// A flat plate of degree 1 takes the shape of a wave after its degree and its
/// spans were raised.
#[test]
fn a_flat_plate_takes_the_shape_of_the_points() {
    let corner = |x: f64, y: f64| DVec3::new(60.0 * x, 60.0 * y, 0.0);
    let net = vec![
        corner(0.0, 0.0),
        corner(0.0, 1.0),
        corner(1.0, 0.0),
        corner(1.0, 1.0),
    ];
    let line = vec![0.0, 0.0, 1.0, 1.0];
    let plate = BsplineSurface::new([1, 1], [line.clone(), line], [2, 2], net, None).unwrap();
    let mut dice = Dice(3);
    let mut points = Vec::new();
    for _ in 0..3000 {
        let (x, y) = (60.0 * dice.next(), 60.0 * dice.next());
        points.push(DVec3::new(x, y, 2.0 * (x / 12.0).sin()));
    }
    let options = PullOptions {
        spans: 10,
        smooth: 1e-6,
        ..PULL
    };
    let found = pull_to_points(&plate, &points, &options).unwrap();
    assert_eq!(found.surface.degree(), [3, 3]);
    assert!(found.after[0] < 0.02, "{:?}", found.after);
    let short = PullOptions {
        most: 0.5,
        ..options
    };
    let found = pull_to_points(&plate, &points, &short);
    assert!(found.map_or(0, |f| f.used.len()) < 1000);
}
