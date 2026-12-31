// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turning Program: its place in the ribbon, texts and icon (docs/design/
//! turning-paths.md): `(key, English, Turkish)`; English only for now.

use crate::commands::turning_program::TurningProgram;
use crate::registry::icon::{Icon, Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign;

pub(super) fn register(r: &mut Registrar, group: &'static str) {
    r.command(
        Cmd::new("make_turning_program")
            .on(PartDesign)
            .create(|_| Box::<TurningProgram>::default())
            .order(1527),
    );
    r.item(group, 24, "make_turning_program");
    r.help(crate::help::turning_program::ENTRIES);
    r.icons(ICONS);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("make_turning_program", "Turning Program", ""),
    ("prompt_trn_face", "Select the flat end face of a round part that looks away from the chuck", ""),
    ("f_trn_face", "Front", ""),
    ("f_trn_face_help", "The flat end of the part away from the chuck. The zero of the program lies there on the axis. For the other end select the other face.", ""),
    ("f_trn_kind", "Way of cutting", ""),
    ("f_trn_kind_help", "Each is a program of its own. The usual order: front, rough, finish, grooves, thread, parting off.", ""),
    ("trn_front", "Across the front", ""),
    ("trn_rough", "Along, rough", ""),
    ("trn_finish", "Along the outline, finish", ""),
    ("trn_groove", "Grooves the insert left", ""),
    ("trn_thread", "Thread outside", ""),
    ("trn_off", "Part off", ""),
    ("f_trn_bar", "Diameter of the raw bar", ""),
    ("f_trn_before", "Metal before the front", ""),
    ("f_trn_before_help", "How far the raw bar stands out before the front of the part when this program begins.", ""),
    ("f_trn_most", "Most turns with this chuck and part, 1/min", ""),
    ("f_trn_most_help", "What chuck, bar and machine bear together. There is no usual value: you have to tell it each time. Near the axis the spindle runs up to it.", ""),
    ("f_trn_even", "Same speed at every diameter", ""),
    ("f_trn_even_help", "The spindle turns faster on smaller diameters, up to the most turns told. Off: the turns that suit the raw bar.", ""),
    ("f_trn_feed", "Feed a turn", ""),
    ("f_trn_nose", "Radius of the nose", ""),
    ("f_trn_groove_help", "Of the insert that turned the part before: where it did not get to is what is cut now.", ""),
    ("f_trn_behind", "Trailing edge to the axis", ""),
    ("f_trn_ahead", "Leading edge to the axis", ""),
    ("f_trn_behind_help", "The two edges beside the nose, as the insert stands in its holder. The leading one looks to the chuck: from 90 degrees on it cuts shoulders square. The trailing one says how steeply the tool can go down into a hollow, less 2 degrees.", ""),
    ("f_trn_wide", "Width of the tool", ""),
    ("f_trn_left", "Left on the part", ""),
    ("f_trn_left_help", "On all sides, for the last cut.", ""),
    ("f_trn_pitch", "Pitch", ""),
    ("f_trn_from", "Begins behind the front by", ""),
    ("f_trn_to", "Ends behind the front by", ""),
    ("f_trn_from_help", "The cylinder there has to be as large as the thread. The tool starts three pitches before it and stops two behind it: there has to be room.", ""),
    ("f_trn_cuts", "Cuts", ""),
    ("f_trn_cuts_help", "Each takes the same area, so they get less deep. At the end the last one is gone over again as often as told.", ""),
    ("f_trn_starts", "Starts of the thread", ""),
    ("f_trn_again", "Cuts at the last depth once more", ""),
    ("f_trn_picture", "Half of the part and the path", ""),
    ("f_trn_past", "Goes past the back by", ""),
    ("f_trn_past_help", "So that parting off meets a clean bar. At least the width of that tool, and never into the chuck.", ""),
    ("f_trn_clear", "Beside the metal when it does not cut", ""),
    ("f_trn_tool", "Number of the tool", ""),
    ("f_trn_coolant", "Coolant", ""),
    ("f_trn_diameter", "Say that X is a diameter (G7)", ""),
    ("f_trn_diameter_help", "X always is a diameter. Some controls want to be told so, others do not know the word.", ""),
    ("trn_file", "turning", ""),
    ("trn_axis_z", "Z", ""),
    ("trn_axis_r", "Radius", ""),
    ("trn_turns", "{} turns a minute", ""),
    ("trn_ridge", "Ridges {} high at the best, Ra {}, from feed and nose alone", ""),
    ("trn_left", "The insert does not get everywhere: up to {} stay. Take a tool for grooves after it", ""),
    ("trn_grooves", "Places cut: {}", ""),
    ("trn_stays", "Up to {} stay there: the tool is too wide", ""),
    ("trn_out", "The bar has to stand out of the chuck by more than {}", ""),
    ("trn_slender", "That is more than four times its diameter: hold the other end, too. The program knows no tailstock.", ""),
    ("trn_air", "The tool does not go into the part. Not proved on a machine: run it in air first. Chuck and holder are not known.", ""),
    ("trn_in", "The tool would go {} into the part near Z {}, diameter {}", ""),
    ("trn_crash", "A rapid move goes {} deep through metal near Z {}, diameter {}", ""),
    ("err_trn_none", "Select the front of the part first", ""),
    ("err_trn_round", "This part has no face that is round about an axis", ""),
    ("err_trn_face", "This is not an end of the part across its axis", ""),
    ("err_trn_bar", "The raw bar is thinner than the part", ""),
    ("err_trn_most", "Tell the most turns this chuck and part bear", ""),
    ("err_trn_feed", "The feed is too large for this nose: it would leave a thread", ""),
    ("err_trn_no_groove", "The insert told gets everywhere: there is no groove left", ""),
    ("err_trn_ends", "The thread has to begin and end on the part", ""),
    ("err_trn_cylinder", "There is no even cylinder between the ends of the thread", ""),
    ("err_trn_room", "The tool has no room before or behind the thread: it needs three pitches before it and three behind it", ""),
];

const ICONS: &[Icon] = &[("make_turning_program", TURNING)];

/// A stepped shaft about its axis and an insert at it.
const TURNING: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.2),
            (0.4, 0.2),
            (0.4, 0.32),
            (0.9, 0.32),
            (0.9, 0.6),
            (0.4, 0.6),
            (0.4, 0.72),
            (0.06, 0.72),
            (0.06, 0.2),
        ],
    ),
    Stroke::Line(Accent, &[(0.02, 0.46), (0.98, 0.46)]),
    Stroke::Line(
        Accent,
        &[(0.56, 0.62), (0.82, 0.8), (0.62, 0.94), (0.56, 0.62)],
    ),
];
