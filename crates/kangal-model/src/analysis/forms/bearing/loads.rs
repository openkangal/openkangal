// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands beside a calculated bearing: a soft seat with a squeezed film
//! of oil, and the oil, dirt and reliability its life is reckoned with.

use super::super::crack_growth::{number, switch};
use super::super::{LoadForm, Settings, Symbol};
use super::{asked, choice};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

const NO_STUDY: &str = "err_ana_no_bearing_case";

fn has_film(s: &Settings) -> bool {
    s.is_on("film")
}

/// Springs around the outer ring, with a film of oil or without.
pub static BEARING_SUPPORT: LoadForm = LoadForm {
    id: "bearing_support",
    base: "Bearing Support",
    command: "ana_bearing_support",
    faces: FacesNeeded::None,
    settings: &[
        number(
            "stiffness",
            "f_ana_support_stiffness",
            Q::Real,
            [10_000.0, 1e-3, 1e12],
        ),
        number("damping", "f_ana_support_damping", Q::Real, [0.0, 0.0, 1e9]),
        switch("film", "f_ana_support_film", true),
        asked(
            number(
                "diameter",
                "f_ana_film_diameter",
                Q::Length,
                [50.0, 1e-3, 1e5],
            ),
            has_film,
        ),
        asked(
            number("length", "f_ana_film_length", Q::Length, [15.0, 1e-3, 1e5]),
            has_film,
        ),
        asked(
            number("gap", "f_ana_film_gap", Q::Length, [0.08, 1e-6, 100.0]),
            has_film,
        ),
        asked(
            number(
                "viscosity",
                "f_ana_film_viscosity",
                Q::Real,
                [10.0, 1e-4, 1e7],
            ),
            has_film,
        ),
        asked(
            number("reach", "f_ana_film_reach", Q::Real, [0.2, 0.0, 0.95]),
            has_film,
        ),
        asked(
            choice(
                "fills",
                "f_ana_film_fills",
                &["half", "whole"],
                &["ana_film_half", "ana_film_whole"],
            ),
            has_film,
        ),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: NO_STUDY,
};

/// What the life beyond the basic one is reckoned with.
pub static LIFE_FACTORS: LoadForm = LoadForm {
    id: "bearing_life",
    base: "Life Factors",
    command: "ana_bearing_life",
    faces: FacesNeeded::None,
    settings: &[
        choice(
            "clean",
            "f_ana_bearing_clean",
            &[
                "extreme", "high", "normal", "slight", "typical", "severe", "worst",
            ],
            &[
                "ana_clean_extreme",
                "ana_clean_high",
                "ana_clean_normal",
                "ana_clean_slight",
                "ana_clean_typical",
                "ana_clean_severe",
                "ana_clean_worst",
            ],
        ),
        choice(
            "reached",
            "f_ana_bearing_reached",
            &["p90", "p95", "p96", "p97", "p98", "p99"],
            &[
                "ana_life_90",
                "ana_life_95",
                "ana_life_96",
                "ana_life_97",
                "ana_life_98",
                "ana_life_99",
            ],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_rolling_case",
};
