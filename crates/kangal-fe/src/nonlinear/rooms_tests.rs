// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rooms against closed forms: a thin ball pressed from outside, empty, full
//! of air and full of water, and a rubber ball that is blown up. The equations
//! with rooms beside them against the same written out.

use super::super::matrix::Equations;
use super::super::motion::{self, Motion};
use super::super::test_parts::*;
use super::super::{run_on, Ending, HistoryPoint, Law, Rubber, Stage, Study, Watch};
use super::*;
use crate::coupling::Model;
use crate::rooms::AIR;
use crate::Problem;
use kangal_field::generate::thin_ball;

const RADIUS: f64 = 100.0;
const THICK: f64 = 1.0;

/// The eighth of a thin ball with its middle at [`RADIUS`].
fn ball(cells: usize) -> Mesh {
    thin_ball(RADIUS, THICK, cells)
}

/// The eighth held in its planes of symmetry, under `push` from outside.
fn held(mesh: &Mesh, push: f64) -> Model {
    let mut own: Problem = empty();
    for (n, p) in mesh.nodes.iter().enumerate() {
        for k in (0..3).filter(|k| p[*k].abs() < 1e-6) {
            pin(&mut own, n as u32, k as u8);
        }
    }
    if push != 0.0 {
        pressure_on(&mut own, mesh, "out", push);
    }
    one(mesh.clone(), own)
}

fn room(mesh: &Mesh, filling: Filling, over: f64, outside: f64) -> Room {
    Room {
        name: "Room".into(),
        sides: vec![(0, mesh.side_sets["in"].clone())],
        set: 0,
        filling,
        over,
        outside,
        in_place: false,
        cut: true,
    }
}

/// `w = q / (2 E t / (R² (1 - nu)) + 3 g / R)`, `g = kap P` or the bulk modulus:
/// 0.01666667 mm empty, 0.01655081 with air at 0.1 MPa, 1.501502e-4 with
/// water, whose pressure rises by 0.00990991 MPa.
#[test]
fn a_thin_ball_gives_way_by_what_is_in_it() {
    let mesh = ball(6);
    let law = Law::Elastic {
        young: 2100.0,
        poisson: 0.3,
    };
    let push = 0.01;
    let model = held(&mesh, push);
    let after = |filling: Option<Filling>| {
        let mut study = Study::new(&model, vec![law.clone()]);
        study.large = true;
        study.rooms = (filling.map(|f| room(&mesh, f, 0.0, 0.1)))
            .into_iter()
            .collect();
        watch_node(&mut study, [RADIUS, 0.0, 0.0]);
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        let last = out.history.last().unwrap().clone();
        (-last.watched[0][0], last.rooms)
    };
    let (alone, none) = after(None);
    close(alone, 0.01666667, 0.03, "empty");
    assert!(none.is_empty());
    let (air, full) = after(Some(Filling::Gas { ratio: 1.4 }));
    // The walls are the same in both, so their error is too.
    close(air / alone, 0.01655081 / 0.01666667, 1e-3, "air");
    close(
        full[0].pressure - 0.1,
        0.42 * air / RADIUS,
        0.05,
        "the air in it",
    );
    let (water, full) = after(Some(Filling::Liquid { bulk: 2200.0 }));
    close(water, 1.501502e-4, 0.05, "water");
    close(full[0].pressure - 0.1, 0.00990991, 0.03, "the water in it");
}

/// The same ball let go under a little too much air swings about its rest with
/// `w² = (2 E t / (R² (1 - nu)) + 3 g / R) / (rho t)`.
#[test]
fn a_thin_ball_breathes_over_the_time() {
    let mesh = ball(4);
    let (young, density, outside) = (2100.0, 1e-9, 10.0);
    let law = Law::Elastic {
        young,
        poisson: 0.3,
    };
    let model = held(&mesh, 0.0);
    let mut study = Study::new(&model, vec![law]);
    study.large = true;
    study.stages.clear();
    study.loads = vec![super::super::LoadSet {
        bodies: vec![Vec::new()],
        ..Default::default()
    }];
    study.rooms = vec![room(&mesh, Filling::Gas { ratio: 1.4 }, 1e-3, outside)];
    let shell = 2.0 * young / (RADIUS * RADIUS * 0.7);
    let gas = 3.0 * 1.4 * outside / RADIUS;
    let half = std::f64::consts::PI / ((shell + gas) / density).sqrt();
    let mut motion = Motion::until(1.3 * half, vec![density]);
    motion.loads = vec![vec![[0.0, 1.0]]];
    motion.longest = Some(half / 60.0);
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    let out = motion::run(&study, &motion, &mut watch).unwrap();
    assert_eq!(out.outcome.ending, Ending::Complete);
    let volume = |p: &motion::MotionPoint| out.outcome.history[p.history].rooms[0].volume;
    let widest = (out.points.iter())
        .max_by(|a, b| volume(a).total_cmp(&volume(b)))
        .unwrap();
    close(widest.time, half, 0.04, "half a swing");
    // Twice as far as at rest.
    let still = 1e-3 / (shell + gas);
    let far = RADIUS * ((volume(widest) / volume(&out.points[0])).cbrt() - 1.0);
    close(far, 2.0 * still, 0.04, "the way");
    // A table that would suck the air out.
    motion.loads = vec![vec![[0.0, 0.0], [half, -1.1e4]]];
    let refused = motion::run(&study, &motion, &mut watch);
    assert!(matches!(refused, Err(NonlinearError::Room { .. })));
}

const MU: f64 = 1.0;

/// What a thin ball of rubber `W = mu/2 (I1 - 3)` stretched by `by` holds.
fn holds(by: f64) -> f64 {
    2.0 * MU * THICK / RADIUS * (1.0 / by - by.powi(-7))
}

fn rubber() -> Law {
    Law::Rubber {
        energy: Rubber::mooney(0.5 * MU, 0.0),
        bulk: 1000.0,
    }
}

fn grown(state: &HistoryPoint, first: &HistoryPoint) -> f64 {
    (state.rooms[0].volume / first.rooms[0].volume).cbrt()
}

/// Filled in place it stands under the pressure asked for; closed there it
/// keeps its gas when it is pressed from outside, also when it goes on from a
/// kept state.
#[test]
fn a_rubber_ball_keeps_what_it_was_filled_with() {
    let mesh = ball(4);
    let model = held(&mesh, 0.004);
    let mut study = Study::new(&model, vec![rubber()]);
    study.large = true;
    let pushes = std::mem::take(&mut study.loads).remove(0);
    let nothing = super::super::LoadSet {
        bodies: vec![Vec::new()],
        ..Default::default()
    };
    study.loads = vec![nothing, pushes];
    let gas = Filling::Gas { ratio: 1.4 };
    study.rooms = vec![Room {
        in_place: true,
        ..room(&mesh, gas, 0.0098, AIR)
    }];
    let stage = |name: &str, loads: [f64; 2]| Stage {
        loads: loads.to_vec(),
        pause: true,
        ..Stage::all(name, 2, 1.0)
    };
    study.stages = vec![stage("Fill", [1.0, 0.0]), stage("Press", [1.0, 1.0])];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let first = &out.history[0];
    let full = out.history.iter().rfind(|h| h.at.stage == 0).unwrap();
    let last = out.history.last().unwrap();
    close(full.rooms[0].pressure, AIR + 0.0098, 1e-12, "asked for");
    close(holds(grown(full, first)), 0.0098, 0.03, "the rubber");
    let amount = |h: &HistoryPoint| h.rooms[0].pressure * h.rooms[0].volume.powf(1.4);
    close(amount(last), amount(full), 1e-9, "the gas");
    assert!(last.rooms[0].volume < full.rooms[0].volume);
    let over = last.rooms[0].pressure - AIR - 0.004;
    close(holds(grown(last, first)), over, 0.04, "the rubber, pressed");

    // The first half alone, written down, read, and gone on from.
    let mut half = study.clone();
    half.stages.truncate(1);
    let kept = compute(&half).paused.expect("asked for");
    let kept = super::super::Paused::from_bytes(&kept.to_bytes()).unwrap();
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    let on = run_on(&study, Some(&kept), &mut watch).unwrap();
    let there = on.history.last().unwrap().rooms[0];
    close(there.pressure, last.rooms[0].pressure, 1e-9, "gone on");
}

/// Blown up by more than 1.38 a rubber ball gives way under any pressure that
/// stands, but not when so much liquid is put into it.
#[test]
fn a_liquid_leads_a_ball_beyond_its_highest_pressure() {
    const BY: f64 = 1.6;
    let mesh = ball(4);
    let model = held(&mesh, 0.0);
    let mut study = Study::new(&model, vec![rubber()]);
    study.large = true;
    // So soft that the pressure itself takes next to nothing of the volume.
    let liquid = Filling::Liquid { bulk: 10.0 };
    study.rooms = vec![room(&mesh, liquid, 10.0 * (BY.powi(3) - 1.0), AIR)];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let last = out.history.last().unwrap();
    close(grown(last, &out.history[0]), BY, 0.005, "its size");
    close(
        last.rooms[0].pressure - AIR,
        holds(BY),
        0.05,
        "its pressure",
    );
}

#[test]
fn what_is_no_room_is_refused() {
    let mesh = ball(2);
    let model = held(&mesh, 0.0);
    let gas = Filling::Gas { ratio: 1.4 };
    let refused = |change: &dyn Fn(&mut Study)| {
        let mut study = Study::new(&model, vec![rubber()]);
        study.large = true;
        study.rooms = vec![room(&mesh, gas, 0.01, AIR)];
        change(&mut study);
        let mut watch = Watch {
            progress: &mut |_| true,
            stopped: &|| false,
            memory: usize::MAX,
        };
        match run_on(&study, None, &mut watch) {
            Ok(_) => String::new(),
            Err(e) => e.to_string(),
        }
    };
    assert!(refused(&|s| s.rooms[0].cut = false).contains("open edge"));
    assert!(refused(&|s| s.rooms[0].over = -1.0).contains("falls below"));
    assert!(refused(&|s| s.large = false).contains("large"));
}

/// Three unknowns that all meet.
fn three() -> Equations {
    let unit = Csr {
        nrows: 3,
        ncols: 3,
        indptr: vec![0, 1, 2, 3],
        indices: vec![0, 1, 2],
        vals: vec![1.0; 3],
    };
    Equations::new(&unit, std::iter::once(vec![0, 1, 2]), usize::MAX).unwrap()
}

fn matrix(equations: &Equations, k: [[f64; 3]; 3]) -> Csr {
    let mut out = equations.zero();
    equations.add(&mut out, &[0, 1, 2], k.as_flattened());
    out
}

fn now(grows: [f64; 3], firm: f64) -> Now {
    Now {
        grows: grows.to_vec(),
        state: RoomState::default(),
        firm,
    }
}

/// `K x` with the rooms written into it.
fn whole(k: [[f64; 3]; 3], rooms: &[Now], x: &[f64]) -> [f64; 3] {
    std::array::from_fn(|i| {
        let own: f64 = (0..3).map(|j| k[i][j] * x[j]).sum();
        let more = rooms.iter().map(|r| r.firm * r.grows[i] * dot(&r.grows, x));
        own + more.sum::<f64>()
    })
}

#[test]
fn rooms_beside_the_equations_are_as_good_as_in_them() {
    let equations = three();
    let push = [1.0, -2.0, 3.0];
    let same = |got: [f64; 3]| {
        for (g, p) in got.iter().zip(push) {
            assert!((g - p).abs() < 1e-8, "{got:?}");
        }
    };
    let k = [[4.0, 1.0, 0.0], [1.0, 3.0, 1.0], [0.0, 1.0, 5.0]];
    // One of them hardly gives at all, as a liquid does.
    let rooms = [now([1.0, 2.0, -1.0], 1e5), now([0.0, 1.0, 1.0], 0.5)];
    let joined = Joined::new(&equations, &matrix(&equations, k), &rooms, &|| false).unwrap();
    same(whole(k, &rooms, &joined.solve(&push).unwrap()));

    // Held by the room alone.
    let k = [[1.0, 0.0, 0.0], [0.0, -0.5, 0.0], [0.0, 0.0, 2.0]];
    let own = matrix(&equations, k);
    assert!(equations.factor(&own, &|| false).is_err());
    let near = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let near = matrix(&equations, near);
    let firm = |by: f64| {
        let rooms = [now([0.0, 1.0, 0.0], by)];
        let mut out = Joined::new(&equations, &near, &rooms, &|| false).unwrap();
        (out.stand_for(own.clone()).unwrap(), out, rooms)
    };
    let (stands, joined, rooms) = firm(2.0);
    assert!(stands);
    same(whole(k, &rooms, &joined.solve(&push).unwrap()));
    assert!(!firm(0.2).0);
}
