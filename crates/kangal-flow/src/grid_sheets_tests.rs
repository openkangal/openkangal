// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls thinner than the cells: nothing may pass through them.

use super::build;

use crate::walls::{Block, Joined, Rod, Triangles};
use crate::{
    solve, Case, Condition, Entering, Fineness, Flow, FlowError, Fluid, Goal, Mesh, Movable,
    Nearest, Opening, Options, Place, Room, Velocity, Walls, Watch,
};
use glam::{DVec3, Vec3Swizzles};
use std::f64::consts::{PI, TAU};

/// The middle of a sheet: how far beyond it a point is, and the way there.
#[derive(Clone, Copy)]
enum Middle {
    Flat {
        normal: DVec3,
        at: f64,
    },
    /// Around the x axis.
    Tube(f64),
    Ball(f64),
}

/// A sheet of even thickness; its low (inner) face is 1, the other 2.
#[derive(Clone, Copy)]
struct Sheet {
    middle: Middle,
    thick: f64,
}

/// No line of the cells runs through it.
const OFF: DVec3 = DVec3::new(0.013, 0.021, -0.017);

impl Sheet {
    fn beyond(&self, p: DVec3) -> (f64, DVec3) {
        let round = |v: DVec3, r: f64| (v.length() - r, v.normalize_or(DVec3::Y));
        match self.middle {
            Middle::Flat { normal, at } => (p.dot(normal) - at, normal),
            Middle::Tube(r) => round((p - OFF).yz().extend(0.0).zxy(), r),
            Middle::Ball(r) => round(p - OFF, r),
        }
    }
}

impl Walls for Sheet {
    fn nearest(&self, p: DVec3) -> Nearest {
        let (far, way) = self.beyond(p);
        let distance = far.abs() - 0.5 * self.thick;
        let side = if far < 0.0 { -1.0 } else { 1.0 };
        Nearest {
            distance,
            point: p - way * (side * distance),
            face: 1 + u32::from(far >= 0.0),
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (DVec3::splat(-9.0), DVec3::splat(9.0))
    }
}

fn a_box() -> Room {
    Room::Box {
        low: DVec3::splat(-1.0),
        high: DVec3::splat(1.0),
        openings: Vec::new(),
        repeats: [false; 3],
    }
}

fn sound(m: &Mesh) {
    assert!(m.is_sound());
    assert!(m.worst_gap() < 1e-7, "{}", m.worst_gap());
}

fn area(m: &Mesh, place: Place) -> f64 {
    let own = m.bounds.iter().filter(|b| b.place == place);
    own.map(|b| b.area.length()).sum()
}

/// The area through which cells on the two sides of a sheet touch.
fn through(m: &Mesh, s: &Sheet) -> f64 {
    let low = |c: u32| s.beyond(m.centre[c as usize]).0 < 0.0;
    (m.faces.iter())
        .filter(|f| low(f.from) != low(f.to))
        .map(|f| f.area.length())
        .sum()
}

/// Rooms of cells that touch.
fn rooms(m: &Mesh) -> usize {
    let mut own: Vec<usize> = (0..m.fluid).collect();
    fn top(own: &mut [usize], mut i: usize) -> usize {
        while own[i] != i {
            own[i] = own[own[i]];
            i = own[i];
        }
        i
    }
    for f in &m.faces {
        let (a, b) = (top(&mut own, f.from as usize), top(&mut own, f.to as usize));
        own[a] = b;
    }
    (0..own.len()).filter(|i| own[*i] == *i).count()
}

fn sheets() -> Vec<(&'static str, Sheet)> {
    let flat = |normal: DVec3, at: f64, thick: f64| Sheet {
        middle: Middle::Flat {
            normal: normal.normalize(),
            at,
        },
        thick,
    };
    let round = |middle, thick| Sheet { middle, thick };
    vec![
        ("in the middle of the cells", flat(DVec3::X, 0.05, 0.01)),
        ("beside the middle", flat(DVec3::X, 0.03, 0.01)),
        ("with a face on the lines", flat(DVec3::X, 0.005, 0.01)),
        ("around the lines", flat(DVec3::X, 0.0, 0.01)),
        ("very thin", flat(DVec3::X, 0.0371, 1e-4)),
        ("oblique", flat(DVec3::new(1.0, 0.4, 0.0), 0.02, 0.01)),
        ("askew", flat(DVec3::new(1.0, 0.7, -0.45), 0.013, 0.02)),
        ("diagonal", flat(DVec3::ONE, 0.0, 0.004)),
        ("half a cell", flat(DVec3::new(0.3, 1.0, 0.2), 0.013, 0.05)),
        ("a cell on the diagonal", flat(DVec3::ONE, 0.03, 0.1)),
        ("a tube", round(Middle::Tube(0.52), 0.01)),
        ("a thicker tube", round(Middle::Tube(0.52), 0.06)),
        ("a shell", round(Middle::Ball(0.61), 0.01)),
    ]
}

#[test]
fn nothing_passes_through_a_sheet() {
    // Cells of one size, with the solid, and with smaller ones in a corner of the box.
    let kinds = [false, true].map(|solid| Fineness {
        solid,
        ..Fineness::even(0.1)
    });
    let mixed = Fineness {
        finer: vec![(DVec3::new(-1.0, 0.13, 0.2), DVec3::splat(1.0), 1)],
        ..Fineness::even(0.1)
    };
    let mut bad = Vec::new();
    for (n, fine) in kinds.into_iter().chain([mixed]).enumerate() {
        for (name, s) in sheets() {
            let r = build(&s, &a_box(), &fine, &|| false).unwrap();
            let m = &r.mesh;
            sound(m);
            let (open, rooms) = (through(m, &s), rooms(m));
            println!(
                "{n} {name}: open {open:.4} m², {rooms} rooms, told {}",
                r.thin.len()
            );
            // Inside a closed shell nothing flows.
            let closed = usize::from(name == "a shell");
            if open > 0.0 || (rooms, r.pockets) != (2 - closed, closed) || !r.thin.is_empty() {
                bad.push((n, name));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Each side has its own face, area and volume, though the wall is a tenth of a cell.
#[test]
fn a_thin_tube_has_its_two_sides() {
    let (radius, thick) = (0.52, 0.01);
    let tube = Sheet {
        middle: Middle::Tube(radius),
        thick,
    };
    for solid in [false, true] {
        let fine = Fineness {
            solid,
            ..Fineness::even(0.1)
        };
        let m = build(&tube, &a_box(), &fine, &|| false).unwrap().mesh;
        sound(&m);
        let [inner, outer] = [radius - 0.5 * thick, radius + 0.5 * thick];
        for (face, r) in [(1, inner), (2, outer)] {
            let own = area(&m, Place::Wall(face)) / (2.0 * TAU * r);
            println!("face {face}: {own:.4} of its area");
            assert!((own - 1.0).abs() < 0.03, "{own}");
        }
        let inside = |c: &usize| tube.beyond(m.centre[*c]).0 < 0.0;
        let volume: f64 = (0..m.fluid).filter(inside).map(|c| m.volume[c]).sum();
        let own = volume / (2.0 * PI * inner * inner);
        assert!((own - 1.0).abs() < 0.01, "{own}");
        let all: f64 = m.volume.iter().sum();
        let wall = 2.0 * PI * (outer * outer - inner * inner);
        println!("fluid and wall: {all}, wall {wall}");
        let left = if solid { 8.0 } else { 8.0 - wall };
        assert!((all / left - 1.0).abs() < 2e-3, "{all} {left}");
    }
}

/// A plate that stands on the floor of a duct: the way over it stays, larger by the cell or
/// so in which the free rim ends.
#[test]
fn a_plate_leaves_the_way_over_it() {
    for floor in [-1.0, -0.97] {
        for (at, top) in [(0.03, 0.32), (0.0, 0.3), (0.05, 0.28)] {
            let block = |low, high, face| Box::new(Block { low, high, face });
            let walls = Joined(vec![
                block(DVec3::splat(-3.0), DVec3::new(3.0, floor, 3.0), 10),
                block(
                    DVec3::new(at, -2.0, -3.0),
                    DVec3::new(at + 0.008, top, 3.0),
                    20,
                ),
            ]);
            let r = build(&walls, &a_box(), &Fineness::even(0.1), &|| false).unwrap();
            let m = &r.mesh;
            sound(m);
            let plate = Sheet {
                middle: Middle::Flat {
                    normal: DVec3::X,
                    at: at + 0.004,
                },
                thick: 0.008,
            };
            let open = through(m, &plate);
            println!(
                "floor {floor}, plate {at} to {top}: {open:.3} of {}",
                2.0 * (1.0 - top)
            );
            assert_eq!(rooms(m), 1);
            assert!((open - 2.0 * (1.0 - top)).abs() < 0.3, "{open}");
            assert!(r.thin.is_empty());
        }
    }
}

/// A plate that ends just before the floor leaves a slit, though lower than a cell; one that
/// stands on it leaves none.
#[test]
fn a_slit_under_a_plate_stays_open() {
    for thick in [0.008, 0.06] {
        for slit in [0.0, 0.03] {
            let block = |low, high, face| Box::new(Block { low, high, face });
            let walls = Joined(vec![
                block(DVec3::splat(-3.0), DVec3::new(3.0, -1.0, 3.0), 10),
                block(
                    DVec3::new(0.02, -1.0 + slit, -3.0),
                    DVec3::new(0.02 + thick, 3.0, 3.0),
                    20,
                ),
            ]);
            let r = build(&walls, &a_box(), &Fineness::even(0.1), &|| false).unwrap();
            let rooms = rooms(&r.mesh);
            println!("plate {thick}, slit {slit}: {rooms} rooms");
            assert_eq!(rooms, if slit > 0.0 { 1 } else { 2 });
        }
    }
}

/// A pin is not kept by cells ten times as large. That is told, with what would keep it.
#[test]
fn a_pin_that_is_lost_is_told() {
    let pin = Rod {
        through: DVec3::new(0.03, 0.04, 0.0),
        along: DVec3::Z,
        radius: 0.005,
        face: 1,
    };
    let r = build(&pin, &a_box(), &Fineness::even(0.1), &|| false).unwrap();
    println!("{:?}", r.thin.first());
    let t = r.thin.first().expect("a remark");
    assert!(
        t.wall > 0.0 && t.wall < 0.0145 && (t.cell - 0.1).abs() < 1e-9,
        "{t:?}"
    );
}

/// The skin of a tube with a thin wall and open ends, as triangles.
fn tube_skin(radius: f64, thick: f64, long: f64) -> Triangles {
    const N: u32 = 96;
    let mut points = Vec::new();
    let (mut triangles, mut faces) = (Vec::new(), Vec::new());
    let rings = [
        (radius, -0.5),
        (radius, 0.5),
        (radius + thick, 0.5),
        (radius + thick, -0.5),
    ];
    for (r, x) in rings {
        points.extend((0..N).map(|i| {
            let a = TAU * f64::from(i) / f64::from(N);
            DVec3::new(x * long, r * a.cos(), r * a.sin())
        }));
    }
    for ring in 0..4 {
        let next = (ring + 1) % 4;
        for i in 0..N {
            let j = (i + 1) % N;
            let (a, b) = (ring * N + i, ring * N + j);
            let (c, d) = (next * N + i, next * N + j);
            triangles.extend([[a, b, c], [b, d, c]]);
            faces.extend([ring + 1; 2]);
        }
    }
    Triangles::new(&points, &triangles, &faces, true).unwrap()
}

/// The inside of a tube closed at its ends: as it should be, or refused with the size of
/// cells that would do where they cannot tell the inside from the outside at the rims.
#[test]
fn a_thin_tube_holds_what_flows_in_it() {
    let (radius, long) = (0.1, 0.5);
    let end = |id, x: f64| Opening {
        id,
        through: DVec3::X * x,
        outward: DVec3::X * x.signum(),
        rim: vec![(0..96)
            .map(|i| TAU * f64::from(i) / 96.0)
            .map(|a| DVec3::new(x, radius * a.cos(), radius * a.sin()))
            .collect()],
    };
    let room = Room::Inside(vec![end(0, -0.5 * long), end(1, 0.5 * long)]);
    let cell = 0.0217;
    for thick in [1.4, 1.02, 0.8, 0.6, 0.4, 0.1].map(|t| t * cell) {
        let walls = tube_skin(radius, thick, long);
        let r = match build(&walls, &room, &Fineness::even(cell), &|| false) {
            Ok(r) => r,
            Err(e) => {
                println!("wall {thick}: {e}");
                let FlowError::ThinRim { wall, .. } = e else {
                    panic!("{thick}: {e}")
                };
                assert!(thick < cell && (wall / thick - 1.0).abs() < 0.1, "{wall}");
                continue;
            }
        };
        sound(&r.mesh);
        let volume: f64 = r.mesh.volume.iter().sum();
        let own = volume / (PI * radius * radius * long);
        let ends = [0, 1].map(|i| area(&r.mesh, Place::Opening(i)) / (PI * radius * radius));
        println!(
            "wall {thick}: volume {own:.4}, ends {ends:.4?}, {:?}",
            r.off
        );
        assert!((own - 1.0).abs() < 0.02, "{own}");
        assert!(ends.iter().all(|e| (e - 1.0).abs() < 0.03), "{ends:?}");
    }
}

const THICK: Fluid = Fluid {
    density: 1.0,
    viscosity: 0.05,
    conductivity: 0.05,
    heat_capacity: 1.0,
    expansion: 0.0,
};

fn run(mesh: &Mesh, case: &Case) -> Flow {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let options = Options {
        tolerance: 1e-8,
        rounds: 3000,
        ..Options::default()
    };
    solve(mesh, case, &options, &mut watch).unwrap()
}

/// Streams in and around a thin tube: what enters the tube leaves it.
#[test]
fn streams_in_and_around_a_thin_tube_do_not_mix() {
    let tube = Sheet {
        middle: Middle::Tube(0.52),
        thick: 0.01,
    };
    let m = build(&tube, &a_box(), &Fineness::even(0.1), &|| false)
        .unwrap()
        .mesh;
    let speed = move |p: DVec3| {
        let inside = tube.beyond(p).0 < 0.0;
        DVec3::X * if inside { 1.0 } else { 0.2 }
    };
    let case = Case::new(THICK)
        .with(
            Place::Side(0),
            Condition::Velocity(
                Velocity::Field(std::sync::Arc::new(speed)),
                Entering::default(),
            ),
        )
        .with(
            Place::Side(1),
            Condition::Pressure(0.0, Entering::default()),
        );
    let f = run(&m, &case);
    assert!(f.converged);
    // By the balance of the cells inside: whatever does not enter or leave at the ends has
    // passed the wall.
    let inside = |c: u32| tube.beyond(m.centre[c as usize]).0 < 0.0;
    let ends = |side: u8| -> f64 {
        (m.bounds.iter())
            .filter(|b| b.place == Place::Side(side) && inside(b.cell))
            .map(|b| f.velocity[b.cell as usize].x * b.area.x.abs())
            .sum()
    };
    let enters = PI * 0.515 * 0.515;
    println!("enters {enters:.4}, leaves {:.4}", ends(1));
    assert!((ends(1) / enters - 1.0).abs() < 0.02);
}

/// A plate across a channel with a pressure behind it: nothing passes, and the plate
/// carries all of it.
#[test]
fn a_plate_across_a_channel_stops_the_flow() {
    // Those that stand between the two ends.
    let across = |s: &Sheet| {
        (0..8).all(|c| {
            let p = DVec3::from([0, 1, 2].map(|a| if c >> a & 1 == 1 { 1.0 } else { -1.0 }));
            (s.beyond(p).0 > 0.0) == (p.x > 0.0) && matches!(s.middle, Middle::Flat { .. })
        })
    };
    for (name, s) in sheets().into_iter().filter(|s| across(&s.1)) {
        let m = build(&s, &a_box(), &Fineness::even(0.2), &|| false)
            .unwrap()
            .mesh;
        let ends = |p| Condition::Pressure(p, Entering::default());
        let case = Case::new(THICK)
            .with(Place::Side(0), ends(1.0))
            .with(Place::Side(1), ends(0.0));
        let f = run(&m, &case);
        let passes = f.opening(Place::Side(1)).unwrap().volume_flow;
        let force = f.force(|_| true, DVec3::ZERO).total().x;
        println!("{name}: {passes:.2e} m³/s pass, force {force:.4} N of 4");
        assert!(passes.abs() < 1e-6, "{name}: {passes}");
    }
}

/// The change of the flow in a gap when a thin plate beside it moves.
#[test]
fn a_thin_plate_moves_the_flow_beside_it() {
    let plate = |at: f64, thick: f64| Sheet {
        middle: Middle::Flat {
            normal: DVec3::Y,
            at,
        },
        thick,
    };
    let room = Room::Box {
        low: DVec3::new(0.0, -1.0, 0.0),
        high: DVec3::new(1.0, 1.0, 0.4),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let ends = |p| Condition::Pressure(p, Entering::default());
    let case = Case::new(THICK)
        .with(Place::Side(0), ends(0.1))
        .with(Place::Side(1), ends(0.0));
    let options = Options {
        tolerance: 1e-9,
        rounds: 4000,
        ..Options::default()
    };
    let goal = Goal::VolumeFlow(Place::Side(0));
    let fine = Fineness::even(0.2);
    let own = plate(0.03, 0.02);
    let m = Movable::build(&own, &room, &fine, &|| false).unwrap();
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let c = m.change(&own, &case, &options, &goal, &mut watch).unwrap();
    let flow = |s: Sheet| {
        let mesh = build(&s, &room, &fine, &|| false).unwrap().mesh;
        let mut watch = Watch {
            stopped: &|| false,
            round: &mut |_| {},
        };
        let f = solve(&mesh, &case, &options, &mut watch).unwrap();
        f.opening(Place::Side(0)).unwrap().volume_flow
    };
    let pieces = || m.region.mesh.bounds.iter().zip(&c.by_piece);
    let side = |face| -> f64 {
        let own = pieces().filter(|(b, _)| b.place == Place::Wall(face));
        own.map(|(_, v)| v).sum()
    };
    let step = 1e-4;
    // Moved up, the upper side goes into the fluid and the lower one out of it.
    let up = (flow(plate(0.03 + step, 0.02)) - flow(plate(0.03 - step, 0.02))) / (2.0 * step);
    let wider = (flow(plate(0.03, 0.02 + step)) - flow(plate(0.03, 0.02 - step))) / step;
    let own = [side(2) - side(1), side(2) + side(1)];
    println!("up {up} {}, thicker {wider} {}", own[0], own[1]);
    assert!((own[1] / wider - 1.0).abs() < 0.02, "{own:?} {up} {wider}");
    assert!(
        (own[0] - up).abs() < 0.02 * wider.abs(),
        "{own:?} {up} {wider}"
    );
}
