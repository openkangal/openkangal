// SPDX-License-Identifier: AGPL-3.0-or-later
//! The adjoint against flows whose walls have really moved.

use super::tests::{mixed_room, quiet, FLUID};
use super::{Goal, Movable};
use crate::walls::{Ball, Bore, Rod};
use crate::{
    build, solve, Axis, Case, Condition, Entering, Fineness, Fluid, Heat, Mesh, Motion, Nearest,
    Options, Place, Room, Rule, Shape, Turbulence, Velocity, Wall, WallHeat, Walls, Zone,
};
use glam::DVec3;

/// Between two plates that are `high` apart.
pub(super) struct Plates {
    pub low: f64,
    pub high: f64,
}

impl Walls for Plates {
    fn nearest(&self, p: DVec3) -> Nearest {
        let (down, up) = (p.y - self.low, self.high - p.y);
        let (distance, y, face) = if down < up {
            (down, self.low, 0)
        } else {
            (up, self.high, 1)
        };
        Nearest {
            distance,
            point: DVec3::new(p.x, y, p.z),
            face,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (DVec3::splat(-9.0), DVec3::splat(9.0))
    }
}

pub(super) fn long_box(low: DVec3, high: DVec3) -> Room {
    Room::Box {
        low,
        high,
        openings: Vec::new(),
        repeats: [false; 3],
    }
}

pub(super) fn exact() -> Options {
    Options {
        tolerance: 1e-9,
        rounds: 4000,
        ..Options::default()
    }
}

/// The sum of a change over a wall that moves `way` out of the material, by place.
pub(super) fn along(m: &Movable, by: &[f64], way: impl Fn(DVec3) -> f64) -> f64 {
    (m.region.mesh.bounds.iter().zip(by))
        .map(|(b, v)| v * way(m.region.mesh.bound_centre(b)))
        .sum()
}

/// Plates pushed by a pressure: the flow grows with the third power of the gap.
#[test]
fn the_flow_between_plates_grows_as_it_should() {
    let room = long_box(DVec3::new(0.0, -0.1, 0.0), DVec3::new(1.0, 1.1, 0.2));
    let fine = Fineness {
        size: DVec3::new(0.2, 0.1, 0.2),
        ..Fineness::even(0.1)
    };
    let fluid = Fluid {
        density: 1.0,
        viscosity: 1.0,
        ..FLUID
    };
    let case = Case::new(fluid)
        .with(
            Place::Side(0),
            Condition::Pressure(1.0, Entering::default()),
        )
        .with(
            Place::Side(1),
            Condition::Pressure(0.0, Entering::default()),
        );
    let goal = Goal::VolumeFlow(Place::Side(0));
    for (low, high) in [(0.0, 1.0), (0.03, 0.96)] {
        let walls = Plates { low, high };
        let m = Movable::build(&walls, &room, &fine, &|| false).unwrap();
        let c = quiet(|w| m.change(&walls, &case, &exact(), &goal, w)).unwrap();
        let flow = |high: f64| {
            let walls = Plates { low, high };
            let mesh = build(&walls, &room, &fine, &|| false).unwrap().mesh;
            let f = quiet(|w| solve(&mesh, &case, &exact(), w)).unwrap();
            f.opening(Place::Side(0)).unwrap().volume_flow
        };
        let gap = high - low;
        let own = -along(&m, &c.by_piece, |p| f64::from(u8::from(p.y > 0.5)));
        let near = (flow(high + 1e-3) - flow(high - 1e-3)) / 2e-3;
        let closed = 0.2 * gap * gap / 4.0;
        println!("{gap}: {own} {near} {closed} left {}", c.left);
        assert!((c.value / (0.2 * gap.powi(3) / 12.0) - 1.0).abs() < 0.03);
        assert!((own / near - 1.0).abs() < 2e-3, "{own} {near}");
        assert!((own / closed - 1.0).abs() < 0.06, "{own} {closed}");
    }
}

/// How unevenly a flow that has not settled yet leaves two plates changes with their
/// distance. What the solution holds is off by the size of the cells: on cells of a tenth of
/// the gap the change, which is small there, is told a third too small.
#[test]
fn the_unevenness_of_an_outlet_follows_the_gap() {
    let room = long_box(DVec3::new(0.0, -0.1, 0.0), DVec3::new(1.0, 1.1, 0.2));
    let fluid = Fluid {
        density: 1.0,
        viscosity: 0.01,
        ..FLUID
    };
    let into = Condition::Velocity(Velocity::Vector(DVec3::X), Entering::default());
    let case = Case::new(fluid).with(Place::Side(0), into).with(
        Place::Side(1),
        Condition::Pressure(0.0, Entering::default()),
    );
    let goal = Goal::Unevenness(vec![Place::Side(1)]);
    let off = [0.05, 0.025].map(|size| {
        let fine = Fineness {
            size: DVec3::new(0.1, size, 0.2),
            ..Fineness::even(0.1)
        };
        let of = |high: f64| {
            let walls = Plates { low: 0.03, high };
            let m = Movable::build(&walls, &room, &fine, &|| false).unwrap();
            let c = quiet(|w| m.change(&walls, &case, &exact(), &goal, w)).unwrap();
            let own = -along(&m, &c.by_piece, |p| f64::from(u8::from(p.y > 0.5)));
            (c.value, own)
        };
        let (value, own) = of(0.96);
        // Between a plug, 0, and the settled profile, 0.447.
        assert!((0.1..0.45).contains(&value), "{value}");
        let off = [2e-3, 1e-3, 5e-4].map(|h| {
            let seen = (of(0.96 + h).0 - of(0.96 - h).0) / (2.0 * h);
            println!("{size}: {value} {own} {seen}");
            (own / seen - 1.0).abs()
        });
        assert!(off.iter().all(|o| *o < 0.03), "{off:?}");
        off[2]
    });
    assert!(off[1] < off[0], "{off:?}");
}

/// Whether the same cells touch each other.
fn alike(m: &Movable, o: &Mesh) -> bool {
    let of = |m: &Mesh| {
        let faces = m.faces.iter().map(|f| (f.from, f.to));
        faces
            .chain(m.bounds.iter().map(|b| (b.cell, u32::MAX)))
            .collect::<Vec<_>>()
    };
    of(&m.region.mesh) == of(o)
}

/// A ball in a stream: its drag against balls that are really larger or stand elsewhere.
#[test]
fn the_drag_of_a_ball_changes_as_if_it_were_moved() {
    let ball = |radius: f64, x: f64| Ball {
        centre: DVec3::new(0.013 + x, 0.021, -0.017),
        radius,
        face: 3,
    };
    let room = long_box(DVec3::new(-2.0, -2.0, -2.0), DVec3::new(4.0, 2.0, 2.0));
    let fine = Fineness {
        at_walls: 1,
        ..Fineness::even(0.4)
    };
    let case = Case::new(FLUID)
        .with(
            Place::Side(0),
            Condition::Velocity(Velocity::Vector(DVec3::X), Entering::default()),
        )
        .with(
            Place::Side(1),
            Condition::Pressure(0.0, Entering::default()),
        );
    let goal = Goal::Force {
        walls: vec![Place::Wall(3)],
        along: DVec3::X,
    };
    let own = ball(0.5, 0.0);
    let m = Movable::build(&own, &room, &fine, &|| false).unwrap();
    let c = quiet(|w| m.change(&own, &case, &exact(), &goal, w)).unwrap();
    let drag = |walls: &Ball| {
        let mesh = build(walls, &room, &fine, &|| false).unwrap().mesh;
        let f = quiet(|w| solve(&mesh, &case, &exact(), w)).unwrap();
        f.force(|_| true, DVec3::ZERO).total().x
    };
    assert!((c.value / drag(&own) - 1.0).abs() < 1e-6);
    // As long as the same cells touch each other, the change is that of the flow in them.
    let larger = along(&m, &c.by_piece, |_| 1.0);
    let moved = |radius: f64, x: f64| {
        let walls = ball(radius, x);
        let mesh = build(&walls, &room, &fine, &|| false).unwrap().mesh;
        assert!(alike(&m, &mesh), "{radius} {x}");
        drag(&walls)
    };
    for step in [1e-5, 1e-4] {
        let near = (moved(0.5 + step, 0.0) - moved(0.5 - step, 0.0)) / (2.0 * step);
        println!("larger by {step}: {larger} {near}");
        assert!((larger / near - 1.0).abs() < 0.01, "{larger} {near}");
    }
    // Moved along the stream, what the front gains the back loses. What is left is off by
    // 1.8 % of the larger ball's, with cells of 0.33, 0.25 and 0.2 m by 0.4, 0.3 and 0.5 %.
    let on = along(&m, &c.by_piece, |p| (p.x - 0.013) / p.distance(own.centre));
    let step = 1e-5;
    let near = (moved(0.5, step) - moved(0.5, -step)) / (2.0 * step);
    println!("farther along: {on} {near}");
    assert!((on - near).abs() < 0.02 * larger, "{on} {near}");
    // Balls that are really larger have other cells, and the drag jumps a little with them.
    for step in [0.01, 0.03] {
        let near = (drag(&ball(0.5 + step, 0.0)) - drag(&ball(0.5 - step, 0.0))) / (2.0 * step);
        println!("really larger by {step}: {larger} {near}");
        assert!((larger / near - 1.0).abs() < 0.1, "{larger} {near}");
    }
}

pub(super) struct Bent(pub f64);
impl Walls for Bent {
    fn nearest(&self, p: DVec3) -> Nearest {
        // Round the axis z at the radius 1 for a quarter turn.
        let flat = DVec3::new(p.x, p.y, 0.0);
        let middle = flat.normalize_or(DVec3::X);
        let out = p - middle;
        let far = out.length();
        Nearest {
            distance: self.0 - far,
            point: middle + out.normalize_or(DVec3::Z) * self.0,
            face: 1,
        }
    }
    fn bounds(&self) -> (DVec3, DVec3) {
        let r = 1.0 + self.0;
        (DVec3::new(-r, -r, -self.0), DVec3::new(r, r, self.0))
    }
}

/// A bore that turns by a quarter: the loss against bends that are really wider.
#[test]
fn the_loss_of_a_bend_changes_as_if_it_were_wider() {
    let room = Room::Box {
        // Not alike on both sides of the diagonal: which of two alike cells joins which
        // would depend on the last digit.
        low: DVec3::new(0.0, 0.0, -0.42),
        high: DVec3::new(1.5, 1.44, 0.4),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let (x, y) = (Place::Side(0), Place::Side(2));
    let case = Case::new(Fluid {
        viscosity: 0.01,
        ..FLUID
    })
    .with(y, Condition::VolumeFlow(0.14, Entering::default()))
    .with(x, Condition::Pressure(0.0, Entering::default()));
    let goal = Goal::PressureLoss {
        from: vec![y],
        to: vec![x],
    };
    let fine = Fineness::even(0.075);
    let own = Bent(0.3);
    let m = Movable::build(&own, &room, &fine, &|| false).unwrap();
    let c = quiet(|w| m.change(&own, &case, &exact(), &goal, w)).unwrap();
    let loss = |r: f64| {
        let mesh = build(&Bent(r), &room, &fine, &|| false).unwrap().mesh;
        let f = quiet(|w| solve(&mesh, &case, &exact(), w)).unwrap();
        f.pressure_loss(y, x).unwrap()
    };
    // Really wider bores have other cells. With cells of 0.05 and 0.035 it comes nearer: 3 %
    // and 1 %.
    let wider = -along(&m, &c.by_piece, |_| 1.0);
    for step in [0.005, 0.01, 0.02] {
        let near = (loss(0.3 + step) - loss(0.3 - step)) / (2.0 * step);
        println!("wider by {step}: {wider} {near}");
        assert!((wider / near - 1.0).abs() < 0.08, "{wider} {near}");
    }
}

#[test]
fn what_cannot_be_told_is_refused() {
    let bore = Bore(Rod {
        through: DVec3::ZERO,
        along: DVec3::X,
        radius: 0.3,
        face: 1,
    });
    let room = long_box(DVec3::splat(-0.4), DVec3::splat(0.4));
    let m = Movable::build(&bore, &room, &Fineness::even(0.2), &|| false).unwrap();
    let mut case = Case::new(FLUID)
        .with(
            Place::Side(0),
            Condition::Pressure(1.0, Entering::default()),
        )
        .with(
            Place::Side(1),
            Condition::Pressure(0.0, Entering::default()),
        );
    let goal = Goal::VolumeFlow(Place::Side(0));
    let few = Options {
        rounds: 2,
        ..Options::default()
    };
    let why = |case: &Case, o: &Options| {
        let e = quiet(|w| m.change(&bore, case, o, &goal, w)).unwrap_err();
        e.to_string()
    };
    assert!(why(&case, &few).contains("has not settled"));
    case.turbulence = Turbulence::Quick;
    assert!(why(&case, &few).contains("k and omega"));
    case.turbulence = Turbulence::Sst;
    case.corrections.bends = true;
    assert!(why(&case, &few).contains("corrections"));
    case.corrections.bends = false;
    assert!(why(&case, &few).contains("has not settled"));
    case.turbulence = Turbulence::Laminar;
    // A wall that turns is not told yet; a zone is, like the rest.
    let turning = Wall {
        motion: Motion::Turning(Axis {
            through: DVec3::ZERO,
            rate: DVec3::X,
        }),
        ..Wall::default()
    };
    let still = case.conditions.clone();
    case = case.with(Place::Wall(1), Condition::Wall(turning));
    assert!(why(&case, &few).contains("where a wall turns"));
    case.conditions = still;
    case.zones = mixed_room().1.zones;
    assert!(why(&case, &few).contains("has not settled"));
    case.zones.clear();
    case.heat = Heat::Rising {
        gravity: DVec3::NEG_Y,
        at: 20.0,
    };
    assert!(why(&case, &few).contains("rises"));
    case.heat = Heat::None;
    let warm = Goal::Temperature(vec![Place::Side(1)]);
    assert!(quiet(|w| m.change(&bore, &case, &few, &warm, w)).is_err());
}

/// Heat that is given goes out with the flow, whatever happens on the way: twice `q L W` over
/// what passes. Between two pressures three times as much passes for each part of the gap,
/// and so much less warm it leaves.
#[test]
#[ignore = "known fault: Adjoint refuses a flow; the heat beside an end with a given pressure"]
fn a_wider_gap_leaves_the_fluid_cooler() {
    let room = long_box(DVec3::new(0.0, -0.1, 0.0), DVec3::new(1.0, 1.1, 0.2));
    let fine = Fineness {
        size: DVec3::new(0.2, 0.05, 0.2),
        ..Fineness::even(0.05)
    };
    let fluid = Fluid {
        density: 1.0,
        viscosity: 1.0,
        ..FLUID
    };
    let into = Entering {
        temperature: 5.0,
        ..Entering::default()
    };
    let warm = || {
        Condition::Wall(Wall {
            heat: WallHeat::Flux(0.1),
            ..Wall::default()
        })
    };
    let mut case = Case::new(fluid)
        .with(Place::Side(0), Condition::Pressure(1.0, into))
        .with(Place::Side(1), Condition::Pressure(0.0, into))
        .with(Place::Wall(0), warm())
        .with(Place::Wall(1), warm());
    case.heat = Heat::Carried;
    let goal = Goal::Temperature(vec![Place::Side(1)]);
    // Heat that flows from cell to cell swings by some 1e-9 of itself in the end.
    let options = Options {
        tolerance: 1e-7,
        ..exact()
    };
    let of = |high: f64| {
        let walls = Plates { low: 0.03, high };
        let m = Movable::build(&walls, &room, &fine, &|| false).unwrap();
        let c = quiet(|w| m.change(&walls, &case, &options, &goal, w)).unwrap();
        let own = -along(&m, &c.by_piece, |p| f64::from(u8::from(p.y > 0.5)));
        (c.value, own)
    };
    let (value, own) = of(0.96);
    let gap: f64 = 0.93;
    let warmer = 2.0 * 0.1 * 0.2 / (0.2 * gap.powi(3) / 12.0);
    let near = (of(0.961).0 - of(0.959).0) / 2e-3;
    let closed = -3.0 * warmer / gap;
    println!("{value}: {own} {near} {closed}");
    assert!((value - 5.0 - warmer).abs() < 0.03 * warmer, "{value}");
    assert!((own / near - 1.0).abs() < 5e-3, "{own} {near}");
    assert!((own / closed - 1.0).abs() < 0.06, "{own} {closed}");
}

/// A ball that turns in a still fluid is held back by `8 pi mu omega r^3` when it turns slowly:
/// three times as strongly with its radius. The same in a zone that turns along.
#[test]
#[ignore = "known fault: Adjoint refuses a flow; told -0.140 for -0.182 where a wall turns"]
fn the_moment_on_a_ball_that_turns_grows_with_its_size() {
    let ball = |radius: f64| Ball {
        centre: DVec3::new(0.013, 0.021, -0.017),
        radius,
        face: 3,
    };
    let own = ball(0.5);
    let axis = Axis {
        through: own.centre,
        rate: DVec3::Z * 0.2,
    };
    let room = long_box(DVec3::splat(-2.0), DVec3::splat(2.0));
    let fine = Fineness {
        at_walls: 1,
        ..Fineness::even(0.25)
    };
    let turning = Wall {
        motion: Motion::Turning(axis),
        ..Wall::default()
    };
    let still = Condition::Pressure(0.0, Entering::default());
    let mut case = Case::new(FLUID)
        .with(Place::Side(4), still.clone())
        .with(Place::Side(5), still)
        .with(Place::Wall(3), Condition::Wall(turning));
    let goal = Goal::Moment {
        walls: vec![Place::Wall(3)],
        through: own.centre,
        axis: DVec3::Z,
    };
    let zone = Zone {
        shape: Shape::Cylinder {
            from: own.centre - DVec3::Z,
            to: own.centre + DVec3::Z,
            radius: 1.0,
        },
        rule: Rule::Turning(axis),
    };
    for zones in [Vec::new(), vec![zone]] {
        case.zones = zones;
        let of = |radius: f64| {
            let walls = ball(radius);
            let m = Movable::build(&walls, &room, &fine, &|| false).unwrap();
            let c = quiet(|w| m.change(&walls, &case, &exact(), &goal, w)).unwrap();
            assert!(c.held.is_empty());
            (c.value, along(&m, &c.by_piece, |_| 1.0))
        };
        let (value, larger) = of(0.5);
        let step = 1e-5;
        let near = (of(0.5 + step).0 - of(0.5 - step).0) / (2.0 * step);
        let slow = -8.0 * std::f64::consts::PI * FLUID.viscosity * 0.2 * 0.125;
        println!("{value} {slow}: {larger} {near}");
        assert!((value / slow - 1.0).abs() < 0.25, "{value} {slow}");
        assert!((larger / near - 1.0).abs() < 0.01, "{larger} {near}");
    }
}
