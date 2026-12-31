// SPDX-License-Identifier: AGPL-3.0-or-later
//! A room that faces close all round, full of a gas, a liquid or both
//! (docs/design/closed-rooms.md): a load of nonlinear cases, motions and blows.

use super::room::{choice, number};
use super::{always, LoadForm, Setting, Settings, Symbol, Takes, NONLINEAR_MOTION};
use crate::analysis::{FacesNeeded, Load, StudyKind};
use crate::units::Quantity as Q;

fn has_gas(s: &Settings) -> bool {
    s.chosen("fill") != "liquid"
}

fn has_liquid(s: &Settings) -> bool {
    s.chosen("fill") != "gas"
}

fn has_both(s: &Settings) -> bool {
    s.chosen("fill") == "both"
}

fn own_exponent(s: &Settings) -> bool {
    has_gas(s) && s.chosen("heat") == "own"
}

/// A liquid that runs out is not followed.
fn may_leak(s: &Settings) -> bool {
    s.chosen("fill") == "gas"
}

fn leaks(s: &Settings) -> bool {
    may_leak(s) && s.get("hole") > 0.0
}

const fn switch(id: &'static str, key: &'static str) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(false),
        when: always,
    }
}

pub static CLOSED_ROOM: LoadForm = LoadForm {
    id: "closed_room",
    base: "Closed Room",
    command: "ana_closed_room",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "fill",
            "f_ana_closed_fill",
            &["gas", "liquid", "both"],
            &["ana_closed_gas", "ana_closed_liquid", "ana_closed_both"],
        ),
        number(
            "pressure",
            "f_ana_closed_pressure",
            Q::Pressure,
            [0.0, -1e3, 1e4],
        ),
        number(
            "outside",
            "f_ana_closed_outside",
            Q::Pressure,
            [0.101325, 0.0, 1e4],
        ),
        Setting {
            when: has_gas,
            ..choice(
                "heat",
                "f_ana_closed_heat",
                &["quick", "slow", "own"],
                &["ana_closed_quick", "ana_closed_slow", "ana_closed_own"],
            )
        },
        Setting {
            when: own_exponent,
            ..number(
                "exponent",
                "f_ana_closed_exponent",
                Q::Real,
                [1.4, 1.0, 3.0],
            )
        },
        Setting {
            when: has_liquid,
            ..number(
                "bulk",
                "f_ana_closed_bulk",
                Q::Pressure,
                [2200.0, 1e-3, 1e6],
            )
        },
        Setting {
            when: has_both,
            ..number("liquid", "f_ana_closed_share", Q::Real, [90.0, 0.01, 99.99])
        },
        choice(
            "full",
            "f_ana_closed_full",
            &["place", "drawn"],
            &["ana_closed_place", "ana_closed_drawn"],
        ),
        switch("cut", "f_ana_closed_cut"),
        Setting {
            when: may_leak,
            ..number("hole", "f_ana_closed_hole", Q::Area, [0.0, 0.0, 1e8])
        },
        Setting {
            when: leaks,
            ..number("jet", "f_ana_closed_jet", Q::Real, [0.6, 0.01, 1.0])
        },
        Setting {
            when: leaks,
            ..number(
                "warmth",
                "f_ana_closed_warmth",
                Q::Temperature,
                [293.15, 1.0, 5000.0],
            )
        },
        Setting {
            when: leaks,
            ..number(
                "constant",
                "f_ana_closed_constant",
                Q::Real,
                [287.05, 1.0, 1e5],
            )
        },
    ],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_closed_room",
};

/// `None`: it is another load.
pub(super) fn taken_by(kind: StudyKind, load: &Load) -> Option<bool> {
    let moves = kind.form().is_some_and(|f| f.of.id == NONLINEAR_MOTION.id);
    let takes = matches!(kind, StudyKind::Nonlinear(_)) || moves || kind.blow().is_some();
    load.is_form(CLOSED_ROOM.id).then_some(takes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{load_forms, Filled};

    fn asked(of: &Filled<LoadForm>) -> Vec<&'static str> {
        of.settings.asked().map(|(s, _)| s.id).collect()
    }

    #[test]
    fn a_window_asks_for_what_the_filling_needs() {
        let usual = Filled::usual(&CLOSED_ROOM);
        assert_eq!(
            asked(&usual),
            ["fill", "pressure", "outside", "heat", "full", "cut", "hole"]
        );
        let with = |id: &str, value: f64| usual.with(id, value).unwrap();
        assert!(asked(&with("hole", 2.0)).contains(&"jet"));
        let liquid = asked(&with("fill", 1.0));
        assert!(liquid.contains(&"bulk") && !liquid.contains(&"heat"));
        assert!(!liquid.contains(&"hole") && !liquid.contains(&"liquid"));
        assert!(asked(&with("fill", 2.0)).contains(&"liquid"));
        // Without a pressure of its own it still is air that is shut in.
        assert!(!Load::Form(usual).is_zero());
        assert_eq!(load_forms().filter(|f| f.id == CLOSED_ROOM.id).count(), 1);
    }

    #[test]
    fn only_what_moves_far_takes_it() {
        let load = Load::Form(Filled::usual(&CLOSED_ROOM));
        assert_eq!(taken_by(StudyKind::Static, &load), Some(false));
        assert_eq!(taken_by(StudyKind::Static, &Load::Pressure(1.0)), None);
        let many = StudyKind::all_new().filter(|k| taken_by(*k, &load) == Some(true));
        // Nonlinear Static, Drop Test, Impact, Nonlinear Motion.
        assert_eq!(many.count(), 4);
    }
}
