// SPDX-License-Identifier: AGPL-3.0-or-later
//! Judged Sound study in the window: its commands, words and icons. The help
//! is in `help.rs`.

use super::file::SoundFile;
use crate::analysis::JUDGED_SOUND;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

pub(in crate::forms) static WINDOW: Window = Window {
    form: &JUDGED_SOUND,
    engine: Engine::Solutions(super::judged),
    create: |_| study(&JUDGED_SOUND),
    loads: &[],
    entries: None,
    group: "tb_ana_sound",
    texts: TEXT,
    help: super::help::HELP,
    icons: &[("ana_case_judged_sound", CASE), ("ana_sound_file", FILE)],
};

/// The command beside the study: it stands with Results and Report.
pub(in crate::forms::sound) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("ana_sound_file")
            .on(ANA)
            .create(|_| Box::new(SoundFile::default())),
    );
    r.item("tb_ana_solution", 70, "ana_sound_file");
}

/// A wave that comes to an ear.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.52, 0.62),
            (0.55, 0.77),
            (0.67, 0.86),
            (0.8, 0.82),
            (0.88, 0.7),
            (0.86, 0.55),
            (0.77, 0.43),
            (0.74, 0.28),
            (0.66, 0.16),
            (0.56, 0.17),
            (0.53, 0.26),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.63, 0.62),
            (0.68, 0.71),
            (0.76, 0.68),
            (0.74, 0.58),
            (0.67, 0.5),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.06, 0.5),
            (0.12, 0.68),
            (0.18, 0.5),
            (0.24, 0.32),
            (0.3, 0.5),
            (0.36, 0.68),
            (0.42, 0.5),
        ],
    ),
];

/// A sheet with a wave on it.
const FILE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.2, 0.08),
            (0.8, 0.08),
            (0.8, 0.72),
            (0.6, 0.92),
            (0.2, 0.92),
        ],
    ),
    Stroke::Line(Plain, &[(0.6, 0.92), (0.6, 0.72), (0.8, 0.72)]),
    Stroke::Line(
        Accent,
        &[
            (0.28, 0.42),
            (0.35, 0.58),
            (0.43, 0.42),
            (0.5, 0.26),
            (0.57, 0.42),
            (0.65, 0.58),
            (0.72, 0.42),
        ],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_judged_sound", "Judged Sound", ""),
    (
        "prompt_ana_case_judged_sound",
        "Choose a study of sound, a recording or a pressure over time, then OK",
        "",
    ),
    (
        "map_ask_judged_sound",
        "How is a sound felt: loud, sharp, rough?",
        "",
    ),
    ("ana_feed_sounding", "Sound", ""),
    ("f_ana_feed_sounding", "Sound of the study", ""),
    ("f_ana_judged_source", "The sound comes from", ""),
    ("ana_judged_study", "another study", ""),
    ("ana_judged_table", "a table over the time", ""),
    ("f_ana_judged_pressure", "s and Pa, in pairs", ""),
    ("ana_judged_recording", "a recorded sound", ""),
    ("f_ana_judged_recording", "Recording", ""),
    ("f_ana_recording_file", "Choose the Sound File...", ""),
    (
        "ana_missing_recording",
        "It has no recording: choose the sound file",
        "",
    ),
    (
        "err_ana_recording",
        "This file cannot be read as a sound: the row of the recording says why",
        "",
    ),
    (
        "err_ana_recording_large",
        "A recording can have 48 MB at most: cut it first",
        "",
    ),
    ("f_ana_judged_channel", "Channel that is judged", ""),
    ("f_ana_judged_full", "True loudness from", ""),
    ("ana_judged_typed", "the pressure of the highest value", ""),
    ("ana_judged_calibrator", "a calibrator in the recording", ""),
    (
        "f_ana_judged_full_pa",
        "The highest value of the file is (Pa)",
        "",
    ),
    ("f_ana_judged_cal_level", "Level of the calibrator", ""),
    ("f_ana_judged_cal_from", "It sounds from", ""),
    ("f_ana_judged_cal_to", "It sounds to", ""),
    ("f_ana_judged_cut_from", "Judged from", ""),
    ("f_ana_judged_cut_to", "Judged to (0: the end)", ""),
    ("f_ana_judged_low", "Only above (0: all)", ""),
    ("f_ana_judged_high", "Only below (0: all)", ""),
    ("f_ana_judged_speed", "Speed of the machine", ""),
    ("ana_judged_no_speed", "not known", ""),
    ("ana_judged_pulses", "pulses in a channel", ""),
    ("ana_judged_speeds", "a table over the time", ""),
    ("f_ana_judged_pulse_channel", "Channel with the pulses", ""),
    ("f_ana_judged_per_turn", "Pulses a turn", ""),
    (
        "f_ana_judged_speed_table",
        "s and turns a minute, in pairs",
        "",
    ),
    ("ana_axis_turns_a_minute", "Turns a minute", ""),
    ("f_ana_judged_highest", "Highest order", ""),
    (
        "f_ana_judged_power",
        "Power of the machine from all channels",
        "",
    ),
    (
        "f_ana_judged_surface",
        "Surface the microphones stand on (m\u{b2})",
        "",
    ),
    (
        "f_ana_judged_silent",
        "Level while it stands, dB(A) (0: silence)",
        "",
    ),
    (
        "f_ana_judged_swallowed",
        "Open window the walls are worth (m\u{b2}, 0: no walls)",
        "",
    ),
    (
        "f_ana_judged_hours",
        "Hours a day beside it (0: not asked)",
        "",
    ),
    ("f_ana_judged_day_limit", "Allowed for 8 hours, dB(A)", ""),
    ("f_ana_judged_day_step", "Half as long for each", ""),
    ("f_ana_judged_lines", "Spectrum is right for", ""),
    ("ana_judged_lines_tones", "tones: the level of each", ""),
    ("ana_judged_lines_noise", "noise: the level in 1 Hz", ""),
    ("f_ana_judged_orders", "Strongest orders", ""),
    ("f_ana_judged_orders_chart", "Orders over the speed", ""),
    ("f_ana_judged_spectrum_chart", "Spectrum", ""),
    (
        "f_ana_judged_roughness_chart",
        "Roughness over the time",
        "",
    ),
    ("ana_col_tone_order", "Order", ""),
    ("ana_col_at_speed", "Turns a minute", ""),
    ("ana_col_roughness", "Roughness, asper", ""),
    (
        "ana_judged_roughness_passed",
        "Roughness passed 10 % of the time, asper",
        "",
    ),
    ("ana_judged_bother", "Annoyance as one number", ""),
    ("ana_judged_level_b", "Mean level of old meters, dB(B)", ""),
    ("ana_judged_slow_max", "Highest level, slow, dB(A)", ""),
    (
        "ana_judged_passed_10",
        "Level passed 10 % of the time, dB(A)",
        "",
    ),
    (
        "ana_judged_passed_50",
        "Level passed 50 % of the time, dB(A)",
        "",
    ),
    (
        "ana_judged_passed_90",
        "Level passed 90 % of the time, dB(A)",
        "",
    ),
    (
        "ana_judged_event",
        "All its energy in one second, dB(A)",
        "",
    ),
    (
        "ana_judged_power_level",
        "Power of the machine, dB(A) of 1 pW",
        "",
    ),
    (
        "ana_judged_power_silent",
        "Taken off for the silent room",
        "",
    ),
    ("ana_judged_power_walls", "Taken off for the walls", ""),
    ("ana_judged_dose", "Of the noise a day may bring, %", ""),
    (
        "ana_judged_day_level",
        "Level over the 8 hours of a day, dB(A)",
        "",
    ),
    ("ana_axis_pascal", "Pressure (Pa)", ""),
    ("f_ana_judged_place", "Its curve of levels, by number", ""),
    ("f_ana_judged_played", "Played as", ""),
    ("ana_judged_run_up", "a run through all frequencies", ""),
    ("ana_judged_steady", "a steady tone", ""),
    ("f_ana_judged_frequency", "Frequency (0: the loudest)", ""),
    ("f_ana_judged_length", "Lasts", ""),
    ("f_ana_judged_field", "It comes to the ear", ""),
    ("ana_judged_free", "from the front", ""),
    ("ana_judged_diffuse", "from all sides", ""),
    ("f_ana_judged_tones", "Single tones", ""),
    (
        "f_ana_judged_bands",
        "In bands a third of an octave wide",
        "",
    ),
    ("f_ana_judged_loudness_chart", "Loudness over the time", ""),
    (
        "f_ana_judged_levels_chart",
        "Levels over the time, in octaves",
        "",
    ),
    (
        "f_ana_judged_specific_chart",
        "Loudness over the critical bands",
        "",
    ),
    ("ana_col_over_noise", "Over the noise", ""),
    ("ana_col_prominence", "Over the bands beside", ""),
    ("ana_col_stands_out", "Stands out", ""),
    ("ana_col_seconds", "Time", ""),
    ("ana_col_loudness", "Loudness, sone", ""),
    ("ana_col_bark", "Critical band, Bark", ""),
    ("ana_col_specific", "sone/Bark", ""),
    (
        "ana_judged_loudness",
        "Loudness passed 5 % of the time, sone",
        "",
    ),
    ("ana_judged_phon", "Loudness level, phon", ""),
    ("ana_judged_loudest", "Highest loudness, sone", ""),
    ("ana_judged_sharpness", "Sharpness, acum", ""),
    ("ana_judged_roughness", "Roughness, asper", ""),
    ("ana_judged_fluctuation", "Fluctuation, vacil", ""),
    ("ana_judged_beats", "It beats with", ""),
    ("ana_judged_level", "Mean level", ""),
    ("ana_judged_level_a", "Mean level as heard, dB(A)", ""),
    ("ana_judged_level_c", "Mean level of loud sounds, dB(C)", ""),
    ("ana_judged_fast_max", "Highest level, fast, dB(A)", ""),
    ("ana_judged_peak_c", "Highest peak, dB(C)", ""),
    ("ana_judged_prominent", "Tones that stand out", ""),
    ("ana_sound_file", "Sound File", ""),
    (
        "prompt_ana_sound_file",
        "Choose the case whose sound is written, then OK",
        "",
    ),
    ("f_ana_sound_file_note", "Loudness", ""),
    (
        "ana_sound_file_note",
        "The name of the file says which pressure its highest possible value stands for",
        "",
    ),
    (
        "err_ana_no_judged_sound",
        "Add a Judged Sound study first",
        "",
    ),
    (
        "err_ana_sound_file",
        "This sound cannot be written: the log says why",
        "",
    ),
    (
        "err_ana_sound_file_old",
        "Compute the case first: its sound is not up to date",
        "",
    ),
];
