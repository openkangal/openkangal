// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of the Judged Sound study and of Sound File.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/sound/judged.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/judged/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/judged/made.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/judged/file.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/judged/recorded.rs",
    "crates/kangal-cmd-analysis/src/commands/recording_row.rs",
    "crates/kangal-model/src/analysis/recording.rs",
    "crates/kangal-sound/src/heard/mod.rs",
];

pub(super) const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_judged_sound",
        summary: en("Adds a case that says how a sound is felt: how loud, how sharp, how rough, and whether a tone stands out of it."),
        when: en("When two designs have the same level but do not sound the same, or to judge a recording or a measured pressure over time."),
        steps: &[
            en("Compute a Room Sound, Sent Sound or Flow Noise study, or have a recording (WAV) or a table of a pressure over time."),
            en("Click Judged Sound, choose that study, the sound file or the table, and click OK."),
            en("Click Compute, then Results: numbers, tones, and the loudness and levels over the time."),
            en("Sound File writes the sound, to be listened to."),
        ],
        inputs: &[
            en("Sound of the study: levels over the frequency from a Room Sound or Sent Sound study, or the noise of a Flow Noise study, which is played as noise with its tones."),
            en("Its curve of levels, by number: the first one, the second one ... of the chart of levels; in a Room Sound study the first is the mean of the space, then come the microphones."),
            en("Played as: one tone that runs through all frequencies, the same time for each octave; or a steady tone, the loudest one or that of the frequency given."),
            en("Table: s and Pa in pairs, typed, pasted or read from a file with a pair in each line. A mean pressure is taken away. At most 100 000 pairs and 60 s."),
            en("From the front, or from all sides as in a room."),
            en("Recording: a WAV file of 8 to 32 bits with any number of channels, 48 MB at most; it is kept in the study as it is. Say which pressure (Pa) its highest value stands for, or from when to when a calibrator of 94 or 114 dB sounds in it. The piece and the band that are judged can be chosen: 60 s at most."),
            en("Speed of the machine: from a channel with pulses, or a table of s and turns a minute. The results then have the strongest orders over the speed. It needs 32 turns without a jump of the speed."),
            en("Power of the machine from all channels: every channel but that of the pulses is a microphone with the same share of the surface and the same loudness of its values. Give the surface around the machine, the level while it stands, and what the walls swallow (0.16 times m\u{b3} over the seconds of the echo)."),
            en("Hours a day beside it: the part of the allowed noise it brings, and the level of the day."),
            en("Spectrum is right for tones, where each line has the level of a tone there, or for noise, with the level in 1 Hz."),
        ],
        creates: en("Judged Sound.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Twice as many sone are felt twice as loud. A narrow noise at 1 kHz has a sharpness of 1 acum; high tones raise it. Beats of 20 to 200 a second are felt as roughness (1 asper: a tone of 1 kHz at 60 dB that swells 70 times a second), slower ones as fluctuation, which only serves to compare sounds. Roughness and annoyance are models of what people say in tests, not of a standard. The numbers can be watched by sensors, so a design loop can work on them."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, JUDGED_SOUND); forms::sound::judged -> kangal_sound::heard::judge", FILES, "Analysis::studies (analysis::Study), Study::curve, Study::recording"),
    },
    ToolHelp {
        id: "ana_sound_file",
        summary: en("Writes the sound of a Judged Sound study as a WAV file for any player."),
        when: en("To hear what a computed curve of levels means, or to let others listen."),
        steps: &[
            en("Compute a Judged Sound study."),
            en("Click Sound File, choose the case and click OK, then say where the file goes."),
        ],
        inputs: &[en("Case: a Judged Sound study whose solution is up to date.")],
        creates: en("A WAV file with one channel of 16 bits. The document does not change."),
        shortcuts: NONE,
        tips: en("Each file is as loud as a file can be. Its name says which pressure its highest possible value stands for: compare two sounds with that in mind, and start with the player turned down."),
        dev: dev("forms::sound::judged::file::SoundFile -> kangal_sound::heard::write_wave", FILES, "FileRequest::Export"),
    },
];
