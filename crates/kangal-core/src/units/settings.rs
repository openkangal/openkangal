// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the units and of how numbers are written, and the
//! number format they make (docs/design/options.md, "Units"). Only
//! quantities some window shows have rows.

use super::{LengthUnit, NumberFormat, Quantity, Style, UnitSystem};
use crate::options::table::UNITS;
use crate::options::{Effect, Options, Row, RowKind, RowValue};

const AREA: &[&str] = &["auto", "mm²", "cm²", "m²", "in²", "ft²"];
const VOLUME: &[&str] = &["auto", "mm³", "cm³", "m³", "L", "in³", "ft³"];
const AREA_SHOWN: &[&str] = &["opt_unit_auto", "mm²", "cm²", "m²", "in²", "ft²"];
const VOLUME_SHOWN: &[&str] = &["opt_unit_auto", "mm³", "cm³", "m³", "L", "in³", "ft³"];
const MASS: &[&str] = &["kg", "g", "t", "lb", "oz"];
const DENSITY: &[&str] = &["kg/m³", "g/cm³", "kg/mm³", "lb/in³", "lb/ft³"];
const INERTIA: &[&str] = &["kg·mm²", "kg·m²", "g·mm²", "lb·in²", "lb·ft²"];
const FORCE: &[&str] = &["N", "kN", "MN", "kgf", "lbf", "kip"];
const PRESSURE: &[&str] = &["MPa", "Pa", "kPa", "GPa", "bar", "psi", "ksi"];
const ENERGY: &[&str] = &["J", "mJ", "kJ", "lbf·in", "lbf·ft"];
const FREQUENCY: &[&str] = &["Hz", "kHz", "MHz"];

const MOMENT: &[&str] = &["N·m", "N·mm", "kN·m", "lbf·in", "lbf·ft"];
const ACCELERATION: &[&str] = &["m/s²", "mm/s²", "in/s²", "ft/s²"];
const SPEED: &[&str] = &["rpm", "rad/s", "deg/s"];
const STIFFNESS: &[&str] = &["N/mm³", "N/m³", "lbf/in³"];
const WARMER: &[&str] = &["K", "°C", "°F"];

const DECIMALS: &[&str] = &["usual", "0", "1", "2", "3", "4", "5", "6"];
const DECIMALS_SHOWN: &[&str] = &["opt_dec_usual", "0", "1", "2", "3", "4", "5", "6"];

const fn choice(names: &'static [&'static str], labels: &'static [&'static str]) -> RowKind {
    RowKind::Choice {
        names,
        labels,
        default: 0,
    }
}

/// A row for the unit of one quantity.
const fn unit(
    key: &'static str,
    stored: &'static str,
    names: &'static [&'static str],
    labels: &'static [&'static str],
) -> Row {
    Row::new(key, stored, &UNITS, "og_units", choice(names, labels)).advanced()
}

/// A row for the decimals of one quantity.
const fn decimals(key: &'static str, stored: &'static str, group: &'static str) -> Row {
    Row::new(key, stored, &UNITS, group, choice(DECIMALS, DECIMALS_SHOWN)).advanced()
}

/// The unit rows of the quantities that have a table of units.
static UNIT_ROWS: [(Quantity, Row); 14] = [
    (
        Quantity::Area,
        unit("o_unit_area", "unit_area", AREA, AREA_SHOWN),
    ),
    (
        Quantity::Volume,
        unit("o_unit_volume", "unit_volume", VOLUME, VOLUME_SHOWN),
    ),
    (Quantity::Mass, unit("o_unit_mass", "unit_mass", MASS, MASS)),
    (
        Quantity::Density,
        unit("o_unit_density", "unit_density", DENSITY, DENSITY),
    ),
    (
        Quantity::Inertia,
        unit("o_unit_inertia", "unit_inertia", INERTIA, INERTIA),
    ),
    (
        Quantity::Force,
        unit("o_unit_force", "unit_force", FORCE, FORCE),
    ),
    (
        Quantity::Pressure,
        unit("o_unit_pressure", "unit_pressure", PRESSURE, PRESSURE),
    ),
    (
        Quantity::Energy,
        unit("o_unit_energy", "unit_energy", ENERGY, ENERGY),
    ),
    (
        Quantity::Frequency,
        unit("o_unit_frequency", "unit_frequency", FREQUENCY, FREQUENCY),
    ),
    (
        Quantity::Moment,
        unit("o_unit_moment", "unit_moment", MOMENT, MOMENT),
    ),
    (
        Quantity::Acceleration,
        unit(
            "o_unit_acceleration",
            "unit_acceleration",
            ACCELERATION,
            ACCELERATION,
        ),
    ),
    (
        Quantity::AngularVelocity,
        unit("o_unit_speed", "unit_speed", SPEED, SPEED),
    ),
    (
        Quantity::Stiffness,
        unit("o_unit_stiffness", "unit_stiffness", STIFFNESS, STIFFNESS),
    ),
    (
        Quantity::TemperatureDifference,
        unit("o_unit_warmer", "unit_warmer", WARMER, WARMER),
    ),
];

static TYPED: [(Quantity, Row); 2] = [
    (
        Quantity::Length,
        decimals("o_typed_length", "typed_length_decimals", "og_typed"),
    ),
    (
        Quantity::Angle,
        decimals("o_typed_angle", "typed_angle_decimals", "og_typed"),
    ),
];

static COMPUTED: [(Quantity, Row); 12] = [
    (
        Quantity::Length,
        decimals("o_read_length", "read_length_decimals", "og_computed"),
    ),
    (
        Quantity::Angle,
        decimals("o_read_angle", "read_angle_decimals", "og_computed"),
    ),
    (
        Quantity::Area,
        decimals("o_read_area", "read_area_decimals", "og_computed"),
    ),
    (
        Quantity::Volume,
        decimals("o_read_volume", "read_volume_decimals", "og_computed"),
    ),
    (
        Quantity::Mass,
        decimals("o_read_mass", "read_mass_decimals", "og_computed"),
    ),
    (
        Quantity::Density,
        decimals("o_read_density", "read_density_decimals", "og_computed"),
    ),
    (
        Quantity::Inertia,
        decimals("o_read_inertia", "read_inertia_decimals", "og_computed"),
    ),
    (
        Quantity::Force,
        decimals("o_read_force", "read_force_decimals", "og_computed"),
    ),
    (
        Quantity::Pressure,
        decimals("o_read_pressure", "read_pressure_decimals", "og_computed"),
    ),
    (
        Quantity::Energy,
        decimals("o_read_energy", "read_energy_decimals", "og_computed"),
    ),
    (
        Quantity::Frequency,
        decimals("o_read_frequency", "read_frequency_decimals", "og_computed"),
    ),
    (
        Quantity::Moment,
        decimals("o_read_moment", "read_moment_decimals", "og_computed"),
    ),
];

static TRAILING: Row = Row::new(
    "o_trailing_zeros",
    "trailing_zeros",
    &UNITS,
    "og_writing",
    RowKind::Flag(false),
);

/// The decimal sign of the numbers shown.
///
/// Decision: it is the person's own setting, like the unit system beside which
/// it is offered. It is not the document's: a document opened by two people is
/// to be read by each in the way they are used to. It is not taken from the
/// computer either: the program then looks the same on every one, and a
/// picture or an instruction made on one fits the others. A point until the
/// person chooses otherwise, as in files, formulas and macros.
pub static SIGN: Row = Row::new(
    "o_decimal_sign",
    "decimal_sign",
    &UNITS,
    "og_units",
    choice(&["point", "comma"], SIGNS),
);

/// The choices of [`SIGN`], for a dialog that offers it beside the units.
pub const SIGNS: &[&str] = &["opt_sign_point", "opt_sign_comma"];

/// The one of [`SIGNS`] that `o` has.
pub fn sign(o: &Options) -> usize {
    o.choice(&SIGN)
}

/// Chooses one of [`SIGNS`]; one that an administrator set stays.
pub fn choose_sign(o: &mut Options, sign: usize) {
    let _ = o.set(&SIGN, &RowValue::Choice(sign.min(SIGNS.len() - 1)));
}

static FRACTION: Row = Row::new(
    "o_inch_fraction",
    "inch_fraction",
    &UNITS,
    "og_writing",
    choice(
        &["0", "2", "4", "8", "16", "32", "64", "128"],
        &[
            "opt_fraction_none",
            "1/2",
            "1/4",
            "1/8",
            "1/16",
            "1/32",
            "1/64",
            "1/128",
        ],
    ),
)
.shown(|o| {
    let shown = format(o, false).length;
    matches!(shown, LengthUnit::Inch | LengthUnit::FootInch)
});

const POWER: RowKind = RowKind::Whole {
    default: 0,
    min: 0,
    max: 12,
};

static LARGE: Row =
    Row::new("o_power_large", "power_large", &UNITS, "og_writing", POWER).advanced();
static SMALL: Row =
    Row::new("o_power_small", "power_small", &UNITS, "og_writing", POWER).advanced();

/// A unit system: every unit of these at once.
struct System {
    length: LengthUnit,
    /// By [`UNIT_ROWS`].
    units: [&'static str; 14],
}

/// By [`UnitSystem::ALL`].
const SYSTEMS: [System; 5] = [
    System {
        length: LengthUnit::Mm,
        units: [
            "auto", "auto", "kg", "kg/m³", "kg·mm²", "N", "MPa", "J", "Hz", "N·m", "m/s²", "rpm",
            "N/mm³", "K",
        ],
    },
    System {
        length: LengthUnit::M,
        units: [
            "auto", "auto", "kg", "kg/m³", "kg·m²", "N", "Pa", "J", "Hz", "N·m", "m/s²", "rpm",
            "N/m³", "K",
        ],
    },
    System {
        length: LengthUnit::Cm,
        units: [
            "auto", "auto", "g", "g/cm³", "g·mm²", "N", "bar", "J", "Hz", "N·m", "m/s²", "rpm",
            "N/mm³", "K",
        ],
    },
    System {
        length: LengthUnit::Inch,
        units: [
            "auto", "auto", "lb", "lb/in³", "lb·in²", "lbf", "psi", "lbf·in", "Hz", "lbf·in",
            "in/s²", "rpm", "lbf/in³", "°F",
        ],
    },
    System {
        length: LengthUnit::FootInch,
        units: [
            "auto", "auto", "lb", "lb/ft³", "lb·ft²", "lbf", "psi", "lbf·ft", "Hz", "lbf·ft",
            "ft/s²", "rpm", "lbf/in³", "°F",
        ],
    },
];

/// Every unit at once; "own" while the units are of no system.
static SYSTEM: Row = Row::new(
    "o_unit_system",
    "unit_system",
    &UNITS,
    "og_units",
    choice(
        &["mm", "m", "cm", "in", "ft-in", "own"],
        &[
            "opt_system_mm",
            "opt_system_m",
            "opt_system_cm",
            "opt_system_in",
            "opt_system_ft",
            "opt_system_own",
        ],
    ),
)
.over(read_system, write_system);

/// The units a new document keeps from the start.
pub static NEW_UNITS: Row = Row::new(
    "o_new_units",
    "new_units",
    &UNITS,
    "og_units",
    choice(
        &["none", "mm", "m", "cm", "in", "ft-in"],
        &[
            "opt_units_person",
            "opt_system_mm",
            "opt_system_m",
            "opt_system_cm",
            "opt_system_in",
            "opt_system_ft",
        ],
    ),
)
.effect(Effect::NewDocuments);

/// The units [`NEW_UNITS`] gives a new document.
pub fn of_new_documents(o: &Options) -> Option<UnitSystem> {
    UnitSystem::from_name(name_of(o, &NEW_UNITS))
}

fn read_system(o: &Options) -> RowValue {
    let now = UNIT_ROWS.each_ref().map(|(_, r)| name_of(o, r));
    let found = SYSTEMS
        .iter()
        .position(|s| s.length == o.length_unit && s.units == now);
    RowValue::Choice(found.unwrap_or(SYSTEMS.len()))
}

fn write_system(o: &mut Options, value: &RowValue) {
    let RowValue::Choice(i) = value else { return };
    let Some(system) = SYSTEMS.get(*i) else {
        return;
    };
    // `set` refuses a unit the administrator locked: it stays.
    o.length_unit = system.length;
    for ((_, row), name) in UNIT_ROWS.iter().zip(system.units) {
        set_name(o, row, name);
    }
    // Three decimals of a metre are a millimetre: too coarse to work with.
    let fine = "6";
    for row in [&TYPED[0].1, &COMPUTED[0].1] {
        if system.length == LengthUnit::M {
            set_name(o, row, fine);
        } else if name_of(o, row) == fine {
            set_name(o, row, DECIMALS[0]);
        }
    }
}

fn name_of(o: &Options, row: &Row) -> &'static str {
    match row.kind {
        RowKind::Choice { names, .. } => names.get(o.choice(row)).copied().unwrap_or(""),
        _ => "",
    }
}

fn set_name(o: &mut Options, row: &Row, name: &str) {
    if let RowKind::Choice { names, .. } = row.kind {
        if let Some(i) = names.iter().position(|n| *n == name) {
            let _ = o.set(row, &RowValue::Choice(i));
        }
    }
}

const fn whole_decimals(
    key: &'static str,
    stored: &'static str,
    default: usize,
    group: &'static str,
) -> Row {
    Row::new(
        key,
        stored,
        &UNITS,
        group,
        RowKind::Whole {
            default: default as i64,
            min: 0,
            max: Options::MAX_DECIMALS as i64,
        },
    )
}

/// The settings of the Units page.
pub static ROWS: &[Row] = &[
    SYSTEM,
    SIGN,
    NEW_UNITS,
    Row::new(
        "o_length_unit",
        "length_unit",
        &UNITS,
        "og_units",
        choice(
            LengthUnit::NAMES,
            &[
                "opt_unit_mm",
                "opt_unit_inch",
                "opt_unit_ftin",
                "opt_unit_ft",
                "opt_unit_thou",
                "opt_unit_yd",
                "opt_unit_nm",
                "opt_unit_um",
                "opt_unit_cm",
                "opt_unit_dm",
                "opt_unit_m",
                "opt_unit_km",
            ],
        ),
    ),
    Row::new(
        "o_angle_unit",
        "angle_unit",
        &UNITS,
        "og_units",
        choice(
            super::AngleUnit::NAMES,
            &[
                "opt_unit_deg",
                "opt_unit_rad",
                "opt_unit_dms",
                "opt_unit_grad",
                "opt_unit_turn",
            ],
        ),
    ),
    UNIT_ROWS[0].1,
    UNIT_ROWS[1].1,
    UNIT_ROWS[2].1,
    UNIT_ROWS[3].1,
    UNIT_ROWS[4].1,
    UNIT_ROWS[5].1,
    UNIT_ROWS[6].1,
    UNIT_ROWS[7].1,
    UNIT_ROWS[8].1,
    UNIT_ROWS[9].1,
    UNIT_ROWS[10].1,
    UNIT_ROWS[11].1,
    UNIT_ROWS[12].1,
    UNIT_ROWS[13].1,
    TRAILING,
    FRACTION,
    LARGE,
    SMALL,
    whole_decimals(
        "o_field_decimals",
        "field_decimals",
        crate::command::FIELD_DECIMALS,
        "og_typed",
    ),
    TYPED[0].1,
    TYPED[1].1,
    whole_decimals(
        "o_reading_decimals",
        "reading_decimals",
        crate::command::READING_DECIMALS,
        "og_computed",
    ),
    COMPUTED[0].1,
    COMPUTED[1].1,
    COMPUTED[2].1,
    COMPUTED[3].1,
    COMPUTED[4].1,
    COMPUTED[5].1,
    COMPUTED[6].1,
    COMPUTED[7].1,
    COMPUTED[8].1,
    COMPUTED[9].1,
    COMPUTED[10].1,
    COMPUTED[11].1,
];

/// The number format of the options: of typed values, or of `computed` ones.
/// The units a document keeps go before the user's own; how numbers are
/// written, the decimals and the unit of angles stay the user's.
pub fn format(o: &Options, computed: bool) -> NumberFormat {
    let kept = o.document_units.map(|u| &SYSTEMS[u as usize]);
    let mut f = NumberFormat {
        length: kept.map_or(o.length_unit, |s| s.length),
        angle: o.angle_unit,
        decimals: if computed {
            o.reading_decimals
        } else {
            o.field_decimals
        },
        style: Style {
            trailing_zeros: o.flag(&TRAILING),
            // A command that asks whether the format changed sees who reads.
            comma: sign(o) == 1 && !super::reader::is_program(),
            fraction: name_of(o, &FRACTION).parse().unwrap_or(0),
            large: o.whole(&LARGE) as u8,
            small: o.whole(&SMALL) as u8,
        },
        ..Default::default()
    };
    for (i, (q, row)) in UNIT_ROWS.iter().enumerate() {
        // "auto" is the first of an area's and a volume's list; the others
        // start with their usual unit, which is the first of the table.
        let at = match (kept, row.kind) {
            (Some(s), RowKind::Choice { names, .. }) => {
                names.iter().position(|n| *n == s.units[i]).unwrap_or(0)
            }
            _ => o.choice(row),
        } as u8;
        let follows = matches!(q, Quantity::Area | Quantity::Volume);
        f.units[q.index()] = if follows { at } else { at + 1 };
    }
    let own: &[(Quantity, Row)] = if computed { &COMPUTED } else { &TYPED };
    for (q, row) in own {
        f.decimals_of[q.index()] = o.choice(row).checked_sub(1).map(|d| d as u8);
    }
    // The decimals of a length that go with metres (`write_system`) come and
    // go with them.
    if let Some(s) = kept {
        let at = Quantity::Length.index();
        if s.length == LengthUnit::M {
            f.decimals_of[at] = f.decimals_of[at].or(Some(6));
        } else if o.length_unit == LengthUnit::M {
            f.decimals_of[at] = None;
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_name_the_units_of_the_table() {
        for (q, row) in &UNIT_ROWS {
            let RowKind::Choice { names, labels, .. } = row.kind else {
                panic!("{} is no choice", row.key)
            };
            let units: Vec<&str> = q.units().iter().map(|u| u.name).collect();
            let named: Vec<&str> = names.iter().copied().filter(|n| *n != "auto").collect();
            assert_eq!(named, units, "{q:?}");
            assert_eq!(names.len(), labels.len());
        }
    }

    #[test]
    fn a_unit_system_sets_every_unit_and_is_recognised() {
        let mut o = Options::default();
        assert_eq!(o.choice(&SYSTEM), 0);
        o.set(&SYSTEM, &RowValue::Choice(3)).unwrap();
        assert_eq!(o.length_unit, LengthUnit::Inch);
        assert_eq!(o.choice(&SYSTEM), 3);
        let f = o.number_format();
        assert_eq!(f.text(Quantity::Mass, 0.453_592_37), "1 lb");
        assert_eq!(f.text(Quantity::Area, 645.16), "1 in\u{b2}");
        // One other unit, and the units are the user's own.
        set_name(&mut o, &UNIT_ROWS[2].1, "kg");
        assert_eq!(o.choice(&SYSTEM), SYSTEMS.len());
        o.reset_row(&SYSTEM);
        assert_eq!(o, Options::default());
    }

    #[test]
    fn the_decimal_sign_is_of_no_unit_system_and_a_point_at_first() {
        let mut o = Options::default();
        assert_eq!(o.number_format().text(Quantity::Real, 1234.5), "1234.5");
        choose_sign(&mut o, 1);
        for system in 0..SYSTEMS.len() {
            o.set(&SYSTEM, &RowValue::Choice(system)).unwrap();
            assert_eq!(o.number_format().text(Quantity::Real, 1234.5), "1234,5");
        }
        // Nor of a document with units of its own.
        o.document_units = Some(UnitSystem::Inch);
        assert_eq!(o.number_format().text(Quantity::Real, 1234.5), "1234,5");
    }

    #[test]
    fn metres_get_decimals_enough_and_lose_them_again() {
        let mut o = Options::default();
        o.set(&SYSTEM, &RowValue::Choice(1)).unwrap();
        assert_eq!(
            o.number_format().text(Quantity::Length, 12.345),
            "0.012345 m"
        );
        o.set(&SYSTEM, &RowValue::Choice(0)).unwrap();
        assert_eq!(o, Options::default());
    }

    #[test]
    fn decimals_of_one_quantity_leave_the_others() {
        let mut o = Options::default();
        set_name(&mut o, &COMPUTED[0].1, "1");
        let r = o.reading_format();
        assert_eq!(r.text(Quantity::Length, 1.234_56), "1.2 mm");
        assert_eq!(r.text(Quantity::Area, 1.234_56), "1.2346 mm\u{b2}");
        assert_eq!(
            o.number_format().text(Quantity::Length, 1.234_56),
            "1.235 mm"
        );
    }

    /// A document in inches shows inches to everybody, and the settings stay
    /// as they are.
    #[test]
    fn the_units_of_a_document_go_before_the_users_own() {
        for person in 0..SYSTEMS.len() {
            let mut o = Options::default();
            write_system(&mut o, &RowValue::Choice(person));
            for units in UnitSystem::ALL {
                o.document_units = Some(units);
                let mut own = Options::default();
                write_system(&mut own, &RowValue::Choice(units as usize));
                for computed in [false, true] {
                    assert_eq!(format(&o, computed), format(&own, computed));
                }
            }
            o.document_units = None;
            assert_eq!(read_system(&o), RowValue::Choice(person));
        }
    }
}
