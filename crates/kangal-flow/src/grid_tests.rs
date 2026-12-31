// SPDX-License-Identifier: AGPL-3.0-or-later
use super::build;
use crate::samples::Bores;
use crate::walls::{Ball, Block, Bore, Joined, NoWalls, Rod};
use crate::{Fineness, FlowError, Mesh, Nearest, Opening, Place, Room, Walls};
use glam::{DVec3, Vec3Swizzles};
use std::f64::consts::{PI, TAU};

fn free_box(half: f64) -> Room {
    Room::Box {
        low: DVec3::splat(-half),
        high: DVec3::splat(half),
        openings: Vec::new(),
        repeats: [false; 3],
    }
}

fn sound(m: &Mesh) {
    assert!(m.is_sound());
    assert!(m.worst_gap() < 1e-7, "{}", m.worst_gap());
}

fn area(m: &Mesh, place: Place) -> f64 {
    (m.bounds.iter().filter(|b| b.place == place))
        .map(|b| b.area.length())
        .sum()
}

fn round_rim(centre: DVec3, radius: f64) -> Vec<DVec3> {
    (0..48)
        .map(|i| {
            let a = TAU * i as f64 / 48.0;
            centre + DVec3::new(0.0, radius * a.cos(), radius * a.sin())
        })
        .collect()
}

#[test]
fn an_empty_box_is_cubes() {
    let r = build(&NoWalls, &free_box(1.0), &Fineness::even(0.25), &|| false).unwrap();
    assert_eq!(r.mesh.cells(), 512);
    assert_eq!(r.mesh.bounds.len(), 6 * 64);
    sound(&r.mesh);
}

/// Cells of several sizes around a ball: closed, and volume and area right to
/// second order.
#[test]
fn a_ball_is_cut_out() {
    let ball = Ball {
        centre: DVec3::new(0.03, -0.05, 0.02),
        radius: 0.6,
        face: 4,
    };
    let error = |level: u32| {
        let fine = Fineness {
            at_walls: level,
            ..Fineness::even(0.25)
        };
        let m = build(&ball, &free_box(1.0), &fine, &|| false).unwrap().mesh;
        sound(&m);
        let volume: f64 = m.volume.iter().sum();
        println!("{} cells", m.cells());
        let away = (volume - (8.0 - 4.0 / 3.0 * PI * 0.216)).abs();
        let skin = (area(&m, Place::Wall(4)) / (4.0 * PI * 0.36) - 1.0).abs();
        (away, skin)
    };
    let (coarse, fine) = (error(0), error(2));
    assert!(fine.0 < coarse.0 / 10.0, "{coarse:?} {fine:?}");
    assert!(fine.1 < 0.01, "{fine:?}");
}

/// A block with a ball beside it, and what they look like in a mirror across x, y or z:
/// the cells are mirrored too, also where small ones touch large ones.
#[test]
fn a_mirrored_part_gets_mirrored_cells() {
    let cells = |side: DVec3| {
        let block = Block {
            low: (DVec3::new(-0.33, -0.21, -0.4) * side).min(DVec3::new(0.12, 0.27, 0.05) * side),
            high: (DVec3::new(-0.33, -0.21, -0.4) * side).max(DVec3::new(0.12, 0.27, 0.05) * side),
            face: 1,
        };
        let ball = Ball {
            centre: DVec3::new(0.31, 0.22, 0.17) * side,
            radius: 0.29,
            face: 2,
        };
        let fine = Fineness {
            finer: vec![(DVec3::ZERO, side, 1)]
                .into_iter()
                .map(|(a, b, n): (DVec3, DVec3, u32)| (a.min(b), a.max(b), n))
                .collect(),
            ..Fineness::even(0.25)
        };
        let walls = Joined(vec![Box::new(block), Box::new(ball)]);
        let m = build(&walls, &free_box(1.0), &fine, &|| false)
            .unwrap()
            .mesh;
        sound(&m);
        let mut out: Vec<[i64; 4]> = (m.volume.iter().zip(&m.centre))
            .map(|(v, c)| {
                let c = *c * side;
                [c.x, c.y, c.z, v.cbrt()].map(|x| (x * 1e7).round() as i64)
            })
            .collect();
        out.sort_unstable();
        out
    };
    let own = cells(DVec3::ONE);
    for side in [
        DVec3::new(-1.0, 1.0, 1.0),
        DVec3::new(1.0, -1.0, 1.0),
        DVec3::new(-1.0, 1.0, -1.0),
    ] {
        let other = cells(side);
        assert_eq!(own.len(), other.len(), "{side}");
        for c in &own {
            let near = other
                .iter()
                .any(|o| (0..4).all(|k| (o[k] - c[k]).abs() < 50));
            assert!(near, "{side} {c:?}");
        }
    }
}

/// A tube with a wall, closed at both ends: only its inside is taken, the
/// openings have their size.
struct Tube {
    radius: f64,
    wall: f64,
    length: f64,
    /// A hole through the wall at the middle, with this radius.
    hole: f64,
}

impl Walls for Tube {
    fn nearest(&self, p: DVec3) -> Nearest {
        let r = p.yz().length();
        // Of the profile of the wall, a rectangle over x and r.
        let (x, y) = (
            (p.x.abs() - 0.5 * self.length),
            (r - self.radius - 0.5 * self.wall).abs() - 0.5 * self.wall,
        );
        let mut distance = if x.max(y) < 0.0 {
            x.max(y)
        } else {
            x.max(0.0).hypot(y.max(0.0))
        };
        if p.z > 0.0 {
            distance = distance.max(self.hole - p.xy().length());
        }
        Nearest {
            distance,
            point: p,
            face: 1 + u32::from(r > self.radius + 0.5 * self.wall),
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let r = self.radius + self.wall;
        let h = DVec3::new(0.5 * self.length, r, r);
        (-h, h)
    }
}

fn closed_ends(length: f64, radius: f64) -> Room {
    let end = |id, x: f64| Opening {
        id,
        through: DVec3::X * x,
        outward: DVec3::X * x.signum(),
        rim: vec![round_rim(DVec3::X * x, radius)],
    };
    Room::Inside(vec![end(0, -0.5 * length), end(1, 0.5 * length)])
}

#[test]
fn the_inside_of_a_tube_is_closed_by_its_openings() {
    let tube = Tube {
        radius: 0.1,
        wall: 0.03,
        length: 0.5,
        hole: 0.0,
    };
    let room = closed_ends(0.5, 0.1);
    let r = build(&tube, &room, &Fineness::even(0.0125), &|| false).unwrap();
    sound(&r.mesh);
    let volume: f64 = r.mesh.volume.iter().sum();
    assert!((volume / (PI * 0.01 * 0.5) - 1.0).abs() < 0.01, "{volume}");
    for id in 0..2 {
        let a = area(&r.mesh, Place::Opening(id));
        assert!((a / (PI * 0.01) - 1.0).abs() < 0.01, "{a}");
    }
    assert_eq!(
        r.mesh.places(),
        [Place::Wall(1), Place::Opening(0), Place::Opening(1)]
    );
}

#[test]
fn a_hole_in_the_tube_is_found() {
    let tube = Tube {
        radius: 0.1,
        wall: 0.03,
        length: 0.5,
        hole: 0.02,
    };
    let room = closed_ends(0.5, 0.1);
    match build(&tube, &room, &Fineness::even(0.01), &|| false) {
        Err(FlowError::Leak { at, width }) => {
            assert!(at.xy().length() < 0.03 && at.z > 0.08, "{at}");
            assert!((0.02..0.06).contains(&width), "{width}");
        }
        other => panic!("{:?}", other.map(|r| r.pockets)),
    }
}

/// An oblique cut through a round bore: the plane meets no line of the cells.
#[test]
fn an_oblique_opening_is_flat() {
    let bore = Bore(Rod {
        through: DVec3::ZERO,
        along: DVec3::new(1.0, 0.3, 0.2).normalize(),
        radius: 0.2,
        face: 1,
    });
    let along = bore.0.along;
    let ring = |x: f64| -> Vec<DVec3> {
        let u = along.any_orthonormal_vector();
        let v = along.cross(u);
        (0..40)
            .map(|i| {
                let a = TAU * i as f64 / 40.0;
                along * x + (u * a.cos() + v * a.sin()) * 0.2
            })
            .collect()
    };
    let end = |id, x: f64| Opening {
        id,
        through: along * x,
        outward: along * x.signum(),
        rim: vec![ring(x)],
    };
    let room = Room::Box {
        low: DVec3::splat(-1.0),
        high: DVec3::splat(1.0),
        openings: vec![end(0, -0.5), end(1, 0.5)],
        repeats: [false; 3],
    };
    let r = build(&bore, &room, &Fineness::even(0.05), &|| false).unwrap();
    sound(&r.mesh);
    for id in 0..2 {
        let a = area(&r.mesh, Place::Opening(id));
        assert!((a / (PI * 0.04) - 1.0).abs() < 0.03, "{a}");
    }
}

/// Fluid between a hot block and a box, with the block computed as well: walls
/// that lie on the lines of the cells and walls that do not.
#[test]
fn solid_and_fluid_fit_together() {
    let block = |s: f64| Block {
        low: DVec3::splat(-s),
        high: DVec3::new(s, s, 0.5),
        face: 10,
    };
    let off = |s: f64, at_walls: u32| {
        let fine = Fineness {
            solid: true,
            at_walls,
            ..Fineness::even(0.25)
        };
        let m = build(&block(s), &free_box(1.0), &fine, &|| false)
            .unwrap()
            .mesh;
        sound(&m);
        assert_eq!(m.contacts.len(), m.solid_bounds.len());
        let volume: f64 = m.volume.iter().sum();
        assert!((volume - 8.0).abs() < 1e-9, "{volume}");
        for (a, b) in &m.contacts {
            let (a, b) = (m.bounds[*a as usize], m.solid_bounds[*b as usize]);
            assert!((a.area + b.area).length() < 1e-15);
            assert!((m.bound_centre(&a) - m.bound_centre(&b)).length() < 1e-12);
        }
        let solid: f64 = m.volume[m.fluid..].iter().sum();
        (solid / (4.0 * s * s * (s + 0.5)) - 1.0).abs()
    };
    assert!(off(0.5, 1) < 1e-9);
    // Edges between the lines are cut off: the loss falls with the square of
    // the size of the cells.
    let (coarse, fine) = (off(0.43, 1), off(0.43, 3));
    assert!(fine < coarse / 8.0 && fine < 0.02, "{coarse} {fine}");
}

/// One layer of cells that is never halved, and a flow that repeats.
#[test]
fn a_flat_region_stays_one_cell_thick() {
    let rod = Rod {
        through: DVec3::ZERO,
        along: DVec3::Z,
        radius: 0.3,
        face: 1,
    };
    let room = Room::Box {
        low: DVec3::new(-1.0, -1.0, 0.0),
        high: DVec3::new(1.0, 1.0, 0.1),
        openings: Vec::new(),
        repeats: [false, false, true],
    };
    let fine = Fineness {
        size: DVec3::new(0.2, 0.2, 0.1),
        at_walls: 2,
        keep: [false, false, true],
        ..Fineness::even(0.1)
    };
    let m = build(&rod, &room, &fine, &|| false).unwrap().mesh;
    sound(&m);
    assert!(m.centre.iter().all(|c| (c.z - 0.05).abs() < 1e-9));
    let sides = (0..4).map(Place::Side);
    let expected: Vec<Place> = std::iter::once(Place::Wall(1)).chain(sides).collect();
    assert_eq!(m.places(), expected);
}

/// A narrow gap between two blocks gets its cells, the wide room keeps large
/// ones.
#[test]
fn a_narrow_passage_gets_finer_cells() {
    let plate = |low: f64, high: f64, face| {
        Box::new(Block {
            low: DVec3::new(-0.5, -1.5, low),
            high: DVec3::new(0.5, 1.5, high),
            face,
        }) as Box<dyn Walls>
    };
    let gap = Joined(vec![plate(-1.5, -0.1, 0), plate(0.1, 1.5, 10)]);
    let fine = Fineness {
        in_gaps: 4,
        across: 8,
        ..Fineness::even(0.25)
    };
    let m = build(&gap, &free_box(1.0), &fine, &|| false).unwrap().mesh;
    sound(&m);
    // Asked for: 0.2 / 8 = 0.025 or finer, so 0.25 / 16; a cut cell keeps at
    // least 0.3 of that volume.
    let smallest = m.volume.iter().copied().fold(f64::MAX, f64::min).cbrt();
    assert!((0.01..0.026).contains(&smallest), "{smallest}");
    assert!(m.volume.iter().any(|v| (v.cbrt() - 0.25).abs() < 1e-9));
}

#[test]
fn bores_that_meet_in_a_part_of_millimetres() {
    let room = Bores::room();
    // At 1 mm the walls of the bores run through corners and diagonals of cells.
    for size in [1e-3, 0.7e-3, 1.3e-3] {
        let fine = Fineness::even(size);
        let mesh = build(&Bores, &room, &fine, &|| false).unwrap().mesh;
        sound(&mesh);
        // Each piece of a wall lies on it, also where it is bent and far from
        // the zero of the drawing. A sharp edge is cut off straight between
        // two diagonals of sides, so by half of their length at most.
        let off: Vec<f64> = (mesh.bounds.iter())
            .filter(|b| matches!(b.place, Place::Wall(_)))
            .map(|b| Bores.nearest(mesh.bound_centre(b)).distance.abs() / size)
            .collect();
        let worst = off.iter().copied().fold(0.0, f64::max);
        let mean = off.iter().sum::<f64>() / off.len() as f64;
        println!("{size}: walls off by {mean:.4} cells, {worst:.3} at most");
        assert!(worst < 0.5 * 2f64.sqrt() && mean < 0.05, "{worst} {mean}");
    }
}

/// A wall and an opening exactly on the plane that the cells are split along.
#[test]
fn walls_and_openings_on_the_diagonal_of_the_cells() {
    struct Slope;
    impl Walls for Slope {
        fn nearest(&self, p: DVec3) -> Nearest {
            let distance = (p.y - p.x) / 2f64.sqrt();
            Nearest {
                distance,
                point: p - DVec3::new(-1.0, 1.0, 0.0) / 2f64.sqrt() * distance,
                face: 1,
            }
        }
        fn bounds(&self) -> (DVec3, DVec3) {
            (DVec3::splat(-1.0), DVec3::splat(1.0))
        }
    }
    let fine = Fineness {
        solid: true,
        ..Fineness::even(0.25)
    };
    let m = build(&Slope, &free_box(1.0), &fine, &|| false)
        .unwrap()
        .mesh;
    sound(&m);
    let fluid: f64 = m.volume[..m.fluid].iter().sum();
    assert!((fluid - 4.0).abs() < 1e-9, "{fluid}");
    let wall = area(&m, Place::Wall(1));
    assert!((wall / 32f64.sqrt() - 1.0).abs() < 1e-9, "{wall}");

    let bore = Bore(Rod {
        through: DVec3::ZERO,
        along: DVec3::X,
        radius: 0.45,
        face: 1,
    });
    let out = DVec3::new(1.0, -1.0, 0.0).normalize();
    let ring = |x: f64, slant: f64| -> Vec<DVec3> {
        (0..64)
            .map(|i| TAU * i as f64 / 64.0)
            .map(|a| {
                let (y, z) = (0.45 * a.cos(), 0.45 * a.sin());
                DVec3::new(x + slant * y, y, z)
            })
            .collect()
    };
    let openings = vec![
        Opening {
            id: 0,
            through: DVec3::X * -1.0,
            outward: DVec3::NEG_X,
            rim: vec![ring(-1.0, 0.0)],
        },
        Opening {
            id: 1,
            through: DVec3::ZERO,
            outward: out,
            rim: vec![ring(0.0, 1.0)],
        },
    ];
    let room = Room::Box {
        low: DVec3::splat(-1.5),
        high: DVec3::splat(1.5),
        openings,
        repeats: [false; 3],
    };
    let m = build(&bore, &room, &Fineness::even(0.125), &|| false)
        .unwrap()
        .mesh;
    sound(&m);
    let (straight, slanted) = (area(&m, Place::Opening(0)), area(&m, Place::Opening(1)));
    let own = slanted / straight / 2f64.sqrt() - 1.0;
    assert!(own.abs() < 0.02, "{own}");
}

/// A bore that ends at a slant, whichever way: beside the opening the wall is taken from
/// farther inside, and cells away from it must not take it from where it is.
#[test]
fn a_slanted_opening_leaves_no_gap() {
    let bore = Bore(Rod {
        through: DVec3::ZERO,
        along: DVec3::X,
        radius: 0.45,
        face: 1,
    });
    let ring = |x: f64, slant: DVec3| -> Vec<DVec3> {
        (0..64)
            .map(|i| TAU * i as f64 / 64.0)
            .map(|a| DVec3::new(x, 0.45 * a.cos(), 0.45 * a.sin()))
            .map(|p| p - DVec3::X * (p.y * slant.y + p.z * slant.z) / slant.x)
            .collect()
    };
    for (slant, size) in [
        (DVec3::new(1.0, 1.0, 0.0), 0.125),
        (DVec3::new(1.0, 0.0, -1.0), 0.125),
        (DVec3::new(1.0, 1.0, 1.0), 0.125),
        (DVec3::new(1.0, -1.0, 0.0), 1.0 / 6.0),
    ] {
        let opening = |id: u32, x: f64, slant: DVec3| Opening {
            id,
            through: DVec3::X * x,
            outward: slant.normalize(),
            rim: vec![ring(x, slant)],
        };
        let room = Room::Box {
            low: DVec3::splat(-1.5),
            high: DVec3::splat(1.5),
            openings: vec![opening(0, -1.0, DVec3::NEG_X), opening(1, 0.0, slant)],
            repeats: [false; 3],
        };
        let made = build(&bore, &room, &Fineness::even(size), &|| false);
        let m = made.unwrap_or_else(|e| panic!("{slant}: {e:?}")).mesh;
        sound(&m);
        let whole = PI * 0.45 * 0.45 * slant.length() / slant.x;
        let slanted = area(&m, Place::Opening(1));
        assert!((slanted / whole - 1.0).abs() < 0.05, "{slant}: {slanted}");
    }
}
