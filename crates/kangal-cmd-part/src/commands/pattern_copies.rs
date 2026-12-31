// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of what the copies of a pattern may do besides being equal
//! (docs/design/pattern-copies.md): spacings that grow, sizes that change
//! from copy to copy, and what is done with a copy that misses the part.

use crate::command::{Cx, Field, FieldValue, ListRow};
use crate::doc::{
    CopyRules, FeatureId, GrowWay, Growth, OnMiss, PatternDirection, SpacingMode, Stretch,
};
use crate::params::table::cell_value;
use crate::params::{ParamKind, ParamRef};

const STRETCH: [&str; 2] = ["f_pat_stretch1", "f_pat_stretch2"];
const STRETCH_BY: [&str; 2] = ["f_pat_stretch_by1", "f_pat_stretch_by2"];
const SIZES: &str = "f_pat_sizes";
const WAY: &str = "f_pat_size_way";
const BY: &str = "f_pat_size_by";
const LIST: &str = "f_pat_size_list";
const FORMULA: &str = "f_pat_size_formula";
const COLUMNS: &str = "f_pat_size_columns";
const ON_MISS: &str = "f_pat_on_miss";

/// How the spacings of a direction change.
pub const STRETCHES: &[&str] = &["stretch_none", "stretch_by", "stretch_times"];
/// How a size changes from copy to copy.
pub const WAYS: &[&str] = &[
    "size_same",
    "size_by",
    "size_times",
    "size_list",
    "size_formula",
];
/// What is done with a copy that misses, in the order of [`OnMiss::ALL`].
pub const MISSES: &[&str] = &["miss_count", "miss_name", "miss_remove", "miss_fail"];

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

/// The rows of the growing spacing of direction `n` (0 or 1).
pub fn stretch_rows(n: usize, d: &PatternDirection) -> Vec<Field> {
    if d.mode != SpacingMode::InstancesSpacing || d.instances < 3 {
        return Vec::new();
    }
    let (selected, by) = match d.stretch {
        None => (0, None),
        Some(Stretch::By(v)) => (1, Some(FieldValue::Length(v))),
        Some(Stretch::Times(v)) => (2, Some(FieldValue::Number(v))),
    };
    let choice = FieldValue::Choice {
        options: STRETCHES,
        selected,
    };
    let mut rows = vec![row(STRETCH[n], choice)];
    rows.extend(by.map(|v| row(STRETCH_BY[n], v)));
    rows
}

/// Takes a row of [`stretch_rows`]; `false` when `key` is another one.
pub fn set_stretch(n: usize, d: &mut PatternDirection, key: &str, value: &FieldValue) -> bool {
    match value {
        FieldValue::Choice { selected, .. } if key == STRETCH[n] => {
            d.stretch = match (*selected, d.stretch) {
                (1, Some(Stretch::By(v))) => Some(Stretch::By(v)),
                (1, _) => Some(Stretch::By(d.spacing / 10.0)),
                (2, Some(Stretch::Times(v))) => Some(Stretch::Times(v)),
                (2, _) => Some(Stretch::Times(1.1)),
                _ => None,
            }
        }
        FieldValue::Length(v) if key == STRETCH_BY[n] => d.stretch = Some(Stretch::By(*v)),
        FieldValue::Number(v) if key == STRETCH_BY[n] => d.stretch = Some(Stretch::Times(*v)),
        _ => return false,
    }
    true
}

/// The sizes of the objects as the dialog lists them, and the one chosen.
#[derive(Default)]
pub struct Sizes {
    all: Vec<Offered>,
    chosen: Option<usize>,
}

struct Offered {
    target: ParamRef,
    kind: ParamKind,
    /// Its name and its value in the user's units.
    text: String,
}

impl Offered {
    fn is(&self, g: &Growth) -> bool {
        self.target == ParamRef::feature(g.feature, g.path.clone())
    }
}

impl Sizes {
    /// The sizes of `objects` as they are now. The chosen one stays chosen.
    pub fn sync(&mut self, cx: &Cx, objects: &[FeatureId]) {
        let before = self
            .chosen
            .and_then(|k| Some(self.all.get(k)?.target.clone()));
        let format = cx.options.number_format();
        self.all = crate::pattern::grown_sizes(&cx.doc, objects)
            .into_iter()
            .map(|(target, kind, v)| Offered {
                text: format!(
                    "{} = {}",
                    cx.doc.param_label(&target),
                    format.param_text(kind, v)
                ),
                target,
                kind,
            })
            .collect();
        self.chosen = before.and_then(|t| self.all.iter().position(|o| o.target == t));
    }

    /// The rows under More: the sizes, how the chosen one changes, and what
    /// a copy that misses does. `grid`: the copies have a second direction.
    pub fn rows(&self, rules: &CopyRules, grid: bool) -> Vec<Field> {
        let mut rows = Vec::new();
        if !self.all.is_empty() {
            let list = FieldValue::List {
                rows: self.all.len(),
                selected: self.chosen,
            };
            rows.push(row(SIZES, list));
        }
        if let Some(o) = self.chosen.and_then(|k| self.all.get(k)) {
            let growth = rules.sizes.iter().find(|g| o.is(g));
            let selected = match growth.map(|g| &g.way) {
                None => 0,
                Some(GrowWay::By(_)) => 1,
                Some(GrowWay::Times(_)) => 2,
                Some(GrowWay::List(_)) => 3,
                Some(GrowWay::Formula(_)) => 4,
            };
            let choice = FieldValue::Choice {
                options: WAYS,
                selected,
            };
            rows.push(row(WAY, choice));
            match growth.map(|g| &g.way) {
                None => {}
                Some(GrowWay::By(v)) => rows.push(row(
                    BY,
                    match o.kind {
                        ParamKind::Length => FieldValue::Length(*v),
                        ParamKind::Angle => FieldValue::Angle(*v),
                        _ => FieldValue::Number(*v),
                    },
                )),
                Some(GrowWay::Times(v)) => rows.push(row(BY, FieldValue::Number(*v))),
                Some(GrowWay::List(_)) => rows.push(row(LIST, FieldValue::Edit)),
                Some(GrowWay::Formula(_)) => rows.push(row(FORMULA, FieldValue::Edit)),
            }
            if let Some(g) = growth.filter(|_| grid) {
                rows.push(row(COLUMNS, FieldValue::Bool(g.columns)));
            }
        }
        let on_miss = FieldValue::Choice {
            options: MISSES,
            selected: OnMiss::ALL
                .iter()
                .position(|m| *m == rules.on_miss)
                .unwrap_or(0),
        };
        rows.push(row(ON_MISS, on_miss));
        rows
    }

    /// The rows of the list of sizes: a mark before those that change.
    pub fn list(&self, key: &str, rules: &CopyRules) -> Vec<ListRow> {
        if key != SIZES {
            return Vec::new();
        }
        let line = |o: &Offered| {
            let changes = rules.sizes.iter().any(|g| o.is(g));
            let mark = if changes { "* " } else { "" };
            ListRow::plain(format!("{mark}{}", o.text))
        };
        self.all.iter().map(line).collect()
    }

    fn growth<'a>(&self, rules: &'a CopyRules) -> Option<&'a Growth> {
        let o = self.all.get(self.chosen?)?;
        rules.sizes.iter().find(|g| o.is(g))
    }

    /// The text of the list and the formula row.
    pub fn text(&self, key: &str, rules: &CopyRules) -> Option<String> {
        let kind = self.all.get(self.chosen?)?.kind;
        match (key, &self.growth(rules)?.way) {
            (LIST, GrowWay::List(values)) => {
                let shown = |v: &f64| match kind {
                    ParamKind::Angle => v.to_degrees(),
                    _ => *v,
                };
                let texts = values
                    .iter()
                    .map(|v| crate::command::number_text(shown(v), 6));
                Some(texts.collect::<Vec<_>>().join("; "))
            }
            (FORMULA, GrowWay::Formula(text)) => Some(text.clone()),
            _ => None,
        }
    }

    /// Takes the text of those rows; `None` when `key` is another one.
    pub fn set_text(
        &self,
        rules: &mut CopyRules,
        key: &str,
        text: &str,
    ) -> Option<Result<(), &'static str>> {
        let o = self.all.get(self.chosen?)?;
        let g = rules.sizes.iter_mut().find(|g| o.is(g))?;
        match key {
            LIST => {
                let cells = text.split([';', '\n']).filter(|c| !c.trim().is_empty());
                let values: Result<Vec<f64>, _> =
                    cells.map(|c| cell_value("", c, o.kind)).collect();
                Some(match values {
                    Ok(v) if !v.is_empty() => {
                        g.way = GrowWay::List(v);
                        Ok(())
                    }
                    _ => Err("err_pattern_size_list"),
                })
            }
            FORMULA => {
                g.way = GrowWay::Formula(text.trim().to_owned());
                Some(Ok(()))
            }
            _ => None,
        }
    }

    /// Takes a row's new value; `false` when `key` is another row.
    pub fn set(&mut self, rules: &mut CopyRules, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (SIZES, FieldValue::List { selected, .. }) => {
                self.chosen = selected.filter(|k| *k < self.all.len());
                return true;
            }
            (ON_MISS, FieldValue::Choice { selected, .. }) => {
                rules.on_miss = OnMiss::ALL.get(*selected).copied().unwrap_or_default();
                return true;
            }
            _ => {}
        }
        let Some(o) = self.chosen.and_then(|k| self.all.get(k)) else {
            return false;
        };
        let at = rules.sizes.iter().position(|g| o.is(g));
        match (key, value, at) {
            (WAY, FieldValue::Choice { selected, .. }, at) => {
                let ParamRef::Feature { feature, path } = &o.target else {
                    return true;
                };
                let way = match selected {
                    1 => GrowWay::By(0.0),
                    2 => GrowWay::Times(1.0),
                    3 => GrowWay::List(Vec::new()),
                    4 => GrowWay::Formula("v0".to_owned()),
                    _ => {
                        if let Some(at) = at {
                            rules.sizes.remove(at);
                        }
                        return true;
                    }
                };
                match at {
                    Some(at) => rules.sizes[at].way = way,
                    None => rules.sizes.push(Growth {
                        feature: *feature,
                        path: path.clone(),
                        way,
                        columns: false,
                    }),
                }
            }
            (BY, FieldValue::Length(v) | FieldValue::Angle(v), Some(at)) => {
                rules.sizes[at].way = GrowWay::By(*v);
            }
            (BY, FieldValue::Number(v), Some(at)) => {
                let g = &mut rules.sizes[at];
                g.way = match g.way {
                    GrowWay::Times(_) => GrowWay::Times(*v),
                    _ => GrowWay::By(*v),
                };
            }
            (COLUMNS, FieldValue::Bool(on), Some(at)) => rules.sizes[at].columns = *on,
            _ => return false,
        }
        true
    }

    /// Drops the rules of sizes whose feature is no longer an object.
    pub fn prune(&self, rules: &mut CopyRules) {
        rules.sizes.retain(|g| self.all.iter().any(|o| o.is(g)));
    }
}

/// Are these rules in use?
pub fn refined(rules: &CopyRules) -> bool {
    !rules.is_default()
}
