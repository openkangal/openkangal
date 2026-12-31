// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Results that say what the picture shows and how: one place
//! for showing them and for taking what the user set.

use super::super::analysis_cut::Cut;
use super::{form_choices, yielding};
use crate::analysis::{
    Arrows, Beyond, Colours, FieldId, Picture, Shown, Shows, Support, DROP_FILM, GRAIN_WORN,
    ICE_FROZEN, ICE_SHARE, ICE_THICK, ICE_WALL, ICE_WATER, LIFE_TURN,
};
use crate::analysis_fields::Step;
use crate::analysis_session::pick_of_support;
use crate::command::{Field, FieldValue, Pick};
use crate::picture::{has_values, Scene, Solved};
use glam::DVec3;

/// What can be shown of a static case, those with stresses first, and
/// their names.
const SHOWN: [Shown; 18] = [
    Shown::VonMises,
    Shown::Tresca,
    Shown::PrincipalMax,
    Shown::PrincipalMid,
    Shown::PrincipalMin,
    Shown::Stress(0),
    Shown::Stress(1),
    Shown::Stress(2),
    Shown::Stress(5),
    Shown::Stress(3),
    Shown::Stress(4),
    Shown::Safety,
    Shown::Displacement,
    Shown::Along(0),
    Shown::Along(1),
    Shown::Along(2),
    Shown::Mesh,
    Shown::Part,
];
const NAMES: &[&str] = &[
    "ana_show_von_mises",
    "ana_show_tresca",
    "ana_show_principal_max",
    "ana_show_principal_mid",
    "ana_show_principal_min",
    "ana_show_xx",
    "ana_show_yy",
    "ana_show_zz",
    "ana_show_xy",
    "ana_show_yz",
    "ana_show_xz",
    "ana_show_safety",
    "ana_show_displacement",
    "ana_show_x",
    "ana_show_y",
    "ana_show_z",
    "ana_show_mesh",
    "ana_show_none",
];
/// Where those without stresses begin, and those without values.
const NO_STRESS: usize = 12;
const NO_VALUES: usize = 16;

/// What can be shown of a response case; the first five have values.
const LARGEST: &[Shown] = &[
    Shown::VonMises,
    Shown::Displacement,
    Shown::Along(0),
    Shown::Along(1),
    Shown::Along(2),
    Shown::Mesh,
    Shown::Part,
];
const LARGEST_NAMES: &[&str] = &[
    "ana_show_von_mises",
    "ana_show_displacement",
    "ana_show_x",
    "ana_show_y",
    "ana_show_z",
    "ana_show_mesh",
    "ana_show_none",
];
const LARGEST_VALUES: usize = 5;

/// What can be shown of a study of heat; the first two have values.
const HEAT: &[Shown] = &[
    Shown::Temperature,
    Shown::HeatFlux,
    Shown::Mesh,
    Shown::Part,
];
const HEAT_NAMES: &[&str] = &[
    "ana_show_temperature",
    "ana_show_heat_flux",
    "ana_show_mesh",
    "ana_show_none",
];
const HEAT_VALUES: usize = 2;

/// With a current: the last picture of it is that of a study over time, whose
/// other moments have none.
const CURRENT: &[Shown] = &[
    Shown::Temperature,
    Shown::HeatFlux,
    Shown::Voltage,
    Shown::Current,
    Shown::Mesh,
    Shown::Part,
];
const CURRENT_NAMES: &[&str] = &[
    "ana_show_temperature",
    "ana_show_heat_flux",
    "ana_show_voltage",
    "ana_show_current",
    "ana_show_mesh",
    "ana_show_none",
];
const CURRENT_VALUES: usize = 4;

/// What can be shown of a fatigue case; the first three have values.
const LIFE: &[Shown] = &[
    Shown::FatigueSafety,
    Shown::Life,
    Shown::Damage,
    Shown::Mesh,
    Shown::Part,
];
const LIFE_NAMES: &[&str] = &[
    "ana_fatigue_safety",
    "ana_life",
    "ana_damage",
    "ana_show_mesh",
    "ana_show_none",
];
const LIFE_VALUES: usize = 3;

/// The same where the directions of the stress can turn.
const TURNING: &[Shown] = &[
    Shown::FatigueSafety,
    Shown::Life,
    Shown::Damage,
    Shown::Form(FieldId(&LIFE_TURN)),
    Shown::Mesh,
    Shown::Part,
];
const TURNING_NAMES: &[&str] = &[
    "ana_fatigue_safety",
    "ana_life",
    "ana_damage",
    "ana_life_turn",
    "ana_show_mesh",
    "ana_show_none",
];
const TURNING_VALUES: usize = 4;

/// What can be shown of a flow; all but the last two have values.
const FLOW: &[Shown] = &[
    Shown::Speed,
    Shown::Mach,
    Shown::Share,
    Shown::Unburnt,
    Shown::Gas(0),
    Shown::Gas(1),
    Shown::Gas(2),
    Shown::Age,
    Shown::Felt,
    Shown::FlowPressure,
    Shown::WallShear,
    Shown::Temperature,
    Shown::HeatFlux,
    Shown::Film,
    Shown::Form(FieldId(&GRAIN_WORN)),
    Shown::Form(FieldId(&DROP_FILM)),
    Shown::Form(FieldId(&ICE_THICK)),
    Shown::Form(FieldId(&ICE_SHARE)),
    Shown::Form(FieldId(&ICE_FROZEN)),
    Shown::Form(FieldId(&ICE_WATER)),
    Shown::Form(FieldId(&ICE_WALL)),
    Shown::Mesh,
    Shown::Part,
];
const FLOW_NAMES: &[&str] = &[
    "ana_show_speed",
    "ana_show_mach",
    "ana_show_share",
    "ana_show_unburnt",
    "ana_show_gas_1",
    "ana_show_gas_2",
    "ana_show_gas_3",
    "ana_show_age",
    "ana_show_felt",
    "ana_show_flow_pressure",
    "ana_show_wall_shear",
    "ana_show_temperature",
    "ana_show_heat_flux",
    "ana_show_film",
    "ana_flow_worn",
    "ana_flow_drop_film",
    "ana_ice_thick",
    "ana_ice_share",
    "ana_ice_frozen",
    "ana_ice_water",
    "ana_ice_wall",
    "ana_show_mesh",
    "ana_show_none",
];
const FLOW_VALUES: usize = 21;

/// What can be shown of a kind that `shows` this, the names, and how many
/// of them have values.
pub(super) type Choices = (&'static [Shown], &'static [&'static str], usize);

fn choices(shows: Shows) -> Choices {
    match shows {
        Shows::Form(_) => form_choices::of(shows),
        Shows::Stress => (&SHOWN, NAMES, NO_VALUES),
        Shows::Shapes => (
            &SHOWN[NO_STRESS..],
            &NAMES[NO_STRESS..],
            NO_VALUES - NO_STRESS,
        ),
        Shows::Yielding(beside) => yielding::of(beside),
        Shows::Largest => (LARGEST, LARGEST_NAMES, LARGEST_VALUES),
        Shows::Heat => (HEAT, HEAT_NAMES, HEAT_VALUES),
        Shows::HeatOfCurrent => (CURRENT, CURRENT_NAMES, CURRENT_VALUES),
        Shows::Flow => (FLOW, FLOW_NAMES, FLOW_VALUES),
        Shows::Life => (LIFE, LIFE_NAMES, LIFE_VALUES),
        Shows::LifeTurning => (TURNING, TURNING_NAMES, TURNING_VALUES),
    }
}

/// The first value of such a study.
pub(super) fn first_shown(shows: Shows) -> Shown {
    choices(shows).0.first().copied().unwrap_or(Shown::Mesh)
}

/// `shown`, or what such a study is first looked at for when it has no
/// such value.
pub(super) fn fitting(shown: Shown, shows: Shows) -> Shown {
    if shown == Shown::Own || choices(shows).0.contains(&shown) {
        return shown;
    }
    match shows {
        Shows::Heat | Shows::HeatOfCurrent => Shown::Temperature,
        Shows::Flow => Shown::Speed,
        Shows::Life | Shows::LifeTurning => Shown::FatigueSafety,
        Shows::Largest | Shows::Yielding(_) => Shown::VonMises,
        Shows::Stress | Shows::Shapes => Shown::Displacement,
        Shows::Form(_) => shows.fields().first().copied().unwrap_or(Shown::Mesh),
    }
}

/// `shown`, or when `step` of a described kind has no values of it the first
/// that it has: the kind may look for shapes, which have no stresses.
pub(super) fn known_in(shown: Shown, shows: Shows, step: Option<&Step>) -> Shown {
    let has = |s: &Shown| step.is_some_and(|step| has_values(step, *s));
    if shown == Shown::Own || !shown.has_values() || has(&shown) {
        return shown;
    }
    let mut all = shows.fields().iter().copied();
    all.find(has).unwrap_or(shown)
}

const SHOW: &str = "f_ana_show";
const SCALE: &str = "f_ana_scale";
const AUTO_SCALE: &str = "f_ana_auto_scale";
pub(super) const AXES: &str = "f_ana_axes_face";
pub(super) const FACES: &str = "f_ana_on_faces";
/// The plane of the section lies in this face.
pub(super) const CUT_FACE: &str = "f_ana_cut_face";
/// Clicks read values again; the faces stay.
pub(super) const FACES_DONE: &str = "f_ana_faces_done";
const AVERAGED: &str = "f_ana_averaged";
const EXTREMES: &str = "f_ana_extremes";
const PEAKS: &str = "f_ana_peaks";
const OWN_RANGE: &str = "f_ana_own_range";
const FROM: &str = "f_ana_range_from";
const TO: &str = "f_ana_range_to";
const COLOURS: &str = "f_ana_colours";
const BANDS: &str = "f_ana_bands";
const LOG: &str = "f_ana_log";
const TARGET: &str = "f_ana_target";
const BEYOND: &str = "f_ana_beyond";
const LIMIT: &str = "f_ana_limit";
const ARROWS: &str = "f_ana_arrows";
const FLOW_LINES: &str = "f_ana_flow_lines";
const GRAINS: &str = "f_ana_show_grains";
const DYE: &str = "f_ana_dye";
const STILL: &str = "f_ana_still";
const OUTLINE: &str = "f_ana_outline";

const COLOURS_AS: &[&str] = &["ana_smooth", "ana_in_bands"];
const BEYOND_AS: &[&str] = &["ana_all_values", "ana_above", "ana_below"];
const ARROWS_AS: &[&str] = &["ana_no_arrows", "ana_arrows_moved", "ana_arrows_principal"];
const ARROWS_OF_FLOW: &[&str] = &["ana_no_arrows", "ana_arrows_velocity"];
const POINTING_AS: &[&str] = &["ana_no_arrows", "ana_arrows_moved", "ana_arrows_shown"];
const POINTING_ONLY_AS: &[&str] = &["ana_no_arrows", "ana_arrows_shown"];
/// The bands a banded picture starts with.
const USUAL_BANDS: u32 = 8;

/// Which selection box the next click on a face fills; none: it reads a
/// value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Filling {
    #[default]
    None,
    Axes,
    Faces,
    /// The plane of the section.
    Plane,
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn box_of(filled: &[Support], active: bool) -> FieldValue {
    let filled = match filled {
        [] => None,
        [one] => Some(pick_of_support(one)),
        more => Some(Pick::Several(more.len())),
    };
    FieldValue::Slot { filled, active }
}

/// The choice of the value shown of a study that `shows` this; with
/// `only_values` without the pictures that have none.
pub(crate) fn shown_row(shown: Shown, shows: Shows, only_values: bool) -> Field {
    let (all, names, valued) = choices(shows);
    let to = if only_values { valued } else { all.len() };
    let own = all[..to].iter().position(|s| *s == shown);
    let value = FieldValue::Choice {
        options: &names[..to],
        selected: own.unwrap_or(0),
    };
    row(SHOW, value)
}

/// What the user chose in [`shown_row`].
pub(crate) fn shown_of(key: &str, value: FieldValue, shows: Shows) -> Option<Shown> {
    let FieldValue::Choice { selected, .. } = value else {
        return None;
    };
    choices(shows)
        .0
        .get(selected)
        .copied()
        .filter(|_| key == SHOW)
}

/// The rows every picture has. A value of one's own has rows of its own
/// (`own.rs`).
pub(super) fn main_rows(picture: &Picture, shows: Shows, times: f64) -> Vec<Field> {
    let mut out = Vec::new();
    if picture.shown != Shown::Own {
        out.push(shown_row(picture.shown, shows, false));
    }
    if shows.moves() && !shows.is_true_size() {
        out.push(row(SCALE, FieldValue::Number(times)));
    }
    out
}

/// The finer rows, in the order a user meets them: the value, its colours,
/// what is marked, what is shown of the part. `over_time`: there are moments
/// before the one on show.
pub(super) fn more_rows(
    picture: &Picture,
    shows: Shows,
    scene: Option<&Scene>,
    filling: Filling,
    over_time: bool,
) -> Vec<Field> {
    let mut out = Vec::new();
    if shows.moves() && !shows.is_true_size() {
        out.push(row(AUTO_SCALE, FieldValue::Bool(picture.amplify.is_none())));
    }
    let shown = picture.shown;
    if shown.is_component() {
        let own = box_of(picture.axes.as_slice(), filling == Filling::Axes);
        out.push(row(AXES, own));
    }
    if shown.has_values() {
        // Of the others the stresses are known at the nodes only.
        if shown.of_stress() && shows == Shows::Stress {
            out.push(row(AVERAGED, FieldValue::Bool(!picture.each_element)));
        }
        if shown == Shown::Safety {
            let target = picture.target.unwrap_or(0.0);
            out.push(row(TARGET, FieldValue::Number(target)));
        }
        colour_rows(&picture.colours, scene, &mut out);
        out.push(row(EXTREMES, FieldValue::Bool(picture.extremes)));
        out.push(row(
            PEAKS,
            FieldValue::Integer {
                value: picture.peaks.into(),
                min: 0,
                max: Picture::MOST_PEAKS.into(),
            },
        ));
        let on = box_of(&picture.faces, filling == Filling::Faces);
        out.push(row(FACES, on));
        if filling == Filling::Faces {
            out.push(row(FACES_DONE, FieldValue::Button { enabled: true }));
        }
        let selected = picture.beyond.map_or(0, |b| if b.above { 1 } else { 2 });
        let choice = FieldValue::Choice {
            options: BEYOND_AS,
            selected,
        };
        out.push(row(BEYOND, choice));
        if let Some(b) = picture.beyond {
            out.push(row(LIMIT, FieldValue::Number(b.value)));
        }
    }
    out.extend(arrows_row(picture, shows));
    if shows.has_room() {
        let max = Picture::MOST_LINES.into();
        let value = picture.flow_lines.into();
        out.push(row(FLOW_LINES, FieldValue::Integer { value, min: 0, max }));
        if picture.flow_lines > 0 && over_time {
            out.push(row(DYE, FieldValue::Bool(picture.dye)));
        }
        out.push(row(GRAINS, FieldValue::Bool(picture.grains)));
    }
    if shows.moves() {
        out.push(row(STILL, FieldValue::Bool(picture.still)));
    }
    out.push(row(OUTLINE, FieldValue::Bool(picture.outline)));
    let cut = Cut::from(picture.cut);
    cut.push_fields(&mut out);
    if cut.is_own() {
        out.push(row(CUT_FACE, box_of(&[], filling == Filling::Plane)));
    }
    out
}

/// The arrows a picture of `shown` can have, and the names behind that of
/// none.
fn arrows_of(shown: Shown, shows: Shows) -> (&'static [Arrows], &'static [&'static str]) {
    let points = match shown {
        Shown::HeatFlux => true,
        Shown::Form(f) => f.0.is_directed,
        _ => false,
    };
    match (shows.moves(), points) {
        _ if shows.has_room() => (&[Arrows::Velocity], ARROWS_OF_FLOW),
        _ if shows == Shows::Stress => (&[Arrows::Displacement, Arrows::Principal], ARROWS_AS),
        (true, true) => (&[Arrows::Displacement, Arrows::Shown], POINTING_AS),
        (true, false) => (&[Arrows::Displacement], &ARROWS_AS[..2]),
        (false, true) => (&[Arrows::Shown], POINTING_ONLY_AS),
        (false, false) => (&[], &[]),
    }
}

fn arrows_row(picture: &Picture, shows: Shows) -> Option<Field> {
    let (all, options) = arrows_of(picture.shown, shows);
    let own = all.iter().position(|a| Some(*a) == picture.arrows);
    let selected = own.map_or(0, |i| i + 1);
    (!all.is_empty()).then(|| row(ARROWS, FieldValue::Choice { options, selected }))
}

fn colour_rows(colours: &Colours, scene: Option<&Scene>, out: &mut Vec<Field>) {
    let own = colours.range.is_some();
    out.push(row(OWN_RANGE, FieldValue::Bool(own)));
    if own {
        let shown = scene.map_or([0.0; 2], |s| s.scale.range);
        let [from, to] = colours.range.unwrap_or(shown);
        out.push(row(FROM, FieldValue::Number(from)));
        out.push(row(TO, FieldValue::Number(to)));
    }
    let choice = FieldValue::Choice {
        options: COLOURS_AS,
        selected: usize::from(colours.bands.is_some()),
    };
    out.push(row(COLOURS, choice));
    if let Some(n) = colours.bands {
        let [min, max] = Colours::BANDS.map(i64::from);
        let value = n.into();
        out.push(row(BANDS, FieldValue::Integer { value, min, max }));
    }
    out.push(row(LOG, FieldValue::Bool(colours.log)));
}

/// Is the number in row `key` one of the value shown?
pub(super) fn is_of_value(key: &str) -> bool {
    matches!(key, FROM | TO | LIMIT)
}

/// The user set row `key` to `value`; false when it is none of these.
pub(super) fn set(
    picture: &mut Picture,
    solved: &Solved,
    scene: Option<&Scene>,
    key: &str,
    value: FieldValue,
    shows: Shows,
) -> bool {
    if let Some(shown) = shown_of(key, value, shows) {
        picture.shown = shown;
        // Another value has another range and other limits.
        picture.colours.range = None;
        picture.beyond = None;
        let can = arrows_of(shown, shows).0;
        picture.arrows = picture.arrows.filter(|a| can.contains(a));
        return true;
    }
    let range = scene.map_or([0.0, 1.0], |s| s.scale.range);
    match (key, value) {
        (SCALE, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => picture.amplify = Some(v),
        (AUTO_SCALE, FieldValue::Bool(on)) => {
            let now = solved.proposed_scale(picture.step);
            picture.amplify = (!on).then_some(picture.amplify.unwrap_or(now));
        }
        (AVERAGED, FieldValue::Bool(on)) => picture.each_element = !on,
        (TARGET, FieldValue::Number(v)) if v.is_finite() => {
            picture.target = (v > 0.0).then_some(v);
        }
        (EXTREMES, FieldValue::Bool(on)) => picture.extremes = on,
        (PEAKS, FieldValue::Integer { value, .. }) => {
            picture.peaks = value.clamp(0, Picture::MOST_PEAKS.into()) as u32;
        }
        (BEYOND, FieldValue::Choice { selected, .. }) => {
            // It starts in the middle of the values.
            let middle = (range[0] + range[1]) / 2.0;
            let limit = picture.beyond.map_or(middle, |b| b.value);
            picture.beyond = (selected > 0).then_some(Beyond {
                value: limit,
                above: selected == 1,
            });
        }
        (LIMIT, FieldValue::Number(v)) if v.is_finite() => {
            if let Some(b) = &mut picture.beyond {
                b.value = v;
            }
        }
        (ARROWS, FieldValue::Choice { selected, .. }) => {
            let all = arrows_of(picture.shown, shows).0;
            picture.arrows = selected.checked_sub(1).and_then(|i| all.get(i).copied());
        }
        (FLOW_LINES, FieldValue::Integer { value, .. }) => {
            picture.flow_lines = value.clamp(0, Picture::MOST_LINES.into()) as u32;
        }
        (GRAINS, FieldValue::Bool(on)) => picture.grains = on,
        (DYE, FieldValue::Bool(on)) => picture.dye = on,
        (STILL, FieldValue::Bool(on)) => picture.still = on,
        (OUTLINE, FieldValue::Bool(on)) => picture.outline = on,
        _ => {
            return set_colours(&mut picture.colours, range, key, value) || {
                let mut cut = Cut::from(picture.cut);
                let bounds: (DVec3, DVec3) = solved.fields.skin.bounds();
                let own = cut.set(key, value, bounds);
                picture.cut = cut.kept();
                own
            }
        }
    }
    true
}

fn set_colours(colours: &mut Colours, shown: [f64; 2], key: &str, value: FieldValue) -> bool {
    match (key, value) {
        (OWN_RANGE, FieldValue::Bool(on)) => {
            let usable = if shown[0] < shown[1] {
                shown
            } else {
                [shown[0], shown[0] + 1.0]
            };
            colours.range = on.then_some(usable);
        }
        (FROM, FieldValue::Number(v)) if v.is_finite() => {
            if let Some(r) = colours.range.as_mut().filter(|r| v < r[1]) {
                r[0] = v;
            }
        }
        (TO, FieldValue::Number(v)) if v.is_finite() => {
            if let Some(r) = colours.range.as_mut().filter(|r| v > r[0]) {
                r[1] = v;
            }
        }
        (COLOURS, FieldValue::Choice { selected, .. }) => {
            colours.bands = (selected == 1).then_some(colours.bands.unwrap_or(USUAL_BANDS));
        }
        (BANDS, FieldValue::Integer { value, .. }) => {
            let [least, most] = Colours::BANDS.map(i64::from);
            colours.bands = Some(value.clamp(least, most) as u32);
        }
        (LOG, FieldValue::Bool(on)) => colours.log = on,
        _ => return false,
    }
    true
}
