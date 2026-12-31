// SPDX-License-Identifier: AGPL-3.0-or-later
//! A layout holds together as a drawing, and the field agrees with what its
//! formulas promise.

use super::*;
use crate::drawing::{Asked, Body, Machine, Magnetised, Stuff};
use crate::field::Field;
use crate::running::{Axes, Bench};
use crate::slant::Slant;
use kangal_electro::magnetic::BhCurve;
use std::sync::Arc;

fn wishes(torque: f64, speed: f64, voltage: f64) -> Wishes {
    Wishes {
        torque,
        speed,
        voltage,
        outside: None,
        longest: None,
        gap: 0.8,
        density: 5.0,
        filled: 0.42,
        remanence: 1.2e-6,
        permeability: 1.05,
        pairs: None,
        slots: None,
    }
}

fn bodies(l: &Layout, w: &Wishes) -> Vec<Body> {
    let points = [
        [0.05, 0.5e-6],
        [0.1, 1.0e-6],
        [0.4, 1.4e-6],
        [2.0, 1.6e-6],
        [10.0, 1.85e-6],
        [40.0, 2.1e-6],
    ];
    let iron = Stuff::Iron(Arc::new(BhCurve::new(&points).unwrap()));
    let of = |role| match role {
        Role::Rotor | Role::Stator => iron.clone(),
        Role::Magnets => Stuff::Magnet {
            permeability: w.permeability,
            remanence: w.remanence,
        },
        Role::Windings => Stuff::Conductor { permeability: 1.0 },
    };
    let drawn = l.drawn().into_iter();
    drawn
        .map(|d| Body {
            name: format!("{:?}", d.role),
            stuff: of(d.role),
            outlines: d.outlines(),
            turns: None,
            magnet: None,
        })
        .collect()
}

/// Torque and linkage of the field of a layout.
fn computed(l: &Layout, w: &Wishes) -> (f64, f64) {
    let asked = Asked {
        pairs: l.pairs,
        drawn: 1,
        magnetised: Magnetised::Round,
        span: Some(l.span),
        two_layers: true,
        in_slot: l.in_slot as f64,
        size: None,
        off: 1e-3,
        whole: false,
    };
    let m = Machine::new(&bodies(l, w), &asked).unwrap();
    assert_eq!(m.slots, l.slots);
    let field = Field::new(m.plan.clone()).unwrap();
    let bench = Bench {
        machine: &m,
        field: &field,
        long: l.long,
        paths: l.paths,
        slant: Slant::NONE,
    };
    let never = || false;
    let idle = bench.idle(12, 0, &never).unwrap();
    let current = Axes {
        d: 0.0,
        q: SQRT_2 * l.current,
    };
    let on = bench
        .loaded(&idle, current, 12, None, None, &never)
        .unwrap();
    (on.torque, idle.linkage)
}

#[test]
fn the_field_of_a_layout_gives_about_the_torque_that_was_asked_for() {
    for (torque, speed, voltage) in [(2.0, 3000.0, 48.0), (40.0, 1500.0, 400.0)] {
        let w = wishes(torque, speed, voltage);
        let l = layout(&w).unwrap();
        let (got, linkage) = computed(&l, &w);
        assert!(
            (got / torque - 1.0).abs() < 0.15,
            "{got} for {torque}: {l:?}"
        );
        assert!((linkage / l.linkage - 1.0).abs() < 0.12, "{linkage}: {l:?}");
    }
}

#[test]
fn a_layout_keeps_to_its_voltage_its_density_and_its_size() {
    let w = Wishes {
        outside: Some(120.0),
        longest: Some(100.0),
        ..wishes(6.0, 3000.0, 300.0)
    };
    let l = layout(&w).unwrap();
    assert_eq!(l.standing[3], 60.0);
    assert!(l.long <= 100.0);
    let hertz = TAU * w.speed / 60.0 * l.pairs as f64;
    let volts = hertz * l.linkage.hypot(l.inductance * SQRT_2 * l.current);
    assert!(volts <= w.voltage / 3.0_f64.sqrt(), "{volts}");
    // Whole turns ask for a little more current than the density allows.
    let density = l.current * l.in_slot as f64 / l.paths as f64 / (l.slot_area() * w.filled);
    assert!(density < 1.0001 * w.density, "{density}");
    assert!(l.efficiency > 0.7 && l.efficiency < 1.0);
}

#[test]
fn chosen_poles_and_slots_are_taken() {
    let w = Wishes {
        pairs: Some(2),
        slots: Some(36),
        ..wishes(10.0, 1500.0, 300.0)
    };
    let l = layout(&w).unwrap();
    assert_eq!((l.pairs, l.slots, l.span), (2, 36, 9));
    assert!(!l.is_beside);
}

#[test]
fn what_cannot_be_is_refused() {
    let small = Wishes {
        outside: Some(40.0),
        longest: Some(20.0),
        ..wishes(50.0, 1500.0, 300.0)
    };
    assert!(layout(&small).is_err());
    let none = Wishes {
        pairs: Some(3),
        slots: Some(12),
        ..wishes(5.0, 1500.0, 300.0)
    };
    assert!(layout(&none).unwrap_err().to_string().contains("winding"));
    assert!(layout(&wishes(-1.0, 1500.0, 300.0)).is_err());
}

#[test]
fn every_outline_is_closed() {
    let l = layout(&wishes(5.0, 2000.0, 100.0)).unwrap();
    let ends = |e: &Edge| match *e {
        Edge::Line(ends) => Some(ends),
        Edge::Arc { radius, from, to } => Some([from, to].map(|a| crate::plane::polar(radius, a))),
        Edge::Circle(_) => None,
    };
    for d in l.drawn() {
        for own in &d.loops {
            let own: Vec<_> = own.iter().filter_map(ends).collect();
            for (a, b) in own.iter().zip(own.iter().cycle().skip(1)) {
                assert!(crate::plane::distance(a[1], b[0]) < 1e-9, "{:?}", d.role);
            }
        }
    }
}
