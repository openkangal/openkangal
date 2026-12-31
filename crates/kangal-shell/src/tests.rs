// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the elements must do at any size: rigid motions without strain,
//! constant strains and bending exactly, beams exactly.

use crate::layers::{Layers, Ply};
use crate::model::*;
use crate::*;
use glam::{DMat3, DVec3};

const STEEL: Ply = Ply {
    e1: 200_000.0,
    e2: 200_000.0,
    nu12: 0.3,
    g12: 200_000.0 / 2.6,
    g13: 200_000.0 / 2.6,
    g23: 200_000.0 / 2.6,
    density: 7.85e-9,
};

fn turned(x: DVec3) -> DVec3 {
    DMat3::from_axis_angle(DVec3::new(1.0, 2.0, -0.5).normalize(), 0.7) * x
}

/// Five uneven elements in a rectangle, the usual patch.
fn patch(corners: usize) -> Model {
    let flat = [
        (0.0, 0.0),
        (24.0, 0.0),
        (24.0, 12.0),
        (0.0, 12.0),
        (4.0, 2.0),
        (18.0, 3.0),
        (16.0, 8.0),
        (8.0, 8.0),
    ];
    let quads = [
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
        [4, 5, 6, 7],
    ];
    let along = turned(DVec3::X);
    let mut m = Model {
        points: flat.map(|(x, y)| turned(DVec3::new(x, y, 0.0))).to_vec(),
        layers: vec![Layers::even(0.5, STEEL)],
        ..Model::default()
    };
    for [a, b, c, d] in quads {
        if corners == 4 {
            m.shells.push(Shell::new(&[a, b, c, d], 0, along).unwrap());
        } else {
            m.shells.push(Shell::new(&[a, b, c], 0, along).unwrap());
            m.shells.push(Shell::new(&[a, c, d], 0, along).unwrap());
        }
    }
    m
}

/// Holds the outer points in a motion with even strains and curvatures; the
/// inner ones must follow and every station show the same.
#[test]
fn even_strains_are_exact() {
    for corners in [3, 4] {
        for bent in [false, true] {
            let mut m = patch(corners);
            // `u = (a x + g y / 2, b y + g x / 2)` or `w` with that second
            // derivative.
            let (a, b, g) = (1e-3, -4e-4, 6e-4);
            let field = |p: DVec3| {
                let (x, y) = (p.x, p.y);
                if bent {
                    let w = -0.5 * (a * x * x + b * y * y + g * x * y);
                    let (wx, wy) = (-(a * x + 0.5 * g * y), -(b * y + 0.5 * g * x));
                    (DVec3::Z * w, DVec3::new(wy, -wx, 0.0))
                } else {
                    let u = DVec3::new(a * x + 0.5 * g * y, b * y + 0.5 * g * x, 0.0);
                    (u, DVec3::ZERO)
                }
            };
            let back =
                |p: DVec3| DMat3::from_axis_angle(DVec3::new(1.0, 2.0, -0.5).normalize(), -0.7) * p;
            for n in 0..4u32 {
                let (u, turn) = field(back(m.points[n as usize]));
                for (k, v) in turned(u).to_array().into_iter().enumerate() {
                    m.holds.push(Hold {
                        place: Place::Point(n),
                        unknown: k,
                        value: v,
                    });
                }
                for (k, v) in turned(turn).to_array().into_iter().enumerate() {
                    m.holds.push(Hold {
                        place: Place::Point(n),
                        unknown: 3 + k,
                        value: v,
                    });
                }
            }
            let r = m.rest(&[vec![]], &|| false).unwrap().remove(0);
            for (n, s) in r.shells.iter().enumerate() {
                for s in &s.stations {
                    let mut want = [0.0; 8];
                    let first = if bent { 3 } else { 0 };
                    want[first..first + 3].copy_from_slice(&[a, b, g]);
                    for (got, want) in s.strains.iter().zip(want) {
                        assert!(
                            (got - want).abs() < 1e-9,
                            "{corners} corners, bent {bent}, element {n}: {:?}",
                            s.strains
                        );
                    }
                }
            }
            let (u, _) = field(back(m.points[5]));
            assert!((r.at(Place::Point(5)).unwrap()[0] - turned(u)).length() < 1e-9);
        }
    }
}

/// A warped element turned as a whole feels nothing.
#[test]
fn a_rigid_turn_gives_no_strain() {
    let points = [
        DVec3::ZERO,
        DVec3::new(10.0, 1.0, 1.5),
        DVec3::new(11.0, 9.0, -1.0),
        DVec3::new(-1.0, 8.0, 2.0),
    ];
    let c = Layers::even(1.0, STEEL).stiffness().unwrap();
    let (move_by, turn) = (DVec3::new(0.3, -0.2, 0.5), DVec3::new(0.01, 0.02, -0.03));
    for e in [
        quad::quad(&points, DVec3::X, &c).unwrap(),
        tri::tri(&points[..3], DVec3::X, &c, [tri::LEAD; 3]).unwrap(),
    ] {
        let u: Vec<f64> = points[..e.corners]
            .iter()
            .flat_map(|p| {
                let u = move_by + turn.cross(*p);
                [u.x, u.y, u.z, turn.x, turn.y, turn.z]
            })
            .collect();
        let of = |row: &element::Row| row.iter().zip(&u).map(|(r, u)| r * u).sum::<f64>();
        for s in &e.stations {
            for row in &s.strains {
                assert!(of(row).abs() < 1e-14, "{}", of(row));
            }
        }
        for (row, _) in &e.ties {
            assert!(of(row).abs() < 1e-14, "{}", of(row));
        }
    }
}

/// What the cells of a strip are made of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cell {
    Quad,
    /// Two triangles, all diagonals alike.
    Triangles,
    /// Both diagonals, each pair of triangles with half the thickness.
    Crossed,
}

fn strip(cell: Cell, [along, across]: [usize; 2], length: f64, height: f64) -> Model {
    let thickness = if cell == Cell::Crossed { 0.5 } else { 1.0 };
    let mut m = Model {
        layers: vec![Layers::even(thickness, STEEL)],
        ..Model::default()
    };
    for i in 0..=along {
        for j in 0..=across {
            let part = |n: usize, of: usize| n as f64 / of as f64;
            m.points.push(DVec3::new(
                length * part(i, along),
                height * part(j, across),
                0.0,
            ));
        }
    }
    let id = |i: usize, j: usize| (i * (across + 1) + j) as u32;
    for i in 0..along {
        for j in 0..across {
            let [a, b, c, d] = [id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)];
            let sides: &[&[u32]] = match cell {
                Cell::Quad => &[&[a, b, c, d]],
                Cell::Triangles => &[&[a, b, c], &[a, c, d]],
                Cell::Crossed => &[&[a, b, c], &[a, c, d], &[a, b, d], &[b, c, d]],
            };
            for s in sides {
                m.shells.push(Shell::new(s, 0, DVec3::X).unwrap());
            }
        }
    }
    m
}

/// Bending in the plane by a moment. One cell over the height, five times as
/// long, is enough for the element with four corners and for triangles along
/// both diagonals: this is what the numbers of the triangle are chosen for, and
/// other numbers miss it by far. Along one diagonal only, triangles bend and
/// shear together, and it takes four cells over the height.
///
/// With four corners the weak tie of the turn about the normal takes part: over
/// cells of `a × h` it adds `1e-3 G / E (a / h)² / 4` to the stiffness, 0.24 %
/// here.
#[test]
fn a_strip_bends_in_its_plane() {
    let all = [
        (Cell::Quad, [4, 1], 3e-3),
        (Cell::Crossed, [4, 1], 1e-3),
        (Cell::Triangles, [16, 4], 5e-3),
    ];
    let mut bad = Vec::new();
    for (cell, cells, limit) in all {
        let mut m = strip(cell, cells, 80.0, 4.0);
        // The middle of a beam twice as long: it does not turn.
        m.hold_where(|p| p.x == 0.0, &[X, Z, TURN_Z]);
        m.hold(0, &[Y]);
        m.hold_where(|_| true, &[Z]);
        // The pull of the moment, from 1 below to -1 above, on the end.
        let across = cells[1];
        let first = m.points.len() - 1 - across;
        let size = 4.0 / across as f64;
        let mut loads = Vec::new();
        for j in 0..across {
            let at = |j: usize| 1.0 - 2.0 * j as f64 / across as f64;
            let (low, high) = (at(j), at(j + 1));
            for (n, f) in [(j, 2.0 * low + high), (j + 1, low + 2.0 * high)] {
                loads.push(Load::Force {
                    place: Place::Point((first + n) as u32),
                    force: DVec3::X * (f * size / 6.0),
                    moment: DVec3::ZERO,
                });
            }
        }
        let r = m.rest(&[loads], &|| false).unwrap().remove(0);
        // M = I * 1 / 2.
        let want = 0.5 * 80.0 * 80.0 / (2.0 * STEEL.e1);
        let got = r.at(Place::Point(first as u32)).unwrap()[0].y;
        println!("{cell:?} {cells:?}: {:.5}", got / want);
        if (got / want - 1.0).abs() > limit {
            bad.push(cell);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// One beam for a cantilever: tip force, even load and torque.
#[test]
fn one_beam_is_exact() {
    let section = Profile::I {
        height: 200.0,
        width: 100.0,
        web: 5.6,
        flange: 8.5,
        round: 12.0,
    };
    let bar = Bar::new(section.section().unwrap(), &STEEL);
    let s = bar.section.clone();
    let mut m = Model {
        points: vec![DVec3::ZERO, DVec3::Y * 2000.0],
        bars: vec![bar],
        beams: vec![Beam {
            ends: [0, 1],
            bar: 0,
            up: DVec3::Z,
            offset: [0.0; 2],
            warp: [Warp::Free; 2],
        }],
        ..Model::default()
    };
    m.hold(0, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    let tip = |force, moment| {
        vec![Load::Force {
            place: Place::Point(1),
            force,
            moment,
        }]
    };
    let cases = [
        tip(DVec3::Z * -1000.0, DVec3::ZERO),
        vec![Load::OnBeam {
            beam: 0,
            force: DVec3::Z * -2.0,
        }],
        tip(DVec3::ZERO, DVec3::Y * 1e5),
    ];
    let r = m.rest(&cases, &|| false).unwrap();
    let (e, l, g) = (STEEL.e1, 2000.0f64, STEEL.g12);
    let close = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-9, "{a} for {b}");
    let bent = e * s.second[1];
    let sheared = g * s.shear_area[1];
    let at = |r: &Rest| r.at(Place::Point(1)).unwrap();
    close(
        at(&r[0])[0].z,
        -(1000.0 * l.powi(3) / (3.0 * bent) + 1000.0 * l / sheared),
    );
    close(
        at(&r[1])[0].z,
        -(2.0 * l.powi(4) / (8.0 * bent) + l * l / sheared),
    );
    close(at(&r[2])[1].y, 1e5 * l / (g * s.twist));
    // Pulled above where it is held.
    close(
        r[0].beams[0].stress(&s, [0.0, 100.0], 0.0),
        2e6 * 100.0 / s.second[1],
    );
    close(
        r[1].beams[0].stress(&s, [0.0, 100.0], 0.0),
        4e6 * 100.0 / s.second[1],
    );
    assert!(r[1].beams[0].moment(1.0)[1].abs() < 1e-3);
    close(r[1].beams[0].moment(0.5)[1], 1e6);
    close(r[1].support.z, 4000.0);
}

/// A strip of two metals, free, heated: Timoshenko's curvature
/// `6 da (1+m)² / (h (3 (1+m)² + (1 + m n)(m² + 1/(m n))))`, here for a plate
/// bent both ways, where both moduli are those over `1 - nu` and `n` stays.
#[test]
fn two_metals_bend_when_heated() {
    let brass = Ply::even(100_000.0, 0.3, 0.0);
    let layer = |ply, free: f64, thickness| Layer {
        thickness,
        ply,
        angle: 0.3,
        free: [free, free, 0.0],
    };
    let mut m = patch(4);
    m.layers = vec![Layers {
        layers: vec![layer(STEEL, 1.2e-3, 0.4), layer(brass, 1.9e-3, 0.6)],
        offset: 0.0,
    }];
    // Held at three points so that it can bend as it likes.
    let r = {
        m.hold(4, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
        m.rest(&[vec![Load::Free(1.0)]], &|| false)
            .unwrap()
            .remove(0)
    };
    // From the lower metal to the upper one.
    let (thick, stiff, h) = (0.4f64 / 0.6, 2.0, 1.0);
    let own = (1.0 + thick).powi(2);
    let want = 6.0 * 0.7e-3 * own
        / (h * (3.0 * own + (1.0 + thick * stiff) * (thick * thick + 1.0 / (thick * stiff))));
    for s in &r.shells {
        let e = s.middle().strains;
        assert!((e[3] / want - 1.0).abs() < 1e-9, "{e:?} for {want}");
        // Nothing holds it: the layers balance each other.
        let own = &m.layers[0];
        let c = own.stiffness().unwrap().forces(&e);
        for (c, f) in c.iter().zip(own.free_forces()) {
            assert!((c - f).abs() < 1e-8, "{c} for {f}");
        }
        let low = own.stress(0, Side::Middle, &e, r.free);
        let high = own.stress(1, Side::Middle, &e, r.free);
        assert!((0.4 * low[0] + 0.6 * high[0]).abs() < 1e-8 && low[0] > 1.0);
    }
}

/// The softness of a strip in shear against bending does not depend on the way
/// it lies in an even material, and the triangle's weight is the known one.
#[test]
fn even_layers_know_no_direction() {
    let c = Layers::even(2.0, STEEL).stiffness().unwrap();
    let one = c.shear_ratio(1.0, 0.0, 5.0);
    for angle in [0.3f64, 0.8, 1.4, 2.5] {
        let (s, k) = angle.sin_cos();
        assert!((c.shear_ratio(k, s, 5.0) / one - 1.0).abs() < 1e-12);
    }
    let nu = STEEL.nu12;
    assert!((c.triangle_weight() - 0.5 * (1.0 - 4.0 * nu * nu)).abs() < 1e-12);
}

/// Even pull along any direction through triangles and four-sided cells side by
/// side, with loads on their sides only.
#[test]
fn mixed_cells_carry_an_even_pull() {
    let mut m = Model {
        points: [
            [0.0, 0.0],
            [4.0, 0.0],
            [9.0, 0.0],
            [0.0, 5.0],
            [5.0, 4.0],
            [9.0, 6.0],
            [0.0, 8.0],
            [3.0, 8.0],
            [9.0, 8.0],
        ]
        .map(|[x, y]| DVec3::new(x, y, 0.0))
        .to_vec(),
        layers: vec![Layers::even(1.0, STEEL)],
        ..Model::default()
    };
    let cells: [&[u32]; 6] = [
        &[0, 1, 4, 3],
        &[1, 2, 5],
        &[1, 5, 4],
        &[3, 4, 7],
        &[3, 7, 6],
        &[4, 5, 8, 7],
    ];
    for c in cells {
        m.shells.push(Shell::new(c, 0, DVec3::X).unwrap());
    }
    m.hold_where(|_| true, &[Z, TURN_X, TURN_Y]);
    m.hold(0, &[X, Y]);
    m.hold(2, &[Y]);
    // n11, n22, n12 as a pull on every outer side.
    let (n11, n22, n12) = (30.0, -10.0, 8.0);
    let sides = [
        (0, [0, 1]),
        (1, [1, 2]),
        (1, [2, 5]),
        (5, [5, 8]),
        (5, [8, 7]),
        (4, [7, 6]),
        (4, [6, 3]),
        (0, [3, 0]),
    ];
    let loads = sides.map(|(shell, ends): (usize, [u32; 2])| {
        let [a, b] = ends.map(|p| m.points[p as usize]);
        let out = (b - a).cross(DVec3::Z).normalize();
        let pull = DVec3::new(n11 * out.x + n12 * out.y, n12 * out.x + n22 * out.y, 0.0);
        Load::OnEdge {
            shell,
            ends,
            force: [pull; 2],
        }
    });
    let r = m.rest(&[loads.to_vec()], &|| false).unwrap().remove(0);
    let c = m.layers[0].stiffness().unwrap();
    for s in &r.shells {
        for at in &s.stations {
            let f = c.forces(&at.strains);
            for (got, want) in f[..3].iter().zip([n11, n22, n12]) {
                assert!((got - want).abs() < 1e-8, "{got} for {want}");
            }
        }
    }
}
