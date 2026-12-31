// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin walls in a blow against closed answers
//! (docs/design/walls-in-a-blow.md, "Known answers").

use crate::parts::{balanced, bar, elastic, follow, near, DENSITY, YOUNG};
use kangal_fe::nonlinear::{Hardening, Law};
use kangal_impact::{Body, Ending, Floor, Follow, Hold, Load, NodeRef, Settings, Study, Wall};
use kangal_response::Curve;
use std::f64::consts::PI;

type Mesh = (Vec<[f64; 3]>, Vec<[u32; 3]>);

/// A flat sheet of `a` by `b` in rows of nearly even triangles, every other row
/// shifted by half a side.
fn sheet([a, b]: [f64; 2], [nx, ny]: [u32; 2]) -> Mesh {
    let (mut points, mut rows) = (Vec::new(), Vec::new());
    let side = a / f64::from(nx);
    for k in 0..=ny {
        let y = b * f64::from(k) / f64::from(ny);
        let at = |i: u32| side * f64::from(i);
        let row: Vec<f64> = match k % 2 {
            0 => (0..=nx).map(at).collect(),
            _ => std::iter::once(0.0)
                .chain((0..nx).map(|i| at(i) + 0.5 * side))
                .chain([a])
                .collect(),
        };
        let first = points.len() as u32;
        rows.push((first, row.len() as u32));
        points.extend(row.into_iter().map(|x| [x, y, 0.0]));
    }
    let mut triangles = Vec::new();
    for pair in rows.windows(2) {
        let [(low, m), (high, n)] = [pair[0], pair[1]];
        let x = |p: u32| points[p as usize][0];
        let (mut i, mut j) = (0, 0);
        while i + 1 < m || j + 1 < n {
            if j + 1 == n || (i + 1 < m && x(low + i + 1) <= x(high + j + 1)) {
                triangles.push([low + i, low + i + 1, high + j]);
                i += 1;
            } else {
                triangles.push([low + i, high + j + 1, high + j]);
                j += 1;
            }
        }
    }
    (points, triangles)
}

fn quiet(time: f64) -> Settings {
    Settings {
        samples: 400,
        frames: 0,
        ..Settings::until(time)
    }
}

fn hold(study: &mut Study, node: usize, axes: &[usize]) {
    for k in axes {
        let mut direction = [0.0; 3];
        direction[*k] = 1.0;
        study.holds.push(Hold {
            body: 0,
            node: node as u32,
            direction,
            speed: None,
        });
    }
}

/// The largest height of the watched node, and when it is back at 0.
fn swing(study: &Study) -> (f64, f64) {
    let out = follow(study);
    assert_eq!(out.ending, Ending::Complete);
    balanced(&out, 0.005);
    let high = out.history.iter().map(|h| (h.time, h.watched[0][0][2]));
    let all: Vec<(f64, f64)> = high.collect();
    let most = all.iter().map(|h| h.1).fold(f64::MIN, f64::max);
    let back = all.windows(2).find(|w| w[0].1 > 0.0 && w[1].1 <= 0.0);
    let back = back.map_or(f64::NAN, |w| {
        w[0].0 + (w[1].0 - w[0].0) * w[0].1 / (w[0].1 - w[1].1)
    });
    (most, back)
}

fn nearest(points: &[[f64; 3]], to: [f64; 3]) -> usize {
    let far = |x: &[f64; 3]| (0..3).map(|k| (x[k] - to[k]).powi(2)).sum::<f64>();
    let each = points.iter().enumerate();
    each.min_by(|a, b| far(a.1).total_cmp(&far(b.1))).unwrap().0
}

/// A square plate held at its edges against moving, struck so that it swings in
/// its first shape: `w = 2 pi² / a² sqrt(E h² / (12 (1 - nu²) rho))`, up to
/// `v / w`, back after `pi / w`. The triangles are a little too stiff.
#[test]
fn a_struck_plate_swings_as_theory_says() {
    let (points, triangles) = sheet([100.0; 2], [10, 12]);
    let rate = 2.0 * PI * PI / 1e4 * (YOUNG / (12.0 * 0.91 * DENSITY)).sqrt();
    let speed = 100.0;
    let shape = |x: &[f64; 3]| (PI * x[0] / 100.0).sin() * (PI * x[1] / 100.0).sin();
    let mut wall = Wall::new(
        "plate",
        (points.clone(), triangles),
        1.0,
        elastic(0.3),
        DENSITY,
    );
    wall.started = points
        .iter()
        .map(|x| [0.0, 0.0, speed * shape(x)])
        .collect();
    let mut study = Study::new(Vec::new(), quiet(1.1 * PI / rate));
    study.walls.push(wall);
    for (n, x) in points.iter().enumerate() {
        if x[..2].iter().any(|v| *v < 1e-9 || *v > 100.0 - 1e-9) {
            hold(&mut study, n, &[0, 1, 2]);
        }
    }
    let middle = nearest(&points, [50.0, 50.0, 0.0]);
    study.watched.push(NodeRef {
        body: 0,
        node: middle as u32,
    });
    let (high, back) = swing(&study);
    near(high, speed * shape(&points[middle]) / rate, 0.06);
    near(back, PI / rate, 0.06);
}

/// A strip that cannot turn at one end swings as a beam: `(1.8751 / L)² sqrt(E
/// h² / (12 rho))`. Without the mirror behind its end it would hang from a hinge
/// and only fly off.
#[test]
fn a_side_that_cannot_turn_clamps() {
    let long = 50.0;
    let (points, triangles) = sheet([long, 12.5], [12, 4]);
    let root: f64 = 1.875_104_07;
    let rate = (root / long).powi(2) * (YOUNG / (12.0 * DENSITY)).sqrt();
    let part = (root.cosh() + root.cos()) / (root.sinh() + root.sin());
    let shape = |x: &[f64; 3]| {
        let z = root * x[0] / long;
        0.5 * (z.cosh() - z.cos() - part * (z.sinh() - z.sin()))
    };
    let mut wall = Wall::new(
        "strip",
        (points.clone(), triangles),
        1.0,
        elastic(0.0),
        DENSITY,
    );
    let mut end: Vec<usize> = (0..points.len()).filter(|n| points[*n][0] < 1e-9).collect();
    end.sort_by(|a, b| points[*a][1].total_cmp(&points[*b][1]));
    wall.still = end.windows(2).map(|w| [w[0] as u32, w[1] as u32]).collect();
    wall.started = points
        .iter()
        .map(|x| [0.0, 0.0, 100.0 * shape(x)])
        .collect();
    let mut study = Study::new(Vec::new(), quiet(1.1 * PI / rate));
    study.walls.push(wall);
    end.iter().for_each(|n| hold(&mut study, *n, &[0, 1, 2]));
    study.watched.push(NodeRef {
        body: 0,
        node: nearest(&points, [long, 6.25, 0.0]) as u32,
    });
    let (high, back) = swing(&study);
    near(high, 100.0 / rate, 0.06);
    near(back, PI / rate, 0.06);
}

/// A ring struck outward all around grows until its strength has taken what it
/// was given: `rho v² / 2 = s² / (2 E) + s e` for each volume, so its radius ends
/// at `exp(e + s / E)` times the drawn one. Its curvature is drawn, so that
/// alone strains nothing.
#[test]
fn a_ring_grows_until_its_strength_took_the_blow() {
    const AROUND: u32 = 36;
    let radius = 50.0;
    let (strength, density) = (200.0, 7.85e-9);
    let height = 1.8 * radius * (PI / f64::from(AROUND)).sin();
    let mut points = Vec::new();
    for j in 0..3u32 {
        for i in 0..AROUND {
            let turn = 2.0 * PI * (f64::from(i) + 0.5 * f64::from(j % 2)) / f64::from(AROUND);
            let (sin, cos) = turn.sin_cos();
            points.push([radius * cos, radius * sin, height * f64::from(j)]);
        }
    }
    let mut triangles = Vec::new();
    let node = |j: u32, i: u32| j * AROUND + i % AROUND;
    for i in 0..AROUND {
        triangles.push([node(0, i), node(0, i + 1), node(1, i)]);
        triangles.push([node(0, i + 1), node(1, i + 1), node(1, i)]);
        triangles.push([node(1, i), node(1, i + 1), node(2, i + 1)]);
        triangles.push([node(1, i), node(2, i + 1), node(2, i)]);
    }
    let law = Law::Plastic {
        young: YOUNG,
        poisson: 0.3,
        hardening: Hardening::ideal(strength),
    };
    let speed = 1e5;
    let mut wall = Wall::new("ring", (points.clone(), triangles), 1.0, law, density);
    let out = |x: &[f64; 3]| [speed * x[0] / radius, speed * x[1] / radius, 0.0];
    wall.started = points.iter().map(out).collect();
    let mut study = Study::new(Vec::new(), quiet(2.4e-4));
    study.walls.push(wall);
    // The first point lies on x.
    study.watched.push(NodeRef { body: 0, node: 0 });
    let out = follow(&study);
    let grown = out
        .history
        .iter()
        .map(|h| 1.0 + h.watched[0][0][0] / radius);
    let most = grown.fold(0.0, f64::max);
    let given = 0.5 * density * speed * speed;
    let flows = (given - 0.5 * strength * strength / YOUNG) / strength;
    near(most.ln(), flows + strength / YOUNG, 0.01);
    balanced(&out, 0.005);
    let last = &out.history[out.history.len() - 1];
    let part = flows * strength / given;
    near(last.energies.plastic, part * last.energies.start, 0.01);
}

/// A sheet folded by 90 degrees flies and turns freely: its fold keeps its
/// angle, and momentum and energy stay.
///
/// What flies outward bends it, and that energy is missing in the motion. It grows
/// with the fourth power of the speed: two strips joined in a corner, reckoned apart,
/// keep up to 0.69 N mm of 356 here and 11 of 1425 at twice the speed.
#[test]
fn a_folded_sheet_flies_as_one_body() {
    let (mut points, triangles) = sheet([20.0, 34.64], [4, 8]);
    for p in points.iter_mut().filter(|p| p[1] > 17.32 + 1e-9) {
        *p = [p[0], 17.32, p[1] - 17.32];
    }
    let mut wall = Wall::new(
        "angle",
        (points.clone(), triangles),
        1.0,
        elastic(0.3),
        DENSITY,
    );
    wall.velocity = [1500.0, -1000.0, 500.0];
    wall.spin = Some(kangal_impact::Spin {
        point: [10.0, 17.32, 0.0],
        speed: [1000.0, 250.0, -400.0],
    });
    // A quarter turn.
    let mut study = Study::new(Vec::new(), quiet(1.6e-3));
    study.walls.push(wall);
    for to in [[10.0, 0.0, 0.0], [10.0, 17.32, 0.0], [10.0, 17.32, 17.32]] {
        study.watched.push(NodeRef {
            body: 0,
            node: nearest(&points, to) as u32,
        });
    }
    let out = follow(&study);
    balanced(&out, 0.002);
    let (first, last) = (&out.history[0], &out.history[out.history.len() - 1]);
    for k in 0..3 {
        near(last.momentum[k], first.momentum[k], 1e-9);
    }
    near(last.energies.kinetic, first.energies.kinetic, 0.005);
    let place = |i: usize| {
        let drawn = points[study.watched[i].node as usize];
        [0, 1, 2].map(|k| drawn[k] + last.watched[i][0][k])
    };
    let [a, b, c] = [place(0), place(1), place(2)];
    let cosine: f64 = (0..3).map(|k| (a[k] - b[k]) * (c[k] - b[k])).sum::<f64>() / 300.0;
    let drawn: f64 = {
        let at = |i: usize| points[study.watched[i].node as usize];
        let (a, b, c) = (at(0), at(1), at(2));
        (0..3).map(|k| (a[k] - b[k]) * (c[k] - b[k])).sum::<f64>() / 300.0
    };
    assert!((cosine - drawn).abs() < 0.01, "{cosine}, drawn {drawn}");
}

/// A plate that falls flat jumps back with its speed; the push of the floor is
/// twice its momentum, and it stops half its thickness above.
#[test]
fn a_plate_falls_flat() {
    let (points, triangles) = sheet([20.0, 17.32], [4, 4]);
    let lift = |p: &[f64; 3]| [p[0], p[1], 0.6];
    let points: Vec<[f64; 3]> = points.iter().map(lift).collect();
    let wall = Wall::new("plate", (points, triangles), 1.0, elastic(0.3), DENSITY);
    let mut study = Study::new(Vec::new(), quiet(1e-4));
    study.walls.push(wall.moving([0.0, 0.0, -5000.0]));
    study.floors.push(Floor {
        point: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        friction: 0.0,
    });
    study.watched.push(NodeRef { body: 0, node: 7 });
    let out = follow(&study);
    let last = &out.history[out.history.len() - 1];
    near(last.speed[0][2], 5000.0, 0.01);
    let lowest = out.history.iter().map(|h| h.watched[0][0][2]);
    let lowest = lowest.fold(f64::INFINITY, f64::min);
    // 0.1 to the floor, and a little into its spring.
    assert!((-0.13..=-0.09).contains(&lowest), "{lowest}");
    let push: f64 = (out.history.windows(2))
        .map(|w| (w[1].time - w[0].time) * w[1].floors[0][2])
        .sum();
    let mass = DENSITY * 20.0 * 17.32;
    near(push, mass * (last.speed[0][2] + 5000.0), 1e-6);
}

/// Two pieces of one wall that lie over each other: the one that flies hands its
/// speed on to the one at rest.
#[test]
fn equal_plates_hand_their_speed_on() {
    let (mut points, mut triangles) = sheet([20.0, 17.32], [4, 4]);
    let count = points.len() as u32;
    let above: Vec<[f64; 3]> = points.iter().map(|p| [p[0], p[1], 2.5]).collect();
    points.extend(above);
    let again: Vec<[u32; 3]> = triangles.iter().map(|t| t.map(|n| n + count)).collect();
    triangles.extend(again);
    let two = [&points[..count as usize], &points[count as usize..]];
    let one = |k: usize, name: &str| {
        let own = triangles[..triangles.len() / 2].to_vec();
        Wall::new(name, (two[k].to_vec(), own), 1.0, elastic(0.3), DENSITY)
    };
    // As two walls.
    let mut study = Study::new(Vec::new(), quiet(1e-3));
    study.walls.push(one(0, "low"));
    study.walls.push(one(1, "high").moving([0.0, 0.0, -5000.0]));
    let out = follow(&study);
    let last = &out.history[out.history.len() - 1];
    near(last.speed[0][2], -5000.0, 0.02);
    assert!(last.speed[1][2].abs() < 100.0, "{:?}", last.speed);
    let mass = DENSITY * 20.0 * 17.32;
    near(last.momentum[2], -5000.0 * mass, 1e-9);

    // As one that touches itself, pushed on one piece.
    let mut study = Study::new(Vec::new(), quiet(1e-3));
    let whole = Wall::new(
        "both",
        (points.clone(), triangles),
        1.0,
        elastic(0.3),
        DENSITY,
    );
    study.walls.push(whole);
    study.itself = true;
    study.curves.push(
        Curve::new(
            vec![[0.0, 1.0], [1e-6, 1.0], [1e-6, 0.0], [1.0, 0.0]],
            Default::default(),
        )
        .expect("a table"),
    );
    let all = study.walls[0].triangles.len() as u32;
    let faces: Vec<(u32, u8)> = (all / 2..all).map(|t| (t, 0)).collect();
    study.loads.push(Load::Pressure {
        body: 0,
        faces,
        // Down on the upper piece: 5000 mm/s after 1e-6 s.
        value: DENSITY * 5000.0 / 1e-6,
        curve: 0,
    });
    for node in [0, count] {
        study.watched.push(NodeRef { body: 0, node });
    }
    let out = follow(&study);
    let last = &out.history[out.history.len() - 1];
    let [low, high] = [0, 1].map(|k| last.watched[k][1][2]);
    assert!(
        low < -3000.0 && high.abs() < 0.5 * low.abs(),
        "{low} {high}"
    );
    near(last.momentum[2], -5000.0 * mass, 0.01);
}

/// A rigid block strikes a free plate: what one loses the other gets, and
/// nothing goes missing.
#[test]
fn a_block_strikes_a_plate() {
    let (points, triangles) = sheet([40.0, 34.64], [8, 8]);
    let mut block = bar(15.0, 10.0, 10.0, 1, 1);
    for x in &mut block.nodes {
        *x = [x[0], x[1] + 12.0, x[2] + 0.7];
    }
    let mut study = Study::new(
        vec![Body::new("block", block, elastic(0.3), DENSITY).moving([0.0, 0.0, -10_000.0])],
        quiet(3e-4),
    );
    study.rigid.push(0);
    let wall = Wall::new("plate", (points, triangles), 1.0, elastic(0.3), DENSITY);
    study.walls.push(wall);
    let out = follow(&study);
    assert_eq!(out.ending, Ending::Complete);
    let (first, last) = (&out.history[0], &out.history[out.history.len() - 1]);
    near(last.momentum[2], first.momentum[2], 1e-9);
    assert!(last.speed[1][2] < last.speed[0][2], "{:?}", last.speed);
    balanced(&out, 0.03);
}

/// A wall whose rim hangs on the middle of another one goes with it, and what
/// pushes one of them moves both.
#[test]
fn a_wall_hangs_on_another() {
    let (points, triangles) = sheet([20.0, 17.32], [4, 4]);
    let one = triangles[10];
    let shares = [0.5, 0.3, 0.2];
    let mut root = [0.0; 3];
    for (n, share) in one.iter().zip(shares) {
        (0..3).for_each(|k| root[k] += share * points[*n as usize][k]);
    }
    // One triangle that stands on it.
    let other = vec![
        root,
        [root[0] + 4.0, root[1], 5.0],
        [root[0] - 1.0, root[1], 5.0],
    ];
    let mut study = Study::new(Vec::new(), quiet(1e-4));
    let low = Wall::new("low", (points, triangles), 1.0, elastic(0.3), DENSITY);
    study.walls.push(low);
    let up = Wall::new("up", (other, vec![[0, 1, 2]]), 1.0, elastic(0.3), DENSITY);
    study.walls.push(up);
    study.apart.push([0, 1]);
    study.follows.push(Follow {
        node: NodeRef { body: 1, node: 0 },
        body: 0,
        of: one,
        shares,
    });
    study.curves.push(Curve::constant(1.0));
    let all = study.walls[0].triangles.len() as u32;
    study.loads.push(Load::Pressure {
        body: 0,
        faces: (0..all).map(|t| (t, 1)).collect(),
        value: 0.01,
        curve: 0,
    });
    study.watched.push(NodeRef { body: 1, node: 0 });
    study
        .watched
        .extend(one.map(|node| NodeRef { body: 0, node }));
    let out = follow(&study);
    let last = &out.history[out.history.len() - 1];
    let [up, a, b, c] = [0, 1, 2, 3].map(|k| last.watched[k][0][2]);
    let want = shares[0] * a + shares[1] * b + shares[2] * c;
    assert!(up > 0.0, "{up}");
    near(up, want, 1e-6);
    // Force by time; the plate stays all but flat.
    near(last.momentum[2], 0.01 * 20.0 * 17.32 * last.time, 0.02);
    balanced(&out, 0.01);
}

/// Fixes the points of wall `body` for which `is` to the triangles of the first
/// one they lie on.
fn fix(study: &mut Study, body: usize, is: impl Fn(&[f64; 3]) -> bool) {
    let low = &study.walls[0];
    let mut out = Vec::new();
    for (n, x) in study.walls[body].points.iter().enumerate() {
        if !is(x) {
            continue;
        }
        let shares = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|k| low.points[k as usize]);
            let part = |p: [f64; 3], q: [f64; 3]| {
                (p[0] - x[0]) * (q[1] - x[1]) - (p[1] - x[1]) * (q[0] - x[0])
            };
            let own = [part(b, c), part(c, a), part(a, b)];
            let whole: f64 = own.iter().sum();
            own.map(|o| o / whole)
        };
        let on = low.triangles.iter().map(|t| (*t, shares(t)));
        let on = on.max_by(|p, q| {
            let least = |s: &[f64; 3]| s.iter().copied().fold(f64::INFINITY, f64::min);
            least(&p.1).total_cmp(&least(&q.1))
        });
        let (of, shares) = on.expect("a triangle");
        let shares = shares.map(|s| s.max(0.0));
        let whole: f64 = shares.iter().sum();
        out.push(Follow {
            node: NodeRef {
                body,
                node: n as u32,
            },
            body: 0,
            of,
            shares: shares.map(|s| s / whole),
        });
    }
    study.follows.extend(out);
}

/// A clamped strip of two halves, the second one hung on the end of the first:
/// it swings as one beam. Without the turning it would fold at the joint.
#[test]
fn a_joint_hands_on_the_turning() {
    let (half, wide) = (25.0, 12.5);
    let long = 2.0 * half;
    let root: f64 = 1.875_104_07;
    let rate = (root / long).powi(2) * (YOUNG / (12.0 * DENSITY)).sqrt();
    let part = (root.cosh() + root.cos()) / (root.sinh() + root.sin());
    let shape = |x: &[f64; 3]| {
        let z = root * x[0] / long;
        0.5 * (z.cosh() - z.cos() - part * (z.sinh() - z.sin()))
    };
    let mut study = Study::new(Vec::new(), quiet(1.1 * PI / rate));
    for (name, from, across) in [("first", 0.0, 4), ("second", half, 6)] {
        let (mut points, triangles) = sheet([half, wide], [8, across]);
        points.iter_mut().for_each(|p| p[0] += from);
        let mut wall = Wall::new(name, (points, triangles), 1.0, elastic(0.0), DENSITY);
        wall.started = wall
            .points
            .iter()
            .map(|x| [0.0, 0.0, 100.0 * shape(x)])
            .collect();
        study.walls.push(wall);
    }
    let points = study.walls[0].points.clone();
    let mut end: Vec<usize> = (0..points.len()).filter(|n| points[*n][0] < 1e-9).collect();
    end.sort_by(|a, b| points[*a][1].total_cmp(&points[*b][1]));
    study.walls[0].still = end.windows(2).map(|w| [w[0] as u32, w[1] as u32]).collect();
    end.iter().for_each(|n| hold(&mut study, *n, &[0, 1, 2]));
    fix(&mut study, 1, |x| x[0] < half + 1e-9);
    study.apart.push([0, 1]);
    let tip = nearest(&study.walls[1].points, [long, 0.5 * wide, 0.0]);
    study.watched.push(NodeRef {
        body: 1,
        node: tip as u32,
    });
    let (high, back) = swing(&study);
    near(high, 100.0 / rate, 0.08);
    near(back, PI / rate, 0.08);
}

/// Two strips welded face to face bend as one of twice the thickness, not as two
/// that slide: eight times as stiff instead of twice.
#[test]
fn a_wall_laid_on_another_bends_with_it() {
    let (long, wide) = (100.0, 25.0);
    let (points, triangles) = sheet([long, wide], [20, 6]);
    // Held at both ends against going up; the first shape is half a wave.
    let rate = (PI / long).powi(2) * (4.0 * YOUNG / (12.0 * DENSITY)).sqrt();
    let speed = |x: &[f64; 3]| [0.0, 0.0, 100.0 * (PI * x[0] / long).sin()];
    let mut study = Study::new(Vec::new(), quiet(1.1 * PI / rate));
    for (name, z) in [("low", 0.0), ("high", 1.0)] {
        let own: Vec<[f64; 3]> = points.iter().map(|p| [p[0], p[1], z]).collect();
        let mesh = (own, triangles.clone());
        let mut wall = Wall::new(name, mesh, 1.0, elastic(0.0), DENSITY);
        wall.started = points.iter().map(speed).collect();
        study.walls.push(wall);
    }
    for (n, x) in points.iter().enumerate() {
        if x[0] < 1e-9 || x[0] > long - 1e-9 {
            hold(&mut study, n, &[2]);
        }
    }
    fix(&mut study, 1, |_| true);
    study.apart.push([0, 1]);
    let middle = nearest(&points, [0.5 * long, 0.5 * wide, 0.0]);
    let there = (PI * points[middle][0] / long).sin();
    study.watched.push(NodeRef {
        body: 0,
        node: middle as u32,
    });
    let (high, back) = swing(&study);
    near(high, 100.0 * there / rate, 0.08);
    near(back, PI / rate, 0.08);
}

/// What a wall does not know is refused, not left out.
#[test]
fn walls_refuse_what_they_do_not_know() {
    let (points, triangles) = sheet([20.0, 17.32], [4, 4]);
    let plain = Wall::new("plate", (points, triangles), 1.0, elastic(0.3), DENSITY);
    let refused = |wall: Wall| {
        let mut study = Study::new(Vec::new(), quiet(1e-5));
        study.walls.push(wall);
        let mut watch = kangal_impact::Watch {
            progress: &mut |_| true,
            stopped: &|| false,
        };
        kangal_impact::run(&study, &mut watch).is_err()
    };
    assert!(!refused(plain.clone()));
    let hardening = Hardening::ideal(200.0).moving(0.5);
    let law = Law::Plastic {
        young: YOUNG,
        poisson: 0.3,
        hardening,
    };
    assert!(refused(Wall {
        law,
        ..plain.clone()
    }));
    let mut thin = plain.clone();
    thin.thickness[0] = 0.0;
    assert!(refused(thin));
    let mut inner = plain;
    // A side with a triangle on both sides.
    let [a, b, _] = inner.triangles[3];
    let both = inner
        .triangles
        .iter()
        .filter(|t| t.contains(&a) && t.contains(&b));
    let side = match both.count() {
        2 => [a, b],
        _ => [inner.triangles[3][1], inner.triangles[3][2]],
    };
    inner.still = vec![side];
    assert!(refused(inner));
}
