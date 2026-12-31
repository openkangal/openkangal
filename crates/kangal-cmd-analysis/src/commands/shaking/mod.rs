// SPDX-License-Identifier: AGPL-3.0-or-later
//! What shakes a part, as rows of the dialog of a response case and as
//! lines of the report (docs/design/response-cases.md). The table of a
//! described kind stands in the same rows (docs/patterns/study-kinds.md).

mod more;
mod movers;
pub(super) mod range_found;
mod swings;
pub(super) mod table;

pub(super) use movers::{Movers, MOVES};
pub(crate) use swings::swing_words;
pub(super) use swings::{Swings, SWINGS};

pub(super) use table::{typed, written};

use super::repeating;
use crate::analysis::{Looked, ShakenBy, Shaking, StudyKind, Takes, Together};
use crate::command::{Axis, Chart, Cx, Field, FieldValue, FileRequest, Series};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};
use table::{Course, Curve};

const BY: &str = "f_ana_shaken_by";
const DAMPING: &str = "f_ana_damping_ratio";
/// Of materials without a damping of their own.
const DAMPING_ELSE: &str = "f_ana_damping_else";
const BY_MATERIAL: &str = "f_ana_damping_by_material";
const SUM: &str = "f_ana_motions_sum";
const MODES: &str = "f_ana_shaken_modes";
const LINK: &str = "f_ana_loads_link";
const FROM: &str = "f_ana_sweep_from";
const TO: &str = "f_ana_sweep_to";
const END: &str = "f_ana_time_end";
/// By natural motions or by the full equations.
const WORKED_BY: &str = "f_ana_worked_by";
const WAYS: &[&str] = &["ana_by_motions", "ana_by_equations"];
const COURSE: &str = "f_shake_course";
const SIZE: &str = "f_ana_pulse_size";
const LENGTH: &str = "f_ana_pulse_length";
const LEVEL: &str = "f_shake_level";
const CHART: &str = "f_ana_table_chart";
const FILE: &str = "f_ana_table_file";
/// A longer table is not shown as text.
const SHOWN: usize = 2000;
/// A chart has no room for more points.
pub(super) const DRAWN: usize = 2000;

/// What the number of row `key` measures.
pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    match key {
        FROM | TO => Some(Quantity::Frequency),
        LENGTH => Some(Quantity::Time),
        DAMPING | DAMPING_ELSE | SIZE | LINK => Some(Quantity::Real),
        _ => more::quantity_of(key).or_else(|| swings::quantity_of(key)),
    }
}

/// Is it worked out by the full equations? Then it does not matter how many
/// natural motions there are.
fn is_full(kind: StudyKind) -> bool {
    matches!(kind, StudyKind::Harmonic(s) if s.full)
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// How many of the ways to shake are not for `kind`: a shock is always that
/// of the base.
fn left_out(kind: StudyKind) -> usize {
    usize::from(matches!(kind, StudyKind::Shock(_)))
}

/// Does it matter how much the loads know of each other? Only when they come
/// at random.
fn links(kind: StudyKind) -> bool {
    matches!(kind, StudyKind::Random(s) if s.by == ShakenBy::Loads)
}

/// With the materials' own damping the typed one is that of the others.
fn damping_key(own: Shaking) -> &'static str {
    match own.by_material {
        true => DAMPING_ELSE,
        false => DAMPING,
    }
}

/// The settings of a response case but its table.
pub(super) fn rows(kind: StudyKind, own: Shaking) -> Vec<Field> {
    let first = left_out(kind);
    let by = FieldValue::Choice {
        options: &ShakenBy::KEYS[first..],
        selected: own.by.index().saturating_sub(first),
    };
    let mut out = vec![row(BY, by)];
    match kind {
        StudyKind::Harmonic(s) => {
            out.push(row(FROM, FieldValue::Number(s.from)));
            out.push(row(TO, FieldValue::Number(s.to)));
            out.push(range_found::row());
            more::sweep_rows(kind, &mut out);
        }
        StudyKind::MotionOverTime(s) => out.push(row(END, FieldValue::Number(s.end))),
        _ => {}
    }
    if links(kind) {
        out.push(row(LINK, FieldValue::Number(own.link)));
    }
    more::beside_rows(kind, own, &mut out);
    out.push(row(BY_MATERIAL, FieldValue::Bool(own.by_material)));
    out.push(row(
        damping_key(own),
        FieldValue::Number(100.0 * own.damping),
    ));
    more::damping_rows(own, &mut out);
    let modes = FieldValue::Integer {
        value: own.modes.into(),
        min: 1,
        max: Shaking::MOST_MODES.into(),
    };
    if let StudyKind::Harmonic(s) = kind {
        let way = FieldValue::Choice {
            options: WAYS,
            selected: usize::from(s.full),
        };
        out.push(row(WORKED_BY, way));
    }
    if !is_full(kind) {
        out.push(row(MODES, modes));
    }
    // Supports that shake unlike each other leave no rule to choose.
    if matches!(kind, StudyKind::Shock(_)) && !own.is_beside() {
        let selected = Together::ALL.iter().position(|s| *s == own.sum);
        let sum = FieldValue::Choice {
            options: Together::KEYS,
            selected: selected.unwrap_or(0),
        };
        out.push(row(SUM, sum));
    }
    more::stiff_rows(kind, own, &mut out);
    out
}

/// Puts `value` of row `key` into `kind`, when it is a response case.
pub(super) fn set(kind: &mut StudyKind, key: &str, value: FieldValue) {
    if more::set(kind, key, &value) {
        return;
    }
    let first = left_out(*kind);
    match (&mut *kind, key, value) {
        (StudyKind::Harmonic(s), FROM, FieldValue::Number(v)) if v >= 0.0 && v < s.to => {
            // At rest there is no octave to run through.
            let above = s.rate > 0.0 || matches!(s.looked, Looked::PerOctave(_));
            if v > 0.0 || !above {
                s.from = v;
            }
        }
        (StudyKind::Harmonic(s), TO, FieldValue::Number(v)) if v.is_finite() && v > s.from => {
            s.to = v;
        }
        (StudyKind::Harmonic(s), WORKED_BY, FieldValue::Choice { selected, .. }) => {
            s.full = selected == 1;
        }
        (StudyKind::MotionOverTime(s), END, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => {
            s.end = v;
        }
        _ => {}
    }
    let Some(own) = kind.shaking_mut() else {
        return;
    };
    match (key, value) {
        (BY, FieldValue::Choice { selected, .. }) => {
            let chosen = ShakenBy::ALL.get(selected + first);
            own.by = chosen.copied().unwrap_or(own.by);
        }
        (DAMPING | DAMPING_ELSE, FieldValue::Number(v))
            if v > 0.0
                && v < 100.0
                && (own.second).is_none_or(|s| s.numbers(v / 100.0).is_some()) =>
        {
            own.damping = v / 100.0;
        }
        (BY_MATERIAL, FieldValue::Bool(on)) => own.by_material = on,
        (SUM, FieldValue::Choice { selected, .. }) => {
            own.sum = Together::ALL.get(selected).copied().unwrap_or(own.sum);
        }
        (LINK, FieldValue::Number(v)) if (0.0..=1.0).contains(&v) => own.link = v,
        (MODES, FieldValue::Integer { value, .. }) => {
            own.modes = value.clamp(1, Shaking::MOST_MODES.into()) as u32;
        }
        _ => {}
    }
}

/// The settings in words: the text key of each, and its value.
pub(super) fn said(
    kind: StudyKind,
    own: Shaking,
    f: &NumberFormat,
    lang: Lang,
) -> Vec<(&'static str, String)> {
    let mut out = vec![(BY, tr(lang, ShakenBy::KEYS[own.by.index()]).to_owned())];
    match kind {
        StudyKind::Harmonic(s) => {
            out.push((FROM, f.result(Quantity::Frequency, s.from)));
            out.push((TO, f.result(Quantity::Frequency, s.to)));
        }
        StudyKind::MotionOverTime(s) => out.push((END, f.result(Quantity::Time, s.end))),
        _ => {}
    }
    if links(kind) {
        out.push((LINK, f.result_number(Quantity::Real, own.link)));
    }
    out.push((
        damping_key(own),
        f.result_number(Quantity::Real, 100.0 * own.damping),
    ));
    match is_full(kind) {
        true => out.push((WORKED_BY, tr(lang, WAYS[1]).to_owned())),
        false => out.push((MODES, own.modes.to_string())),
    }
    if matches!(kind, StudyKind::Shock(_)) && !own.is_beside() {
        let at = Together::ALL.iter().position(|s| *s == own.sum);
        let name = tr(lang, Together::KEYS[at.unwrap_or(0)]);
        out.push((SUM, name.to_owned()));
    }
    out.extend(more::said(kind, own, f, lang));
    out
}

/// The text key of the table of `kind`, which says what its numbers are.
pub(crate) fn table_key(kind: StudyKind) -> Option<&'static str> {
    if let Some(own) = kind.form_table() {
        return Some(own.key);
    }
    if let Some(own) = repeating::table_key(kind) {
        return Some(own);
    }
    let loads = kind.shaking()?.by == ShakenBy::Loads;
    Some(match (kind, loads) {
        (StudyKind::Harmonic(_), false) => "f_ana_table_sweep",
        (StudyKind::Harmonic(_), true) => "f_ana_table_sweep_loads",
        (StudyKind::Random(_), false) => "f_ana_table_random",
        (StudyKind::Random(_), true) => "f_ana_table_random_loads",
        (StudyKind::Shock(_), _) => "f_ana_table_shock",
        (_, true) => "f_ana_table_motion_loads",
        (_, false) => "f_ana_table_motion",
    })
}

/// The table of a study as a diagram.
pub(crate) fn table_chart(kind: StudyKind, curve: &[[f64; 2]], lang: Lang) -> Chart {
    if repeating::table_key(kind).is_some() {
        return repeating::chart(kind, curve, lang);
    }
    let loads = kind.shaking().is_some_and(|s| s.by == ShakenBy::Loads);
    let axis = |key| Axis {
        title: tr(lang, key).to_owned(),
        logarithmic: kind.has_spectrum(),
    };
    let form = kind.form_table().map(|s| s.takes);
    let x = match (kind, form) {
        (_, Some(Takes::Table { x, .. })) => x,
        (StudyKind::MotionOverTime(_), _) => "ana_axis_time",
        _ => "ana_axis_frequency",
    };
    let y = match (kind, loads, form) {
        (_, _, Some(Takes::Table { y, .. })) => y,
        (StudyKind::Random(_), false, _) => "ana_axis_density",
        (StudyKind::Random(_), true, _) => "ana_axis_density_loads",
        (_, false, _) => "ana_axis_g",
        (_, true, _) => "ana_axis_times",
    };
    Chart {
        x: axis(x),
        y: axis(y),
        series: vec![Series {
            name: String::new(),
            points: table::thinned(curve, DRAWN),
        }],
    }
}

/// Why a table does not go with `kind`.
fn refused(kind: StudyKind) -> &'static str {
    match repeating::table_key(kind) {
        Some("f_ana_table_levels") => "err_ana_table_levels",
        _ => "err_ana_table_values",
    }
}

/// The table while its study is set up.
pub(super) struct Table {
    curve: Curve,
    course: Course,
    size: f64,
    length: f64,
    /// The next text comes from a file.
    from_file: bool,
}

impl Table {
    pub(super) fn of(curve: &[[f64; 2]]) -> Table {
        Table {
            curve: curve.to_vec(),
            course: Course::Table,
            // A common shock test: 50 g, 11 ms.
            size: 50.0,
            length: 0.011,
            from_file: false,
        }
    }

    /// The table as it goes into a study of `kind`.
    pub(super) fn curve(&self, kind: StudyKind) -> Result<Curve, &'static str> {
        if !kind.has_table() {
            return Ok(Curve::new());
        }
        let fits = kind.takes_curve(&self.curve);
        fits.then(|| self.curve.clone()).ok_or(refused(kind))
    }

    pub(super) fn drawn(&self) -> &[[f64; 2]] {
        &self.curve
    }

    pub(super) fn push_rows(&self, kind: StudyKind, out: &mut Vec<Field>) {
        let Some(key) = table_key(kind) else {
            return;
        };
        if matches!(kind, StudyKind::MotionOverTime(_)) {
            let selected = Course::ALL.iter().position(|c| *c == self.course);
            let choice = FieldValue::Choice {
                options: Course::KEYS,
                selected: selected.unwrap_or(0),
            };
            out.push(row(COURSE, choice));
        }
        if self.course == Course::Table {
            let typed = match self.curve.len() > SHOWN {
                true => FieldValue::Text,
                false => FieldValue::Edit,
            };
            out.push(row(key, typed));
            out.push(row(FILE, FieldValue::Button { enabled: true }));
        } else {
            out.push(row(SIZE, FieldValue::Number(self.size)));
            out.push(row(LENGTH, FieldValue::Number(self.length)));
        }
        if self.curve.len() > 1 {
            out.push(row(CHART, FieldValue::Chart));
            if matches!(kind, StudyKind::Random(_)) {
                out.push(row(LEVEL, FieldValue::Text));
            }
        }
    }

    pub(super) fn set(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (COURSE, FieldValue::Choice { selected, .. }) => {
                self.course = Course::ALL.get(selected).copied().unwrap_or_default();
            }
            (SIZE, FieldValue::Number(v)) if v.is_finite() && v != 0.0 => self.size = v,
            (LENGTH, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => self.length = v,
            _ => return,
        }
        // Back to the table, the pulse stays in it to be changed.
        if let Some(curve) = table::pulse(self.course, self.size, self.length) {
            self.curve = curve;
        }
    }

    pub(super) fn text(&self, kind: StudyKind, key: &str, f: &NumberFormat) -> Option<String> {
        if key == LEVEL {
            let own = f.result_number(Quantity::Real, table::level(&self.curve));
            let loads = kind.shaking()?.by == ShakenBy::Loads;
            return Some(if loads { own } else { format!("{own} g") });
        }
        if Some(key) != table_key(kind) {
            return None;
        }
        match self.curve.as_slice() {
            [first, .., last] if self.curve.len() > SHOWN => {
                let count = self.curve.len();
                Some(format!("{count} pairs, from {} to {}", first[0], last[0]))
            }
            all => Some(table::written(all)),
        }
    }

    /// Asks for a file with the table when `key` is the button for it.
    pub(super) fn press(&mut self, cx: &mut Cx, kind: StudyKind, key: &str) {
        if let (FILE, Some(field)) = (key, table_key(kind)) {
            cx.file_request = Some(FileRequest::Text {
                field,
                extensions: &["csv", "txt", "dat", "tsv"],
            });
        }
    }

    /// The user chose a file for row `key`; its text follows.
    pub(super) fn file_chosen(&mut self, kind: StudyKind, key: &str) {
        self.from_file = Some(key) == table_key(kind);
    }

    /// The user typed `text` into row `key`; false when it is another's.
    pub(super) fn set_text(
        &mut self,
        kind: StudyKind,
        key: &str,
        text: &str,
    ) -> Result<bool, &'static str> {
        if Some(key) != table_key(kind) {
            return Ok(false);
        }
        let curve = match std::mem::take(&mut self.from_file) {
            true => table::of_file(text)?,
            false => table::typed(text)?,
        };
        if !kind.takes_curve(&curve) {
            return Err(refused(kind));
        }
        self.curve = curve;
        Ok(true)
    }
}
