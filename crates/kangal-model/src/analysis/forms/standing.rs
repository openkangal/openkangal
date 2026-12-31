// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a part as it stands needs beside supports and forces: the things it
//! carries without a model of them (docs/design/carried-masses.md), what
//! becomes of a part that nothing holds (docs/design/free-parts.md), and a
//! pressure along a direction and a pair of forces
//! (docs/design/analysis-options.md, "Loads").
//! They belong to studies of structures, which have code of their own.

use super::{always, LoadForm, Setting, Settings, Symbol, Takes};
use crate::analysis::{FacesNeeded, Item, Load, Study, StudyKind};
use crate::units::Quantity as Q;

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

/// mm.
const FAR: f64 = 1e6;

fn at_point(s: &Settings) -> bool {
    s.chosen("as") == "point"
}

fn own_place(s: &Settings) -> bool {
    at_point(s) && s.is_on("own_place")
}

const fn place(id: &'static str, key: &'static str) -> Setting {
    Setting {
        when: own_place,
        ..number(id, key, Q::Length, [0.0, -FAR, FAR])
    }
}

const fn inertia(id: &'static str, key: &'static str) -> Setting {
    Setting {
        when: at_point,
        ..number(id, key, Q::Inertia, [0.0, 0.0, 1e15])
    }
}

/// Something the part carries: it weighs, and counts in a vibration.
pub static CARRIED_MASS: LoadForm = LoadForm {
    id: "carried_mass",
    base: "Carried Mass",
    command: "ana_carried_mass",
    faces: FacesNeeded::Some,
    settings: &[
        number("mass", "f_ana_carried_mass", Q::Mass, [1.0, 0.0, 1e9]),
        Setting {
            id: "as",
            key: "f_ana_carried_as",
            takes: Takes::Choice {
                ids: &["point", "spread"],
                keys: &["ana_carried_point", "ana_carried_spread"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "own_place",
            key: "f_ana_carried_own_place",
            takes: Takes::Switch(false),
            when: at_point,
        },
        place("x", "f_ana_carried_x"),
        place("y", "f_ana_carried_y"),
        place("z", "f_ana_carried_z"),
        inertia("inertia_x", "f_ana_carried_inertia_x"),
        inertia("inertia_y", "f_ana_carried_inertia_y"),
        inertia("inertia_z", "f_ana_carried_inertia_z"),
    ],
    idle_without: &["mass", "inertia_x", "inertia_y", "inertia_z"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_carrying",
};

/// What becomes of the motions the restraints leave free.
pub static FREE_PART: LoadForm = LoadForm {
    id: "free_part",
    base: "Free Part",
    command: "ana_free_part",
    faces: FacesNeeded::None,
    settings: &[Setting {
        id: "by",
        key: "f_ana_free_by",
        takes: Takes::Choice {
            ids: &["inertia", "weak_springs"],
            keys: &["ana_free_by_inertia", "ana_free_by_springs"],
            usual: 0,
        },
        when: always,
    }],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_static",
};

/// A pressure that acts along a direction, whatever way the faces look.
pub static PRESSURE_ALONG: LoadForm = LoadForm {
    id: "pressure_along",
    base: "Directed Pressure",
    command: "ana_pressure_along",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "pressure",
            "f_ana_directed_pressure",
            Q::Pressure,
            [0.0, -1e6, 1e6],
        ),
        number("x", "f_ana_directed_x", Q::Real, [0.0, -FAR, FAR]),
        number("y", "f_ana_directed_y", Q::Real, [0.0, -FAR, FAR]),
        number("z", "f_ana_directed_z", Q::Real, [-1.0, -FAR, FAR]),
        Setting {
            id: "projected",
            key: "f_ana_directed_projected",
            takes: Takes::Switch(false),
            when: always,
        },
    ],
    idle_without: &["pressure"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_static",
};

/// Two equal forces against each other on the line between the middles of two
/// sides: the first face, and all the others.
pub static FORCE_PAIR: LoadForm = LoadForm {
    id: "force_pair",
    base: "Pair of Forces",
    command: "ana_force_pair",
    faces: FacesNeeded::Some,
    settings: &[number(
        "force",
        "f_ana_pair_force",
        Q::Force,
        [0.0, -1e12, 1e12],
    )],
    idle_without: &["force"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_static",
};

/// Can the engines of `kind` do with `load`, one of this file, of a shaft
/// line or of a fatigue case? `None`: it is another load.
pub(in crate::analysis) fn taken_by(kind: StudyKind, load: &Load) -> Option<bool> {
    if let Some(takes) = super::shaft_line::taken_by(kind, load) {
        return Some(takes);
    }
    if let Some(takes) = super::fatigue_loads::taken_by(kind, load) {
        return Some(takes);
    }
    if let Some(takes) = super::closed_room::taken_by(kind, load) {
        return Some(takes);
    }
    if let Some(takes) = super::made_of::taken_by(kind, load) {
        return Some(takes);
    }
    // Those that are computed on structures of bodies with their loads.
    let loaded = matches!(kind, StudyKind::Static | StudyKind::Nonlinear(_));
    let swings = matches!(kind, StudyKind::Frequency { .. }) || kind.shaking().is_some();
    let described = matches!(kind, StudyKind::Form(_));
    if load.is_form(CARRIED_MASS.id) {
        let shaped = matches!(kind, StudyKind::Form(f) if f.of.id == super::SHAPE.id);
        return Some((loaded || swings) && !described || shaped);
    }
    if load.is_form(FREE_PART.id) {
        return Some(kind == StudyKind::Static);
    }
    let by_faces = load.is_form(PRESSURE_ALONG.id) || load.is_form(FORCE_PAIR.id);
    by_faces.then_some((loaded || kind.shaking().is_some()) && !described)
}

impl Load {
    /// Does it load nothing by itself, but says what the part carries or is made of,
    /// or how it floats?
    pub fn is_of_standing(&self) -> bool {
        let own = self.is_form(CARRIED_MASS.id) || self.is_form(FREE_PART.id);
        own || self.is_of_body()
    }
}

impl Study {
    /// The loads that push, pull or strain, without what is only carried and what says
    /// how the part is made.
    pub fn acting_loads(&self) -> impl Iterator<Item = &Item<Load>> {
        self.loads.iter().filter(|l| {
            let how_made = [super::CHOSEN_WALL.id, super::END_HINGE.id];
            let of_the_part = how_made.iter().any(|id| l.what.is_form(id));
            !l.what.is_of_standing() && !of_the_part
        })
    }

    /// Does it say what becomes of a part that nothing holds?
    pub fn is_let_free(&self) -> bool {
        self.loads.iter().any(|l| l.what.is_form(FREE_PART.id))
    }
}

#[cfg(test)]
#[path = "standing_tests.rs"]
mod tests;
