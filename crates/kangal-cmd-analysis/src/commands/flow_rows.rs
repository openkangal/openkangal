// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a flow as rows of the dialog and as lines of the report
//! (docs/design/flow-case.md).

mod cells;
mod eddies;
mod fluid;
mod gas;
mod onset;
mod rounds;
mod shear;
mod shine;
mod ways;

pub(super) use fluid::quantity_of;

use super::flow_air_rows as air;
use super::flow_carried_rows as carried;
use super::flow_fire_rows as fire;
use super::flow_grain_rows as grains;
use super::flow_ice_rows as ice;
use super::flow_time_rows as steps;
use crate::analysis::{Flowing, StandsOn, StudyKind, Toward};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const IS_FLUID: &str = "f_ana_is_fluid";
const SPEED: &str = "f_ana_stream_speed";
const TOWARD: &str = "f_ana_toward";
const STANDS_ON: &str = "f_ana_stands_on";
/// How far the stream is turned up and to its left.
const ANGLES: [&str; 2] = ["f_ana_stream_climb", "f_ana_stream_turn"];
const MIRROR: &str = "f_ana_mirror";
/// None, and then as [`Toward::KEYS`].
const MIRRORS: &[&str] = &[
    "ana_mirror_none",
    "ana_toward_x",
    "ana_toward_y",
    "ana_toward_z",
    "ana_toward_neg_x",
    "ana_toward_neg_y",
    "ana_toward_neg_z",
];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn number(key: &'static str, value: f64) -> Field {
    row(key, FieldValue::Number(value))
}

/// The choice of `own` among `all`.
fn choice<T: PartialEq>(
    key: &'static str,
    options: &'static [&'static str],
    all: &[T],
    own: T,
) -> Field {
    let selected = all.iter().position(|v| *v == own).unwrap_or(0);
    row(key, FieldValue::Choice { options, selected })
}

pub(super) fn rows(kind: StudyKind) -> Vec<Field> {
    let Some(own) = kind.flowing() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stands = false;
    match kind {
        StudyKind::FlowThrough(p) => out.push(row(IS_FLUID, FieldValue::Bool(p.is_fluid))),
        StudyKind::FlowAround(a) => {
            stands = a.stands_on != StandsOn::Nothing;
            out.extend([
                number(SPEED, a.speed),
                choice(TOWARD, Toward::KEYS, &Toward::ALL, a.toward),
                number(ANGLES[0], a.angles[0]),
                number(ANGLES[1], a.angles[1]),
                choice(STANDS_ON, StandsOn::KEYS, &StandsOn::ALL, a.stands_on),
                row(
                    MIRROR,
                    FieldValue::Choice {
                        options: MIRRORS,
                        selected: a.mirror.map_or(0, |m| m.index() + 1),
                    },
                ),
            ]);
        }
        _ => {}
    }
    fluid::rows(&own, &mut out);
    let through = matches!(kind, StudyKind::FlowThrough(_));
    gas::rows(&own, through, &mut out);
    if matches!(kind, StudyKind::FlowThrough(_)) {
        fire::rows(&own, &mut out);
    }
    if matches!(kind, StudyKind::FlowAround(_)) {
        onset::rows(&own, &mut out);
    }
    ways::rows(&own, stands, &mut out);
    cells::rows(&own, is_hollow(kind), &mut out);
    let around = matches!(kind, StudyKind::FlowAround(_));
    carried::rows(&own, around, &mut out);
    air::rows(&own, !around, &mut out);
    out
}

/// Is the fluid in the hollow of bodies?
fn is_hollow(kind: StudyKind) -> bool {
    matches!(kind, StudyKind::FlowThrough(p) if !p.is_fluid)
}

/// Puts `value` of row `key` into `kind`, when it is a flow.
pub(super) fn set(kind: &mut StudyKind, key: &str, value: FieldValue) {
    match (&mut *kind, key, value) {
        (StudyKind::FlowThrough(p), IS_FLUID, FieldValue::Bool(on)) => p.is_fluid = on,
        (StudyKind::FlowAround(a), SPEED, FieldValue::Number(v)) if v >= 0.0 && v.is_finite() => {
            a.speed = v;
        }
        (StudyKind::FlowAround(a), TOWARD, FieldValue::Choice { selected, .. }) => {
            a.toward = Toward::ALL.get(selected).copied().unwrap_or(a.toward);
        }
        (StudyKind::FlowAround(a), STANDS_ON, FieldValue::Choice { selected, .. }) => {
            a.stands_on = StandsOn::ALL.get(selected).copied().unwrap_or(a.stands_on);
        }
        (StudyKind::FlowAround(a), key, FieldValue::Number(v)) if ANGLES.contains(&key) => {
            if v.abs() < 90.0 {
                a.angles[usize::from(key == ANGLES[1])] = v;
            }
        }
        (StudyKind::FlowAround(a), MIRROR, FieldValue::Choice { selected, .. }) => {
            a.mirror = (selected.checked_sub(1)).and_then(|i| Toward::ALL.get(i).copied());
        }
        _ => {}
    }
    if let Some(own) = kind.flowing_mut() {
        set_flowing(own, key, value);
        fire::set(own, key, value);
        air::set(own, key, value);
    }
}

fn set_flowing(own: &mut Flowing, key: &str, value: FieldValue) {
    carried::set(own, key, value);
    fluid::set(own, key, value);
    gas::set(own, key, value);
    shear::set(own, key, value);
    shine::set(own, key, value);
    ways::set(own, key, value);
    cells::set(own, key, value);
    onset::set(own, key, value);
}

/// The settings in words: the text key of each, and its value.
pub(super) fn said(kind: StudyKind, f: &NumberFormat, lang: Lang) -> Vec<(&'static str, String)> {
    let Some(own) = kind.flowing() else {
        return Vec::new();
    };
    let number = |v| f.result_number(Quantity::Real, v);
    let word = |key: &str| tr(lang, key).to_owned();
    let mut out = Vec::new();
    if let StudyKind::FlowAround(a) = kind {
        out.push((SPEED, number(a.speed)));
        out.push((TOWARD, word(Toward::KEYS[a.toward.index()])));
        let turned = ANGLES.into_iter().zip(a.angles).filter(|t| t.1 != 0.0);
        out.extend(turned.map(|(key, v)| (key, number(v))));
        out.push((STANDS_ON, word(StandsOn::KEYS[a.stands_on as usize])));
        out.extend(a.mirror.map(|m| (MIRROR, word(Toward::KEYS[m.index()]))));
    }
    fluid::said(&own, f, lang, &mut out);
    let through = matches!(kind, StudyKind::FlowThrough(_));
    gas::said(&own, through, (f, lang), &mut out);
    out.extend(fire::said(&own, lang));
    if matches!(kind, StudyKind::FlowAround(_)) {
        onset::said(&own, f, lang, &mut out);
    }
    ways::said(&own, f, lang, &mut out);
    cells::said(&own, is_hollow(kind), (f, lang), &mut out);
    out.extend((own.time.iter()).flat_map(|t| steps::said(t, !own.fast, f, lang)));
    out.extend(grains::said(&own, f, lang));
    if matches!(kind, StudyKind::FlowAround(_)) {
        out.extend(ice::said(&own, f, lang));
    }
    out.extend(air::said(&own, f, lang));
    out
}

#[cfg(test)]
mod tests {
    use super::fluid::{DEGREES, HEIGHT, PRESSURE};
    use super::ways::CELL_SIZE;
    use super::*;
    use crate::analysis::{
        Critical, FlowBending, FlowClosing, FlowGas, FlowGrains, FlowHeat, FlowIce, FlowListener,
        FlowModel, FlowOnset, FlowOverTime, FlowPace, FlowRefine, FlowSection, FlowShine,
        FlowSlice, FlowSun, GasLaw, GrainAtWall, GrainSpread, Medium, OwnFluid, StreamAround,
        SunBy, SunHere, ThroughFlow,
    };

    /// Every row can be set, and comes back with the value.
    #[test]
    fn a_row_shows_what_was_typed_into_it() {
        let mut through = ThroughFlow::USUAL;
        through.flow.medium = Medium::Own(OwnFluid::USUAL);
        through.flow.heat = FlowHeat::Rising;
        through.flow.time = Some(FlowOverTime::USUAL);
        through.flow.carries = Some(1e-9);
        through.flow.grains = Some(FlowGrains {
            spread: Some(GrainSpread::about(50.0)),
            at_walls: GrainAtWall::of_index(1),
            ..FlowGrains::USUAL
        });
        let around = StreamAround {
            stands_on: StandsOn::Floor,
            ..StreamAround::USUAL
        };
        let mut tuned = around;
        tuned.flow.eddies.model = FlowModel::ALL[2];
        tuned.flow.time = Some(FlowOverTime {
            pace: FlowPace::Usual,
            means_from: Some(0.5),
            tone: Some(50.0),
            place: Some([0.0; 3]),
            listener: Some(FlowListener {
                slice: Some(FlowSlice::USUAL),
                ..FlowListener::USUAL
            }),
            ..FlowOverTime::USUAL
        });
        tuned.flow.section = FlowSection::of_index(1);
        tuned.flow.across = Some(8);
        tuned.flow.ice = Some(FlowIce {
            evenness: Some(3.0),
            nose: Some(20.0),
            body_at: Some(-5.0),
            ..FlowIce::USUAL
        });
        let mut closed = ThroughFlow::USUAL;
        closed.flow.section = FlowSection::of_index(2);
        closed.flow.bending = Some(FlowBending::USUAL);
        closed.flow.refine = Some(FlowRefine::USUAL);
        closed.flow.closing = Some(FlowClosing::USUAL);
        let (mut found, mut behind) = (around, around);
        found.flow.eddies.onset = FlowOnset::of_index(2);
        behind.flow.eddies.onset = FlowOnset::of_index(1);
        let mut dense = ThroughFlow::USUAL;
        // Water is pressed together by nothing.
        dense.flow.medium = Medium::Air;
        dense.flow.fast = true;
        dense.flow.time = Some(FlowOverTime::USUAL);
        dense.flow.gas = FlowGas {
            law: GasLaw::Dense(Critical::AIR),
            quiet: Some(0.25),
        };
        let mut eddying = ThroughFlow::USUAL;
        eddying.flow.time = Some(FlowOverTime::USUAL);
        eddying.flow.eddies.model = FlowModel::ALL[4];
        let mut sunny = ThroughFlow::USUAL;
        sunny.flow.heat = FlowHeat::Carried;
        sunny.flow.shine = Some(FlowShine {
            around: Some(10.0),
            sun: Some(FlowSun::USUAL),
            ..FlowShine::USUAL
        });
        let mut placed = sunny;
        placed.flow.shine = placed.flow.shine.map(|s| FlowShine {
            sun: Some(FlowSun {
                by: SunBy::Place(SunHere::USUAL),
                ..FlowSun::USUAL
            }),
            ..s
        });
        for kind in [
            StudyKind::FlowThrough(eddying),
            StudyKind::FlowThrough(sunny),
            StudyKind::FlowThrough(placed),
            StudyKind::FlowThrough(dense),
            StudyKind::FlowAround(found),
            StudyKind::FlowAround(behind),
            StudyKind::FlowThrough(through),
            StudyKind::FlowThrough(closed),
            StudyKind::FlowAround(around),
            StudyKind::FlowAround(tuned),
        ] {
            // The height is told in whole metres, from the pressure.
            for f in rows(kind).into_iter().filter(|f| f.key != HEIGHT) {
                let typed = match f.value {
                    // The parts of a speed a wall leaves are 1 at most.
                    FieldValue::Number(v) if v <= 1.0 && f.key.starts_with("f_ana_grain") => {
                        FieldValue::Number(0.25)
                    }
                    FieldValue::Number(_) if f.key == super::gas::ACENTRIC => {
                        FieldValue::Number(0.25)
                    }
                    // Parts of the light, and of a cell.
                    FieldValue::Number(_)
                        if [
                            super::shine::WALLS,
                            super::shine::CLOUDS,
                            super::shine::TAKES,
                            super::shine::THROUGH,
                            super::eddies::SMALL,
                        ]
                        .contains(&f.key) =>
                    {
                        FieldValue::Number(0.25)
                    }
                    // Within the range of each factor.
                    FieldValue::Number(_) if super::eddies::FACTORS.contains(&f.key) => {
                        FieldValue::Number(0.9)
                    }
                    FieldValue::Number(_) => FieldValue::Number(4.5),
                    FieldValue::Length(_) => FieldValue::Length(7.5),
                    FieldValue::Bool(b) => FieldValue::Bool(!b),
                    FieldValue::Integer { min, max, .. } => FieldValue::Integer {
                        value: max - 1,
                        min,
                        max,
                    },
                    FieldValue::Choice { options, .. } => FieldValue::Choice {
                        options,
                        selected: 1,
                    },
                    other => panic!("{other:?}"),
                };
                let mut changed = kind;
                set(&mut changed, f.key, typed);
                let all = rows(changed);
                let now = all.iter().find(|r| r.key == f.key);
                let same = match (now.map(|r| r.value), typed) {
                    (Some(FieldValue::Number(a)), FieldValue::Number(b)) => (a - b).abs() < 1e-9,
                    (now, typed) => now == Some(typed),
                };
                assert!(same, "{}", f.key);
            }
        }
    }

    #[test]
    fn nothing_that_cannot_be_is_taken() {
        let mut kind = StudyKind::FlowAround(StreamAround::USUAL);
        let before = kind;
        for (key, value) in [
            (SPEED, FieldValue::Number(-1.0)),
            (PRESSURE, FieldValue::Number(0.0)),
            (DEGREES, FieldValue::Number(f64::NAN)),
            (CELL_SIZE, FieldValue::Length(-2.0)),
        ] {
            set(&mut kind, key, value);
        }
        assert_eq!(kind, before);
    }
}
