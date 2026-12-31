// SPDX-License-Identifier: AGPL-3.0-or-later
//! Machines whose answers are known: the field of magnets in a smooth gap in
//! closed form, the torque on two ways, the whole against its part.

use kangal_electro::magnetic::BhCurve;
use kangal_machine::drawing::{Asked, Body, Machine, Magnetised, Stuff};
use kangal_machine::field::Field;
use kangal_machine::plane::polar;
use kangal_machine::running::{Axes, Bench};
use kangal_machine::slant::Slant;
use kangal_machine::{Filling, Law, Magnet, Outline, Plan, Region, P};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn never() -> bool {
    false
}

fn hard_iron() -> Filling {
    Filling {
        law: Law::Straight(1e6),
        ..Filling::empty()
    }
}

/// Magnets on a smooth rotor in a smooth stator, both of ideal iron: the
/// potential of the magnets' radial waves between two circles, solved for
/// each wave from its four conditions. For magnets round the whole pole.
fn smooth_gap(
    [rr, rm, rs]: [f64; 3],
    pairs: usize,
    remanence: f64,
    mu: f64,
    r: f64,
    angle: f64,
) -> f64 {
    // Scalar potential: in the air a r^k + b r^-k, in the magnet the same
    // with c, d and a part of its own; 0 on both irons.
    let mut out = 0.0;
    for n in (1..200).step_by(2) {
        let k = (n * pairs) as f64;
        // M(θ) = M cos kθ, of square poles.
        let sign = if n % 4 == 1 { 1.0 } else { -1.0 };
        let m = 4.0 * remanence / (PI * n as f64) * sign;
        // In the magnet: φ = c (r/rm)^k + d (r/rm)^-k + g r with
        // μ (φ'' + φ'/r - k² φ/r²) = m/r (div M of a radial wave m/r).
        let g = m / (mu * (1.0 - k * k));
        // Unknowns c, d and e with φ_air = e ((r/rs)^k - (r/rs)^-k).
        let q = rr / rm;
        let s = rm / rs;
        // On the rotor: c q^k + d q^-k = -g rr.
        // At rm: c + d + g rm = e (s^k - s^-k).
        // Flux at rm: -μ (k (c - d) / rm + g) + m = -e k (s^k + s^-k) / rm.
        let (qk, ql) = (q.powf(k), q.powf(-k));
        let (minus, plus) = (s.powf(k) - s.powf(-k), s.powf(k) + s.powf(-k));
        // d from the first, then two equations for c and e.
        // c (1 - qk/ql) - e minus = g rr / ql - g rm
        let (a11, a12, b1) = (1.0 - qk / ql, -minus, g * rr / ql - g * rm);
        let (a21, a22) = (-mu * k * (1.0 + qk / ql), k * plus);
        let b2 = mu * g * rm - m * rm + mu * k * g * rr / ql;
        let det = a11 * a22 - a12 * a21;
        let e = (a11 * b2 - a21 * b1) / det;
        let x = r / rs;
        let slope = e * k / r * (x.powf(k) + x.powf(-k));
        out -= slope * (k * angle).cos();
    }
    out
}

#[test]
fn magnets_in_a_smooth_gap_have_the_field_of_the_closed_form() {
    let radii = [20.0, 24.0, 26.0];
    let (pairs, br, mu) = (3, 1.1e-6, 1.05);
    let region = |outline, filling| Region { outline, filling };
    let ring = |a, b| Outline::ring(a, b, 1440);
    // A body for each pole: where the magnets change their way lies on sides of
    // triangles, not across them.
    let pole = TAU / 6.0;
    let poles = (0..6).map(|k| {
        let way = if k % 2 == 0 { br } else { -br };
        let from = pole * (f64::from(k) - 0.5);
        region(
            Outline::arc([radii[0], radii[1]], from, pole, 240),
            Filling::magnet(mu, Magnet::Round(way)),
        )
    });
    let iron = region(ring(5.0, radii[0]), hard_iron());
    let plan = Plan {
        inner: std::iter::once(iron).chain(poles).collect(),
        outer: vec![region(ring(radii[2], 35.0), hard_iron())],
        gap: [radii[1], radii[2]],
        inner_turns: true,
        sectors: 1,
        opposite: false,
        start: [0.0; 2],
        outside: 40.0,
        size: 1.5,
        off: 1e-3,
        along_gap: None,
    };
    let field = Field::new(plan.clone()).unwrap();
    let bench_state = one(&field, 0.0);
    // Close to where the poles meet the field turns within a millimetre:
    // compared away from there.
    for i in 0..12 {
        let angle = 0.05 + TAU / 6.0 * f64::from(i) / 12.0;
        if (3.0 * angle).cos().abs() < 0.2 {
            continue;
        }
        let r = 25.55;
        let b = field.flux_at(&bench_state, polar(r, angle)).unwrap();
        let radial = b[0] * angle.cos() + b[1] * angle.sin();
        let known = smooth_gap(radii, pairs, br, mu, r, angle);
        assert!(
            (radial - known).abs() < 0.015e-6,
            "{angle}: {radial} {known}"
        );
    }
    // Nothing holds the rotor anywhere (with the best current it would carry
    // about 0.15 N·m for each mm), and one pole is as good as all.
    let pole = Field::new(Plan {
        sectors: 6,
        opposite: true,
        start: [0.1, 0.3],
        ..plan
    })
    .unwrap();
    for angle in [0.0, 0.11, 0.3] {
        assert!(field.torque(&one(&field, angle)).abs() < 1e-4);
        let own = one(&pole, angle);
        assert!(pole.torque(&own).abs() < 1e-4);
        assert!((own.energy / bench_state.energy - 1.0).abs() < 2e-3);
    }
}

/// The field without current.
fn one(field: &Field, angle: f64) -> kangal_machine::State {
    let machine = Machine {
        plan: field.plan.clone(),
        bodies: Vec::new(),
        winding: None,
        slots: 0,
        pairs: 1,
        drawn: 1,
        slot_area: 0.0,
        notes: Vec::new(),
    };
    let bench = Bench {
        machine: &machine,
        field,
        long: 1.0,
        paths: 1,
        slant: Slant::NONE,
    };
    let all = bench.turned(&[(angle, [0.0; 3])], &never).unwrap();
    all.into_iter().next().unwrap()
}

fn iron() -> Stuff {
    let points = [
        [0.05, 0.5e-6],
        [0.1, 1.0e-6],
        [0.4, 1.4e-6],
        [2.0, 1.6e-6],
        [10.0, 1.85e-6],
        [40.0, 2.1e-6],
    ];
    Stuff::Iron(Arc::new(BhCurve::new(&points).unwrap()))
}

fn body(name: &str, stuff: Stuff, outlines: Vec<Outline>) -> Body {
    Body {
        name: name.into(),
        stuff,
        outlines,
        turns: None,
        magnet: None,
    }
}

fn toothed(slots: usize, [bore, bottom, outside]: [f64; 3], open: f64) -> Outline {
    let step = TAU / slots as f64;
    let mut inside: Vec<P> = Vec::new();
    for j in 0..slots {
        let middle = step * j as f64;
        for (r, from, way) in [
            (bottom, middle - 0.5 * open, open),
            (bore, middle + 0.5 * open, step - open),
        ] {
            inside.extend((0..=16).map(|i| polar(r, from + way * f64::from(i) / 16.0)));
        }
    }
    Outline {
        loops: vec![Outline::ring(0.0, outside, 1440).loops.remove(0), inside],
    }
}

fn machine(slots: usize, poles: usize) -> Vec<Body> {
    let step = TAU / slots as f64;
    let open = 0.5 * step;
    let pole = TAU / poles as f64;
    let magnets = (0..poles)
        .map(|k| Outline::arc([22.0, 25.0], pole * (k as f64 + 0.1), 0.8 * pole, 60))
        .collect();
    let copper = (0..slots)
        .map(|j| Outline::arc([27.5, 37.5], step * j as f64 - 0.45 * open, 0.9 * open, 16))
        .collect();
    let magnet = Stuff::Magnet {
        permeability: 1.05,
        remanence: 1.2e-6,
    };
    vec![
        body("Rotor", iron(), vec![Outline::ring(8.0, 22.0, 1440)]),
        body("Magnets", magnet, magnets),
        body(
            "Stator",
            iron(),
            vec![toothed(slots, [26.0, 38.0, 45.0], open)],
        ),
        body("Copper", Stuff::Conductor { permeability: 1.0 }, copper),
    ]
}

fn asked(pairs: usize) -> Asked {
    Asked {
        pairs,
        drawn: 1,
        magnetised: Magnetised::Round,
        span: None,
        two_layers: true,
        in_slot: 20.0,
        size: None,
        off: 1e-3,
        whole: false,
    }
}

#[test]
fn the_torque_is_the_fall_of_the_energy_and_the_work_of_the_voltages() {
    let m = Machine::new(&machine(12, 10), &asked(5)).unwrap();
    let field = Field::new(m.plan.clone()).unwrap();
    let bench = Bench {
        machine: &m,
        field: &field,
        long: 50.0,
        paths: 1,
        slant: Slant::NONE,
    };
    let idle = bench.idle(18, 12, &never).unwrap();
    // One place, three ways: from the gap, and from the energy beside it.
    let currents = Axes { d: 0.0, q: 25.0 }.phases(5.0 * 0.05 + idle.lead);
    let d = 1e-3;
    let at = [0.05 - d, 0.05, 0.05 + d].map(|a| (a, currents));
    let own = bench.turned(&at, &never).unwrap();
    let gap = field.torque(&own[1]);
    let energy = -(own[2].lowest - own[0].lowest) / (2.0 * d);
    assert!((gap / energy - 1.0).abs() < 2e-3, "{gap} {energy}");
    // Over half a period: the gap against the work of the voltages.
    let on = bench
        .loaded(&idle, Axes { d: 0.0, q: 25.0 }, 36, None, None, &never)
        .unwrap();
    // 2.981 N·m by a grid of arcs and rays in a script apart from the program.
    assert!((on.torque / 2.981 - 1.0).abs() < 0.02, "{}", on.torque);
    assert!(
        (on.torque / on.torque_of_work - 1.0).abs() < 5e-3,
        "{} {}",
        on.torque,
        on.torque_of_work
    );
    // The magnets alone: cogging has no mean.
    let mean: f64 = idle.cogging[..12].iter().map(|c| c[1]).sum::<f64>() / 12.0;
    let allowed = 0.1 * idle.cogging_swing + 1e-3 * on.torque;
    assert!(mean.abs() < allowed, "{mean}");
    assert!(idle.cogging_swing < 0.1 * on.torque);
}

#[test]
fn a_part_gives_what_the_whole_gives() {
    let bodies = machine(24, 8);
    let run = |whole: bool| {
        let m = Machine::new(&bodies, &Asked { whole, ..asked(4) }).unwrap();
        let field = Field::new(m.plan.clone()).unwrap();
        let bench = Bench {
            machine: &m,
            field: &field,
            long: 40.0,
            paths: 2,
            slant: Slant::NONE,
        };
        let idle = bench.idle(6, 0, &never).unwrap();
        let at = [(0.02, Axes { d: -10.0, q: 20.0 }.phases(0.08 + idle.lead))];
        let s = bench.turned(&at, &never).unwrap();
        (m.plan.sectors, idle.linkage, field.torque(&s[0]))
    };
    let (part, whole) = (run(false), run(true));
    assert_eq!((part.0, whole.0), (8, 1));
    // Both have a mesh of their own, with the corners of the teeth in it.
    assert!((part.1 / whole.1 - 1.0).abs() < 5e-3, "{part:?} {whole:?}");
    assert!((part.2 / whole.2 - 1.0).abs() < 2e-2, "{part:?} {whole:?}");
}

/// A rotor outside gives the same torque as its picture turned inside out
/// would: here only its sign and its two ways are looked at.
#[test]
fn a_rotor_outside_turns_the_same_way() {
    let (slots, poles) = (9, 8);
    let step = TAU / slots as f64;
    let pole = TAU / poles as f64;
    let open = 0.5 * step;
    let mut edge: Vec<P> = Vec::new();
    for j in 0..slots {
        let middle = step * j as f64;
        for (r, from, way) in [
            (18.0, middle - 0.5 * open, open),
            (30.0, middle + 0.5 * open, step - open),
        ] {
            edge.extend((0..=16).map(|i| polar(r, from + way * f64::from(i) / 16.0)));
        }
    }
    let stator = Outline {
        loops: vec![edge, Outline::ring(0.0, 8.0, 720).loops.remove(0)],
    };
    let bodies = vec![
        body("Stator", iron(), vec![stator]),
        body(
            "Copper",
            Stuff::Conductor { permeability: 1.0 },
            (0..slots)
                .map(|j| Outline::arc([18.5, 28.5], step * j as f64 - 0.45 * open, 0.9 * open, 16))
                .collect(),
        ),
        body(
            "Magnets",
            Stuff::Magnet {
                permeability: 1.05,
                remanence: 1.2e-6,
            },
            (0..poles)
                .map(|k| Outline::arc([31.0, 34.0], pole * k as f64, 0.85 * pole, 60))
                .collect(),
        ),
        body("Rotor", iron(), vec![Outline::ring(34.0, 40.0, 1440)]),
    ];
    let m = Machine::new(&bodies, &asked(4)).unwrap();
    assert!(!m.plan.inner_turns);
    let field = Field::new(m.plan.clone()).unwrap();
    let bench = Bench {
        machine: &m,
        field: &field,
        long: 20.0,
        paths: 1,
        slant: Slant::NONE,
    };
    let idle = bench.idle(12, 0, &never).unwrap();
    let on = bench
        .loaded(&idle, Axes { d: 0.0, q: 10.0 }, 18, None, None, &never)
        .unwrap();
    // 0.4824 N·m by a grid of arcs and rays in a script apart from the program.
    assert!((on.torque / 0.4824 - 1.0).abs() < 0.02, "{}", on.torque);
    assert!((on.torque / on.torque_of_work - 1.0).abs() < 1e-2);
}
