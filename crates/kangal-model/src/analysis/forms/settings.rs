// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a form asks for: numbers, counts, switches and choices with their
//! limits, and the values given (docs/patterns/study-kinds.md).

use crate::units::Quantity;
use serde_json::{Map, Value};

/// A form asks for so many things at most.
pub const MOST_SETTINGS: usize = 48;

/// One thing a form asks for.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    /// Its name in files; it never changes.
    pub id: &'static str,
    /// The text key of its row.
    pub key: &'static str,
    pub takes: Takes,
    /// Is it asked for with these other settings? [`always`] for most. One
    /// that is not keeps its value.
    pub when: fn(&Settings) -> bool,
}

/// For [`Setting::when`].
pub fn always(_: &Settings) -> bool {
    true
}

#[derive(Clone, Copy, Debug)]
pub enum Takes {
    /// In the unit the quantity is held in; both limits are allowed.
    Number {
        quantity: Quantity,
        usual: f64,
        least: f64,
        most: f64,
    },
    Count {
        usual: u32,
        least: u32,
        most: u32,
    },
    Switch(bool),
    Choice {
        /// Their names in files.
        ids: &'static [&'static str],
        /// The text keys of their names, in the same order.
        keys: &'static [&'static str],
        usual: usize,
    },
    /// Pairs of numbers, typed, pasted or read from a file; the study holds
    /// them ([`crate::analysis::Study::curve`]), so a form has one table at
    /// most. The text keys of its axes.
    Table {
        x: &'static str,
        y: &'static str,
    },
}

impl Takes {
    const fn usual(&self) -> f64 {
        match self {
            Takes::Number { usual, .. } => *usual,
            Takes::Count { usual, .. } => *usual as f64,
            Takes::Switch(on) => {
                if *on {
                    1.0
                } else {
                    0.0
                }
            }
            Takes::Choice { usual, .. } => *usual as f64,
            Takes::Table { .. } => 0.0,
        }
    }

    /// Can `v` be its value?
    fn holds(&self, v: f64) -> bool {
        let whole = v.fract() == 0.0;
        match *self {
            Takes::Number { least, most, .. } => v.is_finite() && (least..=most).contains(&v),
            Takes::Count { least, most, .. } => {
                whole && (f64::from(least)..=f64::from(most)).contains(&v)
            }
            Takes::Switch(_) => v == 0.0 || v == 1.0,
            Takes::Choice { ids, .. } => whole && v >= 0.0 && v < ids.len() as f64,
            Takes::Table { .. } => v == 0.0,
        }
    }

    fn written(&self, v: f64) -> Value {
        match self {
            Takes::Number { .. } => v.into(),
            Takes::Count { .. } => (v as u32).into(),
            Takes::Switch(_) => (v != 0.0).into(),
            Takes::Choice { ids, .. } => ids[(v as usize).min(ids.len() - 1)].into(),
            Takes::Table { .. } => Value::Null,
        }
    }

    fn read(&self, v: &Value) -> Option<f64> {
        let read = match self {
            Takes::Number { .. } | Takes::Count { .. } => v.as_f64()?,
            Takes::Switch(_) => f64::from(u8::from(v.as_bool()?)),
            Takes::Choice { ids, .. } => {
                let own = v.as_str()?;
                ids.iter().position(|id| *id == own)? as f64
            }
            Takes::Table { .. } => return None,
        };
        self.holds(read).then_some(read)
    }
}

impl Setting {
    pub fn quantity(&self) -> Option<Quantity> {
        match self.takes {
            Takes::Number { quantity, .. } => Some(quantity),
            _ => None,
        }
    }
}

/// A form filled in: a value for each of its settings.
#[derive(Clone, Copy)]
pub struct Settings {
    of: &'static [Setting],
    values: [f64; MOST_SETTINGS],
}

impl PartialEq for Settings {
    fn eq(&self, other: &Settings) -> bool {
        self.values == other.values
    }
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(self.of.iter().zip(&self.values).map(|(s, v)| (s.id, v)))
            .finish()
    }
}

impl Settings {
    /// Everything as it usually is.
    pub const fn usual(of: &'static [Setting]) -> Settings {
        assert!(of.len() <= MOST_SETTINGS, "a form asks for too much");
        let mut values = [0.0; MOST_SETTINGS];
        let mut i = 0;
        while i < of.len() {
            values[i] = of[i].takes.usual();
            i += 1;
        }
        Settings { of, values }
    }

    fn place(&self, id: &str) -> usize {
        let found = self.of.iter().position(|s| s.id == id);
        found.unwrap_or_else(|| panic!("the form has no setting {id}"))
    }

    /// The number, count or place in the choices of setting `id`, which
    /// must be one of the form.
    pub fn get(&self, id: &str) -> f64 {
        self.values[self.place(id)]
    }

    pub fn count(&self, id: &str) -> usize {
        self.get(id) as usize
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.get(id) != 0.0
    }

    /// The name in files of what is chosen for `id`.
    pub fn chosen(&self, id: &str) -> &'static str {
        let i = self.place(id);
        match self.of[i].takes {
            Takes::Choice { ids, .. } => ids[self.values[i] as usize],
            _ => panic!("{id} is no choice"),
        }
    }

    /// Changes setting `id`; `None` when it does not take `v`.
    #[must_use]
    pub fn with(mut self, id: &str, v: f64) -> Option<Settings> {
        let i = self.place(id);
        self.of[i].takes.holds(v).then(|| {
            self.values[i] = v;
            self
        })
    }

    /// Puts `v` into the row `key`; a value it does not take changes
    /// nothing.
    pub fn put(&mut self, key: &str, v: f64) {
        let rows = self.of.iter().zip(&mut self.values);
        for (s, own) in rows.filter(|(s, _)| s.key == key) {
            if s.takes.holds(v) {
                *own = v;
            }
        }
    }

    /// The settings that are asked for, with their values.
    pub fn asked(&self) -> impl Iterator<Item = (&'static Setting, f64)> + '_ {
        let all = self.of.iter().zip(self.values);
        all.filter(move |(s, _)| (s.when)(self))
    }

    /// The table that is asked for with these settings.
    pub fn table(&self) -> Option<&'static Setting> {
        let mut all = self.asked().map(|(s, _)| s);
        all.find(|s| matches!(s.takes, Takes::Table { .. }))
    }

    pub fn is_usable(&self) -> bool {
        let all = self.of.iter().zip(self.values);
        all.into_iter().all(|(s, v)| s.takes.holds(v))
    }

    /// As the file has them.
    pub(super) fn written(&self) -> Map<String, Value> {
        let own = |(s, v): (&Setting, f64)| (s.id.to_owned(), s.takes.written(v));
        let all = self.of.iter().zip(self.values);
        let of_study = |s: &Setting| matches!(s.takes, Takes::Table { .. });
        all.filter(|(s, _)| !of_study(s)).map(own).collect()
    }

    /// Those of a file: what is not said is as usual. A setting the form does
    /// not have, or a value it does not take, is told by its name.
    pub(super) fn read(
        of: &'static [Setting],
        given: &Map<String, Value>,
    ) -> Result<Settings, String> {
        let mut out = Settings::usual(of);
        for (id, value) in given {
            let i = of.iter().position(|s| s.id == *id);
            let read = i.and_then(|i| Some((i, of[i].takes.read(value)?)));
            let (i, v) = read.ok_or_else(|| id.clone())?;
            out.values[i] = v;
        }
        Ok(out)
    }

    /// As a stamp writes them: only what is asked for. The form learned to ask for
    /// `later` after files were saved with it: these stand in it only when they are not as usual, so
    /// what was computed before stays up to date.
    pub(super) fn stamp_with_later(&self, later: &[&str]) -> String {
        let new = |s: &Setting, v: f64| later.contains(&s.id) && v == s.takes.usual();
        self.asked()
            .filter(|(s, v)| !new(s, *v))
            .map(|(s, v)| format!("{} {v} ", s.id))
            .collect()
    }
}
