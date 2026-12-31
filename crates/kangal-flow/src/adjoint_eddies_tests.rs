// SPDX-License-Identifier: AGPL-3.0-or-later
//! The adjoint of turbulent flows: its equations against small steps of every unknown and of the
//! cells, and its answers against flows whose walls have really moved.

use super::back::Each;
use super::moved_tests::{along, exact, long_box, Bent, Plates};
use super::settled::Settled;
use super::tests::{mixed_room, quiet, weights, Mixed, FLUID};
use super::{Goal, Movable};
use crate::scheme::Cells;
use crate::solve::{hold, pressed, Edges, Medium, Meets, Reach, Slopes, State, ZoneShares};
use crate::turbulence::{Around, Begin, Model};
use crate::{
    build, solve, Axis, Case, Condition, Corrections, Entering, Fineness, Fluid, Heat, Mesh,
    Motion, Options, Place, Room, Rule, Shape, Tuning, Turbulence, Wall, WallHeat, Zone,
};
use glam::DVec3;

/// The room of the laminar tests without its turning zone, thin enough for eddies, and values
/// for all that is unknown; those of `k` and `omega` stand in `stirs`.
fn stirred_room(kind: Turbulence) -> (Mesh, Case, Each) {
    let (mesh, mut case, mut at) = mixed_room();
    case.zones.pop();
    case.fluid.viscosity = 1e-4;
    case.turbulence = kind;
    let mut r = Mixed(11);
    at.stirs = [(0.03, 0.02), (6.0, 5.0)]
        .map(|(mean, more)| (0..mesh.fluid).map(|_| mean + more * r.next()).collect());
    (mesh, case, at)
}

/// The right half of the room, and with it the part of the ball there, turns.
fn turn(case: &mut Case) {
    let axis = Axis {
        through: DVec3::new(0.1, 0.0, -0.1),
        rate: DVec3::new(0.0, 0.3, 0.8),
    };
    case.zones.push(Zone {
        shape: Shape::Box {
            low: DVec3::new(0.13, -0.5, -0.5),
            high: DVec3::splat(0.5),
        },
        rule: Rule::Turning(axis),
    });
    let wall = Wall {
        motion: Motion::Turning(axis),
        ..Wall::default()
    };
    (case.conditions).push((Place::Wall(7), Condition::Wall(wall)));
}

struct Found {
    left: Each,
    value: f64,
}

/// The balances and the result for any values, written down once more. `ease`: how easily each
/// cell moves, which is held; `look`: gets the flow itself.
fn balances(
    (mesh, case, at): (&Mesh, &Case, &Each),
    ease: Option<&[f64]>,
    goal: &Goal,
    look: &mut dyn FnMut(&Settled, &super::goal::Aim),
) -> Found {
    let cells = Cells::fluid(mesh);
    let edges = Edges::new(mesh, &cells, case).unwrap();
    let zones = ZoneShares::new(&cells, &case.zones);
    let slopes = Slopes::new(&cells, &edges);
    let (density, own) = (case.fluid.density, case.fluid.viscosity);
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
    let rises = pressed(&cells, &edges, &s.p, &slope, Reach::TURBULENT);
    hold(&mut slope, &rises);
    for (i, c, _) in cells.outer() {
        if !edges.meets[i].is_free() {
            s.p_at[i] = s.p[c] + slope[c].dot(cells.bounds[i].offset);
        }
    }

    // The friction velocity at the walls, as a round finds it.
    let walls: Vec<Option<DVec3>> = (edges.meets.iter())
        .map(|m| match m {
            Meets::Wall(v) => Some(*v),
            _ => None,
        })
        .collect();
    let rough: Vec<Option<f64>> = walls.iter().map(|w| w.map(|_| 0.0)).collect();
    let nu = vec![own / density; cells.count()];
    let mut model = Model::new(
        &cells,
        (case.turbulence, Corrections::default()),
        &rough,
        (&medium.density, &nu),
        Begin::Known(at.stirs.clone()),
    );
    let around = Around {
        cells: &cells,
        turn: &[],
        u: &s.u,
        density: &medium.density,
        viscosity: &medium.viscosity,
        flux: &s.flux,
        flux_out: &s.flux_out,
        walls: &walls,
        brings: &[Vec::new(), Vec::new()],
        relax: 1.0,
        time: None,
        frames: zones.frames(),
        seen: &[],
        lifts: &[],
    };
    model.at_walls(&around, &mut vec![0.0; walls.len()]);
    let at_walls: Vec<bool> = walls.iter().map(|w| w.is_some()).collect();
    let stirs = model.followed(&cells, &at_walls);

    let parts = (&cells, &edges, &zones, &slopes);
    let mut of = Settled::new(parts, case.fluid, Some(0.0), s, case.drive, rises, stirs);
    of.goes = super::turning::goes(case, &cells);
    if let Some(ease) = ease {
        of.ease = ease.to_vec();
    }
    let force = |c: usize, way: DVec3| of.force.get(c).map_or(0.0, |f| f.dot(way));
    let mut out = Each::stirred(cells.count(), cells.bounds.len());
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
        let added = |c: usize| of.eddies.as_ref().unwrap().added(c);
        let viscosity = own + shape.mean(added(a), added(b));
        let near = of.turn[a] * shape.shift_from - of.turn[b] * shape.shift_to;
        let slides = (of.state.u[a] - of.state.u[b] + near) * (shape.size / shape.apart);
        let mean = of.turn[a] * (1.0 - shape.second) + of.turn[b] * shape.second;
        let pull = (slides - mean.transpose() * cells.faces[i].area) * viscosity;
        let [first, second] = of.carried(i).1;
        out.u[a] += pull + (first.value - of.state.u[a]) * first.seen;
        out.u[b] -= pull + (second.value - of.state.u[b]) * second.seen;
    }
    let mut shear = vec![DVec3::ZERO; cells.bounds.len()];
    for (i, c, shape) in cells.outer() {
        let b = &cells.bounds[i];
        let u = of.state.u[c];
        out.u[c] += (u - of.state.u_at[i]) * of.enters(i);
        out.p[c] += of.state.flux_out[i];
        let pull = of.past(i, c, shape) * (of.viscosity_at[i] / shape.apart);
        out.u[c] += pull * shape.size;
        if of.edges.meets[i].is_wall() {
            shear[i] = pull;
        }
        if of.edges.meets[i].is_free() {
            let along = of.push[c].dot(b.offset) + force(c, b.offset);
            let jump = of.state.p_at[i] - of.state.p[c] - along;
            let tie = of.ease[c] * shape.size / shape.apart;
            out.q[i] = at.q[i] - density * (u.dot(b.area) - tie * jump);
        }
    }
    for (c, push) in of.push.iter().enumerate() {
        out.u[c] += *push * cells.volume[c];
    }
    out.stirs = of.eddies.as_ref().unwrap().left(&of);
    let aim = goal.aim(&of, &shear, None).unwrap();
    look(&of, &aim);
    Found {
        value: aim.value,
        left: out,
    }
}

fn goals() -> [Goal; 6] {
    let ball = || vec![Place::Wall(7)];
    [
        Goal::PressureLoss {
            from: vec![Place::Side(0), Place::Side(2)],
            to: vec![Place::Side(1)],
        },
        Goal::Force {
            walls: ball(),
            along: DVec3::new(0.6, 0.0, 0.8),
        },
        Goal::Moment {
            walls: ball(),
            through: DVec3::new(0.3, -0.2, 0.1),
            axis: DVec3::new(0.0, 0.6, 0.8),
        },
        Goal::Swirl(vec![Place::Side(1)]),
        Goal::MeanSpeed(DVec3::X),
        Goal::Unevenness(vec![Place::Side(1)]),
    ]
}

/// Weights without order for all balances.
fn all_weights(mesh: &Mesh, case: &Case, r: &mut Mixed) -> Each {
    let mut out = weights(mesh, case, r);
    out.stirs = [0, 1].map(|_| (0..mesh.fluid).map(|_| r.next()).collect());
    out
}

/// The transposed equations against small steps of velocity, pressure, flow, `k` and `omega`,
/// those by parts of the value.
#[test]
fn going_backwards_agrees_with_small_steps_of_the_eddies() {
    let mut wrong = 0;
    let kinds = [Turbulence::Sst, Turbulence::Tunable(Tuning::USUAL)];
    for (kind, turns) in [(kinds[0], false), (kinds[1], false), (kinds[0], true)] {
        let (mesh, mut case, at) = stirred_room(kind);
        if turns {
            turn(&mut case);
        }
        let mut r = Mixed(3);
        for goal in goals() {
            let by = all_weights(&mesh, &case, &mut r);
            let mut told = None;
            balances((&mesh, &case, &at), None, &goal, &mut |of, aim| {
                told = Some((of.back(&by, Some(&aim.seeds)).0, of.ease.clone()));
            });
            let (back, ease) = told.unwrap();
            for unknown in 0..5 {
                let mut way = all_weights(&mesh, &case, &mut r);
                if unknown != 0 {
                    way.u.fill(DVec3::ZERO);
                }
                if unknown != 1 {
                    way.p.fill(0.0);
                }
                if unknown != 2 {
                    way.q.fill(0.0);
                }
                for which in 0..2 {
                    if unknown != 3 + which {
                        way.stirs[which].fill(0.0);
                    }
                }
                let near = |e: f64| {
                    let mut to = at.clone();
                    let mut step = way.clone();
                    for (step, own) in step.stirs.iter_mut().zip(&at.stirs) {
                        step.iter_mut().zip(own).for_each(|(s, v)| *s *= v);
                    }
                    to.add(e, &step);
                    let room = (&mesh, &case, &to);
                    let f = balances(room, Some(&ease), &goal, &mut |_, _| {});
                    f.left.dot(&by, [1.0; 3]) + f.value
                };
                let e = 1e-7;
                let steps = (near(e) - near(-e)) / (2.0 * e);
                let own = back.dot(&way, [1.0; 3]);
                println!("{kind:?} {turns} {goal:?} {unknown}: {own} {steps}");
                wrong += usize::from((own - steps).abs() > 1e-4 * steps.abs().max(1.0));
            }
        }
    }
    assert_eq!(wrong, 0);
}

/// How the weighted balances change with the shape of the cells and with their places, from
/// which the distance to the wall follows, against small steps.
#[test]
fn going_backwards_agrees_with_small_steps_of_stirred_cells() {
    let (mesh, mut still, at) = stirred_room(Turbulence::Sst);
    // How much of a cell lies in a filter is held.
    still.zones.clear();
    let mut turning = still.clone();
    turn(&mut turning);
    let mut r = Mixed(5);
    let mut wrong = 0;
    for (goal, case) in goals().iter().flat_map(|g| [(g, &still), (g, &turning)]) {
        let by = all_weights(&mesh, case, &mut r);
        let volume: Vec<bool> = (mesh.bounds.iter())
            .map(|b| b.place == Place::Side(0))
            .collect();
        let mut told = None;
        balances((&mesh, case, &at), None, goal, &mut |of, aim| {
            let (_, mid) = of.back(&by, Some(&aim.seeds));
            let mut shape = of.by_shape(&by, &aim.seeds, &aim.given, &mid, &volume);
            of.swept_ways(&by, None, &mut shape);
            for (i, by) in aim.by_area.iter().enumerate() {
                shape.bounds[i][0] += *by;
                shape.places[i] += aim.by_place[i];
            }
            for (own, by) in shape.volume.iter_mut().zip(&aim.by_volume) {
                *own += *by;
            }
            told = Some((shape, of.ease.clone()));
        });
        let (shape, ease) = told.unwrap();
        // Volumes; area, start and end of the faces; area and offset of the pieces; centres.
        for kind in 0..7 {
            let ways: Vec<DVec3> = (0..mesh.faces.len() + mesh.bounds.len() + mesh.fluid)
                .map(|_| r.way() * 0.2)
                .collect();
            let way_of = |i: usize| match kind {
                0 => DVec3::X * (ways[i].x * 0.01),
                1 => ways[i] * 0.1,
                // The sides are flat: a piece of them only grows.
                4 if !matches!(mesh.bounds[i].place, Place::Wall(_)) => {
                    (ways[i] * 0.1).project_onto(mesh.bounds[i].area)
                }
                4 => ways[i] * 0.1,
                _ => ways[i],
            };
            let moved = |e: f64| {
                let mut m = mesh.clone();
                match kind {
                    0 => (m.volume.iter_mut().enumerate())
                        .take(mesh.fluid)
                        .for_each(|(i, v)| *v += e * way_of(i).x),
                    1..=3 => {
                        for (i, f) in m.faces.iter_mut().enumerate() {
                            let to = [&mut f.area, &mut f.start, &mut f.end];
                            *to.into_iter().nth(kind - 1).unwrap() += way_of(i) * e;
                        }
                    }
                    4 => {
                        (m.bounds.iter_mut().enumerate()).for_each(|(i, b)| b.area += way_of(i) * e)
                    }
                    5 => (m.bounds.iter_mut().enumerate())
                        .for_each(|(i, b)| b.offset += way_of(i) * e),
                    _ => (m.centre.iter_mut().enumerate())
                        .take(mesh.fluid)
                        .for_each(|(i, c)| *c += way_of(i) * e),
                }
                let f = balances((&m, case, &at), Some(&ease), goal, &mut |_, _| {});
                f.left.dot(&by, [1.0; 3]) + f.value
            };
            let own: f64 = match kind {
                0 => (0..mesh.fluid).map(|i| way_of(i).x * shape.volume[i]).sum(),
                1..=3 => (0..mesh.faces.len())
                    .map(|i| way_of(i).dot(shape.faces[i][kind - 1]))
                    .sum(),
                4 => (0..mesh.bounds.len())
                    .map(|i| way_of(i).dot(shape.bounds[i][0]))
                    .sum(),
                5 => (0..mesh.bounds.len())
                    .map(|i| way_of(i).dot(shape.bounds[i][1] + shape.places[i]))
                    .sum(),
                _ => {
                    let cells = (0..mesh.fluid).map(|i| way_of(i).dot(shape.centre[i]));
                    // A piece stands where its cell and its offset put it.
                    let pieces = mesh.bounds.iter().zip(&shape.places);
                    let pieces = pieces.map(|(b, by)| way_of(b.cell as usize).dot(*by));
                    cells.chain(pieces).sum()
                }
            };
            let e = 1e-7;
            let steps = (moved(e) - moved(-e)) / (2.0 * e);
            println!("{goal:?} {kind}: {own} {steps}");
            wrong += usize::from((own - steps).abs() > 2e-4 * steps.abs().max(1.0));
        }
    }
    assert_eq!(wrong, 0);
}

fn thin(viscosity: f64) -> Fluid {
    Fluid {
        density: 1.0,
        viscosity,
        ..FLUID
    }
}

/// Between plates driven by a force, where the flow is free. By the units alone the flow
/// `q` changes with the gap `d` three times as strongly as with the push `G`, both as parts,
/// whatever the viscosity; with eddies that are held the first is 3, the second 1, and a
/// flow through a rough or a turbulent layer comes to about 1.7 and 0.56 (a line of cells
/// computed apart from this program: 1.7033 and 0.56777).
#[test]
fn a_driven_turbulent_flow_follows_its_gap() {
    let room = Room::Box {
        low: DVec3::new(0.0, -0.1, 0.0),
        high: DVec3::new(0.2, 2.1, 0.2),
        openings: Vec::new(),
        repeats: [true, false, true],
    };
    let fine = Fineness {
        size: DVec3::new(0.2, 0.05, 0.2),
        ..Fineness::even(0.05)
    };
    let mut case = Case::new(thin(2e-4));
    case.turbulence = Turbulence::Sst;
    let goal = Goal::MeanSpeed(DVec3::X);
    let (low, high) = (0.03, 1.98);
    let gap = high - low;
    let run = |high: f64, push: f64| {
        let walls = Plates { low, high };
        let m = Movable::build(&walls, &room, &fine, &|| false).unwrap();
        let mut case = case.clone();
        case.drive = DVec3::X * push;
        let c = quiet(|w| m.change(&walls, &case, &exact(), &goal, w)).unwrap();
        let wider = -along(&m, &c.by_piece, |p| f64::from(u8::from(p.y > 1.0)));
        (c.value, wider)
    };
    let (speed, wider) = run(high, 1.0);
    // Of the flow, which is the speed times the gap.
    let told = 1.0 + wider * gap / speed;
    let h = 1e-3;
    let seen = (run(high + h, 1.0).0 - run(high - h, 1.0).0) / (2.0 * h);
    println!("speed {speed}: with the gap {wider} {seen}");
    assert!((wider / seen - 1.0).abs() < 5e-3, "{wider} {seen}");
    let pushed = (run(high, 1.01).0 / run(high, 0.99).0).ln() / (1.01f64 / 0.99).ln();
    println!("flow with gap {told}, with push {pushed}");
    assert!(
        (told / (3.0 * pushed) - 1.0).abs() < 0.05,
        "{told} {pushed}"
    );
    assert!((1.5..2.0).contains(&told), "{told}");
}

/// Between two pressures, with a rough wall: how much passes, and how the walls are moved.
#[test]
fn a_turbulent_flow_between_pressures_follows_its_gap() {
    let room = long_box(DVec3::new(0.0, -0.1, 0.0), DVec3::new(4.0, 1.1, 0.2));
    let fine = Fineness {
        size: DVec3::new(0.4, 0.05, 0.2),
        ..Fineness::even(0.05)
    };
    let grains = Wall {
        roughness: 0.005,
        ..Wall::default()
    };
    let into = Entering::default();
    let mut case = Case::new(thin(1e-4))
        // Out of still surroundings: at a static pressure alone the speed of what enters is
        // free, and with so little friction it grows for ever (KNOWN-FAULTS).
        .with(Place::Side(0), Condition::OpenAir(1.0, into))
        .with(Place::Side(1), Condition::Pressure(0.0, into))
        .with(Place::Wall(0), Condition::Wall(grains));
    case.turbulence = Turbulence::Sst;
    let goal = Goal::VolumeFlow(Place::Side(0));
    let run = |high: f64| {
        let walls = Plates { low: 0.03, high };
        let m = Movable::build(&walls, &room, &fine, &|| false).unwrap();
        let c = quiet(|w| m.change(&walls, &case, &exact(), &goal, w)).unwrap();
        let wider = -along(&m, &c.by_piece, |p| f64::from(u8::from(p.y > 0.5)));
        (c.value, wider)
    };
    let (value, wider) = run(0.96);
    let h = 5e-4;
    let seen = (run(0.96 + h).0 - run(0.96 - h).0) / (2.0 * h);
    println!("{value}: {wider} {seen}");
    assert!((wider / seen - 1.0).abs() < 0.01, "{wider} {seen}");
}

/// Heat between warm plates and a turbulent flow that two pressures drive: what it takes up,
/// how warm and how evenly warm it leaves, and how that follows the gap.
#[test]
#[ignore = "known fault: Adjoint tells changes of a flow too weak"]
fn the_heat_of_a_turbulent_flow_follows_the_gap() {
    let room = long_box(DVec3::new(0.0, -0.1, 0.0), DVec3::new(4.0, 1.1, 0.2));
    let fine = Fineness {
        size: DVec3::new(0.4, 0.05, 0.2),
        ..Fineness::even(0.05)
    };
    let warm = |heat| {
        Condition::Wall(Wall {
            heat,
            ..Wall::default()
        })
    };
    let into = Entering::default();
    let fluid = Fluid {
        conductivity: 2e-4,
        ..thin(1e-4)
    };
    let mut case = Case::new(fluid)
        // Out of still surroundings: at a static pressure alone the speed of what enters is
        // free, and with so little friction it grows for ever (KNOWN-FAULTS).
        .with(Place::Side(0), Condition::OpenAir(1.0, into))
        .with(Place::Side(1), Condition::Pressure(0.0, into))
        .with(Place::Wall(0), warm(WallHeat::Temperature(60.0)))
        .with(Place::Wall(1), warm(WallHeat::Flux(0.1)));
    case.turbulence = Turbulence::Sst;
    case.heat = Heat::Carried;
    let ends = || vec![Place::Side(1)];
    for goal in [
        Goal::WallHeat(vec![Place::Wall(0)]),
        Goal::Temperature(ends()),
        Goal::UnevenTemperature(ends()),
        Goal::HottestWall(vec![Place::Wall(1)]),
    ] {
        let run = |high: f64| {
            let walls = Plates { low: 0.03, high };
            let m = Movable::build(&walls, &room, &fine, &|| false).unwrap();
            let c = quiet(|w| m.change(&walls, &case, &exact(), &goal, w)).unwrap();
            let wider = -along(&m, &c.by_piece, |p| f64::from(u8::from(p.y > 0.5)));
            (c.value, wider)
        };
        let (value, wider) = run(0.96);
        let h = 5e-4;
        let seen = (run(0.96 + h).0 - run(0.96 - h).0) / (2.0 * h);
        println!("{goal:?} {value}: {wider} {seen}");
        assert!((wider / seen - 1.0).abs() < 0.02, "{goal:?} {wider} {seen}");
    }
}

/// A bore that turns by a quarter at a given flow: the loss against bends really wider.
#[test]
#[ignore = "known fault: Adjoint tells changes of a flow too weak"]
fn the_loss_of_a_turbulent_bend_changes_as_if_it_were_wider() {
    let room = Room::Box {
        low: DVec3::new(0.0, 0.0, -0.42),
        high: DVec3::new(1.5, 1.44, 0.4),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let (x, y) = (Place::Side(0), Place::Side(2));
    let into = Entering::default();
    let mut case = Case::new(thin(1e-5))
        .with(y, Condition::VolumeFlow(0.28, into))
        .with(x, Condition::Pressure(0.0, into));
    case.turbulence = Turbulence::Sst;
    let goal = Goal::PressureLoss {
        from: vec![y],
        to: vec![x],
    };
    let fine = Fineness::even(0.03);
    let own = Bent(0.3);
    // What a bend in a turbulent flow comes to rest at, and what is asked for of any.
    let calm = Options {
        tolerance: 1e-6,
        ..exact()
    };
    let m = Movable::build(&own, &room, &fine, &|| false).unwrap();
    let c = quiet(|w| m.change(&own, &case, &calm, &goal, w)).unwrap();
    let options = Options {
        tolerance: 1e-6,
        ..exact()
    };
    let loss = |r: f64| {
        let mesh = build(&Bent(r), &room, &fine, &|| false).unwrap().mesh;
        let f = quiet(|w| solve(&mesh, &case, &options, w)).unwrap();
        f.pressure_loss(y, x).unwrap()
    };
    let wider = -along(&m, &c.by_piece, |_| 1.0);
    for step in [0.01, 0.02] {
        let near = (loss(0.3 + step) - loss(0.3 - step)) / (2.0 * step);
        println!("wider by {step}: {wider} {near}, left {}", c.left);
        assert!((wider / near - 1.0).abs() < 0.05, "{wider} {near}");
    }
}
