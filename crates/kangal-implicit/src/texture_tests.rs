// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of the texture and Voronoi leaves (docs/design/surface-texture.md).

use super::*;

#[test]
fn atan2_matches_the_platform() {
    let mut a = -PI;
    while a < PI {
        for r in [0.001, 1.0, 1e3] {
            let (y, x) = (r * a.sin(), r * a.cos());
            assert!((atan2(y, x) - y.atan2(x)).abs() < 1e-13, "{a} {r}");
        }
        a += 0.0123;
    }
    assert_eq!(atan2(0.0, 0.0), 0.0);
    assert_eq!(atan(0.0), 0.0);
}

fn spec(pattern: Pattern, mapping: Mapping) -> TextureSpec {
    TextureSpec {
        pattern,
        mapping,
        cell: 2.0,
        depth: 0.5,
        size: 0.8,
        seed: 7,
        image: None,
        stand: Stand::default(),
    }
}

/// Every pattern stays in `[0, depth]`, is continuous across the
/// cylinder's seam, and its intervals hold the point values.
#[test]
fn patterns_are_bounded_continuous_and_enclosed() {
    let cyl = Mapping::Cylindrical {
        origin: DVec3::ZERO,
        axis: DVec3::Z,
        radius: 10.0,
    };
    let plane = Mapping::Planar {
        origin: DVec3::ZERO,
        normal: DVec3::Z,
    };
    for pattern in Pattern::ALL {
        for mapping in [cyl, plane] {
            let mut s = spec(pattern, mapping);
            if pattern == Pattern::Image {
                let px = (0..64).map(|i| (i % 8) as f32 / 7.0).collect();
                s.image = Some(Arc::new(GrayImage::new(8, 8, px).unwrap()));
            }
            let t = Texture::new("tex0", s, None);
            // Across the seam (the negative x axis) the value is
            // continuous.
            let a = t.eval(DVec3::new(-10.0, 1e-9, 3.3));
            let b = t.eval(DVec3::new(-10.0, -1e-9, 3.3));
            assert!((a - b).abs() < 1e-6, "{pattern:?} {a} {b}");
            for i in 0..400 {
                let f = i as f64;
                let p = DVec3::new(
                    10.0 * (0.37 * f).cos(),
                    10.0 * (0.37 * f).sin(),
                    0.1 * f - 20.0,
                );
                let v = t.eval(p);
                assert!((-0.5..=0.5).contains(&v), "{pattern:?} {v}");
                let h = DVec3::splat(0.05 + 0.01 * (i % 7) as f64);
                let iv = t.interval(p - h, p + h);
                for k in 0..8 {
                    let q = p + DVec3::new(
                        if k & 1 == 0 { -1.0 } else { 1.0 },
                        if k & 2 == 0 { -1.0 } else { 1.0 },
                        if k & 4 == 0 { -1.0 } else { 1.0 },
                    ) * h
                        * 0.9;
                    let w = t.eval(q);
                    assert!(
                        iv.lo <= w + 1e-12 && w <= iv.hi + 1e-12,
                        "{pattern:?} {w} not in {iv:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn voronoi_is_seeded_and_its_walls_are_a_distance() {
    let a = VoronoiCells::new("v", 5.0, 0.6, 1);
    let b = VoronoiCells::new("v", 5.0, 0.6, 2);
    let p = DVec3::new(3.1, 7.2, -4.4);
    assert_eq!(
        a.eval(p).to_bits(),
        VoronoiCells::new("v", 5.0, 0.6, 1).eval(p).to_bits()
    );
    let differ = (0..50).any(|i| {
        let q = p + DVec3::splat(i as f64 * 0.7);
        a.eval(q) != b.eval(q)
    });
    assert!(differ);
    // 1-Lipschitz: neighbouring points differ by at most their gap.
    for i in 0..2000 {
        let q = DVec3::new(0.013 * i as f64, 0.007 * i as f64, 0.011 * i as f64);
        let r = q + DVec3::new(0.01, 0.0, 0.0);
        assert!((a.eval(q) - a.eval(r)).abs() <= 0.01 + 1e-9, "{q}");
    }
}

/// The gradient is that of the plain central differences to the last bit,
/// in the fade, on the textured face and away from it; and the weight that
/// of the two distances it is made of.
#[test]
fn the_short_gradient_and_weight_are_the_plain_ones() {
    use kangal_geom::primitive::make_cylinder;
    use kangal_geom::surface::Surface;
    let solid = make_cylinder(&kangal_geom::geom::Frame::WORLD, 10.0, 20.0).unwrap();
    let distance = Arc::new(SolidDistance::new(&solid).unwrap());
    let chosen: Vec<bool> = solid
        .faces
        .iter()
        .map(|f| matches!(f.surface, Surface::Cylinder(_)))
        .collect();
    let rest: Vec<bool> = chosen.iter().map(|c| !c).collect();
    let mapping = Mapping::Cylindrical {
        origin: DVec3::ZERO,
        axis: DVec3::Z,
        radius: 10.0,
    };
    let t = Texture::new(
        "tex0",
        spec(Pattern::KnurlDiamond, mapping),
        Some(Region {
            solid: distance.clone(),
            chosen: chosen.clone(),
            falloff: 1.5,
        }),
    );
    let mut faded = 0;
    for i in 0..4000 {
        let f = f64::from(i);
        let r = 7.0 + 0.0015 * f;
        let p = DVec3::new(
            r * (0.37 * f).cos(),
            r * (0.37 * f).sin(),
            (0.0613 * f) % 24.0 - 2.0,
        );
        let near = |faces: &[bool]| distance.nearest_on_faces(p, faces).unwrap().distance;
        let x = ((near(&rest) - near(&chosen)) / 1.5).clamp(0.0, 1.0);
        let w = x * x * (3.0 - 2.0 * x);
        assert!((t.weight(p) - w).abs() < 1e-12, "{p}");
        faded += usize::from(w > 0.0 && w < 1.0);
        let (v, g) = t.eval_gradient(p);
        assert_eq!(v.to_bits(), t.eval(p).to_bits(), "{p}");
        assert_eq!(g, central_difference(p, |q| t.eval(q)), "{p}");
    }
    assert!(faded > 100, "{faded}");
}

/// Straight ridges turned round a cylinder still close, at the nearest angle.
#[test]
fn a_turned_pattern_closes_round_a_cylinder() {
    let round = Mapping::Cylindrical {
        origin: DVec3::ZERO,
        axis: DVec3::Z,
        radius: 10.0,
    };
    for pattern in Pattern::ALL {
        for turn in [0.3, 0.8, PI / 2.0, 2.5] {
            let mut s = spec(pattern, round);
            s.stand.turn = turn;
            if pattern == Pattern::Image {
                let px = (0..64).map(|i| (i % 8) as f32 / 7.0).collect();
                s.image = Some(Arc::new(GrayImage::new(8, 8, px).unwrap()));
            }
            let t = Texture::new("tex0", s, None);
            for n in 0..50 {
                let z = 0.37 * f64::from(n);
                let a = t.eval(DVec3::new(-10.0, 1e-9, z));
                let b = t.eval(DVec3::new(-10.0, -1e-9, z));
                assert!((a - b).abs() < 1e-6, "{pattern:?} {turn} {z}: {a} {b}");
            }
        }
    }
}

/// On a plane a straight knurl turned by 90 degrees runs the other way.
#[test]
fn a_pattern_turns_on_a_plane() {
    let plane = Mapping::Planar {
        origin: DVec3::ZERO,
        normal: DVec3::Z,
    };
    let mut s = spec(Pattern::KnurlStraight, plane);
    let straight = Texture::new("tex0", s.clone(), None);
    s.stand.turn = PI / 2.0;
    let turned = Texture::new("tex0", s, None);
    for n in 0..40 {
        let (u, v) = (0.31 * f64::from(n), 0.17 * f64::from(n) - 2.0);
        let (e1, e2) = frame(DVec3::Z);
        let a = straight.eval(e1 * v + e2 * -u);
        let b = turned.eval(e1 * u + e2 * v);
        assert!((a - b).abs() < 1e-9, "{n}: {a} {b}");
    }
}

/// A white picture there once: its rectangle stands out, all else stays; turned
/// over nothing does.
#[test]
fn a_picture_stands_once_and_turned_over() {
    let plane = Mapping::Planar {
        origin: DVec3::ZERO,
        normal: DVec3::Z,
    };
    let mut s = spec(Pattern::Image, plane);
    s.image = Some(Arc::new(GrayImage::new(2, 1, vec![1.0; 2]).unwrap()));
    s.stand.once = true;
    s.stand.at = DVec2::new(5.0, 3.0);
    let (e1, e2) = frame(DVec3::Z);
    let at = |t: &Texture, u: f64, v: f64| t.eval(e1 * u + e2 * v);
    // 2 mm wide and, as it is twice as wide as high, 1 mm high.
    let t = Texture::new("tex0", s.clone(), None);
    for (u, v, out) in [
        (5.0, 3.0, true),
        (5.95, 3.45, true),
        (6.05, 3.0, false),
        (5.0, 3.55, false),
        (0.0, 0.0, false),
    ] {
        let want = if out { -0.5 } else { 0.0 };
        assert!((at(&t, u, v) - want).abs() < 1e-9, "{u} {v}");
    }
    s.stand.inverted = true;
    let t = Texture::new("tex0", s, None);
    assert!(at(&t, 5.0, 3.0).abs() < 1e-9 && at(&t, 0.0, 0.0).abs() < 1e-9);
}
