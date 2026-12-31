// SPDX-License-Identifier: AGPL-3.0-or-later
use super::back::Each;
use super::goal::Aim;
use super::settled::Settled;
use super::Goal;
use crate::scheme::Cells;
use crate::solve::{hold, pressed, Edges, Medium, Meets, Reach, Slopes, State, ZoneShares};
use crate::walls::Ball;
use crate::{
    build, Axis, Case, Condition, Entering, Fineness, Fluid, Mesh, Motion, Place, Room, Rule,
    Shape, Velocity, Wall, Watch, Zone,
};
use glam::DVec3;

pub(super) const FLUID: Fluid = Fluid {
    density: 1.3,
    viscosity: 0.05,
    conductivity: 1.0,
    heat_capacity: 1.0,
    expansion: 0.0,
};

pub(super) fn quiet<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stopped: &|| false,
        round: &mut |_| {},
    })
}

/// Numbers without order, the same every time.
pub(super) struct Mixed(pub u64);

impl Mixed {
    pub(super) fn next(&mut self) -> f64 {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 40) as f64 / (1u64 << 23) as f64 - 1.0
    }

    pub(super) fn way(&mut self) -> DVec3 {
        DVec3::new(self.next(), self.next(), self.next())
    }
}

type Held<'a> = [&'a [f64]; 3];

/// The balances and the result for any velocities, pressures and flows, written down once
/// more in the order they are thought of. `held`: how easily each cell
/// moves and what parts of its gradients count.
fn balances(mesh: &Mesh, case: &Case, at: &Each, held: Option<Held>, goal: &Goal) -> Found {
    let cells = Cells::fluid(mesh);
    let edges = Edges::new(mesh, &cells, case).unwrap();
    let zones = ZoneShares::new(&cells, &case.zones);
    let slopes = Slopes::new(&cells, &edges);
    let density = case.fluid.density;
    let medium = Medium::even(&cells, &case.fluid);
    let mut s = State::at_rest(&cells, &edges, &medium);
    s.u.clone_from(&at.u);
    s.p.clone_from(&at.p);
    for (i, _, shape) in cells.outer() {
        if let Meets::Pressure(p) | Meets::Open(p) = edges.meets[i] {
            s.flux_out[i] = at.q[i];
            let into = (-at.q[i]).max(0.0) / (density * shape.size);
            let still = matches!(edges.meets[i], Meets::Open(_));
            s.p_at[i] = p - if still {
                0.5 * density * into * into
            } else {
                0.0
            };
        }
    }
    s.follow_velocity(&cells, &edges, &medium);
    let mut slope = slopes.pressure(&cells, &s.p, &s.p_at);
    let rises = match held {
        Some([_, _, rises]) => rises.to_vec(),
        None => pressed(&cells, &edges, &s.p, &slope, Reach::LAMINAR),
    };
    hold(&mut slope, &rises);
    for (i, c, _) in cells.outer() {
        if !edges.meets[i].is_free() {
            s.p_at[i] = s.p[c] + slope[c].dot(cells.bounds[i].offset);
        }
    }
    let parts = (&cells, &edges, &zones, &slopes);
    let mut of = Settled::new(
        parts,
        case.fluid,
        Some(1.0 / 3.0),
        s,
        case.drive,
        rises,
        None,
    );
    of.goes = super::turning::goes(case, &cells);
    if let Some([ease, counts, _]) = held {
        of.ease = ease.to_vec();
        of.counts = counts.to_vec();
    }
    let force = |c: usize, way: DVec3| of.force.get(c).map_or(0.0, |f| f.dot(way));
    let mut out = Each::none(cells.count(), cells.bounds.len());
    let mut flux = vec![0.0; cells.faces.len()];
    for (i, a, b, shape) in cells.inner() {
        let f = &cells.faces[i];
        let rise = force(a, f.start) - force(b, f.end);
        let along = shape.mean(of.push[a], of.push[b]).dot(f.step()) + rise;
        let more = of.state.p[b] - of.state.p[a] - along;
        flux[i] = density * (of.carried(i).0.dot(f.area) - of.tie(i) * more);
        out.p[a] += flux[i];
        out.p[b] -= flux[i];
    }
    of.state.flux = flux;
    for (i, a, b, shape) in cells.inner() {
        let rub = case.fluid.viscosity * shape.size / shape.apart;
        let near = of.turn[a] * shape.shift_from - of.turn[b] * shape.shift_to;
        let pull = (of.state.u[a] - of.state.u[b] + near) * rub;
        let [first, second] = of.carried(i).1;
        out.u[a] += pull + (first.value - of.state.u[a]) * first.seen;
        out.u[b] -= pull + (second.value - of.state.u[b]) * second.seen;
    }
    let mut shear = vec![DVec3::ZERO; cells.bounds.len()];
    for (i, c, shape) in cells.outer() {
        let b = &cells.bounds[i];
        let rub = case.fluid.viscosity * shape.size / shape.apart;
        let u = of.state.u[c];
        out.u[c] += (u - of.state.u_at[i]) * of.enters(i);
        out.p[c] += of.state.flux_out[i];
        match of.edges.meets[i] {
            Meets::Wall(v) => {
                let slip = crate::solve::friction::slip(shape, u, &of.turn[c], v, false);
                out.u[c] += slip * rub;
                shear[i] = slip * (case.fluid.viscosity / shape.apart);
            }
            Meets::Slip => out.u[c] += shape.unit * (2.0 * rub * u.dot(shape.unit)),
            Meets::Velocity(v) => out.u[c] += (u + of.turn[c] * shape.shift - v) * rub,
            Meets::Pressure(_) | Meets::Open(_) => {
                let along = of.push[c].dot(b.offset) + force(c, b.offset);
                let jump = of.state.p_at[i] - of.state.p[c] - along;
                let tie = of.ease[c] * shape.size / shape.apart;
                out.q[i] = at.q[i] - density * (u.dot(b.area) - tie * jump);
            }
        }
    }
    for (c, push) in of.push.iter().enumerate() {
        out.u[c] += *push * cells.volume[c];
    }
    let aim = goal.aim(&of, &shear, None).unwrap();
    Found {
        value: aim.value,
        left: out,
    }
}

struct Found {
    left: Each,
    value: f64,
}

/// A room with a ball in it, a filter and a part that is looked at from a turning frame:
/// what enters on the left is known, on the right the fluid comes and goes.
pub(super) fn mixed_room() -> (Mesh, Case, Each) {
    let ball = Ball {
        centre: DVec3::new(0.05, -0.03, 0.02),
        radius: 0.31,
        face: 7,
    };
    let room = Room::Box {
        low: DVec3::splat(-0.5),
        high: DVec3::splat(0.5),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let mesh = build(&ball, &room, &Fineness::even(0.2), &|| false)
        .unwrap()
        .mesh;
    let v = Velocity::Vector(DVec3::new(0.8, 0.1, 0.0));
    let mut case = Case::new(FLUID)
        .with(
            Place::Side(0),
            Condition::VolumeFlow(0.7, Entering::default()),
        )
        .with(Place::Side(1), Condition::OpenAir(0.3, Entering::default()))
        .with(Place::Side(2), Condition::Velocity(v, Entering::default()));
    case.drive = DVec3::new(0.1, 0.0, 0.2);
    case.zones = vec![
        Zone {
            shape: Shape::Box {
                low: DVec3::new(-0.5, -0.5, -0.5),
                high: DVec3::new(-0.2, 0.5, 0.5),
            },
            rule: Rule::Porous {
                viscous: DVec3::new(3.0, 5.0, 4.0),
                inertial: DVec3::new(1.0, 2.0, 0.5),
            },
        },
        Zone {
            shape: Shape::Box {
                low: DVec3::new(0.2, -0.5, -0.5),
                high: DVec3::splat(0.5),
            },
            rule: Rule::Turning(Axis {
                through: DVec3::ZERO,
                rate: DVec3::new(0.0, 0.3, 0.8),
            }),
        },
    ];
    let mut r = Mixed(7);
    let mut at = Each::none(mesh.fluid, mesh.bounds.len());
    for c in 0..mesh.fluid {
        at.u[c] = DVec3::X * 0.6 + r.way() * 0.4;
        at.p[c] = r.next();
    }
    for (b, q) in mesh.bounds.iter().zip(&mut at.q) {
        if b.place == Place::Side(1) {
            *q = r.next() * 0.02;
        }
    }
    (mesh, case, at)
}

fn goals() -> [Goal; 4] {
    [
        Goal::PressureLoss {
            from: vec![Place::Side(0), Place::Side(2)],
            to: vec![Place::Side(1)],
        },
        Goal::Force {
            walls: vec![Place::Wall(7)],
            along: DVec3::new(0.6, 0.0, 0.8),
        },
        Goal::VolumeFlow(Place::Side(1)),
        Goal::Unevenness(vec![Place::Side(1)]),
    ]
}

/// Weights without order.
pub(super) fn weights(mesh: &Mesh, case: &Case, r: &mut Mixed) -> Each {
    let mut out = Each::none(mesh.fluid, mesh.bounds.len());
    for c in 0..mesh.fluid {
        out.u[c] = r.way();
        out.p[c] = r.next();
    }
    for (b, q) in mesh.bounds.iter().zip(&mut out.q) {
        if matches!(case.condition(b.place), Some(Condition::OpenAir(..))) {
            *q = r.next();
        }
    }
    out
}

/// The weighted balances and the result together, and how they were gone through backwards.
fn sum(mesh: &Mesh, case: &Case, at: &Each, held: Held, by: &Each, goal: &Goal) -> f64 {
    let f = balances(mesh, case, at, Some(held), goal);
    f.left.dot(by, [1.0; 3]) + f.value
}

fn settled<T>(mesh: &Mesh, case: &Case, at: &Each, goal: &Goal, run: T)
where
    T: FnOnce(&Settled, &Aim),
{
    // As in `balances`; the flow through the faces follows from the rest.
    let cells = Cells::fluid(mesh);
    let edges = Edges::new(mesh, &cells, case).unwrap();
    let zones = ZoneShares::new(&cells, &case.zones);
    let slopes = Slopes::new(&cells, &edges);
    let density = case.fluid.density;
    let medium = Medium::even(&cells, &case.fluid);
    let mut s = State::at_rest(&cells, &edges, &medium);
    s.u.clone_from(&at.u);
    s.p.clone_from(&at.p);
    for (i, _, shape) in cells.outer() {
        if let Meets::Open(p) = edges.meets[i] {
            s.flux_out[i] = at.q[i];
            let into = (-at.q[i]).max(0.0) / (density * shape.size);
            s.p_at[i] = p - 0.5 * density * into * into;
        }
    }
    s.follow_velocity(&cells, &edges, &medium);
    let mut slope = slopes.pressure(&cells, &s.p, &s.p_at);
    let rises = pressed(&cells, &edges, &s.p, &slope, Reach::LAMINAR);
    hold(&mut slope, &rises);
    for (i, c, _) in cells.outer() {
        if !edges.meets[i].is_free() {
            s.p_at[i] = s.p[c] + slope[c].dot(cells.bounds[i].offset);
        }
    }
    let parts = (&cells, &edges, &zones, &slopes);
    let mut of = Settled::new(
        parts,
        case.fluid,
        Some(1.0 / 3.0),
        s,
        case.drive,
        rises,
        None,
    );
    of.goes = super::turning::goes(case, &cells);
    for (i, a, b, shape) in cells.inner() {
        let f = &cells.faces[i];
        let force = |c: usize, way: DVec3| of.force.get(c).map_or(0.0, |f| f.dot(way));
        let rise = force(a, f.start) - force(b, f.end);
        let along = shape.mean(of.push[a], of.push[b]).dot(f.step()) + rise;
        let more = of.state.p[b] - of.state.p[a] - along;
        of.state.flux[i] = density * (of.carried(i).0.dot(f.area) - of.tie(i) * more);
    }
    let shear: Vec<DVec3> = (cells.outer())
        .map(|(i, c, shape)| match edges.meets[i] {
            Meets::Wall(v) => {
                crate::solve::friction::slip(shape, at.u[c], &of.turn[c], v, false)
                    * (case.fluid.viscosity / shape.apart)
            }
            _ => DVec3::ZERO,
        })
        .collect();
    let aim = goal.aim(&of, &shear, None).unwrap();
    run(&of, &aim);
}

/// The transposed equations against small steps of every kind of unknown.
#[test]
fn going_backwards_agrees_with_small_steps_of_the_flow() {
    let (mesh, case, at) = mixed_room();
    let mut r = Mixed(3);
    for goal in goals() {
        let by = weights(&mesh, &case, &mut r);
        settled(&mesh, &case, &at, &goal, |of, aim| {
            let (back, _) = of.back(&by, Some(&aim.seeds));
            let held = [&of.ease[..], &of.counts, &of.rises];
            for kind in 0..3 {
                let mut way = weights(&mesh, &case, &mut r);
                if kind != 0 {
                    way.u.fill(DVec3::ZERO);
                }
                if kind != 1 {
                    way.p.fill(0.0);
                }
                if kind != 2 {
                    way.q.fill(0.0);
                }
                let near = |e: f64| {
                    let mut to = at.clone();
                    to.add(e, &way);
                    sum(&mesh, &case, &to, held, &by, &goal)
                };
                let e = 1e-7;
                let steps = (near(e) - near(-e)) / (2.0 * e);
                let own = back.dot(&way, [1.0; 3]);
                println!("{goal:?} {kind}: {own} {steps}");
                assert!((own - steps).abs() < 2e-5 * steps.abs().max(1.0), "{kind}");
            }
        });
    }
}

/// What a flow leaves over, against the balances as they are written down here.
#[test]
fn what_is_left_over_is_that_of_the_balances() {
    let (mesh, case, at) = mixed_room();
    let goal = Goal::VolumeFlow(Place::Side(1));
    let left = balances(&mesh, &case, &at, None, &goal).left;
    settled(&mesh, &case, &at, &goal, |of, _| {
        let rest = of.rest();
        for c in 0..mesh.fluid {
            assert!((rest.u[c] - left.u[c]).length() < 1e-9, "{c}");
            assert!((rest.p[c] - left.p[c]).abs() < 1e-9, "{c}");
        }
    });
}

/// How the weighted balances change with the shape of the cells, against small steps.
#[test]
fn going_backwards_agrees_with_small_steps_of_the_cells() {
    let (mesh, mut case, at) = mixed_room();
    let mut turning = case.clone();
    // The ball turns with the part of the room it reaches into.
    turning.zones.remove(0);
    let Rule::Turning(axis) = turning.zones[0].rule else {
        panic!("no turning zone");
    };
    let wall = Wall {
        motion: Motion::Turning(axis),
        ..Wall::default()
    };
    turning = turning.with(Place::Wall(7), Condition::Wall(wall));
    case.zones.pop();
    let mut plain = case.clone();
    plain.zones.clear();
    let cases = [&plain, &case, &turning];
    let mut r = Mixed(5);
    let mut wrong = 0;
    for (goal, case) in goals().iter().flat_map(|g| cases.map(|c| (g, c))) {
        let by = weights(&mesh, case, &mut r);
        settled(&mesh, case, &at, goal, |of, aim| {
            let (_, mid) = of.back(&by, Some(&aim.seeds));
            let volume: Vec<bool> = (mesh.bounds.iter())
                .map(|b| b.place == Place::Side(0))
                .collect();
            let mut shape = of.by_shape(&by, &aim.seeds, &aim.given, &mid, &volume);
            let pieces = shape.bounds.iter_mut().zip(&aim.by_area);
            pieces.for_each(|(by, own)| by[0] += *own);
            of.swept_ways(&by, None, &mut shape);
            // How much of a cell lies in a filter is held.
            let filter = (case.zones.iter()).any(|z| matches!(z.rule, Rule::Porous { .. }));
            for kind in usize::from(filter)..6 {
                let ways: Vec<DVec3> = (0..mesh.faces.len() + mesh.bounds.len() + mesh.fluid)
                    .map(|_| r.way() * 0.2)
                    .collect();
                let mut own = 0.0;
                let mut moved = |mesh: &mut Mesh, e: f64| {
                    own = 0.0;
                    match kind {
                        0 => {
                            for (i, v) in mesh.volume.iter_mut().enumerate() {
                                *v += e * ways[i].x * 0.01;
                                own += ways[i].x * 0.01 * shape.volume[i];
                            }
                        }
                        1..=3 => {
                            for (i, f) in mesh.faces.iter_mut().enumerate() {
                                let to = [&mut f.area, &mut f.start, &mut f.end];
                                let way = ways[i] * if kind == 1 { 0.1 } else { 1.0 };
                                *to.into_iter().nth(kind - 1).unwrap() += way * e;
                                own += way.dot(shape.faces[i][kind - 1]);
                            }
                        }
                        _ => {
                            for (i, b) in mesh.bounds.iter_mut().enumerate() {
                                let area = b.area;
                                let to = [&mut b.area, &mut b.offset];
                                let mut way = ways[i] * if kind == 4 { 0.1 } else { 1.0 };
                                if kind == 4 && !matches!(b.place, Place::Wall(_)) {
                                    // The sides are flat: a piece of them only grows.
                                    way = way.project_onto(area);
                                }
                                *to.into_iter().nth(kind - 4).unwrap() += way * e;
                                own += way.dot(shape.bounds[i][kind - 4]);
                                if kind == 5 {
                                    own += way.dot(shape.places[i]);
                                }
                            }
                        }
                    }
                };
                let e = 1e-7;
                let near = [e, -e].map(|e| {
                    let mut m = mesh.clone();
                    moved(&mut m, e);
                    sum(&m, case, &at, [&of.ease, &of.counts, &of.rises], &by, goal)
                });
                let steps = (near[0] - near[1]) / (2.0 * e);
                println!("{goal:?} {kind}: {own} {steps}");
                wrong += usize::from((own - steps).abs() > 1e-4 * steps.abs().max(1.0));
            }
        });
    }
    assert_eq!(wrong, 0);
}
