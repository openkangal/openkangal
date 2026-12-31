// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that move through the cells, against what is known without computing.

use super::{Agreement, Framed, MovingFlow, Pose, Posed, Sweeps};
use crate::walls::{Block, Bore, Joined, Rod};
use crate::{
    build, Case, Condition, Entering, Fineness, Flow, FlowError, Fluid, Mesh, Nearest, Options,
    Place, Region, Room, Walls, Watch,
};
use glam::DVec3;
use std::f64::consts::PI;
use std::sync::Arc;

const OPEN: Place = Place::Side(1);

pub(super) fn fluid(viscosity: f64) -> Fluid {
    Fluid {
        density: 1000.0,
        viscosity,
        ..Fluid::WATER
    }
}

pub(super) fn flat_room(low: [f64; 3], high: [f64; 3]) -> Room {
    Room::Box {
        low: low.into(),
        high: high.into(),
        openings: Vec::new(),
        repeats: [false; 3],
    }
}

pub(super) fn cells(walls: &dyn Walls, room: &Room, fine: &Fineness) -> Arc<Mesh> {
    let made: Result<Region, FlowError> = build(walls, room, fine, &|| false);
    Arc::new(made.unwrap_or_else(|e| panic!("{e}")).mesh)
}

pub(super) fn options() -> Options {
    Options {
        rounds: 40,
        tolerance: 1e-6,
        ..Options::default()
    }
}

pub(super) fn attempt(
    flow: &mut MovingFlow,
    mesh: &Arc<Mesh>,
    velocity: &(dyn Fn(Place, DVec3) -> DVec3 + Sync),
    how: Sweeps,
) -> Result<Flow, FlowError> {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    flow.attempt(mesh, velocity, how, &mut watch)
}

/// The rate of a value by the last ones, the newest first.
fn rate(flow: &MovingFlow, now: f64, before: &[f64]) -> f64 {
    let (new, old) = flow.weights();
    now * new - before.iter().zip(old).map(|(b, w)| b * w).sum::<f64>()
}

const LONG: f64 = 0.1;
const HIGH: f64 = 0.02;

/// A piston that fills a channel from the left up to `x`, seen without friction.
fn piston(x: f64) -> Block {
    Block {
        low: DVec3::new(-1.0, -1.0, -1.0),
        high: DVec3::new(x, 1.0, 1.0),
        face: 0,
    }
}

fn channel() -> (Room, Fineness) {
    let fine = Fineness {
        size: DVec3::new(0.0025, 0.005, 0.005),
        ..Fineness::even(0.0025)
    };
    (flat_room([0.0; 3], [LONG, HIGH, 0.005]), fine)
}

/// A piston pushes a liquid out of a channel. All of it moves as one body, so the push on
/// the piston is the mass before it times how fast it speeds up, and what leaves is what the
/// piston sweeps, through cells that open and close.
#[test]
fn a_piston_pushes_a_liquid() {
    let (room, fine) = channel();
    let (stroke, period, steps) = (0.03, 1.0, 200);
    let step = period / steps as f64;
    let at = |t: f64| 0.0213 + 0.5 * stroke * (1.0 - (2.0 * PI * t / period).cos());
    let speeds_up = |t: f64| 2.0 * stroke * (PI / period).powi(2) * (2.0 * PI * t / period).cos();
    let case = Case::new(fluid(1e-3)).with(OPEN, Condition::Pressure(0.0, Entering::default()));
    let first = cells(&piston(at(0.0)), &room, &fine);
    let start = volume(&first);
    let mut flow = MovingFlow::new(first, case, options(), step, None).unwrap();
    let area = HIGH * 0.005;
    let mut before = vec![at(0.0)];
    let (mut left, mut worst) = (0.0, 0.0f64);
    for n in 1..=steps {
        let t = n as f64 * step;
        let mesh = cells(&piston(at(t)), &room, &fine);
        let v = rate(&flow, at(t), &before);
        let f = attempt(&mut flow, &mesh, &|_, _| DVec3::X * v, Sweeps::AsCells).unwrap();
        flow.accept();
        before.insert(0, at(t));
        assert!(f.mass_error.abs() < 1e-6, "{t}: {}", f.mass_error);
        left -= f.openings[0].volume_flow * step;
        let push = f
            .force(|p| matches!(p, Place::Wall(_)), DVec3::ZERO)
            .pressure
            .x;
        let mass = 1000.0 * area * (LONG - at(t));
        // The first steps are of first order.
        if n > 5 {
            let largest = 1000.0 * area * (LONG - at(0.0)) * speeds_up(0.0);
            let off = (-push - mass * speeds_up(t)) / largest;
            worst = worst.max(off.abs());
        }
        if n == steps / 2 {
            let swept = area * stroke;
            println!("half way {left:.4e} left, {swept:.4e} swept");
            assert!((left / swept - 1.0).abs() < 1e-3, "{left} {swept}");
        }
    }
    let v = flow.volumes();
    println!("the push is off by {worst:.2e}; {v:?}, {left:.2e} at the end, {start:.2e}");
    assert!(worst < 0.02, "{worst}");
    assert!(
        v.lost.abs() < 1e-9 * v.swept && v.evened < 1e-6 * v.swept,
        "{v:?}"
    );
}

fn volume(m: &Mesh) -> f64 {
    m.volume[..m.fluid].iter().sum()
}

/// A light piston on a spring before a long column of liquid, 25 times as heavy: together
/// they swing as slowly as the sum of the masses says. Taking turns alone would blow up.
#[test]
fn a_light_piston_on_a_spring_swings_with_the_liquid() {
    let (room, fine) = channel();
    let area = HIGH * 0.005;
    let rest = 0.0213;
    let column = 1000.0 * area * (LONG - rest);
    let mass = column / 25.0;
    let period: f64 = 1.0;
    let spring = (mass + column) * (2.0 * PI / period).powi(2);
    let (steps, step) = (150, period / 60.0);
    let case = Case::new(fluid(1e-3)).with(OPEN, Condition::Pressure(0.0, Entering::default()));
    let away = 0.0011;
    let first = cells(&piston(rest + away), &room, &fine);
    let mut flow = MovingFlow::new(first, case, options(), step, None).unwrap();
    let mut agree = Agreement::new(0.05);
    // Displacement and speed, the newest first.
    let (mut x, mut v) = (vec![away], vec![0.0]);
    let mut tries = Vec::new();
    for _ in 0..steps {
        let expected = match x.len() {
            1 => x[0],
            _ => x[0] + 1.5 * step * v[0] - 0.5 * step * v[1],
        };
        let mesh = cells(&piston(rest + expected), &room, &fine);
        let (new, old) = flow.weights();
        let sum = |a: &[f64]| a.iter().zip(old).map(|(a, w)| a * w).sum::<f64>();
        let (x_old, v_old) = (sum(&x), sum(&v));
        let mut now = expected;
        for round in 1.. {
            assert!(round < 30, "does not agree");
            let speed = now * new - x_old;
            let f = attempt(&mut flow, &mesh, &|_, _| DVec3::X * speed, Sweeps::AsTold).unwrap();
            let push = f
                .force(|p| matches!(p, Place::Wall(_)), DVec3::ZERO)
                .pressure
                .x;
            // m (new v - v_old) + k x = push, with v = new x - x_old.
            let wants = (push + mass * (new * x_old + v_old)) / (mass * new * new + spring);
            if (wants - now).abs() < 1e-6 * away {
                now = wants;
                tries.push(round);
                break;
            }
            now = agree.next(&[now], &[wants])[0];
        }
        flow.accept();
        agree.end_step();
        v.insert(0, now * new - x_old);
        x.insert(0, now);
    }
    x.reverse();
    // Falling through the middle, twice a period.
    let through: Vec<f64> = (x.windows(2).enumerate())
        .filter(|(_, p)| p[0] * p[1] < 0.0)
        .map(|(i, p)| (i as f64 + p[0] / (p[0] - p[1])) * step)
        .collect();
    let found = 2.0 * (through[through.len() - 1] - through[0]) / (through.len() - 1) as f64;
    let largest = x[x.len() - 40..].iter().fold(0.0f64, |a, x| a.max(x.abs()));
    println!(
        "period {found:.4} of {period}, {largest:.2e} of {away:.2e} left, tries {:?}, {:?}",
        &tries[..10],
        flow.volumes()
    );
    assert!((found / period - 1.0).abs() < 0.01, "{found}");
    assert!(largest < 1.01 * away && largest > 0.9 * away, "{largest}");
    let mean = tries.iter().sum::<usize>() as f64 / tries.len() as f64;
    assert!(mean < 5.0, "{mean}");
}

/// A rod that swings in a round basin of hardly any friction carries a mass of fluid with
/// it that is known: `rho pi a² (b² + a²) / (b² - a²)`. Nothing can leave, and the rod
/// crosses cells.
#[test]
fn a_rod_swings_in_a_closed_basin() {
    let (a, b, thick) = (0.01, 0.025, 0.002);
    let size = 0.05 / 60.0;
    let rod = |x: f64, radius, face| Rod {
        through: DVec3::new(x, 0.0, 0.0),
        along: DVec3::Z,
        radius,
        face,
    };
    let both = |x: f64| {
        Joined(vec![
            Box::new(rod(x, a, 1)) as Box<dyn Walls>,
            Box::new(Bore(rod(0.0, b, 0))),
        ])
    };
    let room = flat_room([-0.026, -0.026, 0.0], [0.026, 0.026, thick]);
    let fine = Fineness {
        size: DVec3::new(size, size, thick),
        keep: [false, false, true],
        ..Fineness::even(size)
    };
    let (far, period, steps) = (0.0012, 1.0, 120);
    let step = period / 80.0;
    let turns = 2.0 * PI / period;
    let at = |t: f64| far * (turns * t).cos();
    let mut flow = MovingFlow::new(
        cells(&both(at(0.0)), &room, &fine),
        Case::new(fluid(1e-4)),
        options(),
        step,
        None,
    )
    .unwrap();
    let mut before = vec![at(0.0)];
    // By cosine and sine over the last period.
    let mut found = [0.0; 2];
    let mut last = 0.0;
    let mut rough = 0.0f64;
    for n in 1..=steps {
        let t = n as f64 * step;
        let mesh = cells(&both(at(t)), &room, &fine);
        let v = rate(&flow, at(t), &before);
        let moves = |p: Place, _: DVec3| match p {
            Place::Wall(1) => DVec3::X * v,
            _ => DVec3::ZERO,
        };
        let f = attempt(&mut flow, &mesh, &moves, Sweeps::AsCells).unwrap();
        flow.accept();
        before.insert(0, at(t));
        let push = f.force(|p| p == Place::Wall(1), DVec3::ZERO).total().x / thick;
        if n > steps - 80 {
            found[0] += push * (turns * t).cos() / 40.0;
            found[1] += push * (turns * t).sin() / 40.0;
            rough = rough.max((push - last).abs());
        }
        last = push;
    }
    let carried = 1000.0 * PI * a * a * (b * b + a * a) / (b * b - a * a);
    let wanted = carried * far * turns * turns;
    println!(
        "in step {found:?} of {wanted}, jumps {rough}; {:?}",
        flow.volumes()
    );
    // The thin layer that friction drags along makes it a little heavier.
    let ratio = found[0] / wanted;
    assert!((0.98..1.08).contains(&ratio), "{ratio}");
    assert!(found[1].abs() < 0.1 * wanted, "{found:?}");
    // From step to step a cosine changes by 2 pi / 80 of its size: cells that open and
    // close add little to it.
    assert!(rough < 0.2 * wanted, "{rough} {wanted}");
    assert!(flow.volumes().part_lost() < 1e-3);
}

/// A slide that closes a channel, waits and opens it again. What it sweeps goes out at
/// both ends, nothing passes while it is closed, and no fluid is lost.
#[test]
fn a_slide_closes_and_opens() {
    let slide = Block {
        low: DVec3::new(0.045, 0.0, -1.0),
        high: DVec3::new(0.055, 0.04, 1.0),
        face: 0,
    };
    let room = flat_room([0.0; 3], [LONG, HIGH, 0.002]);
    let fine = Fineness {
        size: DVec3::new(0.002, 0.002, 0.002),
        keep: [false, false, true],
        ..Fineness::even(0.002)
    };
    let (steps, step) = (60, 0.01);
    let lift = |t: f64| 0.02 * (2.0 * (t / 0.6 - 0.5).abs() * 1.25 - 0.25).clamp(0.0, 1.0);
    let posed = |t: f64| Posed {
        walls: &slide,
        pose: Pose {
            shift: DVec3::Y * (lift(t) - 1e-4),
            ..Pose::DRAWN
        },
    };
    let entering = Entering::default();
    let case = Case::new(fluid(0.01))
        .with(Place::Side(0), Condition::Pressure(50.0, entering))
        .with(OPEN, Condition::Pressure(0.0, entering))
        .with(Place::Side(2), Condition::Wall(Default::default()))
        .with(Place::Side(3), Condition::Wall(Default::default()));
    let framed = |t| {
        let own = posed(t);
        let (low, high) = own.bounds();
        cells(
            &Framed {
                walls: &own,
                low,
                high,
            },
            &room,
            &fine,
        )
    };
    let mut flow = MovingFlow::new(framed(0.0), case, options(), step, None).unwrap();
    let mut before = vec![lift(0.0)];
    let mut passes = Vec::new();
    for n in 1..=steps {
        let t = n as f64 * step;
        let mesh = framed(t);
        let v = rate(&flow, lift(t), &before);
        let f = attempt(
            &mut flow,
            &mesh,
            &|p, _| match p {
                Place::Wall(_) => DVec3::Y * v,
                _ => DVec3::ZERO,
            },
            Sweeps::AsCells,
        )
        .unwrap_or_else(|e| panic!("{t}: {e}"));
        flow.accept();
        before.insert(0, lift(t));
        assert!(f.mass_error.abs() < 1e-4, "{t}: {}", f.mass_error);
        passes.push(-f.opening(OPEN).unwrap().volume_flow);
    }
    let v = flow.volumes();
    println!("{passes:?}\n{v:?}");
    let closed = passes[steps / 2 - 1].abs();
    let open = passes.iter().fold(0.0f64, |a, p| a.max(*p));
    assert!(closed < 1e-6 * open, "{closed} {open}");
    assert!(v.part_lost() < 0.02, "{v:?}");
}

/// Without a way out nothing can be pressed together, and it is said where.
#[test]
fn a_piston_in_a_closed_room_is_refused() {
    let (room, fine) = channel();
    let first = cells(&piston(0.0213), &room, &fine);
    let case = Case::new(fluid(1e-3));
    let mut flow = MovingFlow::new(first, case, options(), 0.01, None).unwrap();
    let mesh = cells(&piston(0.0233), &room, &fine);
    let r = attempt(&mut flow, &mesh, &|_, _| DVec3::X * 0.2, Sweeps::AsCells);
    assert!(
        matches!(r, Err(FlowError::NoWayOut { .. })),
        "{:?}",
        r.err()
    );
}

/// A round bar along z that ends at `top`.
pub(super) struct Plunger {
    pub radius: f64,
    pub top: f64,
}

impl Walls for Plunger {
    fn nearest(&self, p: DVec3) -> Nearest {
        let out = DVec3::new(p.x, p.y, 0.0).normalize_or(DVec3::X);
        let (aside, above) = (p.x.hypot(p.y) - self.radius, p.z - self.top);
        let side = out * self.radius;
        let (distance, point) = match (aside > 0.0, above > 0.0) {
            (true, true) => (aside.hypot(above), side + DVec3::Z * self.top),
            (false, true) => (above, DVec3::new(p.x, p.y, self.top)),
            (false, false) if above > aside => (above, DVec3::new(p.x, p.y, self.top)),
            _ => (aside, side + DVec3::Z * p.z),
        };
        Nearest {
            distance,
            point,
            face: 1,
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let r = DVec3::new(self.radius, self.radius, 0.0);
        (-r - DVec3::Z, r + DVec3::Z * self.top)
    }
}

/// In the corner between a round piston and its bore the cells are cut to slivers, wherever
/// the piston stands. What the piston sweeps there would run away in so little room.
#[test]
fn a_round_piston_in_its_bore_leaves_no_slivers() {
    let (radius, size) = (0.005, 0.00125);
    let bore = Rod {
        through: DVec3::ZERO,
        along: DVec3::Z,
        radius,
        face: 0,
    };
    let room = flat_room([-0.006, -0.006, 0.0], [0.006, 0.006, 0.03]);
    let fine = Fineness {
        at_walls: 1,
        ..Fineness::even(size)
    };
    for n in 0..30 {
        let top = 0.02 - 0.015 * f64::from(n) / 29.0;
        let walls = Joined(vec![
            Box::new(Bore(bore)),
            Box::new(Plunger { radius, top }),
        ]);
        let mesh = cells(&walls, &room, &fine);
        let least = (mesh.volume[..mesh.fluid].iter()).fold(f64::INFINITY, |a, v| a.min(*v));
        // The lines divide the box evenly, so cells are nearly as large as asked for.
        let cell = (0.5 * size).powi(3);
        assert!(least > 0.2 * cell, "{top}: {least:e} of {cell:e}");
        let whole = PI * radius * radius * (0.03 - top);
        assert!((volume(&mesh) / whole - 1.0).abs() < 0.03, "{top}");
    }
}
