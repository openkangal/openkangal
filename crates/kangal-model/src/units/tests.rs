// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the number formatter.

use super::*;

fn inch() -> NumberFormat {
    NumberFormat {
        length: LengthUnit::Inch,
        angle: AngleUnit::Rad,
        decimals: 4,
        ..Default::default()
    }
}

#[test]
fn texts_in_mm_inch_degrees_and_radians() {
    let mm = NumberFormat::default();
    assert_eq!(mm.text(Quantity::Length, 25.4), "25.4 mm");
    assert_eq!(
        mm.text(Quantity::Angle, std::f64::consts::FRAC_PI_2),
        "90 deg"
    );
    assert_eq!(mm.text(Quantity::Volume, 1000.0), "1000 mm\u{b3}");
    let i = inch();
    assert_eq!(i.text(Quantity::Length, 25.4), "1 in");
    assert_eq!(i.text(Quantity::Length, 10.0), "0.3937 in");
    assert_eq!(
        i.text(Quantity::Angle, std::f64::consts::FRAC_PI_2),
        "1.5708 rad"
    );
    assert_eq!(i.text(Quantity::Area, 645.16), "1 in\u{b2}");
    assert_eq!(i.text(Quantity::Real, 2.5), "2.5");
}

#[test]
fn parsing_reads_display_units_and_explicit_units() {
    let i = inch();
    assert!((i.parse(ParamKind::Length, "2").unwrap() - 50.8).abs() < 1e-12);
    assert!((i.parse(ParamKind::Length, "10 mm").unwrap() - 10.0).abs() < 1e-12);
    assert!((i.parse(ParamKind::Length, "1 + 1in").unwrap() - 50.8).abs() < 1e-12);
    assert!((i.parse(ParamKind::Angle, "1").unwrap() - 1.0).abs() < 1e-12);
    assert!(
        (i.parse(ParamKind::Angle, "90deg").unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-12
    );
    let mm = NumberFormat::default();
    assert!((mm.parse(ParamKind::Angle, "45").unwrap() - 45f64.to_radians()).abs() < 1e-12);
    assert!(mm.parse(ParamKind::Length, "H * 2").is_err());
    assert!(mm.parse(ParamKind::Length, "30deg").is_err());
}

#[test]
fn every_value_round_trips_through_text_in_every_unit() {
    for length in LengthUnit::ALL {
        for angle in AngleUnit::ALL {
            let f = NumberFormat {
                length,
                angle,
                decimals: 6,
                ..Default::default()
            };
            // Within half a unit of the last decimal shown.
            let tol = |q: Quantity| f.factor(q) * 0.5e-6 + 1e-12;
            for v in [0.0, 1.0, -3.25, 25.4, 123.456789, 1e-3] {
                let text = f.text(Quantity::Length, v);
                let back = f.parse(ParamKind::Length, &text).unwrap();
                assert!(
                    (back - v).abs() <= tol(Quantity::Length),
                    "{text}: {back} != {v}"
                );
            }
            for v in [0.0, 0.5, -1.25, std::f64::consts::PI] {
                let text = f.text(Quantity::Angle, v);
                let back = f.parse(ParamKind::Angle, &text).unwrap();
                assert!(
                    (back - v).abs() <= tol(Quantity::Angle),
                    "{text}: {back} != {v}"
                );
            }
        }
    }
}

fn feet(fraction: u16) -> NumberFormat {
    NumberFormat {
        length: LengthUnit::FootInch,
        style: Style {
            fraction,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[test]
fn feet_and_inches_carry_into_the_foot() {
    let f = feet(16);
    let shown = |inches: f64| f.text(Quantity::Length, inches * 25.4);
    assert_eq!(shown(15.5), "1' 3 1/2\"");
    assert_eq!(shown(0.75), "3/4\"");
    assert_eq!(shown(0.0), "0\"");
    assert_eq!(shown(12.0), "1' 0\"");
    // A hair under a foot is the foot, never twelve inches.
    assert_eq!(shown(11.999), "1' 0\"");
    assert_eq!(shown(-15.5), "-1' 3 1/2\"");
    assert_eq!(shown(-0.001), "0\"", "no negative zero");
    assert_eq!(feet(0).text(Quantity::Length, 15.25 * 25.4), "1' 3.25\"");
    assert_eq!(feet(0).text(Quantity::Length, 11.9999 * 25.4), "1' 0\"");
}

#[test]
fn feet_inches_and_fractions_read_back_what_they_show() {
    for fraction in [0, 2, 16, 128] {
        let mut f = feet(fraction);
        for length in [LengthUnit::FootInch, LengthUnit::Inch] {
            f.length = length;
            let step = match fraction {
                0 => 25.4e-3,
                n => 25.4 / f64::from(n),
            };
            for v in [0.3, 7.7, 25.4, 304.8, 304.7999, -500.123, 12345.678] {
                let text = f.text(Quantity::Length, v);
                let back = f.parse(ParamKind::Length, &text).unwrap();
                assert!((back - v).abs() <= step * 0.500001, "{text}: {back} != {v}");
                // And what is read shows the same again.
                assert_eq!(f.text(Quantity::Length, back), text);
            }
        }
    }
}

#[test]
fn a_field_left_as_it_was_keeps_its_exact_value() {
    let v = 10.0 / 3.0;
    for f in [NumberFormat::default(), feet(4), inch()] {
        for text in [f.text(Quantity::Length, v), f.number(Quantity::Length, v)] {
            assert_eq!(f.parse_over(ParamKind::Length, &text, v), Ok(v), "{text}");
        }
    }
    let mm = NumberFormat::default();
    assert_eq!(mm.parse_over(ParamKind::Length, "3.4", v), Ok(3.4));
}

#[test]
fn degrees_with_minutes_and_seconds() {
    let f = NumberFormat {
        angle: AngleUnit::Dms,
        ..Default::default()
    };
    let shown = |d: f64| f.text(Quantity::Angle, d.to_radians());
    assert_eq!(shown(30.0), "30\u{b0}");
    assert_eq!(shown(30.25), "30\u{b0} 15'");
    assert_eq!(shown(30.0 + 1.0 / 3600.0), "30\u{b0} 0' 1\"");
    assert_eq!(shown(29.999_999_9), "30\u{b0}");
}

#[test]
fn the_way_of_writing_changes_the_text_and_not_the_value() {
    let mut f = NumberFormat::default();
    f.style.trailing_zeros = true;
    assert_eq!(f.text(Quantity::Length, 2.5), "2.500 mm");
    assert_eq!(f.text(Quantity::Length, 10.0), "10.000 mm");
    f.style.comma = true;
    assert_eq!(f.text(Quantity::Length, 2.5), "2,500 mm");
    assert_eq!(f.parse(ParamKind::Length, "2,5"), Ok(2.5));
    assert_eq!(f.list(Quantity::Length, &[1.0, 2.5]), "1,000; 2,500");
    f.style = Style {
        large: 6,
        small: 3,
        ..Default::default()
    };
    assert_eq!(f.text(Quantity::Length, 2.5e6), "2.5e6 mm");
    assert_eq!(f.text(Quantity::Length, 2.5e5), "250000 mm");
    assert_eq!(f.text(Quantity::Length, 2.5e-4), "2.5e-4 mm");
    assert_eq!(f.text(Quantity::Length, 0.0), "0 mm");
    assert_eq!(f.parse(ParamKind::Length, "2.5e6 mm"), Ok(2.5e6));
}

#[test]
fn every_unit_of_every_quantity_is_one_the_formulas_know() {
    for q in [
        Quantity::Area,
        Quantity::Volume,
        Quantity::Mass,
        Quantity::Density,
        Quantity::Inertia,
        Quantity::Force,
        Quantity::Moment,
        Quantity::Pressure,
        Quantity::Energy,
        Quantity::Temperature,
        Quantity::Time,
        Quantity::Frequency,
        Quantity::Velocity,
        Quantity::Acceleration,
        Quantity::AngularVelocity,
        Quantity::AngularAcceleration,
        Quantity::Stiffness,
        Quantity::TemperatureDifference,
        Quantity::Power,
        Quantity::HeatFlux,
        Quantity::HeatTransfer,
        Quantity::Illuminance,
        Quantity::LuminousFlux,
        Quantity::LuminousIntensity,
        Quantity::StressIntensity,
        Quantity::SoundPressure,
        Quantity::Level,
        Quantity::Voltage,
        Quantity::ElectricField,
        Quantity::Charge,
        Quantity::Capacitance,
        Quantity::Current,
        Quantity::CurrentDensity,
        Quantity::FluxDensity,
        Quantity::MagneticField,
        Quantity::MagneticFlux,
        Quantity::Inductance,
        Quantity::Resistance,
        Quantity::HeatDensity,
        Quantity::WaveFrequency,
        Quantity::SecondMoment,
    ] {
        let f = NumberFormat::metric(6);
        for u in q.units() {
            let held = 3.0 * u.factor + u.offset;
            let got = f.parse_quantity(q, &format!("3{}", u.suffix));
            let got = got.unwrap_or_else(|e| panic!("{q:?} in {}: {e:?}", u.name));
            assert!(
                (got / held - 1.0).abs() < 1e-9,
                "{}: {got} != {held}",
                u.name
            );
        }
    }
}

#[test]
fn a_quantity_refuses_another_dimension() {
    let f = NumberFormat::default();
    assert_eq!(f.parse_quantity(Quantity::Force, "2 kN"), Ok(2000.0));
    assert_eq!(f.parse_quantity(Quantity::Force, "5"), Ok(5.0));
    assert!(f.parse_quantity(Quantity::Force, "2 bar").is_err());
    assert!(f.parse(ParamKind::Length, "2 kg").is_err());
    let c = f.parse_quantity(Quantity::Temperature, "20").unwrap();
    assert!((c - 293.15).abs() < 1e-9);
    assert_eq!(f.text(Quantity::Temperature, 293.15), "20 \u{b0}C");
}

#[test]
fn a_result_shows_four_significant_digits() {
    for (v, text) in [
        (0.0, "0"),
        (0.071_428, "0.07143"),
        (-0.071_428, "-0.07143"),
        (0.5, "0.5"),
        (27.346, "27.35"),
        (999.96, "1000"),
        (1150.0, "1150"),
        (123_456.0, "123500"),
        (1.234_56e-9, "1.235e-9"),
    ] {
        assert_eq!(significant(v), text);
    }
    let mut f = NumberFormat::default();
    assert_eq!(f.result(Quantity::Pressure, 27.346), "27.35 MPa");
    f.decimals_of[Quantity::Pressure.index()] = Some(1);
    assert_eq!(f.result(Quantity::Pressure, 27.346), "27.3 MPa");
    assert_eq!(feet(16).result(Quantity::Length, 25.4), "1 in");
}

#[test]
fn labels_say_the_unit_in_little_room() {
    let mut f = NumberFormat::default();
    assert_eq!(f.angle_label(30f64.to_radians()), "30\u{b0}");
    assert_eq!(f.mark(Quantity::Length), None);
    f.angle = AngleUnit::Rad;
    assert_eq!(f.angle_label(0.5), "0.5 rad");
    assert_eq!(inch().mark(Quantity::Length), Some("in"));
    assert_eq!(feet(16).mark(Quantity::Length), None);
    assert!((NumberFormat::default().drag_step(Quantity::Length) - 0.5).abs() < 1e-12);
    assert!((inch().drag_step(Quantity::Length) - 0.05).abs() < 1e-12);
}
