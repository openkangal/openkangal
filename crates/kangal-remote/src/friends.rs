// SPDX-License-Identifier: AGPL-3.0-or-later
//! The computers a person made friends, kept as a file beside the key. Each
//! side of a friendship has a list of its own; taking somebody out of one
//! ends it.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Hash, RemoteError};

const FILE: &str = "computers.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friend {
    /// As this list calls it: no two have the same.
    pub name: String,
    /// The hash of its key, in hex.
    pub key: String,
    /// Where it computes for us, `name:port`; `None`: only we compute for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// What it computes with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processor: Option<String>,
    /// It may send us jobs.
    #[serde(default)]
    pub may_send: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Friends(pub Vec<Friend>);

pub(crate) fn in_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What another computer said, for one line of a window: no more than `most`
/// signs, without those that cannot be seen or turn the order of the others.
pub(crate) fn one_line(text: &str, most: usize) -> String {
    let turns = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let shown = text.chars().filter(|c| !c.is_control() && !turns(*c));
    let text: String = shown.take(most).collect();
    text.trim().to_owned()
}

/// A name for a list.
fn plain(name: &str) -> String {
    match one_line(name, 60) {
        name if name.is_empty() => "Computer".into(),
        name => name,
    }
}

impl Friend {
    /// Has it another kind of processor than this computer? Then the last
    /// digits may differ.
    pub fn is_other_kind(&self) -> bool {
        let own = self.processor.as_ref();
        own.is_some_and(|p| *p != crate::processor())
    }

    pub(crate) fn is(&self, key: &Hash) -> bool {
        self.key == in_hex(key)
    }
}

impl Friends {
    pub fn read(folder: &Path) -> Friends {
        let text = fs::read_to_string(folder.join(FILE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn write(&self, folder: &Path) -> Result<(), RemoteError> {
        let files = |e: &dyn ToString| RemoteError::Files(e.to_string());
        let text = serde_json::to_string_pretty(self).map_err(|e| files(&e))?;
        // In one step: a crash leaves the list there is.
        let new = folder.join(format!("{FILE}.new"));
        fs::create_dir_all(folder).map_err(|e| files(&e))?;
        fs::write(&new, text).map_err(|e| files(&e))?;
        fs::rename(&new, folder.join(FILE)).map_err(|e| files(&e))
    }

    pub fn named(&self, name: &str) -> Option<&Friend> {
        self.0.iter().find(|f| f.name == name)
    }

    pub(crate) fn of_key(&self, key: &Hash) -> Option<&Friend> {
        self.0.iter().find(|f| f.is(key))
    }

    /// Notes the computer with `key`: where it computes for us, or that it may
    /// send us jobs. One that is known already keeps its name.
    pub(crate) fn note(&mut self, key: &Hash, name: &str, address: Option<&str>, may_send: bool) {
        if let Some(own) = self.0.iter_mut().find(|f| f.is(key)) {
            own.may_send |= may_send;
            if let Some(address) = address {
                own.address = Some(address.to_owned());
            }
            return;
        }
        let wanted = plain(name);
        let mut name = wanted.clone();
        let mut number = 2;
        while self.named(&name).is_some() {
            name = format!("{wanted} {number}");
            number += 1;
        }
        self.0.push(Friend {
            name,
            key: in_hex(key),
            address: address.map(str::to_owned),
            processor: None,
            may_send,
        });
    }

    pub(crate) fn computes_with(&mut self, key: &Hash, processor: &str) {
        if let Some(own) = self.0.iter_mut().find(|f| f.is(key)) {
            own.processor = Some(processor.to_owned());
        }
    }

    pub fn forget(&mut self, name: &str) {
        self.0.retain(|f| f.name != name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_others_say_is_one_line() {
        assert_eq!(one_line(" a\nb\u{202e}c\x1b[2J ", 60), "abc[2J");
        assert_eq!(one_line("abcdef", 3), "abc");
        assert_eq!(plain("\n"), "Computer");
    }

    #[test]
    fn a_friend_is_known_by_its_key() {
        let mut all = Friends::default();
        all.note(&[1; 32], "Tower", None, true);
        all.note(&[2; 32], "Tower\n", Some("tower:4711"), false);
        all.note(&[1; 32], "Other", Some("house:4711"), false);
        assert_eq!(all.0.len(), 2);
        let first = all.of_key(&[1; 32]).unwrap();
        assert_eq!(first.name, "Tower");
        assert!(first.may_send && first.address.as_deref() == Some("house:4711"));
        let second = all.named("Tower 2").unwrap();
        assert!(second.is(&[2; 32]) && !second.may_send);
        all.forget("Tower");
        assert!(all.of_key(&[1; 32]).is_none());
        let text = serde_json::to_string(&all).unwrap();
        assert_eq!(serde_json::from_str::<Friends>(&text).unwrap(), all);
    }
}
