// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillings with a closed form (docs/design/moulding.md, "Checks").

use glam::DVec3;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use kangal_mould::{
    air_ends, fill, meetings, Cavity, Filling, Melt, Process, Room, Shear, Thickness,
};
use std::f64::consts::PI;

const NEVER: &dyn Fn() -> bool = &|| false;

/// It never freezes: only the flow counts.
fn melt(exponent: f64, consistency: f64) -> Melt {
    Melt {
        shear: Shear::Power {
            exponent,
            consistency,
        },
        still: Thickness::Even(consistency),
        conductivity: 0.2,
        capacity: 2.0,
        freezes: 0.0,
    }
}

fn process(flow: f64) -> Process {
    Process {
        melt: 500.0,
        mould: 320.0,
        film: None,
        flow,
        most: 1e6,
        switch: 1.0,
        opens: DVec3::Z,
        pictures: 3,
    }
}

fn cut(mut mesh: Mesh, stays: impl Fn(DVec3) -> bool) -> Mesh {
    let nodes = mesh.nodes.clone();
    let block = &mut mesh.blocks[0];
    let kept = block.conn.chunks(4).filter(|c| {
        let sum: DVec3 = c.iter().map(|n| DVec3::from(nodes[*n as usize])).sum();
        stays(sum / 4.0)
    });
    block.conn = kept.flatten().copied().collect();
    mesh
}

fn run(c: &Cavity, m: &Melt, p: &Process, gates: &[u32]) -> Filling {
    fill(c, m, p, gates, &mut |_| {}, NEVER).unwrap()
}

fn on(c: &Mesh, is: impl Fn(DVec3) -> bool) -> Vec<u32> {
    let all = (0u32..).zip(&c.nodes);
    all.filter(|(_, p)| is(DVec3::from(**p)))
        .map(|(n, _)| n)
        .collect()
}

/// `dp/dx = 2 K / h ((2 (2n + 1) / n) U / h)^n`.
fn slope(n: f64, consistency: f64, speed: f64, thick: f64) -> f64 {
    2.0 * consistency / thick * (2.0 * (2.0 * n + 1.0) / n * speed / thick).powf(n)
}

/// The pressure at the gate when `x` mm are filled, between two moments.
fn pressure_at(f: &Filling, full: f64) -> f64 {
    let next = f.moments.iter().position(|m| m.full >= full).unwrap();
    let (a, b) = (f.moments[next - 1], f.moments[next]);
    a.pressure + (full - a.full) / (b.full - a.full) * (b.pressure - a.pressure)
}

#[test]
fn a_strip_fills_as_the_power_law_says() {
    let (long, wide, thick) = (100.0, 10.0, 2.0);
    let mesh = box_tet4(
        &linspace(0.0, long, 50),
        &linspace(0.0, wide, 4),
        &[0.0, thick],
    );
    let c = Cavity::new(&mesh).unwrap();
    let gates = on(&mesh, |p| p.x == 0.0);
    for n in [1.0, 0.5, 0.3] {
        let m = melt(n, 5e-3);
        let f = run(&c, &m, &process(1000.0), &gates);
        assert!(f.is_full() && (f.time() - 2.0).abs() < 1e-6, "{}", f.time());
        // The front passes each place in proportion to its way.
        for (p, t) in mesh.nodes.iter().zip(&f.arrival) {
            assert!((t - 2.0 * p[0] / long).abs() < 0.05, "{n} {p:?}: {t}");
        }
        let exact = 0.75 * long * slope(n, 5e-3, 1000.0 / (wide * thick), thick);
        let found = pressure_at(&f, 0.75);
        assert!((found / exact - 1.0).abs() < 0.03, "{n}: {found} {exact}");
    }
}

/// `p = 2 K / h ((2n + 1) Q / (n π h²))^n (R^(1-n) - r^(1-n)) / (1 - n)`.
#[test]
fn a_disc_fills_as_the_power_law_says() {
    let thick = 2.0;
    let side = linspace(-60.0, 60.0, 80);
    let mesh = box_tet4(&side, &side, &[0.0, thick]);
    let c = Cavity::new(&mesh).unwrap();
    let hole = 6.0;
    let gates = on(&mesh, |p| p.truncate().length() < hole + 0.1);
    let (n, k, flow) = (0.4, 5e-3, 20_000.0);
    let f = run(&c, &melt(n, k), &process(flow), &gates);
    // Up to the round front at 50 mm the corners play no part.
    let far: f64 = 50.0;
    let full = PI * far * far * thick / c.volume();
    let steep = 2.0 * k / thick * ((2.0 * n + 1.0) * flow / (n * PI * thick * thick)).powf(n);
    let exact = steep * (far.powf(1.0 - n) - hole.powf(1.0 - n)) / (1.0 - n);
    let found = pressure_at(&f, full);
    assert!((found / exact - 1.0).abs() < 0.04, "{found} {exact}");
    for (p, t) in mesh.nodes.iter().zip(&f.arrival) {
        let r = DVec3::from(*p).truncate().length();
        if (15.0..50.0).contains(&r) {
            let exact = PI * r * r * thick / flow;
            assert!((t / exact - 1.0).abs() < 0.12, "{r}: {t} {exact}");
        }
    }
}

/// 40 mm of 3 mm and 40 mm of 1.5 mm, one after the other.
#[test]
fn a_strip_of_two_thicknesses_adds_its_pressures() {
    let mesh = box_tet4(
        &linspace(0.0, 80.0, 80),
        &linspace(0.0, 10.0, 8),
        &[0.0, 1.5, 3.0],
    );
    let mesh = cut(mesh, |p| p.x < 40.0 || p.z < 1.5);
    let c = Cavity::new(&mesh).unwrap();
    let gates = on(&mesh, |p| p.x == 0.0);
    let (n, k, flow) = (0.5, 5e-3, 600.0);
    let f = run(&c, &melt(n, k), &process(flow), &gates);
    let part = |long: f64, thick: f64| long * slope(n, k, flow / (10.0 * thick), thick);
    let exact = part(40.0, 3.0) + part(30.0, 1.5);
    let full = (1200.0 + 450.0) / 1800.0;
    let found = pressure_at(&f, full);
    assert!((found / exact - 1.0).abs() < 0.05, "{found} {exact}");
}

/// What came in is what is full, at every moment, and the end is the volume
/// over the flow.
#[test]
fn no_melt_is_lost_or_won() {
    let side = linspace(0.0, 40.0, 24);
    let mesh = box_tet4(&side, &side, &[0.0, 1.0, 2.0]);
    let mesh = cut(mesh, |p| {
        (p.truncate() - glam::DVec2::new(22.0, 20.0)).length() > 7.0
    });
    let c = Cavity::new(&mesh).unwrap();
    let f = run(
        &c,
        &melt(0.3, 5e-3),
        &process(3000.0),
        &on(&mesh, |p| p.x == 0.0),
    );
    for m in &f.moments {
        assert!(
            (m.full * c.volume() / 3000.0 / m.at - 1.0).abs() < 1e-6,
            "{m:?}"
        );
    }
    assert!((f.time() - c.volume() / 3000.0).abs() < 1e-6);
}

/// Behind a hole two fronts meet along the middle, and the air of a plate
/// filled from all sides is caught.
#[test]
fn fronts_meet_behind_a_hole() {
    let mesh = box_tet4(
        &linspace(0.0, 60.0, 40),
        &linspace(0.0, 40.0, 27),
        &[0.0, 2.0],
    );
    let mesh = cut(mesh, |p| {
        (p.truncate() - glam::DVec2::new(20.0, 20.0)).length() > 7.0
    });
    let c = Cavity::new(&mesh).unwrap();
    let f = run(
        &c,
        &melt(0.4, 5e-3),
        &process(3000.0),
        &on(&mesh, |p| p.x == 0.0),
    );
    let met = meetings(&c, &f);
    // The line runs between two rows of nodes, so either may be the one that is
    // marked. Worked out apart (volumes of fluid on squares of 0.5 mm, the same
    // exponent) the fronts stand at 2.2, 1.7 and 1.3 rad to each other 28.5, 30
    // and 31.5 mm along, at 0.86 at 33 and at 0.35 at 36: a line is seen from
    // 0.785 on.
    let most = |from: f64, to: f64| {
        let own = mesh.nodes.iter().zip(&met);
        own.filter(|(p, _)| p[0] > from && p[0] < to && (p[1] - 20.0).abs() < 1.0)
            .fold(0.0, |most: f64, (_, a)| most.max(*a))
    };
    for x in [28.5, 30.0, 31.5] {
        let angle = most(x - 0.1, x + 0.1);
        assert!(angle > 0.0, "{x}: {angle}");
    }
    assert_eq!(most(35.9, 50.0), 0.0);
    // Nowhere else, but for the ends in the corners.
    let far = |p: DVec3| p.x < 55.0 && (p.y - 20.0).abs() > 8.0;
    let own = mesh.nodes.iter().zip(&met);
    let wrong: Vec<_> = own
        .filter(|(p, a)| **a > 0.0 && far(DVec3::from(**p)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    let ends = air_ends(&c, &f);
    assert!(ends.iter().all(|e| !e.shut_in), "{ends:?}");
    assert!(ends[0].at.x > 59.0);

    let round = on(&mesh, |p| {
        p.x == 0.0 || p.x == 60.0 || p.y == 0.0 || p.y == 40.0
    });
    let f = run(&c, &melt(0.4, 5e-3), &process(3000.0), &round);
    let ends = air_ends(&c, &f);
    assert!(
        ends[0].shut_in || ends.iter().any(|e| e.shut_in),
        "{ends:?}"
    );
}

/// Two gates at the ends of a strip meet in the middle, head on.
#[test]
fn two_gates_meet_in_the_middle() {
    let mesh = box_tet4(
        &linspace(0.0, 81.0, 54),
        &linspace(0.0, 10.0, 6),
        &[0.0, 2.0],
    );
    let c = Cavity::new(&mesh).unwrap();
    let f = run(
        &c,
        &melt(0.4, 5e-3),
        &process(1000.0),
        &on(&mesh, |p| p.x == 0.0 || p.x == 81.0),
    );
    for (p, a) in mesh.nodes.iter().zip(meetings(&c, &f)) {
        let off = (p[0] - 40.5).abs();
        if off < 0.1 {
            assert!(a > 2.5, "{p:?}: {a}");
        } else if off > 4.0 {
            assert_eq!(a, 0.0, "{p:?}");
        }
    }
}

/// A real melt in a cold mould: the thinner part of the plate freezes first,
/// and one that is too long for the pressure stays short.
#[test]
fn a_cold_mould_asks_more_and_can_stop_the_flow() {
    let polystyrene = Melt {
        shear: Shear::Cross {
            exponent: 0.261,
            limit: 0.0242,
        },
        still: Thickness::Wlf {
            viscosity: 1.94e7,
            reference: 363.15,
            by_pressure: 0.0,
            fall: 31.29,
            span: 51.57,
        },
        conductivity: 0.259,
        capacity: 2.08,
        freezes: 370.86,
    };
    let mesh = box_tet4(
        &linspace(0.0, 150.0, 60),
        &linspace(0.0, 10.0, 4),
        &[0.0, 1.0],
    );
    let c = Cavity::new(&mesh).unwrap();
    let gates = on(&mesh, |p| p.x == 0.0);
    let volume = c.volume();
    let asked = |seconds: f64, mould: f64, most: f64| {
        let p = Process {
            melt: 503.15,
            mould,
            most,
            switch: 0.98,
            ..process(volume / seconds)
        };
        run(&c, &polystyrene, &p, &gates)
    };
    let quick = asked(0.5, 323.15, 1e4);
    let warm = asked(0.5, 363.15, 1e4);
    assert!(quick.is_full() && quick.most_pressure() > warm.most_pressure());
    // Plates of this size take some hundred bar for each 100 mm and more.
    assert!(
        (20.0..200.0).contains(&quick.most_pressure()),
        "{}",
        quick.most_pressure()
    );
    let near = |f: &Filling, x: f64| {
        let n = mesh
            .nodes
            .iter()
            .position(|p| (p[0] - x).abs() < 0.1)
            .unwrap();
        (f.frozen[n], f.mean[n])
    };
    assert!(near(&quick, 50.0).0 > 0.05 && near(&quick, 50.0).1 < 503.0);
    // With 15 MPa it does not get to the end.
    let short = asked(0.5, 323.15, 15.0);
    assert!(short.ran_out && !short.is_full());
    assert!((0.1..0.9).contains(&short.full), "{}", short.full);
    assert!(short.arrival.iter().any(|t| t.is_infinite()));
    assert!(short.most_pressure() <= 15.0 + 1e-6);
}

/// A runner beside a strip, each with a mesh of its own: the pressure is the
/// sum of both, and no melt is lost between them.
#[test]
fn a_runner_adds_its_pressure() {
    let runner = box_tet4(
        &linspace(-40.0, 0.0, 20),
        &linspace(0.0, 10.0, 5),
        &[0.0, 3.0],
    );
    let strip = box_tet4(
        &linspace(0.0, 40.0, 18),
        &linspace(0.0, 10.0, 7),
        &[0.0, 1.5],
    );
    let of = |mesh, round| Room { mesh, round };
    let c = Cavity::joined(&[of(&runner, false), of(&strip, false)]).unwrap();
    assert_eq!(c.bodies[1].start, runner.nodes.len());
    let gates = on(&runner, |p| p.x == -40.0);
    let (n, k, flow) = (0.5, 5e-3, 600.0);
    let f = run(&c, &melt(n, k), &process(flow), &gates);
    assert!(f.is_full());
    let part = |long: f64, thick: f64| long * slope(n, k, flow / (10.0 * thick), thick);
    let exact = part(40.0, 3.0) + part(30.0, 1.5);
    let found = pressure_at(&f, (1200.0 + 450.0) / 1800.0);
    assert!((found / exact - 1.0).abs() < 0.06, "{found} {exact}");
}

/// A round channel against `8 Q η L / (π R⁴)` and the power law of a pipe.
#[test]
fn a_round_runner_takes_the_pressure_of_a_pipe() {
    // A square bar stands for the round one: its ball has the same diameter,
    // and the area is put right in the flow.
    let (d, long) = (4.0, 80.0);
    let mesh = box_tet4(
        &linspace(0.0, long, 40),
        &linspace(0.0, d, 3),
        &linspace(0.0, d, 3),
    );
    let c = Cavity::joined(&[Room {
        mesh: &mesh,
        round: true,
    }])
    .unwrap();
    let gates = on(&mesh, |p| p.x == 0.0);
    for n in [1.0, 0.3] {
        let speed = 100.0;
        let f = run(&c, &melt(n, 5e-3), &process(speed * d * d), &gates);
        // `dp/dx = 4 K / D ((2 (3n + 1) / n) U / D)^n`.
        let steep = 4.0 * 5e-3 / d * (2.0 * (3.0 * n + 1.0) / n * speed / d).powf(n);
        let found = pressure_at(&f, 0.75);
        let exact = 0.75 * long * steep;
        assert!((found / exact - 1.0).abs() < 0.12, "{n}: {found} {exact}");
    }
}
