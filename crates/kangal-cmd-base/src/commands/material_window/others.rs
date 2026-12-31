// SPDX-License-Identifier: AGPL-3.0-or-later
//! Project libraries whose files hold something else than the library here:
//! somebody else changed them. The user says whose changes stay before
//! anything is written (docs/design/materials.md, "The libraries").

use crate::material::Library;
use kangal_matdata::Library as Data;

/// A file with what it holds now.
struct Other {
    name: String,
    location: String,
    now: Data,
}

#[derive(Default)]
pub(super) struct Others {
    /// Asked about one after the other.
    open: Vec<Other>,
    /// The files that were taken over.
    taken: Vec<String>,
}

/// How the materials of `now` differ from those `here`.
fn differences(here: &Data, now: &Data) -> String {
    let of = |l: &Data, name: &str| l.materials().iter().find(|m| m.name == name).cloned();
    let (mut new, mut other) = (0, 0);
    for m in now.materials() {
        match of(here, &m.name) {
            None => new += 1,
            Some(own) if own != *m => other += 1,
            Some(_) => {}
        }
    }
    let missing = here.materials().iter();
    let missing = missing.filter(|m| of(now, &m.name).is_none()).count();
    format!("{other} with other values, {new} not here, {missing} missing there")
}

impl Others {
    pub(super) fn add(&mut self, name: String, location: String, now: Data) {
        self.open.retain(|o| o.location != location);
        self.open.push(Other {
            name,
            location,
            now,
        });
    }

    /// Nothing is left to decide.
    pub(super) fn are_settled(&self) -> Result<(), &'static str> {
        match self.open.is_empty() {
            true => Ok(()),
            false => Err("err_matw_other"),
        }
    }

    /// What the first one is about; empty when there is none.
    pub(super) fn text(&self, library: &Library) -> String {
        let Some(o) = self.open.first() else {
            return String::new();
        };
        let mut projects = library.projects().iter();
        let here = projects.find(|p| p.location == o.location);
        let what = here.map_or_else(String::new, |p| differences(&p.library, &o.now));
        format!("{}: {what}", o.name)
    }

    /// Takes the first one as its file has it.
    pub(super) fn take(&mut self, library: &mut Library) -> Result<(), &'static str> {
        if self.open.is_empty() {
            return Ok(());
        }
        let o = self.open.remove(0);
        let text = o.now.to_json();
        library
            .attach(&o.location, &text)
            .map_err(|_| "err_matw_file")?;
        self.taken.push(o.location);
        Ok(())
    }

    /// The places taken since this was last asked.
    pub(super) fn taken(&mut self) -> Vec<String> {
        std::mem::take(&mut self.taken)
    }

    /// The first one stays as it is here; what its file holds and will be
    /// written over.
    pub(super) fn keep(&mut self) -> Option<(String, Data)> {
        if self.open.is_empty() {
            return None;
        }
        let o = self.open.remove(0);
        Some((o.location, o.now))
    }
}
