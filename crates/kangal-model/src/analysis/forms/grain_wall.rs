// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wall for Grains: what some walls of a flow do with the grains that hit them, where they
//! do not as the study says of all (docs/design/flow-case.md). It belongs to the flows,
//! which have code of their own.

use super::stream_rows::{choice, number};
use super::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::{FacesNeeded, GrainAtWall};
use crate::units::Quantity as Q;

const ID: &str = "grain_wall";

fn bounces(s: &Settings) -> bool {
    s.chosen("does") == "bounces"
}

fn wets(s: &Settings) -> bool {
    s.chosen("does") == "wets"
}

pub static GRAIN_WALL: LoadForm = LoadForm {
    id: ID,
    base: "Wall for Grains",
    command: "ana_grain_wall",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "does",
            "f_ana_grain_at_walls",
            &["sticks", "bounces", "hard_on_metal", "wets"],
            GrainAtWall::KEYS,
            1,
        ),
        Setting {
            when: bounces,
            ..number(
                "square",
                "f_ana_grain_square",
                Q::Real,
                [GrainAtWall::KEEPS[0], 0.0, 1.0],
            )
        },
        Setting {
            when: bounces,
            ..number(
                "along",
                "f_ana_grain_along",
                Q::Real,
                [GrainAtWall::KEEPS[1], 0.0, 1.0],
            )
        },
        Setting {
            when: wets,
            ..number(
                "splashes",
                "f_ana_grain_splashes",
                Q::Real,
                [GrainAtWall::SPLASH[0], 0.0, 1e9],
            )
        },
        Setting {
            when: wets,
            ..number(
                "thrown",
                "f_ana_grain_thrown",
                Q::Real,
                [GrainAtWall::SPLASH[1], 0.0, 1.0],
            )
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_flow",
};

impl GrainAtWall {
    /// As the settings of such a load say.
    pub fn of_load(s: &Settings) -> GrainAtWall {
        match s.chosen("does") {
            "bounces" => GrainAtWall::Bounces {
                square: s.get("square"),
                along: s.get("along"),
            },
            "hard_on_metal" => GrainAtWall::HardOnMetal,
            "wets" => GrainAtWall::Wets {
                splashes: s.get("splashes"),
                thrown: s.get("thrown"),
            },
            _ => GrainAtWall::Sticks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn a_load_says_what_its_walls_do() {
        let usual = Filled::usual(&GRAIN_WALL);
        let [square, along] = GrainAtWall::KEEPS;
        let bounces = GrainAtWall::Bounces { square, along };
        assert_eq!(GrainAtWall::of_load(&usual.settings), bounces);
        for k in 0..GrainAtWall::KEYS.len() {
            let own = usual.with("does", k as f64).unwrap();
            assert_eq!(GrainAtWall::of_load(&own.settings).index(), k);
        }
    }
}
