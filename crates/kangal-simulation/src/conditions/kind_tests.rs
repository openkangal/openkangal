// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the table of kinds itself: every entry is complete and in order.

use super::*;
use crate::selection::EntityKind;
use std::collections::BTreeSet;

#[test]
fn ids_and_names_are_unique_and_every_entry_is_complete() {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for k in all_kinds() {
        assert!(ids.insert(k.id), "{} twice", k.id);
        assert!(names.insert(k.name), "{} twice", k.name);
        assert!(
            !k.id.is_empty() && k.id.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "{}",
            k.id
        );
        assert!(!k.supports.is_empty(), "{} stands on nothing", k.id);
        assert!(k.help.ends_with('.'), "{} has no help sentence", k.id);
        assert!(
            k.shapes.is_empty() || k.supports == [EntityKind::Face],
            "{}: shapes are of faces",
            k.id
        );
        assert_eq!(kind(k.id).map(|s| s.name), Some(k.name));
    }
    assert!(kind("wind").is_none());
}

#[test]
fn values_and_choices_of_every_entry_fit_together() {
    for k in all_kinds() {
        let mut keys = BTreeSet::new();
        for v in k.values {
            assert!(keys.insert(v.key), "{}: {} twice", k.id, v.key);
            assert!(
                !v.label.is_empty() && v.help.ends_with('.'),
                "{}: {}",
                k.id,
                v.key
            );
            if let Some((number, unit)) = v.default {
                assert!(
                    number.is_finite() && v.quantity.unit(unit).is_some(),
                    "{}: default of {}",
                    k.id,
                    v.key
                );
            }
            if let Some((choice, option)) = v.when {
                let c = k.choice(choice).expect("the choice exists");
                assert!(
                    c.options.iter().any(|o| o.0 == option),
                    "{}: {option}",
                    k.id
                );
            }
            let place = v
                .over
                .iter()
                .any(|o| matches!(o, Variable::X | Variable::Y | Variable::Z));
            assert!(
                !place || k.axis_system,
                "{}: a table over place needs axes",
                k.id
            );
        }
        for c in k.choices {
            assert!(c.options.len() > 1, "{}: {} is no choice", k.id, c.key);
        }
        assert!(
            k.direction == DirectionNeed::No || k.axis_system,
            "{}: components need axes",
            k.id
        );
        if k.point != PointNeed::No {
            assert!(
                ["x", "y", "z"].iter().all(|c| k.value(c).is_some()),
                "{}: no point",
                k.id
            );
        }
    }
}

#[test]
fn what_an_entry_holds_exists_and_fits_its_role() {
    for k in all_kinds() {
        let restraint = k.role == Role::Restraint;
        assert_eq!(k.holds != Holds::Nothing, restraint, "{}", k.id);
        match k.holds {
            Holds::Chosen(keys) => {
                assert!(keys.iter().all(|c| k
                    .choice(c)
                    .is_some_and(|c| c.options.iter().any(|o| o.0 == HELD))));
            }
            Holds::Given(keys) => {
                assert!(keys.iter().all(|c| k.value(c).is_some_and(|v| !v.required)))
            }
            Holds::Springs(keys) => assert!(keys.iter().all(|c| k.value(c).is_some())),
            Holds::Field(key) => assert!(k.value(key).is_some_and(|v| v.required)),
            _ => {}
        }
    }
}

#[test]
fn the_kinds_of_the_plan_are_there() {
    let of = |p| kinds_of(p).map(|k| k.id).collect::<Vec<_>>();
    let mechanical = of(Physics::Mechanical);
    for id in [
        "clamp",
        "surface_slider",
        "held_directions",
        "cylinder_slider",
        "cylinder_pivot",
        "ball_joint",
        "isostatic",
        "enforced_displacement",
        "elastic_support",
        "gravity",
        "acceleration",
        "moment",
        "bearing_load",
        "hydrostatic_pressure",
        "force",
        "rotation",
        "temperature_load",
        "remote_force",
        "bolt_pretension",
        "pressure",
        "point_mass",
        "distributed_mass",
    ] {
        assert!(mechanical.contains(&id), "{id}");
    }
    let thermal = of(Physics::Thermal);
    assert_eq!(
        thermal,
        [
            "fixed_temperature",
            "heat_flow",
            "heat_flux",
            "convection",
            "heat_source",
            "initial_temperature"
        ]
    );
}

#[test]
fn units_convert_by_hand() {
    let base = |q: Quantity, x: f64, unit: &str| q.unit(unit).unwrap().to_base(x);
    let near =
        |a: f64, b: f64| assert!((a - b).abs() <= 1e-12 * b.abs().max(1.0), "{a} is not {b}");
    near(base(Quantity::Force, 1.5, "kN"), 1500.0);
    near(base(Quantity::Moment, 2.0, "N.m"), 2000.0);
    near(base(Quantity::Pressure, 10.0, "bar"), 1.0);
    // 1 psi = 6894.757293168 Pa.
    near(base(Quantity::Pressure, 1.0, "psi"), 6.894_757_293_168e-3);
    near(base(Quantity::Temperature, 20.0, "C"), 293.15);
    near(base(Quantity::Temperature, 212.0, "°F"), 373.15);
    near(
        base(Quantity::AngularVelocity, 60.0, "rpm"),
        2.0 * std::f64::consts::PI,
    );
    near(base(Quantity::Density, 7.85, "g/cm3"), 7.85e-6);
    // 25 W/(m²·K) on 1 m² at 1 K is 25 W = 25 000 mW over 1e6 mm².
    near(
        base(
            Quantity::HeatTransfer,
            25.0,
            "W/(m^2 K)".replace(' ', "·").as_str(),
        ),
        25_000.0 / 1e6,
    );
    near(base(Quantity::HeatSource, 1.0, "W/m³"), 1e3 / 1e9);
    assert!(Quantity::Force.unit("MPa").is_none());
    for q in all_kinds().flat_map(|k| k.values).map(|v| v.quantity) {
        near(q.base_unit().to_base(3.0), 3.0);
        for u in q.units() {
            near(u.from_base(u.to_base(7.0)), 7.0);
        }
    }
}
