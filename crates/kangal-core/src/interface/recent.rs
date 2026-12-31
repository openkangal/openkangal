// SPDX-License-Identifier: AGPL-3.0-or-later
//! The files used last, with a small picture of each, for the start page
//! (docs/design/interface-customize.md, "Documents"). Only places the front
//! end can open again are kept: a file the browser handed over is not.

use super::Interface;
use serde_json::{json, Value};

/// The most files that are kept; the row `recent_files` shows fewer.
pub const MAX_FILES: usize = 20;
/// The size of a picture in pixels.
pub const PICTURE: [usize; 2] = [96, 72];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentFile {
    /// Where the front end opens it again.
    pub location: String,
    /// The document's name when it was stored.
    pub name: String,
    /// Grey levels, row by row ([`PICTURE`]); 0 is empty. Empty: no picture.
    pub picture: Vec<u8>,
}

/// Sixteen grey levels are enough for a small picture: one letter a pixel.
fn picture_text(picture: &[u8]) -> String {
    picture.iter().map(|p| char::from(b'a' + p / 16)).collect()
}

fn picture_of(text: &str) -> Option<Vec<u8>> {
    let level = |b: u8| (b'a'..=b'p').contains(&b).then(|| (b - b'a') * 17);
    let all: Option<Vec<u8>> = text.bytes().map(level).collect();
    all.filter(|p| p.len() == PICTURE[0] * PICTURE[1])
}

impl RecentFile {
    pub(crate) fn to_value(&self) -> Value {
        json!({
            "location": self.location,
            "name": self.name,
            "picture": picture_text(&self.picture),
        })
    }

    pub(crate) fn from_value(value: &Value) -> Option<RecentFile> {
        let text = |key: &str| value.get(key).and_then(Value::as_str);
        let location = text("location").filter(|l| !l.is_empty())?;
        Some(RecentFile {
            location: location.to_owned(),
            name: text("name").unwrap_or(location).to_owned(),
            picture: text("picture").and_then(picture_of).unwrap_or_default(),
        })
    }
}

impl Interface {
    /// The files to show on the start page, the one used last first.
    pub fn recent_files(&self) -> &[RecentFile] {
        let shown = self.number("recent_files") as usize;
        &self.files[..self.files.len().min(shown)]
    }

    /// `location` was opened or stored. Without a picture the one it has is
    /// kept.
    pub fn note_file(&mut self, location: &str, name: &str, picture: Option<Vec<u8>>) {
        if location.is_empty() {
            return;
        }
        let old = self.files.iter().position(|f| f.location == location);
        let old = old.map(|i| self.files.remove(i));
        let file = RecentFile {
            location: location.to_owned(),
            name: name.to_owned(),
            picture: picture
                .or_else(|| old.map(|f| f.picture))
                .unwrap_or_default(),
        };
        self.files.insert(0, file);
        self.files.truncate(MAX_FILES);
        self.changed = true;
    }

    /// Takes `location` off the list (the file itself is not touched).
    pub fn forget_file(&mut self, location: &str) {
        self.files.retain(|f| f.location != location);
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_file_is_first_and_pictures_survive_the_stored_form() {
        let mut i = Interface::default();
        let picture = vec![17 * 5; PICTURE[0] * PICTURE[1]];
        i.note_file("a.kpart", "A", Some(picture.clone()));
        i.note_file("b.kpart", "B", None);
        i.note_file("a.kpart", "A2", None);
        let names: Vec<_> = i.recent_files().iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["A2", "B"]);
        assert_eq!(i.recent_files()[0].picture, picture);
        let read = Interface::from_json(&i.to_json());
        assert_eq!(read.recent_files(), i.recent_files());
        i.forget_file("a.kpart");
        assert_eq!(i.recent_files().len(), 1);
    }
}
