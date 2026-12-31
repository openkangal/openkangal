// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves on bricks against answers in closed form (docs/design/waves-over-time.md).

use kangal_pulse::{
    divided, through, Case, Grid, Pulse, Rest, Room, Side, Stretch, Stuff, Through, Wave, LIGHT, Z0,
};
use std::f64::consts::{PI, TAU};

type C = [f64; 2];

fn times([a, b]: C, [c, d]: C) -> C {
    [a * c - b * d, a * d + b * c]
}

fn over(a: C, [c, d]: C) -> C {
    let s = c * c + d * d;
    let [x, y] = times(a, [c, -d]);
    [x / s, y / s]
}

/// The root whose imaginary part is not above 0: a wave that dies out.
fn root([a, b]: C) -> C {
    let size = a.hypot(b);
    let re = (0.5 * (size + a)).max(0.0).sqrt();
    let im = (0.5 * (size - a)).max(0.0).sqrt();
    match b > 0.0 {
        true => [-re, -im],
        false => [re, -im],
    }
}

fn off(a: C, b: C) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// What a plate `thick` mm sends back and lets through.
fn plate(f: f64, e: C, mu: f64, thick: f64) -> [C; 2] {
    let k = TAU * f / LIGHT;
    let q = root(times(e, [mu, 0.0]));
    // Its impedance over that of empty space.
    let z = over([mu, 0.0], q);
    let g = over([z[0] - 1.0, z[1]], [z[0] + 1.0, z[1]]);
    let size = (k * q[1] * thick).exp();
    let (sin, cos) = (-k * q[0] * thick).sin_cos();
    let (t, gg) = ([size * cos, size * sin], times(g, g));
    let tt = times(t, t);
    let round = times(gg, tt);
    let below = [1.0 - round[0], -round[1]];
    let back = over(times(g, [1.0 - tt[0], -tt[1]]), below);
    let gone = over(times([1.0 - gg[0], -gg[1]], t), below);
    [back, gone]
}

/// A wall of `stuffs`, the first of them empty: `of` says for a brick along the way, along
/// the field and along the third axis which it is. `sizes`: of the bricks of the bodies.
struct Wall<'a> {
    axis: usize,
    field: usize,
    lines: [Vec<f64>; 3],
    stuffs: &'a [Stuff],
    of: &'a dyn Fn([usize; 3]) -> u16,
    room: [f64; 2],
}

fn sent(w: &Wall, band: [f64; 2], at: &[f64]) -> Through {
    let out = sent_for(w, band, at, 1e-6);
    assert!(out.rings.is_none() && out.left < 1e-8);
    out
}

/// The same with a limit of time, s, whatever is left then.
fn sent_for(w: &Wall, band: [f64; 2], at: &[f64], longest: f64) -> Through {
    let other = 3 - w.axis - w.field;
    let on = Stretch::around(&w.lines[0], w.room[0], w.room[1]);
    let mut lines = [Vec::new(), Vec::new(), Vec::new()];
    lines[w.axis] = on.lines.clone();
    lines[w.field] = w.lines[1].clone();
    lines[other] = w.lines[2].clone();
    let n = [0, 1, 2].map(|a: usize| lines[a].len() - 1);
    let mut of = Vec::with_capacity(n[0] * n[1] * n[2]);
    for x in 0..n[0] {
        for y in 0..n[1] {
            for z in 0..n[2] {
                let i = [x, y, z];
                let along = i[w.axis];
                of.push(match (on.front..on.back).contains(&along) {
                    true => (w.of)([along - on.front, i[w.field], i[other]]),
                    false => 0,
                });
            }
        }
    }
    let grid = Grid { lines, of };
    let case = Case {
        grid: &grid,
        stuffs: w.stuffs,
        axis: w.axis,
        field: w.field,
        on: &on,
        band,
        at,
        shown: at[0],
        near: &[],
        longest,
    };
    through(&case, &mut |_| false).unwrap()
}

/// A plate over all of the wall in even bricks.
fn of_plate(own: Wave, thick: f64, size: f64, band: [f64; 2], at: &[f64]) -> Through {
    let wall = Wall {
        axis: 0,
        field: 2,
        lines: [divided(&[0.0, thick], size), vec![0.0, 1.0], vec![0.0, 1.0]],
        stuffs: &[Stuff::Wave(Wave::EMPTY), Stuff::Wave(own)],
        of: &|_| 1,
        room: [LIGHT / band[0] / 4.0, size],
    };
    sent(&wall, band, at)
}

const FEW: [f64; 3] = [3e9, 6e9, 9e9];

/// A box of metal swings at the frequency of the grid itself, to rounding: every sign and
/// every place at once. 48 x 40 x 32 mm, one half wave along two sides.
#[test]
fn a_box_swings_to_rounding() {
    for axis in 0..3 {
        let long = [48.0, 40.0, 32.0];
        let count = [24, 20, 16];
        let [a, b] = [(axis + 1) % 3, (axis + 2) % 3];
        let mut lines = [Vec::new(), Vec::new(), Vec::new()];
        for (k, c) in [(0, a), (1, b), (2, axis)] {
            lines[c] = (0..=count[k])
                .map(|i| long[k] * i as f64 / count[k] as f64)
                .collect();
        }
        let grid = Grid {
            lines,
            of: vec![0; count.iter().product()],
        };
        let stuffs = [Stuff::Wave(Wave::EMPTY)];
        let mut room = Room::new(&grid, &stuffs, [[Side::Metal; 2]; 3]).unwrap();
        let start = |i: [usize; 3]| {
            let part = |c: usize, k: usize| (PI * i[c] as f64 / count[k] as f64).sin();
            part(a, 0) * part(b, 1)
        };
        let n = grid.bricks();
        let mut edges = Vec::new();
        for x in 0..=n[0] {
            for y in 0..=n[1] {
                for z in 0..=n[2] {
                    let i = [x, y, z];
                    if i[axis] < n[axis] {
                        edges.push(i);
                    }
                }
            }
        }
        for i in &edges {
            room.set_electric(axis, *i, start(*i));
        }
        let steps = 300;
        for k in 0..steps {
            room.step_magnetic(if k == 0 { 0.5 } else { 1.0 });
            room.step_electric();
        }
        let dt = room.dt();
        let slope = |k: usize| (0.5 * PI / count[k] as f64).sin();
        let sum = slope(0).hypot(slope(1));
        let w = 2.0 / dt * (LIGHT * dt / 2.0 * sum).asin();
        assert!((w / TAU - 4.876_416_3e9).abs() < 1e3, "{}", w / TAU);
        let now = (w * steps as f64 * dt).cos();
        let miss = edges
            .iter()
            .map(|i| (room.electric(axis, *i) - now * start(*i)).abs());
        let miss = miss.fold(0.0, f64::max);
        println!("axis {axis}: {miss:e}");
        assert!(miss < 1e-12, "{miss:e}");
    }
}

#[test]
fn a_plate_sends_back_and_lets_through() {
    let own = Wave {
        permittivity: 4.0,
        ..Wave::EMPTY
    };
    let mut worst = Vec::new();
    for size in [0.5, 0.25] {
        let found = of_plate(own.clone(), 10.0, size, [3e9, 9e9], &FEW);
        let mut most = 0.0f64;
        for p in &found.points {
            let [back, gone] = plate(p.frequency, [4.0, 0.0], 1.0, 10.0);
            println!("{size} {p:?} wanted {back:?} {gone:?}");
            most = most.max(off(p.back, back)).max(off(p.through, gone));
        }
        worst.push(most);
    }
    // The note's numbers of the formula itself.
    let [back, gone] = plate(3e9, [4.0, 0.0], 1.0, 10.0);
    assert!(off(back, [-0.56224, -0.14571]) < 1e-5 && off(gone, [0.20422, -0.78800]) < 1e-5);
    assert!(worst[1] < 3e-3, "{worst:?}");
    // Half the brick, a quarter of the error.
    assert!((3.0..5.0).contains(&(worst[0] / worst[1])), "{worst:?}");
}

/// With bricks that grow in the empty room, sixty in the shortest wave.
#[test]
fn a_room_of_growing_bricks_does_as_well() {
    let wall = Wall {
        axis: 1,
        field: 0,
        lines: [divided(&[0.0, 10.0], 0.25), vec![0.0, 1.0], vec![0.0, 1.0]],
        stuffs: &[
            Stuff::Wave(Wave::EMPTY),
            Stuff::Wave(Wave {
                permittivity: 4.0,
                ..Wave::EMPTY
            }),
        ],
        of: &|_| 1,
        room: [LIGHT / 3e9 / 4.0, LIGHT / 9e9 / 60.0],
    };
    for p in &sent(&wall, [3e9, 9e9], &FEW).points {
        let [back, gone] = plate(p.frequency, [4.0, 0.0], 1.0, 10.0);
        assert!(off(p.back, back) < 3e-3 && off(p.through, gone) < 3e-3);
    }
}

/// With permittivity and permeability alike nothing comes back.
#[test]
fn a_plate_that_fits_the_room_sends_nothing_back() {
    let own = Wave {
        permittivity: 2.0,
        permeability: 2.0,
        ..Wave::EMPTY
    };
    for p in &of_plate(own, 10.0, 0.25, [3e9, 9e9], &FEW).points {
        let [back, gone] = plate(p.frequency, [2.0, 0.0], 2.0, 10.0);
        assert!(off(back, [0.0, 0.0]) < 1e-12);
        assert!(off(p.back, back) < 1e-3, "{p:?}");
        assert!(off(p.through, gone) < 2e-3, "{p:?} {gone:?}");
    }
}

/// 5 mm of water at 25 °C, 3 GHz: a permittivity that comes late.
#[test]
fn water_takes_its_time() {
    let (steady, end, at) = (78.300_969_310_7, 5.167_863_974_5, 19.373_067_060_4e9);
    let own = Wave {
        permittivity: end,
        rests: vec![Rest {
            share: steady - end,
            at,
        }],
        ..Wave::EMPTY
    };
    let x = 3e9 / at;
    let share = (steady - end) / (1.0 + x * x);
    let [back, gone] = plate(3e9, [end + share, -share * x], 1.0, 5.0);
    assert!(off(back, [-0.700_793, 0.260_845]) < 2e-6, "{back:?}");
    let found = of_plate(own, 5.0, 0.05, [2e9, 4e9], &[3e9]);
    let p = found.points[0];
    println!("{p:?} wanted {back:?} {gone:?}");
    assert!(off(p.back, back) < 2e-4 && off(p.through, gone) < 2e-4);
}

/// A plate that carries a current: 0.5 S/m.
#[test]
fn a_current_takes_power() {
    let conductivity = 0.5e-3;
    let own = Wave {
        permittivity: 4.0,
        conductivity,
        ..Wave::EMPTY
    };
    for p in &of_plate(own, 10.0, 0.25, [3e9, 9e9], &FEW).points {
        let lost = conductivity * Z0 * LIGHT / (TAU * p.frequency);
        let [back, gone] = plate(p.frequency, [4.0, -lost], 1.0, 10.0);
        println!("{p:?} wanted {back:?} {gone:?}");
        assert!(off(p.back, back) < 3e-3 && off(p.through, gone) < 3e-3);
    }
}

/// Strips of metal, closer to each other than half a wave: what does not come back gets
/// through.
#[test]
fn metal_loses_nothing() {
    let across = divided(&[0.0, 10.0], 0.5);
    let wall = Wall {
        axis: 2,
        field: 0,
        lines: [divided(&[0.0, 1.0], 0.5), across.clone(), across],
        stuffs: &[Stuff::Wave(Wave::EMPTY), Stuff::Metal],
        of: &|[_, j, k]| u16::from(j < 10 && k < 14),
        room: [LIGHT / 3e9 / 4.0, 0.5],
    };
    // Half a wave of 15 GHz fits between the mirrors: such a wave goes nowhere, so what
    // little the pulse has of it stays, far above the band that is asked for.
    let found = sent_for(&wall, [3e9, 9e9], &FEW, 1e-8);
    let rings = found.rings.expect("told what still swings");
    assert!((rings / 15e9 - 1.0).abs() < 5e-3, "{rings}");
    assert!(found.left < 1e-3, "{}", found.left);
    for p in &found.points {
        let size = |v: C| v[0] * v[0] + v[1] * v[1];
        let sum = size(p.back) + size(p.through);
        println!("{p:?}: {sum}");
        assert!((sum - 1.0).abs() < 5e-3, "{sum}");
        assert!(size(p.back) > 1e-4);
    }
}

/// A piece without any likeness answers alike, whichever way it is turned.
#[test]
fn every_way_through_is_alike() {
    let stuffs = [
        Stuff::Wave(Wave::EMPTY),
        Stuff::Wave(Wave {
            permittivity: 3.0,
            permeability: 1.5,
            conductivity: 1e-4,
            rests: vec![Rest {
                share: 2.0,
                at: 5e9,
            }],
            along: [1.0; 3],
        }),
        Stuff::Metal,
    ];
    let mut first: Option<Through> = None;
    for axis in 0..3 {
        for field in (0..3).filter(|f| *f != axis) {
            let wall = Wall {
                axis,
                field,
                lines: [
                    divided(&[0.0, 3.0], 1.0),
                    divided(&[0.0, 6.0], 1.0),
                    divided(&[0.0, 8.0], 1.0),
                ],
                stuffs: &stuffs,
                of: &|[i, j, k]| match (i, j, k) {
                    (0, 0..=2, 1..=5) => 1,
                    (1, 1..=3, 0..=4) => 1,
                    (2, 4, 2..=6) => 2,
                    _ => 0,
                },
                room: [20.0, 1.0],
            };
            let found = sent(&wall, [3e9, 9e9], &FEW);
            let Some(first) = &first else {
                first = Some(found);
                continue;
            };
            for (p, q) in found.points.iter().zip(&first.points) {
                let miss = off(p.back, q.back).max(off(p.through, q.through));
                assert!(miss < 1e-9, "{axis} {field}: {miss:e}");
            }
        }
    }
}

/// One line of bricks of 1 mm: what the layer sends back, against a line so long that
/// nothing returns.
#[test]
fn an_open_end_sends_hardly_anything_back() {
    let run = |bricks: usize| {
        let grid = Grid {
            lines: [
                (0..=bricks).map(|i| i as f64).collect(),
                vec![0.0, 1.0],
                vec![0.0, 1.0],
            ],
            of: vec![0; bricks],
        };
        let sides = [[Side::Open; 2], [Side::Metal; 2], [Side::Mirror; 2]];
        let mut room = Room::new(&grid, &[Stuff::Wave(Wave::EMPTY)], sides).unwrap();
        let pulse = Pulse::over([0.5e9, 10e9]);
        let dt = room.dt();
        // The wave starts in the middle and is seen 20 bricks further.
        let mid = bricks / 2;
        let mut seen = Vec::new();
        for n in 1..=700 {
            let value = pulse.value((n as f64 - 0.5) * dt);
            room.step_magnetic(1.0);
            room.step_electric();
            for k in 0..2 {
                room.drive(1, [mid, 0, k], 2.0 * value / Z0);
            }
            seen.push(room.electric(1, [mid + 20, 0, 0]));
        }
        seen
    };
    // Light goes 0.57 bricks in a step: from the ends of the long line nothing is back yet.
    let (short, long) = (run(120), run(1600));
    let most = |v: &mut dyn Iterator<Item = f64>| v.fold(0.0, |m: f64, v| m.max(v.abs()));
    let pulse = most(&mut long.iter().copied());
    let miss = most(&mut short.iter().zip(&long).map(|(a, b)| a - b));
    println!("{:e}", miss / pulse);
    assert!(pulse > 0.5 && miss < 1e-4 * pulse);
}

#[test]
fn what_cannot_be_is_refused() {
    let grid = Grid {
        lines: [vec![0.0, 1.0], vec![0.0, 1.0], vec![0.0, 1.0]],
        of: vec![0],
    };
    let bad = [Stuff::Wave(Wave {
        permittivity: 0.5,
        ..Wave::EMPTY
    })];
    assert!(Room::new(&grid, &bad, [[Side::Metal; 2]; 3]).is_err());
    let empty = [Stuff::Wave(Wave::EMPTY)];
    assert!(Room::new(&grid, &empty, [[Side::Open; 2]; 3]).is_err());
}
