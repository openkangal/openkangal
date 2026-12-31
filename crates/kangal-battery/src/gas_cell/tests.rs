// SPDX-License-Identifier: AGPL-3.0-or-later
//! Against sums by hand (docs/design/gas-cells.md, "Known answers"): 80 °C, 1.5 bar on both
//! sides, saturated, air. They test the sums; no measured cell is behind them.

use super::*;

fn close(got: f64, want: f64, off: f64, what: &str) {
    assert!((got - want).abs() <= off, "{what}: {got} is not {want}");
}

fn place() -> Place {
    Place {
        temperature: 353.15,
        pressures: [1.5e5; 2],
        oxygen: 0.21,
        moist: 1.0,
    }
}

fn cell() -> GasCell {
    GasCell {
        slow: Slow::Platinum(150.0),
        membrane: 25e-4,
        contact: 0.0,
        most: Some(2.0),
    }
}

#[test]
fn gases_and_the_voltage_without_loss() {
    let p = place();
    close(saturated(353.15), 47_368.3, 0.5, "the steam");
    let [hydrogen, oxygen] = p.gases();
    close(hydrogen, 1.012_896, 1e-5, "hydrogen");
    close(oxygen, 0.212_708, 1e-5, "oxygen");
    close(p.without_loss(), 1.170_669, 1e-5, "without loss");
    close(p.leads().unwrap(), 0.124_440, 1e-6, "the membrane");
    let [rest, _] = cell().rest(&p);
    close(rest / 150.0, 1.062_110e-8, 1e-13, "at rest");
}

#[test]
fn the_curve_of_a_fuel_cell() {
    for (current, voltage) in [
        (0.1, 0.831_690),
        (0.5, 0.771_079),
        (1.0, 0.733_770),
        (1.5, 0.700_839),
        (1.9, 0.661_120),
    ] {
        let parts = cell().parts(&place(), current).unwrap().unwrap();
        close(parts.gives(), voltage, 1e-5, "the voltage");
    }
    close(WHOLE, 1.481_210, 1e-5, "all of the heat");
    assert!(cell().parts(&place(), 2.0).unwrap().is_none());
    // 50 cells at 100 A, mg/s.
    let gas = hydrogen(100.0, 50.0);
    close(1e6 * gas * HYDROGEN, 52.2328, 1e-3, "hydrogen");
    close(1e6 * gas * WATER, 466.788, 1e-2, "water");
}

/// 1 atm of each gas, 1e-7 A/cm² at rest, half of the voltage helps, 175 um, 2 A/cm².
#[test]
fn an_electrolyser_takes_more_than_the_water_holds() {
    let steam = saturated(353.15);
    let p = Place {
        pressures: [ATM + steam; 2],
        oxygen: 1.0,
        ..place()
    };
    let cell = GasCell {
        slow: Slow::Typed([1e-7, 0.5]),
        membrane: 0.0175,
        contact: 0.0,
        most: None,
    };
    let each = cell.parts(&p, 2.0).unwrap().unwrap().takes();
    close(each, 2.486_714, 1e-5, "the voltage");
    close(work_for_hydrogen(each), 66.1226, 1e-3, "the work");
    close(WHOLE / each, 0.5956, 1e-4, "the share");
}

#[test]
fn along_a_channel_the_current_falls() {
    let plenty = Fed {
        hydrogen: 1e6,
        air: 1e6,
    };
    let even = along(&cell(), &place(), plenty, 1.0).unwrap();
    close(even.voltage, 0.733_770, 2e-5, "with air in plenty");
    let usual = Fed {
        hydrogen: 1.5,
        air: 2.0,
    };
    let own = along(&cell(), &place(), usual, 0.6).unwrap();
    let mean = own.currents.iter().sum::<f64>() / PIECES as f64;
    close(mean, 0.6, 1e-5, "the mean");
    assert!(own.currents.windows(2).all(|w| w[1] < w[0]));
    // Half of the oxygen is taken: 0.21 / 0.79 falls to its half.
    let end: f64 = 0.105 / (0.105 + 0.79);
    close(*own.oxygen.last().unwrap(), end, 1e-5, "what is left");
    let single = cell().parts(&place(), 0.6).unwrap().unwrap().gives();
    assert!(own.voltage < single);
    let little = Fed { air: 1.0, ..usual };
    assert!(along(&cell(), &place(), little, 1.0).is_err());
}

#[test]
fn what_lies_outside_is_refused() {
    let cold = Place {
        temperature: 293.15,
        ..place()
    };
    assert!(matches!(cold.check(), Err(BatteryError::Outside(_))));
    let dry = Place {
        moist: 0.02,
        ..place()
    };
    assert!(dry.leads().is_err());
    let thin = Place {
        pressures: [0.4e5; 2],
        ..place()
    };
    assert!(thin.check().is_err());
}
