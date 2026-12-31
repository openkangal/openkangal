// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known problems of shells and beams. Refined further and with their agreed
//! errors they are in `kangal-verify`.

use glam::DVec3;
use kangal_shell::cases::*;
use kangal_shell::grid::{grid, Cells};
use kangal_shell::*;
use std::f64::consts::PI;

const STEEL: (f64, f64, f64) = (210_000.0, 0.3, 7.85e-9);

fn steel() -> Ply {
    Ply::even(STEEL.0, STEEL.1, STEEL.2)
}

type Make = fn(usize, Cells) -> Result<Case, ShellError>;

/// The obstacle course: how near the reference a mesh of 16 cells comes. The
/// hemisphere, 250 times as wide as thick, takes 32 cells of triangles: flat ones
/// hinder its bending until they are small enough (0.09, 0.50, 0.93, 0.99).
#[test]
fn the_obstacle_course() {
    let all: [(&str, Make, [f64; 2], usize); 5] = [
        ("roof", roof, [0.03, 0.03], 16),
        ("pinched cylinder", pinched_cylinder, [0.08, 0.08], 16),
        ("hemisphere", holed_hemisphere, [0.03, 0.03], 32),
        (
            "twisted, flat",
            |n, c| twisted_strip(n, c, true),
            [0.02, 0.02],
            16,
        ),
        (
            "twisted, on edge",
            |n, c| twisted_strip(n, c, false),
            [0.02, 0.02],
            16,
        ),
    ];
    let mut bad = Vec::new();
    for (name, make, limits, triangles) in all {
        for (cells, limit) in [Cells::Quads, Cells::Triangles].into_iter().zip(limits) {
            let ratio = |n: usize| {
                let c = make(n, cells).unwrap();
                c.solve().unwrap() / c.reference
            };
            let finest = if cells == Cells::Triangles {
                triangles
            } else {
                16
            };
            let all = [finest / 4, finest / 2, finest].map(ratio);
            println!("{name}, {cells:?}: {all:.4?}");
            if (all[2] - 1.0).abs() > limit {
                bad.push(name);
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

fn middle(n: usize) -> Place {
    Place::Point(((n + 1) * (n / 2) + n / 2) as u32)
}

/// Thin and thick plates, even and uneven cells: no locking. The cells stay
/// convex up to a skew of a quarter.
#[test]
fn a_plate_sags_as_it_should() {
    let n = 16;
    for thickness in [0.02, 2.0, 20.0] {
        for cells in [Cells::Quads, Cells::Triangles] {
            for skew in [0.0, 0.2] {
                let layers = Layers::even(thickness, steel());
                let m = plate(n, cells, layers, skew).unwrap();
                let pressure = thickness.powi(3) * 0.01;
                let loads = (0..m.shells.len())
                    .map(|shell| Load::Pressure { shell, pressure })
                    .collect();
                let mut m = m;
                m.hold_where(|_| true, &[X, Y, TURN_Z]);
                let r = m.rest(&[loads], &|| false).unwrap().remove(0);
                let d = hand::plate_stiffness(STEEL.0, STEEL.1, thickness);
                let thin = hand::plate_sag(200.0, 200.0, d, pressure);
                // Shear of a plate held like this: that of a membrane.
                let s = 5.0 / 6.0 * STEEL.0 / 2.6 * thickness;
                let shear = 0.0736713 * pressure * 200.0 * 200.0 / s;
                let got = r.at(middle(n)).unwrap()[0].z;
                let ratio = got / (thin + shear);
                println!("{thickness} {cells:?} {skew}: {ratio:.4}");
                assert!((ratio - 1.0).abs() < 0.015, "{ratio}");
                assert!(r.unbalanced < 1e-6);
                assert!((r.support.z + pressure * 4e4).abs() < 1e-6 * pressure * 4e4);
            }
        }
    }
}

/// Cells with a corner that points inwards are refused, not computed.
#[test]
fn a_folded_cell_is_refused() {
    let mut m = plate(16, Cells::Quads, Layers::even(2.0, steel()), 0.3).unwrap();
    m.hold_where(|_| true, &[X, Y, TURN_Z]);
    assert!(matches!(
        m.rest(&[vec![Load::Free(1.0)]], &|| false),
        Err(ShellError::BadShell(_))
    ));
}

#[test]
fn a_plate_vibrates_and_buckles() {
    let n = 16;
    for cells in [Cells::Quads, Cells::Triangles] {
        let mut m = plate(n, cells, Layers::even(2.0, steel()), 0.2).unwrap();
        let mut flat = m.clone();
        flat.hold_where(|_| true, &[X, Y, TURN_Z]);
        let v = flat.vibrate(4, &|| false).unwrap();
        let d = hand::plate_stiffness(STEEL.0, STEEL.1, 2.0);
        let mass = 2.0 * STEEL.2;
        assert!((v.mass / (mass * 4e4) - 1.0).abs() < 1e-9);
        for (mode, waves) in v.modes.iter().zip([[1, 1], [1, 2], [2, 1], [2, 2]]) {
            let want = hand::plate_frequency([200.0; 2], waves, d, mass);
            println!("{cells:?} {waves:?}: {} for {want}", mode.frequency);
            assert!((mode.frequency / want - 1.0).abs() < 0.03);
            assert!(mode.remainder < 1e-6, "{:e} is left", mode.remainder);
        }
        // Pressed along x by 1 N/mm from both sides.
        let mut loads = Vec::new();
        for (p, x) in m.points.iter().enumerate() {
            let side = if x.x == 0.0 {
                1.0
            } else if (x.x - 200.0).abs() < 1e-9 {
                -1.0
            } else {
                continue;
            };
            let end = x.y == 0.0 || (x.y - 200.0).abs() < 1e-9;
            let share = 200.0 / n as f64 * if end { 0.5 } else { 1.0 };
            loads.push(Load::Force {
                place: Place::Point(p as u32),
                force: DVec3::X * (side * share),
                moment: DVec3::ZERO,
            });
        }
        let Place::Point(centre) = middle(n) else {
            unreachable!()
        };
        m.hold(centre, &[X, Y]);
        m.hold(centre + 1, &[Y]);
        let b = m.buckle(&loads, 2, &|| false).unwrap();
        let want = hand::plate_buckling(200.0, d);
        println!("{cells:?}: buckles at {} for {want}", b.modes[0].factor);
        assert!((b.modes[0].factor / want - 1.0).abs() < 0.02);
        assert!(b.modes[0].remainder < 1e-4 && b.complete);
    }
}

fn round(diameter: f64) -> Bar {
    Bar::new(Profile::Rod { diameter }.section().unwrap(), &steel())
}

/// A portal of three equal bars, feet held, pushed at the top, against slopes
/// and sway without stretch and shear.
#[test]
fn a_portal_sways() {
    let (h, l, f) = (3000.0, 4000.0, 1000.0);
    let mut m = Model {
        points: vec![
            DVec3::ZERO,
            DVec3::Z * h,
            DVec3::new(l, 0.0, h),
            DVec3::X * l,
        ],
        bars: vec![round(100.0)],
        ..Model::default()
    };
    for ends in [[0, 1], [1, 2], [2, 3]] {
        m.beams.push(Beam {
            ends,
            bar: 0,
            up: DVec3::Y,
            offset: [0.0; 2],
            warp: [Warp::Free; 2],
        });
    }
    for foot in [0, 3] {
        m.hold(foot, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    }
    let push = Load::Force {
        place: Place::Point(1),
        force: DVec3::X * f,
        moment: DVec3::ZERO,
    };
    let r = m.rest(&[vec![push]], &|| false).unwrap().remove(0);
    let i = PI / 64.0 * 1e8;
    // Both corners turn by `a`, the top sways by `d`. The corner:
    // `4 a / h - 6 d / h² + 6 a / l = 0`; the posts:
    // `f = 2 E I (12 d / h³ - 6 a / h²)`.
    let turn = 6.0 / (h * h) / (4.0 / h + 6.0 / l);
    let want = f / (2.0 * STEEL.0 * i * (12.0 / h.powi(3) - 6.0 * turn / (h * h)));
    let got = r.at(Place::Point(1)).unwrap()[0].x;
    println!("{got} for {want}");
    assert!((got / want - 1.0).abs() < 0.01);
    assert!((r.support.x + f).abs() < 1e-6);
}

/// A cantilever beam: bending frequencies `(1.8751, 4.6941)² / 2π √(E I / m L⁴)`
/// and Euler's load.
#[test]
fn a_beam_vibrates_and_buckles() {
    let l = 1000.0;
    let n = 8u32;
    let mut m = Model {
        bars: vec![round(10.0)],
        ..Model::default()
    };
    m.points = (0..=n)
        .map(|i| DVec3::X * (l * f64::from(i) / f64::from(n)))
        .collect();
    for i in 0..n {
        m.beams.push(Beam {
            ends: [i, i + 1],
            bar: 0,
            up: DVec3::Z,
            offset: [0.0; 2],
            warp: [Warp::Free; 2],
        });
    }
    m.hold(0, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    let (i, area) = (PI / 64.0 * 1e4, 25.0 * PI);
    let v = m.vibrate(4, &|| false).unwrap();
    for (mode, k) in [(0, 1.875_104), (1, 1.875_104), (2, 4.694_091)] {
        let by = (STEEL.0 * i / (STEEL.2 * area)).sqrt() / (2.0 * PI * l * l);
        let want = k * k * by;
        let got = v.modes[mode].frequency;
        println!("{got} for {want}");
        assert!((got / want - 1.0).abs() < 2e-3);
    }
    let press = vec![Load::Force {
        place: Place::Point(n),
        force: DVec3::NEG_X,
        moment: DVec3::ZERO,
    }];
    let b = m.buckle(&press, 1, &|| false).unwrap();
    let want = hand::column_buckling(STEEL.0, i, l, 2.0);
    println!("{} for {want}", b.modes[0].factor);
    assert!((b.modes[0].factor / want - 1.0).abs() < 1e-3);
}

/// Layers along, across and along: the sag of a thin square plate is Navier's
/// series with `D11, D12 + 2 D66, D22`.
#[test]
fn a_layered_plate_sags_as_it_should() {
    let ply = Ply {
        e1: 140_000.0,
        e2: 10_000.0,
        nu12: 0.3,
        g12: 5_000.0,
        g13: 5_000.0,
        g23: 3_500.0,
        density: 1.6e-9,
    };
    let layer = |angle: f64| Layer {
        thickness: 0.25,
        ply,
        angle,
        free: [0.0; 3],
    };
    let across = 0.5 * PI;
    let layers = Layers {
        layers: vec![layer(0.0), layer(across), layer(across), layer(0.0)],
        offset: 0.0,
    };
    let by = 1.0 - 0.09 * ply.e2 / ply.e1;
    let (q1, q2, q12) = (ply.e1 / by, ply.e2 / by, 0.3 * ply.e2 / by);
    // Outer quarters and the inner half: 7/8 and 1/8 of the cube.
    let d = [q1 * 7.0 + q2, q2 * 7.0 + q1].map(|q| q / 8.0 / 12.0);
    let mixed = (q12 + 2.0 * ply.g12) / 12.0;
    let mut want = 0.0;
    for a in (1..60).step_by(2) {
        for b in (1..60).step_by(2) {
            let sign = if (a + b) / 2 % 2 == 1 { 1.0 } else { -1.0 };
            let (a, b) = (f64::from(a), f64::from(b));
            let k = d[0] * a.powi(4) + 2.0 * mixed * (a * b).powi(2) + d[1] * b.powi(4);
            want += sign * 16e-3 * 200f64.powi(4) / (PI.powi(6) * a * b * k);
        }
    }
    for cells in [Cells::Quads, Cells::Triangles] {
        let mut m = plate(16, cells, layers.clone(), 0.2).unwrap();
        m.hold_where(|_| true, &[X, Y, TURN_Z]);
        let loads = (0..m.shells.len())
            .map(|shell| Load::Pressure {
                shell,
                pressure: 1e-3,
            })
            .collect();
        let r = m.rest(&[loads], &|| false).unwrap().remove(0);
        let got = r.at(middle(16)).unwrap()[0].z;
        println!("{cells:?}: {got} for {want}");
        assert!((got / want - 1.0).abs() < 0.015);
    }
}

/// The shear between layers of an even plate is `1.5 Q / t` in the middle.
#[test]
fn shear_between_layers() {
    let one = Layer {
        thickness: 0.5,
        ply: steel(),
        angle: 0.0,
        free: [0.0; 3],
    };
    let layers = Layers {
        layers: vec![one; 4],
        offset: 0.3,
    };
    let c = layers.stiffness().unwrap();
    let strains = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1e-4, 0.0];
    let q = c.forces(&strains)[6];
    assert!((q / (5.0 / 6.0 * STEEL.0 / 2.6 * 2.0 * 1e-4) - 1.0).abs() < 1e-9);
    let all = layers.shear_between(&strains);
    let want = [0.0, 0.75, 1.0, 0.75, 0.0].map(|f| 1.5 * f * q / 2.0);
    for (got, want) in all.iter().zip(want) {
        assert!((got[0] - want).abs() < 1e-9 * q, "{all:?}");
    }
    // In a layer that lies across, 13 of the element is its -23.
    let mut turned = layers;
    turned.layers[1].angle = 0.5 * PI;
    let own = turned.shear_in_layer(1, Side::Top, &strains);
    assert!(own[0].abs() < 1e-9 * q && (own[1] + 0.75 * q).abs() < 1e-9 * q);
}

/// A box of plates: the walls share their edges at right angles. Twisted it
/// follows Bredt's formula.
#[test]
fn a_box_of_plates_twists() {
    let (side, length, t) = (50.0, 500.0, 1.0);
    for cells in [Cells::Quads, Cells::Triangles] {
        let mut m = Model {
            layers: vec![Layers::even(t, steel())],
            ..Model::default()
        };
        // Around the box and along it; the seam is joined by links.
        let (n, k) = (16, 20);
        let id = grid(
            &mut m,
            [n, k],
            cells,
            0,
            |_| DVec3::Z,
            |s, u| {
                let s = 4.0 * s;
                let (wall, f) = ((s.floor() as usize).min(3), s - s.floor().min(3.0));
                let corners = [
                    DVec3::ZERO,
                    DVec3::X * side,
                    DVec3::new(side, side, 0.0),
                    DVec3::Y * side,
                    DVec3::ZERO,
                ];
                corners[wall].lerp(corners[wall + 1], f) + DVec3::Z * (length * u)
            },
        )
        .unwrap();
        for j in 1..=k {
            m.links.push(Link::Follow {
                place: Place::Point(id[n + (n + 1) * j]),
                of: vec![(id[(n + 1) * j], 1.0)],
            });
        }
        m.hold_where(|p| p.z == 0.0, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
        // The end turns as one piece about its middle.
        let middle = m.points.len() as u32;
        m.points.push(DVec3::new(0.5 * side, 0.5 * side, length));
        let rim: Vec<Place> = (0..n).map(|i| Place::Point(id[i + (n + 1) * k])).collect();
        m.links.extend(point_to_places(middle, &rim, Joint::Stiff));
        let moment = 1e5;
        let turn = Load::Force {
            place: Place::Point(middle),
            force: DVec3::ZERO,
            moment: DVec3::Z * moment,
        };
        let r = m.rest(&[vec![turn]], &|| false).unwrap().remove(0);
        let g = STEEL.0 / 2.6;
        let want = moment * length * 4.0 * side / (4.0 * side.powi(4) * g * t);
        let got = r.at(Place::Point(middle)).unwrap()[1].z;
        println!("{cells:?}: {got} for {want}");
        assert!((got / want - 1.0).abs() < 0.03);
    }
}

#[test]
fn what_cannot_be_solved_is_said() {
    let mut m = plate(4, Cells::Quads, Layers::even(1.0, steel()), 0.0).unwrap();
    m.holds.clear();
    assert!(matches!(
        m.rest(&[vec![]], &|| false),
        Err(ShellError::NotHeld)
    ));
    m.hold(0, &[X]);
    m.links.push(Link::Follow {
        place: Place::Point(0),
        of: vec![(5, 1.0)],
    });
    assert!(matches!(
        m.rest(&[vec![]], &|| false),
        Err(ShellError::TiedTwice(Place::Point(0)))
    ));
}

/// The estimated error falls with the size of the elements and is about the true
/// one; a good result has no remarks.
#[test]
fn a_result_is_judged() {
    let load = |m: &Model| -> Vec<Load> {
        let all = (0..m.shells.len()).map(|shell| Load::Pressure {
            shell,
            pressure: 1e-3,
        });
        all.collect()
    };
    for cells in [Cells::Quads, Cells::Triangles] {
        let solved = [4, 8, 16, 32].map(|n| {
            let mut m = plate(n, cells, Layers::even(2.0, steel()), 0.2).unwrap();
            m.hold_where(|_| true, &[X, Y, TURN_Z]);
            let r = m.rest(&[load(&m)], &|| false).unwrap().remove(0);
            (m.judge(&r).unwrap(), r.energy)
        });
        let whole = solved[3].1;
        for (v, energy) in &solved {
            let real = ((energy - whole).abs() / whole).sqrt();
            println!("{cells:?}: {:.4} for {real:.4}, {:?}", v.error, v.remarks);
        }
        assert!(solved.windows(2).all(|w| w[1].0.error < 0.7 * w[0].0.error));
        assert!(solved[3].0.is_good(), "{:?}", solved[3].0.remarks);
        let shares: f64 = solved[0].0.shells.iter().sum();
        assert!((shares - 1.0).abs() < 1e-9);
    }
}
