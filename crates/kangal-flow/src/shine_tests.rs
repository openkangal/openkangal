// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that shine, each against an equation solved by hand.

use super::{Patches, Piece, Shine, ShineBy};
use crate::{
    blocks, solve, Bound, Case, Condition, Entering, Flow, FlowError, Fluid, Heat, Mesh, Options,
    Place, Solid, Wall, WallHeat, Watch,
};
use std::sync::Arc;

const LOW: Place = Place::Side(2);
const HIGH: Place = Place::Side(3);
/// Conducts next to nothing.
const EMPTY: Fluid = Fluid {
    density: 1.0,
    viscosity: 1e-3,
    conductivity: 1e-9,
    heat_capacity: 1.0,
    expansion: 0.0,
};

fn run(mesh: &Mesh, case: &Case) -> Result<Flow, FlowError> {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    solve(mesh, case, &Options::default(), &mut watch)
}

/// Cells one above the other between two walls.
fn gap(rows: usize) -> Mesh {
    blocks([1, rows, 1], [true, false, true], |p| p)
}

fn wall(heat: WallHeat) -> Condition {
    Condition::Wall(Wall {
        heat,
        ..Wall::default()
    })
}

/// The low and the high wall take up these parts and see each other alone.
fn facing(mesh: &Mesh, takes: [f64; 2], zero: f64) -> Shine {
    let which = |b: &Bound| usize::from(b.place == HIGH);
    Shine {
        zero,
        pieces: (mesh.bounds.iter())
            .map(|b| Piece::Wall(takes[which(b)]))
            .collect(),
        sun: Vec::new(),
        by: ShineBy::Faces(Patches {
            of: mesh.bounds.iter().map(|b| which(b) as u32).collect(),
            own: vec![1.0; 2],
            seen: Arc::new(vec![0.0, 1.0, 1.0, 0.0]),
            outside: vec![0.0; 2],
            around: 300.0,
            shines: takes.to_vec(),
            given: vec![None; 2],
        }),
    }
}

fn case(low: WallHeat, high: WallHeat, shine: Shine) -> Case {
    let mut out = Case::new(EMPTY).with(LOW, wall(low)).with(HIGH, wall(high));
    out.heat = Heat::Carried;
    out.shine = Some(Arc::new(shine));
    out
}

/// `s (T1⁴ - T2⁴) / (1/e1 + 1/e2 - 1)`, and all of it arrives.
#[test]
fn two_plates_shine_at_each_other() {
    let mesh = gap(4);
    let (hot, cold) = (400.0 - 273.15, 300.0 - 273.15);
    let shine = facing(&mesh, [0.8, 0.5], 273.15);
    let case = case(
        WallHeat::Temperature(hot),
        WallHeat::Temperature(cold),
        shine,
    );
    let f = run(&mesh, &case).unwrap();
    let of = |p: Place| f.walls.iter().find(|w| w.place == p).unwrap().shine;
    assert!((of(LOW) / -441.0291 - 1.0).abs() < 1e-5, "{}", of(LOW));
    assert!((of(HIGH) / 441.0291 - 1.0).abs() < 1e-5, "{}", of(HIGH));
    let shone = f.shone.unwrap();
    assert!(shone.off < 1e-6 && shone.lost == 0.0, "{shone:?}");
}

/// Behind the low wall a film of 5 W/(m² K) at 350 K, before it a black wall at 300 K.
#[test]
fn a_wall_that_shines_is_cooler_than_what_warms_it() {
    let mesh = gap(4);
    let shine = facing(&mesh, [0.9, 1.0], 0.0);
    let case = case(
        WallHeat::Film(5.0, 350.0),
        WallHeat::Temperature(300.0),
        shine,
    );
    let f = run(&mesh, &case).unwrap();
    let t = f.walls.iter().find(|w| w.place == LOW).unwrap().temperature;
    assert!((t - 322.4010).abs() < 0.01, "{t}");
}

/// The same where the warmth comes through a solid of 5 W/(m² K): its face is a wall whose
/// two sides are both computed.
#[test]
fn the_face_of_a_body_shines() {
    let whole = blocks([1, 8, 1], [true, false, true], |p| p);
    let mut mesh = Mesh {
        volume: whole.volume.clone(),
        centre: whole.centre.clone(),
        fluid: 4,
        ..Mesh::default()
    };
    let side = |cell, area, offset| Bound {
        cell,
        place: Place::Wall(1),
        area,
        offset,
    };
    for b in &whole.bounds {
        match b.cell < 4 {
            true => mesh.bounds.push(*b),
            false => mesh.solid_bounds.push(*b),
        }
    }
    for f in &whole.faces {
        match (f.from < 4, f.to < 4) {
            (true, true) => mesh.faces.push(*f),
            (false, false) => mesh.solid_faces.push(*f),
            _ => {
                (mesh.contacts).push((mesh.bounds.len() as u32, mesh.solid_bounds.len() as u32));
                mesh.bounds.push(side(f.from, f.area, f.start));
                mesh.solid_bounds.push(side(f.to, -f.area, f.end));
            }
        }
    }
    // The low wall is black and cold; the body above it is half a metre thick.
    let low = |b: &Bound| b.place == LOW;
    let shine = Shine {
        zero: 0.0,
        pieces: (mesh.bounds.iter())
            .map(|b| Piece::Wall(if low(b) { 1.0 } else { 0.9 }))
            .collect(),
        sun: Vec::new(),
        by: ShineBy::Faces(Patches {
            of: mesh.bounds.iter().map(|b| u32::from(!low(b))).collect(),
            own: vec![1.0; 2],
            seen: Arc::new(vec![0.0, 1.0, 1.0, 0.0]),
            outside: vec![0.0; 2],
            around: 300.0,
            shines: vec![1.0, 0.9],
            given: vec![None; 2],
        }),
    };
    let mut case = case(
        WallHeat::Temperature(300.0),
        WallHeat::Temperature(350.0),
        shine,
    );
    case.solid = Some(Solid {
        density: 1.0,
        conductivity: 2.5,
        heat_capacity: 1.0,
        source: 0.0,
    });
    let f = run(&mesh, &case).unwrap();
    let face = f.walls.iter().find(|w| w.place == Place::Wall(1)).unwrap();
    assert!((face.temperature - 322.4010).abs() < 0.01, "{face:?}");
    let whole = 5.0 * (350.0 - 322.4010);
    assert!(f.heat_error.abs() < 1e-3 * whole, "{}", f.heat_error);
}

/// 800 W/m² of sun, of which 0.9 are taken up, a film of 10 W/(m² K) and an open view, both
/// at 300 K.
#[test]
fn a_plate_in_the_sun_grows_warm() {
    let mesh = gap(4);
    let mut shine = facing(&mesh, [0.9, 0.0], 0.0);
    let low = |b: &Bound| b.place == LOW;
    shine.sun = (mesh.bounds.iter())
        .map(|b| if low(b) { 720.0 } else { 0.0 })
        .collect();
    if let ShineBy::Faces(p) = &mut shine.by {
        p.seen = Arc::new(vec![0.0; 4]);
        p.outside = vec![1.0; 2];
    }
    let case = case(WallHeat::Film(10.0, 300.0), WallHeat::Insulated, shine);
    let f = run(&mesh, &case).unwrap();
    let t = f.walls.iter().find(|w| w.place == LOW).unwrap().temperature;
    assert!((t - 342.8356).abs() < 0.01, "{t}");
    let shone = f.shone.unwrap();
    assert!((shone.sun - 720.0).abs() < 1e-6, "{shone:?}");
    // All of the sun goes to the open or to the air behind.
    let sent = 0.9 * super::SIGMA * (t.powi(4) - 300.0_f64.powi(4));
    assert!((shone.lost / sent - 1.0).abs() < 1e-3, "{shone:?} {sent}");
}

/// Between black plates gas that swallows `a` on each metre lets `1 / (1 + 3/4 a L)` of the
/// heat of clear gas through, by the one equation.
#[test]
fn gas_that_swallows_light_holds_heat_back() {
    for (swallows, part, rows) in [(1.0, 0.571_43, 20), (5.0, 0.210_53, 40)] {
        let mesh = gap(rows);
        let shine = Shine {
            zero: 0.0,
            pieces: vec![Piece::Wall(1.0); mesh.bounds.len()],
            sun: Vec::new(),
            by: ShineBy::Gas(swallows),
        };
        let case = case(
            WallHeat::Temperature(400.0),
            WallHeat::Temperature(300.0),
            shine,
        );
        let f = run(&mesh, &case).unwrap();
        let of = f.walls.iter().find(|w| w.place == HIGH).unwrap().shine;
        let clear = super::SIGMA * (400.0_f64.powi(4) - 300.0_f64.powi(4));
        assert!(
            (of / clear / part - 1.0).abs() < 0.01,
            "{} {part}",
            of / clear
        );
        let shone = f.shone.unwrap();
        assert!(shone.off < 2e-3, "{shone:?}");
    }
}

/// An opening takes light up and gives none back but its own.
#[test]
fn an_opening_is_black() {
    let mesh = gap(4);
    let mut shine = facing(&mesh, [0.9, 1.0], 0.0);
    // The high side is an opening into air of 300 K.
    for (p, b) in shine.pieces.iter_mut().zip(&mesh.bounds) {
        if b.place == HIGH {
            *p = Piece::Open(300.0);
        }
    }
    if let ShineBy::Faces(p) = &mut shine.by {
        (p.of.iter_mut().zip(&mesh.bounds))
            .filter(|(_, b)| b.place == HIGH)
            .for_each(|(of, _)| *of = u32::MAX);
        p.given[1] = Some(300.0);
    }
    let mut case = case(WallHeat::Film(5.0, 350.0), WallHeat::Insulated, shine);
    case = case.with(
        HIGH,
        Condition::Pressure(
            0.0,
            Entering {
                temperature: 300.0,
                ..Entering::default()
            },
        ),
    );
    let f = run(&mesh, &case).unwrap();
    let t = f.walls.iter().find(|w| w.place == LOW).unwrap().temperature;
    assert!((t - 322.4010).abs() < 0.02, "{t}");
    let shone = f.shone.unwrap();
    assert!(
        (shone.lost + shone.walls).abs() < 1e-3 * shone.lost,
        "{shone:?}"
    );
}

#[test]
fn a_flow_without_heat_does_not_shine() {
    let mesh = gap(2);
    let shine = facing(&mesh, [0.9, 0.9], 0.0);
    let mut case = case(WallHeat::Insulated, WallHeat::Insulated, shine);
    case.heat = Heat::None;
    assert!(matches!(run(&mesh, &case), Err(FlowError::BadInput(_))));
    // Lists that do not fit the mesh.
    case.heat = Heat::Carried;
    assert!(matches!(run(&gap(3), &case), Ok(_)));
    let wide = blocks([2, 2, 1], [true, false, true], |p| p);
    assert!(matches!(run(&wide, &case), Err(FlowError::BadInput(_))));
}
