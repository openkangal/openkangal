// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words the studies of sound share, and those that say how far a mesh
//! carries an answer.

use crate::analysis::{FormValues, Weight};
use kangal_sound::{Fineness, Verdict};

pub(in crate::forms) const TEXT: &[(&str, &str, &str)] = &[
    ("f_ana_sound_space", "The sound is in", ""),
    ("ana_sound_inside", "the space inside the part", ""),
    ("ana_sound_body", "the body: it is the space itself", ""),
    ("f_ana_sound_medium", "The sound runs through", ""),
    ("ana_sound_air", "air", ""),
    ("ana_sound_water", "water", ""),
    ("ana_sound_own", "another gas or liquid", ""),
    ("f_ana_sound_air_temperature", "Temperature of the air", ""),
    ("f_ana_sound_air_pressure", "Pressure of the air", ""),
    (
        "f_ana_sound_water_temperature",
        "Temperature of the water",
        "",
    ),
    ("f_ana_sound_density", "Density", ""),
    ("f_ana_sound_speed", "Speed of sound", ""),
    ("f_ana_sound_elements", "Element size (0: by itself)", ""),
    ("ana_sound_good_up_to", "Mesh is good up to", ""),
    ("ana_sound_volume", "Volume of the space", ""),
    ("ana_sound_of_speed", "Speed of sound", ""),
    ("ana_col_sound_frequency", "Frequency", ""),
    ("ana_col_per_wave", "Elements in a wave", ""),
    (
        "err_ana_no_sound_case",
        "Add a Room Resonances study, a Room Sound study or a Filled Part study first",
        "",
    ),
    (
        "err_ana_no_listening",
        "Add a Room Sound study or a Sent Sound study first",
        "",
    ),
    ("tb_ana_sound", "SOUND", ""),
    ("ana_room_opening", "Room Opening", ""),
    ("f_ana_room_opening_end", "The hole is", ""),
    ("ana_room_open", "open to the outside", ""),
    ("ana_room_lid", "closed by a hard lid", ""),
    ("ana_room_wall", "open, in a wide wall", ""),
];

/// Says up to which frequency the mesh carries the answer that was asked for
/// up to `asked`, both in Hz; `speed` in mm/s.
pub(super) fn say_fineness(out: FormValues, f: &Fineness, speed: f64, asked: f64) -> FormValues {
    let good = f.highest(speed);
    let size = f.size_for(asked, speed);
    let (weight, end) = match f.verdict(asked, speed) {
        Verdict::Good => (
            Weight::Good,
            "which holds all that was asked for.".to_owned(),
        ),
        Verdict::Rough => (
            Weight::Warning,
            format!(
                "but {asked:.0} Hz was asked for: what lies above is rough. Elements of {size:.2} \
                 mm would carry it."
            ),
        ),
        Verdict::TooCoarse => (
            Weight::Critical,
            format!(
                "but {asked:.0} Hz was asked for: do not trust what lies above {:.0} Hz. Elements \
                 of {size:.2} mm would carry it.",
                good * f.good / f.least
            ),
        ),
    };
    let text = format!(
        "The mesh is good up to {good:.0} Hz ({:.0} elements in the length of a wave), {end}",
        f.good
    );
    out.number("good_up_to", good).say(weight, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::ROOM_MODES;

    /// Elements of 100 mm in air: four in a wave up to 857.5 Hz.
    #[test]
    fn a_coarse_mesh_is_told() {
        let mesh = Fineness {
            longest: 100.0,
            least: 3.0,
            good: 4.0,
        };
        let said = |asked| {
            let out = say_fineness(FormValues::of(&ROOM_MODES), &mesh, 343_000.0, asked);
            assert!((out.numbers["good_up_to"][0] - 857.5).abs() < 1e-9);
            out.said[0].weight
        };
        assert_eq!(said(800.0), Weight::Good);
        assert_eq!(said(1000.0), Weight::Warning);
        assert_eq!(said(1200.0), Weight::Critical);
    }
}
