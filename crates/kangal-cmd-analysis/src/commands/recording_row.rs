// SPDX-License-Identifier: AGPL-3.0-or-later
//! The recorded sound of a study in its dialog: what the file holds, and the
//! button that asks for another (docs/design/heard-sound.md, "Recordings").

use crate::analysis::{Recording, StudyKind, RECORDING_ROW};
use crate::command::{Cx, Field, FieldValue, FileRequest};
use crate::surface_texture::base64_decode;
use kangal_sound::heard::read_wave;
use kangal_sound::SoundError;

const FILE: &str = "f_ana_recording_file";
/// The pressure a full value stands for, which files of ours have in their
/// names.
const FULL: &str = "f_ana_judged_full_pa";

#[derive(Default)]
pub(super) struct RecordingRow {
    own: Option<Recording>,
    /// What the row says: what is in the file, or why it cannot be read.
    said: String,
}

/// `take.wav: 2 channels, 12.5 s, 48000 values a second`.
fn told(r: &Recording) -> Result<String, SoundError> {
    let own = read_wave(r.bytes())?;
    let count = own.channels.len();
    let length = own.channels[0].len() as f64 / own.rate;
    let channels = if count == 1 { "channel" } else { "channels" };
    Ok(format!(
        "{}: {count} {channels}, {length:.1} s, {:.0} values a second",
        r.name, own.rate
    ))
}

/// The `0.632` of `Case, full 0.632 Pa.wav`.
fn full_in(name: &str) -> Option<f64> {
    let (_, behind) = name.rsplit_once(", full ")?;
    let (number, _) = behind.split_once(" Pa")?;
    number.parse().ok().filter(|v: &f64| *v > 0.0)
}

impl RecordingRow {
    pub(super) fn of(own: Option<&Recording>) -> RecordingRow {
        let said = own.map(|r| told(r).unwrap_or_else(|why| format!("{}: {why}", r.name)));
        RecordingRow {
            own: own.cloned(),
            said: said.unwrap_or_default(),
        }
    }

    pub(super) fn push_rows(&self, kind: StudyKind, out: &mut Vec<Field>) {
        if !kind.takes_recording() {
            return;
        }
        out.push(Field {
            key: RECORDING_ROW,
            value: FieldValue::Text,
        });
        out.push(Field {
            key: FILE,
            value: FieldValue::Button { enabled: true },
        });
    }

    pub(super) fn press(&self, cx: &mut Cx, key: &str) {
        if key == FILE {
            cx.file_request = Some(FileRequest::Import);
        }
    }

    pub(super) fn text(&self, key: &str) -> Option<String> {
        (key == RECORDING_ROW).then(|| self.said.clone())
    }

    /// `name|base64`; false when the row is another's.
    pub(super) fn set_text(
        &mut self,
        kind: &mut StudyKind,
        key: &str,
        text: &str,
    ) -> Result<bool, &'static str> {
        if key != RECORDING_ROW || !kind.takes_recording() {
            return Ok(false);
        }
        let own = text.rsplit_once('|');
        let own = own.and_then(|(name, data)| Some((name, base64_decode(data)?)));
        let (place, bytes) = own.ok_or("err_ana_recording")?;
        if bytes.len() > Recording::MOST {
            return Err("err_ana_recording_large");
        }
        let name = place.rsplit(['/', '\\']).next().unwrap_or(place);
        let new = Recording::new(name.to_owned(), bytes);
        match told(&new) {
            Ok(said) => self.said = said,
            Err(why) => {
                self.said = format!("{name}: {why}");
                self.own = None;
                return Err("err_ana_recording");
            }
        }
        if let (StudyKind::Form(form), Some(full)) = (kind, full_in(name)) {
            form.settings.put(FULL, full);
        }
        self.own = Some(new);
        Ok(true)
    }

    /// As it goes into a study of `kind`.
    pub(super) fn kept(&self, kind: StudyKind) -> Option<Recording> {
        self.own.clone().filter(|_| kind.takes_recording())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_can_say_how_loud_it_is() {
        assert_eq!(full_in("Judged Sound.1, full 0.632 Pa.wav"), Some(0.632));
        assert_eq!(full_in("take 7.wav"), None);
        assert_eq!(full_in("x, full loud Pa.wav"), None);
    }
}
