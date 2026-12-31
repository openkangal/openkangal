// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dimensions and the units of the formula language
//! (docs/design/parameters.md §3): every unit that may be written after a
//! number, in a formula, a design table or a value row, and what it
//! measures. The units a value is *shown* in are chosen from these
//! (`units/table.rs`).
//!
//! Values are computed in one coherent system: mm, radians, kg, s, K. A
//! newton is then 1000 kg·mm/s², and a load divided by a pressure is an
//! area without a table of combinations.

use super::ParamKind;
use crate::i18n::{tr, Lang};

/// The physical dimension of a value: powers of length, angle, mass, time,
/// temperature and electric current.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dim {
    pub length: i8,
    pub angle: i8,
    pub mass: i8,
    pub time: i8,
    pub temperature: i8,
    pub current: i8,
}

/// The dimension of the given powers of length, mass, time, temperature.
const fn d(length: i8, mass: i8, time: i8, temperature: i8) -> Dim {
    Dim {
        length,
        angle: 0,
        mass,
        time,
        temperature,
        current: 0,
    }
}

/// The same times a power of the current (A).
const fn with_current(of: Dim, current: i8) -> Dim {
    Dim { current, ..of }
}

/// The dimensions that have a name, with its text key.
const NAMED: &[(Dim, &str)] = &[
    (Dim::REAL, "fx_dim_real"),
    (Dim::LENGTH, "fx_dim_length"),
    (Dim::ANGLE, "fx_dim_angle"),
    (Dim::AREA, "fx_dim_area"),
    (Dim::VOLUME, "fx_dim_volume"),
    (Dim::MASS, "fx_dim_mass"),
    (Dim::DENSITY, "fx_dim_density"),
    (Dim::TIME, "fx_dim_time"),
    (Dim::TEMPERATURE, "fx_dim_temperature"),
    (Dim::FORCE, "fx_dim_force"),
    (Dim::MOMENT, "fx_dim_moment"),
    (Dim::PRESSURE, "fx_dim_pressure"),
    (Dim::POWER, "fx_dim_power"),
    (Dim::VELOCITY, "fx_dim_velocity"),
    (Dim::ACCELERATION, "fx_dim_acceleration"),
    (Dim::FREQUENCY, "fx_dim_frequency"),
    (Dim::VOLTAGE, "fx_dim_voltage"),
    (Dim::CHARGE, "fx_dim_charge"),
    (Dim::CAPACITANCE, "fx_dim_capacitance"),
    (Dim::CURRENT, "fx_dim_current"),
    (Dim::FLUX_DENSITY, "fx_dim_flux_density"),
    (Dim::MAGNETIC_FLUX, "fx_dim_magnetic_flux"),
    (Dim::INDUCTANCE, "fx_dim_inductance"),
    (Dim::RESISTANCE, "fx_dim_resistance"),
];

impl Dim {
    pub const REAL: Dim = d(0, 0, 0, 0);
    pub const LENGTH: Dim = d(1, 0, 0, 0);
    pub const ANGLE: Dim = Dim {
        angle: 1,
        ..Dim::REAL
    };
    pub const AREA: Dim = d(2, 0, 0, 0);
    pub const VOLUME: Dim = d(3, 0, 0, 0);
    /// A second moment of area.
    pub const SECOND_MOMENT: Dim = d(4, 0, 0, 0);
    pub const MASS: Dim = d(0, 1, 0, 0);
    pub const DENSITY: Dim = d(-3, 1, 0, 0);
    pub const INERTIA: Dim = d(2, 1, 0, 0);
    pub const TIME: Dim = d(0, 0, 1, 0);
    pub const FREQUENCY: Dim = d(0, 0, -1, 0);
    pub const TEMPERATURE: Dim = d(0, 0, 0, 1);
    pub const FORCE: Dim = d(1, 1, -2, 0);
    /// Also energy.
    pub const MOMENT: Dim = d(2, 1, -2, 0);
    pub const PRESSURE: Dim = d(-1, 1, -2, 0);
    pub const POWER: Dim = d(2, 1, -3, 0);
    pub const VELOCITY: Dim = d(1, 0, -1, 0);
    pub const ACCELERATION: Dim = d(1, 0, -2, 0);
    pub const ANGULAR_VELOCITY: Dim = Dim {
        angle: 1,
        ..Dim::FREQUENCY
    };

    pub const ANGULAR_ACCELERATION: Dim = Dim {
        angle: 1,
        time: -2,
        ..Dim::REAL
    };
    /// A power by an area, and that by a temperature.
    pub const HEAT_FLUX: Dim = d(0, 1, -3, 0);
    pub const HEAT_TRANSFER: Dim = d(0, 1, -3, -1);
    /// A power by a volume.
    pub const HEAT_DENSITY: Dim = d(-1, 1, -3, 0);
    /// A power by a current.
    pub const VOLTAGE: Dim = with_current(Dim::POWER, -1);
    pub const ELECTRIC_FIELD: Dim = with_current(d(1, 1, -3, 0), -1);
    pub const CHARGE: Dim = with_current(Dim::TIME, 1);
    /// A charge by a voltage.
    pub const CAPACITANCE: Dim = with_current(d(-2, -1, 4, 0), 2);
    pub const CURRENT: Dim = with_current(Dim::REAL, 1);
    pub const CURRENT_DENSITY: Dim = with_current(d(-2, 0, 0, 0), 1);
    /// A voltage in time by an area.
    pub const FLUX_DENSITY: Dim = with_current(d(0, 1, -2, 0), -1);
    pub const MAGNETIC_FIELD: Dim = with_current(d(-1, 0, 0, 0), 1);
    pub const MAGNETIC_FLUX: Dim = with_current(Dim::MOMENT, -1);
    pub const INDUCTANCE: Dim = with_current(Dim::MOMENT, -2);
    pub const RESISTANCE: Dim = with_current(Dim::POWER, -2);
    /// A pressure by a length.
    pub const STIFFNESS: Dim = d(-2, 1, -2, 0);

    /// The dimension a parameter of `kind` holds.
    pub fn of(kind: ParamKind) -> Dim {
        match kind {
            ParamKind::Length => Dim::LENGTH,
            ParamKind::Angle => Dim::ANGLE,
            ParamKind::Area => Dim::AREA,
            ParamKind::Volume => Dim::VOLUME,
            ParamKind::Mass => Dim::MASS,
            ParamKind::Force => Dim::FORCE,
            // Yes and no and texts have none (`ParamKind::is_number`).
            ParamKind::Real
            | ParamKind::Integer
            | ParamKind::Truth
            | ParamKind::Text
            | ParamKind::Choice => Dim::REAL,
        }
    }

    /// `f` on each power of `self` and `o`; `None` beyond what is held.
    fn with(self, o: Dim, f: impl Fn(i8, i8) -> Option<i8>) -> Option<Dim> {
        Some(Dim {
            length: f(self.length, o.length)?,
            angle: f(self.angle, o.angle)?,
            mass: f(self.mass, o.mass)?,
            time: f(self.time, o.time)?,
            temperature: f(self.temperature, o.temperature)?,
            current: f(self.current, o.current)?,
        })
    }

    pub(super) fn mul(self, o: Dim) -> Option<Dim> {
        self.with(o, i8::checked_add)
    }

    pub(super) fn div(self, o: Dim) -> Option<Dim> {
        self.with(o, i8::checked_sub)
    }

    pub(super) fn pow(self, n: i64) -> Option<Dim> {
        let n = i8::try_from(n).ok()?;
        self.with(Dim::REAL, |a, _| a.checked_mul(n))
    }

    /// The dimension of the square root; `None` for an odd power.
    pub(super) fn sqrt(self) -> Option<Dim> {
        self.with(Dim::REAL, |a, _| (a % 2 == 0).then_some(a / 2))
    }

    /// Is it made of lengths and angles only (as every parameter is)?
    pub fn is_geometric(self) -> bool {
        self.mass == 0 && self.time == 0 && self.temperature == 0 && self.current == 0
    }

    /// The dimension in words: `a length`, `a force`, `length^2*time^-1`.
    pub fn text(self, lang: Lang) -> String {
        if let Some((_, key)) = NAMED.iter().find(|(d, _)| *d == self) {
            return tr(lang, key).to_owned();
        }
        [
            ("length", self.length),
            ("angle", self.angle),
            ("mass", self.mass),
            ("time", self.time),
            ("temperature", self.temperature),
            ("current", self.current),
        ]
        .into_iter()
        .filter(|(_, n)| *n != 0)
        .map(|(name, n)| match n {
            1 => name.to_owned(),
            n => format!("{name}^{n}"),
        })
        .collect::<Vec<_>>()
        .join("*")
    }
}

/// A unit as the language knows it.
#[derive(Debug)]
struct Def {
    /// As it is written in a formula.
    name: &'static str,
    /// Other spellings.
    also: &'static [&'static str],
    factor: f64,
    /// Added after the factor (the scales of temperature).
    offset: f64,
    dim: Dim,
}

const fn u(name: &'static str, also: &'static [&'static str], factor: f64, dim: Dim) -> Def {
    Def {
        name,
        also,
        factor,
        offset: 0.0,
        dim,
    }
}

const fn scale(name: &'static str, also: &'static [&'static str], factor: f64, zero: f64) -> Def {
    Def {
        name,
        also,
        factor,
        offset: zero,
        dim: Dim::TEMPERATURE,
    }
}

const PI: f64 = std::f64::consts::PI;
const IN: f64 = 25.4;
const FT: f64 = 304.8;
const LB: f64 = 0.453_592_37;
/// One newton, kg·mm/s².
const N: f64 = 1000.0;
/// Standard gravity, mm/s².
const G0: f64 = 9806.65;
const LBF: f64 = LB * G0;
/// Joule and watt: N·m = 1000 N·mm.
const J: f64 = 1000.0 * N;
/// Pascal: N/m².
const PA: f64 = N * 1e-6;

/// Every unit. A name is written after a number (`5 kN`) or, joined by `*`
/// and `/`, after another unit (`7850 kg/m³`).
static UNITS: &[Def] = &[
    // Length (mm).
    u("mm", &[], 1.0, Dim::LENGTH),
    u("cm", &[], 10.0, Dim::LENGTH),
    u("m", &[], 1000.0, Dim::LENGTH),
    u("in", &["inch", "\""], IN, Dim::LENGTH),
    u("um", &["\u{b5}m", "\u{3bc}m"], 1e-3, Dim::LENGTH),
    u("nm", &[], 1e-6, Dim::LENGTH),
    u("dm", &[], 100.0, Dim::LENGTH),
    u("km", &[], 1e6, Dim::LENGTH),
    u("ft", &["'"], FT, Dim::LENGTH),
    u("yd", &[], 914.4, Dim::LENGTH),
    u("mi", &[], 1_609_344.0, Dim::LENGTH),
    u("thou", &["mil"], IN / 1000.0, Dim::LENGTH),
    // Angle (radians).
    u("deg", &["\u{b0}"], PI / 180.0, Dim::ANGLE),
    u("rad", &[], 1.0, Dim::ANGLE),
    u("grad", &["gon"], PI / 200.0, Dim::ANGLE),
    u("turn", &["rev"], 2.0 * PI, Dim::ANGLE),
    u("arcmin", &[], PI / 10_800.0, Dim::ANGLE),
    u("arcsec", &[], PI / 648_000.0, Dim::ANGLE),
    // Area and volume.
    u("mm\u{b2}", &["mm2"], 1.0, Dim::AREA),
    u("cm\u{b2}", &["cm2"], 100.0, Dim::AREA),
    u("m\u{b2}", &["m2"], 1e6, Dim::AREA),
    u("in\u{b2}", &["in2"], IN * IN, Dim::AREA),
    u("ft\u{b2}", &["ft2"], FT * FT, Dim::AREA),
    u("mm\u{b3}", &["mm3"], 1.0, Dim::VOLUME),
    u("cm\u{b3}", &["cm3"], 1e3, Dim::VOLUME),
    u("m\u{b3}", &["m3"], 1e9, Dim::VOLUME),
    u("in\u{b3}", &["in3"], IN * IN * IN, Dim::VOLUME),
    u("ft\u{b3}", &["ft3"], FT * FT * FT, Dim::VOLUME),
    u("L", &["l"], 1e6, Dim::VOLUME),
    u("mL", &["ml"], 1e3, Dim::VOLUME),
    u("mm\u{2074}", &["mm4"], 1.0, Dim::SECOND_MOMENT),
    u("cm\u{2074}", &["cm4"], 1e4, Dim::SECOND_MOMENT),
    u("m\u{2074}", &["m4"], 1e12, Dim::SECOND_MOMENT),
    u(
        "in\u{2074}",
        &["in4"],
        IN * IN * IN * IN,
        Dim::SECOND_MOMENT,
    ),
    u(
        "ft\u{2074}",
        &["ft4"],
        FT * FT * FT * FT,
        Dim::SECOND_MOMENT,
    ),
    // Mass (kg).
    u("kg", &[], 1.0, Dim::MASS),
    u("g", &[], 1e-3, Dim::MASS),
    u("mg", &[], 1e-6, Dim::MASS),
    u("t", &[], 1e3, Dim::MASS),
    u("lb", &["lbm"], LB, Dim::MASS),
    u("oz", &[], LB / 16.0, Dim::MASS),
    // Time (s).
    u("s", &[], 1.0, Dim::TIME),
    u("ms", &[], 1e-3, Dim::TIME),
    u("min", &[], 60.0, Dim::TIME),
    u("h", &[], 3600.0, Dim::TIME),
    u("s\u{b2}", &["s2"], 1.0, d(0, 0, 2, 0)),
    // Temperature (K).
    u("K", &[], 1.0, Dim::TEMPERATURE),
    scale("degC", &["\u{b0}C"], 1.0, 273.15),
    scale("degF", &["\u{b0}F"], 5.0 / 9.0, 459.67 * 5.0 / 9.0),
    // Force, moment, pressure, energy, power.
    u("N", &[], N, Dim::FORCE),
    u("mN", &[], 1e-3 * N, Dim::FORCE),
    u("kN", &[], 1e3 * N, Dim::FORCE),
    u("MN", &[], 1e6 * N, Dim::FORCE),
    u("lbf", &[], LBF, Dim::FORCE),
    u("kip", &[], 1e3 * LBF, Dim::FORCE),
    u("kgf", &[], G0, Dim::FORCE),
    u("Nm", &[], J, Dim::MOMENT),
    u("Nmm", &[], N, Dim::MOMENT),
    u("Pa", &[], PA, Dim::PRESSURE),
    u("mPa", &[], 1e-3 * PA, Dim::PRESSURE),
    u("kPa", &[], 1e3 * PA, Dim::PRESSURE),
    u("MPa", &[], 1e6 * PA, Dim::PRESSURE),
    u("GPa", &[], 1e9 * PA, Dim::PRESSURE),
    u("bar", &[], 1e5 * PA, Dim::PRESSURE),
    u("mbar", &[], 1e2 * PA, Dim::PRESSURE),
    u("atm", &[], 101_325.0 * PA, Dim::PRESSURE),
    u("psi", &[], LBF / (IN * IN), Dim::PRESSURE),
    u("ksi", &[], 1e3 * LBF / (IN * IN), Dim::PRESSURE),
    u("dB", &[], 1.0, Dim::REAL),
    u("lx", &[], 1.0, Dim::REAL),
    u("klx", &[], 1e3, Dim::REAL),
    u("fc", &[], 1.0 / (FT * FT * 1e-6), Dim::REAL),
    u("lm", &[], 1.0, Dim::REAL),
    u("klm", &[], 1e3, Dim::REAL),
    u("cd", &[], 1.0, Dim::REAL),
    u("kcd", &[], 1e3, Dim::REAL),
    u("J", &[], J, Dim::MOMENT),
    u("mJ", &[], 1e-3 * J, Dim::MOMENT),
    u("kJ", &[], 1e3 * J, Dim::MOMENT),
    u("Btu", &["BTU"], 1055.055_852_62 * J, Dim::MOMENT),
    u("W", &[], J, Dim::POWER),
    u("mW", &[], 1e-3 * J, Dim::POWER),
    u("kW", &[], 1e3 * J, Dim::POWER),
    u("hp", &[], 550.0 * 12.0 * IN * LBF, Dim::POWER),
    // Frequency and speed of rotation.
    u("Hz", &[], 1.0, Dim::FREQUENCY),
    u("kHz", &[], 1e3, Dim::FREQUENCY),
    u("rpm", &[], PI / 30.0, Dim::ANGULAR_VELOCITY),
    // Electricity (A for the current). C and F are left out: too near to
    // degrees.
    u("V", &[], J, Dim::VOLTAGE),
    u("mV", &[], 1e-3 * J, Dim::VOLTAGE),
    u("kV", &[], 1e3 * J, Dim::VOLTAGE),
    u("MV", &[], 1e6 * J, Dim::VOLTAGE),
    u("pC", &[], 1e-12, Dim::CHARGE),
    u("nC", &[], 1e-9, Dim::CHARGE),
    u("uC", &["\u{b5}C", "\u{3bc}C"], 1e-6, Dim::CHARGE),
    u("pF", &[], 1e-12 / J, Dim::CAPACITANCE),
    u("nF", &[], 1e-9 / J, Dim::CAPACITANCE),
    u("uF", &["\u{b5}F", "\u{3bc}F"], 1e-6 / J, Dim::CAPACITANCE),
    u("A", &[], 1.0, Dim::CURRENT),
    u("mA", &[], 1e-3, Dim::CURRENT),
    u("kA", &[], 1e3, Dim::CURRENT),
    // Magnetism.
    u("T", &[], 1.0, Dim::FLUX_DENSITY),
    u("mT", &[], 1e-3, Dim::FLUX_DENSITY),
    u("uT", &["\u{b5}T", "\u{3bc}T"], 1e-6, Dim::FLUX_DENSITY),
    u("Wb", &[], J, Dim::MAGNETIC_FLUX),
    u("mWb", &[], 1e-3 * J, Dim::MAGNETIC_FLUX),
    u(
        "uWb",
        &["\u{b5}Wb", "\u{3bc}Wb"],
        1e-6 * J,
        Dim::MAGNETIC_FLUX,
    ),
    u("H", &[], J, Dim::INDUCTANCE),
    u("mH", &[], 1e-3 * J, Dim::INDUCTANCE),
    u("uH", &["\u{b5}H", "\u{3bc}H"], 1e-6 * J, Dim::INDUCTANCE),
    u("nH", &[], 1e-9 * J, Dim::INDUCTANCE),
    u("ohm", &["\u{3a9}", "\u{2126}"], J, Dim::RESISTANCE),
    u(
        "mohm",
        &["m\u{3a9}", "m\u{2126}"],
        1e-3 * J,
        Dim::RESISTANCE,
    ),
    u(
        "uohm",
        &["\u{b5}\u{3a9}", "\u{3bc}\u{3a9}"],
        1e-6 * J,
        Dim::RESISTANCE,
    ),
    u("kohm", &["k\u{3a9}", "k\u{2126}"], 1e3 * J, Dim::RESISTANCE),
    // Frequencies of electromagnetic waves.
    u("MHz", &[], 1e6, Dim::FREQUENCY),
    u("GHz", &[], 1e9, Dim::FREQUENCY),
    u("THz", &[], 1e12, Dim::FREQUENCY),
];

/// A unit written after a number: a place in the list of units.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct UnitLit(u8);

impl std::fmt::Debug for UnitLit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl UnitLit {
    /// Every unit there is.
    pub fn all() -> impl Iterator<Item = UnitLit> {
        (0..UNITS.len()).map(|i| UnitLit(i as u8))
    }

    fn def(self) -> &'static Def {
        &UNITS[self.0 as usize]
    }

    /// The unit as it is written in a formula.
    pub fn name(self) -> &'static str {
        self.def().name
    }

    /// The unit of a spelling (`in`, `inch`; `m³`, `m3`). Case counts: `mN`
    /// is a millinewton, `MN` a meganewton.
    pub fn from_name(name: &str) -> Option<UnitLit> {
        UnitLit::all().find(|u| u.name() == name || u.def().also.contains(&name))
    }

    /// The factor to the coherent system (mm, radians, kg, s, K).
    pub fn factor(self) -> f64 {
        self.def().factor
    }

    /// The value of `v` of this unit in the coherent system; a point on a
    /// temperature scale is an absolute temperature (`20 °C` is 293.15 K).
    pub fn value(self, v: f64) -> f64 {
        v * self.def().factor + self.def().offset
    }

    /// Does zero of this unit stand for something else than nothing (°C)?
    pub fn is_scale(self) -> bool {
        self.def().offset != 0.0
    }

    pub fn dim(self) -> Dim {
        self.def().dim
    }

    fn named(name: &str) -> UnitLit {
        UnitLit::from_name(name).unwrap_or(UnitLit(0))
    }

    pub(super) fn inch() -> UnitLit {
        UnitLit::named("in")
    }

    pub(super) fn foot() -> UnitLit {
        UnitLit::named("ft")
    }

    pub(super) fn degree() -> UnitLit {
        UnitLit::named("deg")
    }

    pub(super) fn kelvin() -> UnitLit {
        UnitLit::named("K")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spelling_names_one_unit() {
        let mut seen: Vec<&str> = Vec::new();
        for u in UnitLit::all() {
            for name in std::iter::once(&u.name()).chain(u.def().also) {
                assert!(!seen.contains(name), "{name} twice");
                assert_eq!(UnitLit::from_name(name), Some(u), "{name}");
                seen.push(name);
            }
            assert!(u.factor() > 0.0 && u.factor().is_finite());
        }
    }

    #[test]
    fn derived_units_fit_together() {
        let f = |n: &str| UnitLit::from_name(n).unwrap().factor();
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-9, "{a} {b}");
        near(f("MPa"), f("N") / f("mm\u{b2}"));
        near(f("Pa"), f("N") / f("m\u{b2}"));
        near(f("psi"), 6894.757_293_168 * f("Pa"));
        near(f("lbf"), 4.448_221_615_260_5 * f("N"));
        near(f("W"), f("J") / f("s"));
        near(f("J"), f("Nm"));
        near(f("hp"), 745.699_871_582 * f("W"));
        near(f("ft"), 12.0 * f("in"));
        near(f("L"), 1000.0 * f("mL"));
        let c = UnitLit::from_name("\u{b0}C").unwrap();
        assert!((c.value(20.0) - 293.15).abs() < 1e-9);
        let fahrenheit = UnitLit::from_name("degF").unwrap();
        assert!((fahrenheit.value(212.0) - 373.15).abs() < 1e-9);
    }
}
