// SPDX-License-Identifier: AGPL-3.0-or-later
//! A recorded sound kept in a study (docs/design/heard-sound.md,
//! "Recordings"): the file as it came, never changed.

use super::{Study, StudyKind, JUDGED_SOUND};
use crate::implicit::GridBytes;
use serde::{Deserialize, Serialize};

/// The row of the dialog that takes the file: `name|base64`.
pub const RECORDING_ROW: &str = "f_ana_judged_recording";

/// A sound file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Written")]
pub struct Recording {
    /// The name of the file.
    pub name: String,
    /// Its bytes: shared by the copies of the study.
    data: GridBytes,
    /// A number made of all bytes, for stamps.
    #[serde(skip)]
    print: u64,
}

#[derive(Deserialize)]
struct Written {
    name: String,
    data: GridBytes,
}

impl From<Written> for Recording {
    fn from(w: Written) -> Recording {
        Recording {
            print: print(w.data.as_slice()),
            name: w.name,
            data: w.data,
        }
    }
}

/// FNV-1a. It must not change: files hold stamps made of it.
fn print(bytes: &[u8]) -> u64 {
    let next = |sum: u64, b: &u8| (sum ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, next)
}

impl Recording {
    /// The most bytes of one file.
    pub const MOST: usize = 48 << 20;

    pub fn new(name: String, bytes: Vec<u8>) -> Recording {
        Recording {
            name,
            print: print(&bytes),
            data: GridBytes::new(bytes),
        }
    }

    pub fn bytes(&self) -> &[u8] {
        self.data.as_slice()
    }

    /// What a stamp says of it.
    pub fn stamp(&self) -> String {
        format!("recording {:x}", self.print)
    }
}

impl StudyKind {
    /// Is it one that judges a recorded sound?
    pub fn takes_recording(self) -> bool {
        self.form().is_some_and(|f| {
            f.of.id == JUDGED_SOUND.id && f.settings.chosen("source") == "recording"
        })
    }
}

impl Study {
    /// Is it without the recording it asks for?
    pub fn lacks_recording(&self) -> bool {
        self.recording.is_none() && self.kind.takes_recording()
    }

    /// Can what it has be kept? One that is not asked for now does no harm.
    pub(super) fn recording_is_usable(&self) -> bool {
        let judges = self.kind.form().is_some_and(|f| f.of.id == JUDGED_SOUND.id);
        let fits = |r: &Recording| judges && r.bytes().len() <= Recording::MOST;
        self.recording.as_ref().is_none_or(fits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_comes_back_from_its_file() {
        let own = Recording::new("a.wav".into(), vec![1, 2, 3, 255]);
        let text = serde_json::to_string(&own).unwrap();
        assert_eq!(text, r#"{"name":"a.wav","data":"AQID/w=="}"#);
        let back: Recording = serde_json::from_str(&text).unwrap();
        assert_eq!((&back, back.stamp()), (&own, own.stamp()));
        // The known print of a letter.
        assert_eq!(print(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
