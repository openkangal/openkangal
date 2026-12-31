// SPDX-License-Identifier: AGPL-3.0-or-later
//! Number format, units and base64.

use crate::base64;
use crate::number::{count, exponent10, Style};
use crate::{Numbers, Quantity, UnitSystem, Value};

const METRIC: Numbers = Numbers {
    system: UnitSystem::Metric,
    digits: 4,
};
const US: Numbers = Numbers {
    system: UnitSystem::UsInch,
    digits: 4,
};

#[test]
fn computed_numbers_have_the_chosen_digits() {
    let cases = [
        (0.0, "0"),
        (-0.0, "0"),
        (123.456, "123.5"),
        (-1.5, "−1.500"),
        (999.96, "1000"),
        (12346.0, "12\u{202f}350"),
        (1234567.0, "1\u{202f}235\u{202f}000"),
        (1e7, "1.000×10⁷"),
        (0.00034567, "0.0003457"),
        (0.000034567, "3.457×10⁻⁵"),
        (-2.5e-12, "−2.500×10⁻¹²"),
    ];
    for (x, text) in cases {
        assert_eq!(METRIC.computed(x, &Quantity::None), text, "{x}");
    }
    let two = Numbers {
        digits: 2,
        ..METRIC
    };
    assert_eq!(two.computed(9.96, &Quantity::None), "10");
}

#[test]
fn given_numbers_read_as_typed() {
    assert_eq!(METRIC.given(0.1 + 0.2, &Quantity::None), "0.3");
    assert_eq!(METRIC.given(1234.5, &Quantity::Force), "1234.5");
    assert_eq!(METRIC.given(210000.0, &Quantity::Stress), "210\u{202f}000");
    assert_eq!(US.given(25.4, &Quantity::Length), "1");
}

#[test]
fn units_match_their_definitions() {
    // One pound-force is 4.4482 N, one psi 6894.76 Pa, one Btu 1055.06 J.
    let cases = [
        (10.0, Quantity::Force, "2.248"),
        (1.0, Quantity::Stress, "145.0"),
        (1000.0, Quantity::Moment, "8.851"),
        (293.15, Quantity::Temperature, "68.00"),
        (10.0, Quantity::TemperatureDifference, "18.00"),
        (7860.0, Quantity::Density, "0.2840"),
        (1.0, Quantity::HeatFlow, "3.412"),
        (1.0, Quantity::HeatFlux, "0.3170"),
        (1.0, Quantity::Conductivity, "0.5778"),
        (1.0, Quantity::HeatTransfer, "0.1761"),
        (4186.8, Quantity::SpecificHeat, "1.000"),
    ];
    for (x, q, text) in cases {
        assert_eq!(US.computed(x, &q), text, "{q:?}");
    }
    assert_eq!(METRIC.computed(293.15, &Quantity::Temperature), "20.00");
    assert_eq!(METRIC.computed(84.3, &Quantity::Energy), "0.08430");
    assert_eq!(METRIC.computed(0.125, &Quantity::Share), "12.50");
    let si = Numbers {
        system: UnitSystem::Si,
        digits: 3,
    };
    assert_eq!(si.computed(250.0, &Quantity::Stress), "2.50×10⁸");
}

#[test]
fn values_carry_their_unit_unless_the_column_does() {
    let v = Value::Computed(61.5, Quantity::Stress);
    assert_eq!(v.write(&METRIC, true, Style::Print), "61.50\u{a0}MPa");
    assert_eq!(v.write(&METRIC, false, Style::Print), "61.50");
    let place = Value::vector(glam::DVec3::new(80.0, -5.0, 0.0), Quantity::Length);
    assert_eq!(
        place.write(&METRIC, true, Style::Print),
        "(80.00, −5.000, 0)\u{a0}mm"
    );
    assert_eq!(Value::Missing.write(&METRIC, true, Style::Print), "–");
    assert_eq!(Value::Missing.write(&METRIC, true, Style::Plain), "");
    assert_eq!(count(9999, Style::Print), "9999");
    assert_eq!(count(53693, Style::Print), "53\u{202f}693");
    assert_eq!(count(53693, Style::Plain), "53693");
}

#[test]
fn powers_of_ten_are_exact() {
    for k in -30..=30 {
        let x: f64 = format!("1e{k}").parse().unwrap();
        assert_eq!(exponent10(x), k);
    }
    assert_eq!(exponent10(999.999), 2);
}

#[test]
fn base64_matches_the_standard_and_comes_back() {
    // The examples of RFC 4648, section 10.
    for (raw, coded) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(base64::encode(raw.as_bytes()), coded);
        assert_eq!(base64::decode(coded).unwrap(), raw.as_bytes());
    }
    let all: Vec<u8> = (0..=255).collect();
    assert_eq!(base64::decode(&base64::encode(&all)).unwrap(), all);
    assert_eq!(base64::decode("Zg="), None);
    assert_eq!(base64::decode("Z*=="), None);
}
