// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of messages (docs/design/messages.md): what the program told the person
//! in this run. It is the memory; where a message shows today, in its dialog, in the
//! tree or in the status bar, it shows as well. Nothing of it is stored or sent.

use crate::doc::FeatureId;
use crate::workspace::DocumentId;

/// So many are kept; the oldest goes first.
const MOST: usize = 200;
/// The longest text, in characters.
const LONGEST: usize = 2000;

/// What a message is, the worst last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Said in passing.
    News,
    /// Work that ended well.
    Done,
    /// It was done, and something about it is odd.
    Warning,
    /// It was not done.
    Error,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Error, Kind::Warning, Kind::Done, Kind::News];

    /// Its name for scripts and agents.
    pub fn name(self) -> &'static str {
        match self {
            Kind::News => "news",
            Kind::Done => "done",
            Kind::Warning => "warning",
            Kind::Error => "error",
        }
    }

    /// The key of the text for several of them.
    pub fn text(self) -> &'static str {
        match self {
            Kind::News => "msg_news",
            Kind::Done => "msg_done",
            Kind::Warning => "msg_warnings",
            Kind::Error => "msg_errors",
        }
    }
}

/// Where a message came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub document: Option<DocumentId>,
    /// The name of the document.
    pub name: String,
    /// The command that ran.
    pub command: Option<&'static str>,
    /// The feature, constraint or study it is about.
    pub item: Option<FeatureId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// Counts all that was said. One said again has a new number.
    pub number: u64,
    pub kind: Kind,
    pub text: String,
    pub source: Source,
    /// When it was said last, in seconds since 1970.
    pub at: Option<u64>,
    /// How often it was said.
    pub count: u32,
    pub read: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Messages {
    /// The newest last.
    all: Vec<Message>,
    said: u64,
}

impl Messages {
    /// Adds a message. `seen`: the person has it before their eyes already, so it
    /// counts as read. The same one said again moves to the front and is counted.
    pub fn add(&mut self, kind: Kind, text: &str, source: Source, at: Option<u64>, seen: bool) {
        let text: String = text.trim().chars().take(LONGEST).collect();
        if text.is_empty() {
            return;
        }
        self.said += 1;
        // The command is no part of it: the same fault may come from OK and from
        // the update after it.
        let same = |m: &Message| {
            m.kind == kind
                && m.text == text
                && (m.source.document, m.source.item) == (source.document, source.item)
        };
        let before = self.all.iter().position(same).map(|i| self.all.remove(i));
        if self.all.len() >= MOST {
            self.all.remove(0);
        }
        self.all.push(Message {
            number: self.said,
            kind,
            text,
            source,
            at,
            count: before.map_or(1, |m| m.count.saturating_add(1)),
            read: seen,
        });
    }

    /// The newest first.
    pub fn iter(&self) -> impl Iterator<Item = &Message> {
        self.all.iter().rev()
    }

    pub fn get(&self, number: u64) -> Option<&Message> {
        self.all.iter().find(|m| m.number == number)
    }

    pub fn unread(&self) -> usize {
        self.all.iter().filter(|m| !m.read).count()
    }

    /// The worst kind of what is not read.
    pub fn worst(&self) -> Option<Kind> {
        let unread = self.all.iter().filter(|m| !m.read);
        unread.map(|m| m.kind).max()
    }

    pub fn mark_read(&mut self) {
        self.all.iter_mut().for_each(|m| m.read = true);
    }

    pub fn remove(&mut self, number: u64) {
        self.all.retain(|m| m.number != number);
    }

    pub fn clear(&mut self) {
        self.all.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(list: &mut Messages, kind: Kind, text: &str) {
        list.add(kind, text, Source::default(), None, false);
    }

    #[test]
    fn the_same_again_is_counted_and_comes_to_the_front() {
        let mut list = Messages::default();
        told(&mut list, Kind::Error, "a");
        told(&mut list, Kind::Warning, "b");
        list.mark_read();
        told(&mut list, Kind::Error, " a ");
        let rows: Vec<_> = list.iter().map(|m| (&*m.text, m.count, m.read)).collect();
        assert_eq!(rows, [("a", 2, false), ("b", 1, true)]);
        // Another kind or another place is another message.
        told(&mut list, Kind::Warning, "a");
        let there = Source {
            document: Some(2),
            ..Source::default()
        };
        list.add(Kind::Error, "a", there, None, false);
        assert_eq!(list.iter().count(), 4);
        told(&mut list, Kind::Error, "  ");
        assert_eq!(list.iter().count(), 4, "nothing was said");
    }

    #[test]
    fn the_list_is_bounded_and_the_oldest_goes() {
        let mut list = Messages::default();
        for n in 0..MOST + 5 {
            told(&mut list, Kind::News, &format!("{n}"));
        }
        assert_eq!(list.iter().count(), MOST);
        assert_eq!(list.iter().last().unwrap().text, "5");
        told(&mut list, Kind::Error, &"x".repeat(LONGEST + 1));
        assert_eq!(list.iter().next().unwrap().text.len(), LONGEST);
    }

    #[test]
    fn the_worst_unread_one_leads() {
        let mut list = Messages::default();
        assert_eq!((list.worst(), list.unread()), (None, 0));
        told(&mut list, Kind::Done, "a");
        told(&mut list, Kind::Error, "b");
        told(&mut list, Kind::Warning, "c");
        list.add(Kind::News, "d", Source::default(), None, true);
        assert_eq!((list.worst(), list.unread()), (Some(Kind::Error), 3));
        let error = list.iter().find(|m| m.kind == Kind::Error).unwrap().number;
        list.remove(error);
        assert_eq!(list.worst(), Some(Kind::Warning));
        list.mark_read();
        assert_eq!((list.worst(), list.unread()), (None, 0));
        list.clear();
        assert!(list.iter().next().is_none());
    }
}
