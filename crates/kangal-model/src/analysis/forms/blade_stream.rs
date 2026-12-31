// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a stream does to the blades of a Wheel Response study
//! (docs/design/blades-in-the-stream.md): the stream itself with the wakes of
//! the vanes before it, or the damping of each wave from elsewhere.

use super::stream_rows::{count, number};
use super::{always, FacesNeeded, Line, LoadForm, RowsForm, Setting, Settings, Symbol};
use crate::units::Quantity as Q;

const DAMPING_ID: &str = "wave_damping";
const NO_STUDY: &str = "err_ana_no_wheel_response";

fn has_vanes(s: &Settings) -> bool {
    s.count("vanes") > 0
}

/// The stream past the blades. Speeds in mm/s, angles in rad.
pub(super) static BLADE_STREAM: LoadForm = LoadForm {
    id: "blade_stream",
    base: "Blade Stream",
    command: "ana_blade_stream",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "along",
            "f_ana_bst_along",
            Q::Velocity,
            [100_000.0, -1e7, 1e7],
        ),
        number("turned", "f_ana_bst_turned", Q::Angle, [0.0, -1.4, 1.4]),
        number(
            "density",
            "f_ana_bst_density",
            Q::Density,
            [1.2, 1e-6, 25_000.0],
        ),
        number(
            "sound",
            "f_ana_bst_sound",
            Q::Velocity,
            [340_000.0, 1.0, 1e8],
        ),
        count("strips", "f_ana_bst_strips", [8, 1, 40]),
        count("vanes", "f_ana_bst_vanes", [0, 0, 1000]),
        Setting {
            when: has_vanes,
            ..number("deep", "f_ana_bst_deep", Q::Real, [10.0, 0.0, 100.0])
        },
        Setting {
            when: has_vanes,
            ..number("wide", "f_ana_bst_wide", Q::Length, [2.0, 1e-3, 1e4])
        },
        Setting {
            when: has_vanes,
            ..count("harmonics", "f_ana_bst_harmonics", [3, 1, 20])
        },
    ],
    idle_without: &["along"],
    symbol: Symbol::Line,
    no_study: NO_STUDY,
};

/// The damping of waves, measured or from another program.
pub(super) static WAVE_DAMPING: LoadForm = LoadForm {
    id: DAMPING_ID,
    base: "Wave Damping",
    command: "ana_wave_damping",
    faces: FacesNeeded::None,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: NO_STUDY,
};

/// Waves around the wheel, the way they run (1 with the turning, -1 against
/// it, 0 both), and the damping, % of the critical one.
fn is_wave(r: &[f64]) -> bool {
    let whole = r[0] >= 0.0 && r[0].fract() == 0.0;
    whole && [-1.0, 0.0, 1.0].contains(&r[1]) && r[2].abs() <= 50.0
}

/// The damping over the waves, those against the turning to the left.
fn over_waves(rows: &[Vec<f64>]) -> Vec<Line> {
    let mut points: Vec<[f64; 2]> = rows
        .iter()
        .flat_map(|r| {
            let ways: &[f64] = match r[1] {
                way if way > 0.0 => &[1.0],
                way if way < 0.0 => &[-1.0],
                _ => &[-1.0, 1.0],
            };
            ways.iter().map(|w| [w * r[0], r[2]]).collect::<Vec<_>>()
        })
        .collect();
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    vec![(String::new(), points)]
}

pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: DAMPING_ID,
    key: "f_ana_wdp_rows",
    columns: 3,
    when: always,
    holds: is_wave,
    rising: false,
    least: 1,
    axes: ["ana_axis_wdp_waves", "ana_col_wrs_damping"],
    lines: over_waves,
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wave_has_a_whole_number_and_a_way() {
        assert!(is_wave(&[3.0, -1.0, -0.4]) && is_wave(&[0.0, 0.0, 0.2]));
        assert!(!is_wave(&[1.5, 1.0, 0.2]) && !is_wave(&[1.0, 2.0, 0.2]));
        let lines = over_waves(&[vec![2.0, 0.0, 0.3], vec![1.0, 1.0, 0.1]]);
        assert_eq!(lines[0].1, [[-2.0, 0.3], [1.0, 0.1], [2.0, 0.3]]);
    }
}
