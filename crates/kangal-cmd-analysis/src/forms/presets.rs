// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several settings of a described kind filled in at once from a list, such
//! as the bearings of the parts library (docs/patterns/study-kinds.md,
//! "Presets"). Nothing is kept of the choice: it is the row whose values the
//! settings have.

use super::bearing;
use crate::analysis::{Filled, Settings, StudyForm, StudyKind, ROLLING_BEARING};

pub(crate) struct Preset {
    pub name: String,
    /// The settings it says, by their names.
    pub set: Vec<(&'static str, f64)>,
}

/// The list of a kind.
pub(crate) struct Presets {
    /// The text key of its row.
    pub key: &'static str,
    /// The text key of its first line: values of the user's own.
    pub typed: &'static str,
    pub all: fn() -> Vec<Preset>,
}

/// The kinds that have one.
static LISTS: &[(&StudyForm, &Presets)] = &[(&ROLLING_BEARING, &bearing::SIZES)];

/// The list as the dialog of a study holds it.
pub(crate) struct Offered {
    pub list: &'static Presets,
    pub all: Vec<Preset>,
}

impl Preset {
    /// Do the settings `s` have its values?
    fn is_in(&self, s: &Settings) -> bool {
        self.set.iter().all(|(id, v)| s.get(id) == *v)
    }
}

impl Offered {
    /// For a study of `kind`, when it has a list.
    pub(crate) fn of(kind: StudyKind) -> Option<Offered> {
        let id = kind.form()?.of.id;
        let list = LISTS.iter().find(|l| l.0.id == id)?.1;
        Some(Offered {
            list,
            all: (list.all)(),
        })
    }

    /// The one whose values `kind` has.
    pub(crate) fn chosen(&self, kind: StudyKind) -> Option<usize> {
        let s = kind.form()?.settings;
        self.all.iter().position(|p| p.is_in(&s))
    }

    /// `kind` with the values of number `i`; one a setting does not take is
    /// left as it was.
    pub(crate) fn filled(&self, kind: StudyKind, i: usize) -> StudyKind {
        let (Some(own), Some(preset)) = (kind.form(), self.all.get(i)) else {
            return kind;
        };
        let mut settings = own.settings;
        for (id, v) in &preset.set {
            settings = settings.with(id, *v).unwrap_or(settings);
        }
        StudyKind::Form(Filled { settings, ..own })
    }
}
