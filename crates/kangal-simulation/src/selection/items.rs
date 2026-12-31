// SPDX-License-Identifier: AGPL-3.0-or-later
//! A list of items with permanent ids and unique names, as named selections
//! and conditions both are, and its layout in a file.
//! Design note: docs/design/analysis-conditions.md.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The newest layout of an [`ItemSet`] in a file.
const VERSION: u32 = 1;

pub trait Item: Clone {
    type Id: Copy + PartialEq + From<u64> + Into<u64>;
    /// What messages call it.
    const WORD: &'static str;

    fn id(&self) -> Self::Id;
    fn set_id(&mut self, id: Self::Id);
    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
}

/// Why a change of a set, or its file, is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemError {
    NameTaken {
        word: &'static str,
        name: String,
    },
    EmptyName {
        word: &'static str,
    },
    IdTaken {
        word: &'static str,
        id: u64,
    },
    Unknown {
        word: &'static str,
        id: u64,
    },
    /// Still used, by the items with these names.
    InUse {
        word: &'static str,
        by: Vec<String>,
    },
    /// Written by a newer program.
    NewerVersion {
        word: &'static str,
        version: u32,
    },
    /// No kind of condition has this id.
    UnknownKind(String),
}

impl fmt::Display for ItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ItemError::NameTaken { word, name } => {
                write!(f, "there is already a {word} named {name}")
            }
            ItemError::EmptyName { word } => write!(f, "a {word} needs a name"),
            ItemError::IdTaken { word, id } => {
                write!(f, "there is already a {word} with the number {id}")
            }
            ItemError::Unknown { word, id } => write!(f, "there is no {word} with the number {id}"),
            ItemError::InUse { word, by } => write!(f, "the {word} is used by {}", by.join(", ")),
            ItemError::NewerVersion { word, version } => {
                write!(
                    f,
                    "the list of {word}s was written by a newer version ({version})"
                )
            }
            ItemError::UnknownKind(kind) => write!(f, "there is no kind of condition \"{kind}\""),
        }
    }
}

impl std::error::Error for ItemError {}

/// Items in the order of the tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    try_from = "Stored<T>",
    into = "Stored<T>",
    bound(
        serialize = "T: Item + Serialize",
        deserialize = "T: Item + Deserialize<'de>"
    )
)]
pub struct ItemSet<T> {
    next_id: u64,
    items: Vec<T>,
}

/// The set as it stands in a file.
#[derive(Serialize, Deserialize)]
struct Stored<T> {
    version: u32,
    next_id: u64,
    items: Vec<T>,
}

impl<T> From<ItemSet<T>> for Stored<T> {
    fn from(s: ItemSet<T>) -> Self {
        Stored {
            version: VERSION,
            next_id: s.next_id,
            items: s.items,
        }
    }
}

impl<T: Item> TryFrom<Stored<T>> for ItemSet<T> {
    type Error = ItemError;

    fn try_from(s: Stored<T>) -> Result<Self, ItemError> {
        if s.version > VERSION {
            return Err(ItemError::NewerVersion {
                word: T::WORD,
                version: s.version,
            });
        }
        let mut set = ItemSet {
            next_id: s.next_id.max(1),
            items: Vec::new(),
        };
        for item in s.items {
            set.insert(item)?;
        }
        Ok(set)
    }
}

impl<T> Default for ItemSet<T> {
    fn default() -> Self {
        Self {
            next_id: 1,
            items: Vec::new(),
        }
    }
}

impl<T: Item> ItemSet<T> {
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, id: T::Id) -> Option<&T> {
        self.items.iter().find(|s| s.id() == id)
    }

    pub fn by_name(&self, name: &str) -> Option<&T> {
        self.items.iter().find(|s| s.name() == name)
    }

    /// Changes an item. Its id stays; a name that is empty or taken refuses
    /// the whole change.
    pub fn update(&mut self, id: T::Id, change: impl FnOnce(&mut T)) -> Result<(), ItemError> {
        let at = self.position(id)?;
        let mut item = self.items[at].clone();
        change(&mut item);
        item.set_id(id);
        let name = self.checked_name(item.name(), id)?;
        item.set_name(name);
        self.items[at] = item;
        Ok(())
    }

    pub fn rename(&mut self, id: T::Id, name: &str) -> Result<(), ItemError> {
        self.update(id, |item| item.set_name(name.to_string()))
    }

    /// Takes an item with its own id, for example one of the counter of the
    /// document.
    pub fn insert(&mut self, mut item: T) -> Result<T::Id, ItemError> {
        let id = item.id();
        if self.get(id).is_some() {
            return Err(ItemError::IdTaken {
                word: T::WORD,
                id: id.into(),
            });
        }
        let name = self.checked_name(item.name(), id)?;
        item.set_name(name);
        self.next_id = self.next_id.max(id.into().saturating_add(1));
        self.items.push(item);
        Ok(id)
    }

    /// Moves an item to a place in the order, counted from 0.
    pub fn move_to(&mut self, id: T::Id, place: usize) -> Result<(), ItemError> {
        let at = self.position(id)?;
        let item = self.items.remove(at);
        self.items.insert(place.min(self.items.len()), item);
        Ok(())
    }

    /// The first free name "base.n".
    pub fn free_name(&self, base: &str) -> String {
        let taken: std::collections::HashSet<&str> = self.items.iter().map(Item::name).collect();
        let mut n = 1;
        loop {
            let name = format!("{base}.{n}");
            if !taken.contains(name.as_str()) {
                return name;
            }
            n += 1;
        }
    }

    /// Appends an item with the next id and a free name.
    pub(crate) fn push_new(&mut self, base: &str, make: impl FnOnce(T::Id, String) -> T) -> T::Id {
        let id = T::Id::from(self.next_id);
        self.next_id += 1;
        let item = make(id, self.free_name(base));
        self.items.push(item);
        id
    }

    pub(crate) fn take(&mut self, id: T::Id) -> Result<T, ItemError> {
        let at = self.position(id)?;
        Ok(self.items.remove(at))
    }

    fn position(&self, id: T::Id) -> Result<usize, ItemError> {
        let found = self.items.iter().position(|s| s.id() == id);
        found.ok_or(ItemError::Unknown {
            word: T::WORD,
            id: id.into(),
        })
    }

    fn checked_name(&self, name: &str, id: T::Id) -> Result<String, ItemError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ItemError::EmptyName { word: T::WORD });
        }
        match self.by_name(name) {
            Some(other) if other.id() != id => Err(ItemError::NameTaken {
                word: T::WORD,
                name: name.to_string(),
            }),
            _ => Ok(name.to_string()),
        }
    }
}
