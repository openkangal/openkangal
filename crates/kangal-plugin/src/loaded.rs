// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plugins of this run of the program: read once at its start, before
//! the commands are put together. One that cannot be used stays in the list
//! with the reason, and the program goes on without it.

use crate::describe;
use crate::manifest::{Manifest, FILE};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The texts of a plugin by their names in its folder.
pub type Files = BTreeMap<String, String>;

/// A folder that may be a plugin.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// Its name, for messages.
    pub folder: String,
    /// Where it is; empty where there are no folders.
    pub place: String,
    pub files: Files,
    /// Why it could not be read.
    pub problem: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Loaded {
    pub folder: String,
    pub place: String,
    pub manifest: Option<Manifest>,
    pub files: Files,
    /// Why it is not used.
    pub problem: Option<String>,
}

static PLUGINS: OnceLock<Vec<Loaded>> = OnceLock::new();

/// Every plugin found, those with a problem included.
pub fn all() -> &'static [Loaded] {
    PLUGINS.get().map_or(&[], Vec::as_slice)
}

/// The plugins that can be used.
pub(crate) fn usable() -> impl Iterator<Item = (&'static Manifest, &'static Loaded)> {
    let all = all().iter().filter(|p| p.problem.is_none());
    all.filter_map(|p| Some((p.manifest.as_ref()?, p)))
}

/// Is a generator here and on?
fn generates() -> bool {
    usable().any(|(m, _)| m.generates() && crate::is_on(&m.id))
}

/// Takes the plugins `found`, with what the user agreed to (`stored`, as
/// [`crate::take_change`] gave it). Called once, after the commands of the
/// program were installed and before anything asked for one; later calls
/// change nothing and say so.
pub fn start(found: Vec<Found>, stored: Option<&str>) -> bool {
    if PLUGINS.set(load(found)).is_err() {
        return false;
    }
    crate::state::read(stored);
    kangal_core::plugin_script::install_hooks(kangal_core::plugin_script::Hooks {
        here: crate::module::here,
        open: crate::command::reopen,
        attempt: kangal_macro::try_plugin,
        generates,
    });
    kangal_core::artisan::offer_nodes(crate::blocks::nodes());
    kangal_core::registry::install(&[crate::module::MODULE])
}

fn load(found: Vec<Found>) -> Vec<Loaded> {
    let mut out: Vec<Loaded> = Vec::new();
    for f in found {
        let mut loaded = one(f);
        let id = |l: &Loaded| l.manifest.as_ref().map(|m| m.id.clone());
        let own = id(&loaded);
        let twin = out.iter().find(|o| own.is_some() && id(o) == own);
        // What is wrong with the plugin itself is said first.
        if let Some(twin) = twin.filter(|_| loaded.problem.is_none()) {
            let first = &twin.folder;
            loaded.problem = Some(format!("the folder {first} has a plugin with the same id"));
        }
        if let Some(problem) = &loaded.problem {
            let folder = &loaded.folder;
            log::warn!(target: "kangal_plugin", "plugin {folder} is not used: {problem}");
        }
        out.push(loaded);
    }
    out
}

fn one(found: Found) -> Loaded {
    let mut out = Loaded {
        folder: found.folder,
        place: found.place,
        manifest: None,
        problem: found.problem,
        files: found.files,
    };
    if out.problem.is_some() {
        return out;
    }
    let text = describe::text_of(&out.files, FILE);
    match text.and_then(describe::read) {
        Ok(m) => {
            out.problem = describe::check_files(&m, &out.files).err();
            out.manifest = Some(m);
        }
        Err(e) => out.problem = Some(e),
    }
    out
}
