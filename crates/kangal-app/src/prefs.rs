// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where user preferences are kept between runs: a small JSON file in the
//! user's configuration folder on the desktop, the browser's local storage on
//! the web, memory in tests. What a preference means is decided in
//! `kangal-core` (`ribbon::RibbonPins`: large buttons and the mode each family
//! shows; `options::Options`: Tools > Options); this only stores text by key. The place of the tool settings
//! window is a layout preference of the window (`tool_settings.rs`).
//!
//! (eframe's own storage needs its `persistence` feature, which brings a new
//! dependency, and on the desktop it exists only with that feature.)

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The key of the ribbon's large buttons.
pub const RIBBON_KEY: &str = "ribbon_pins";
/// The key of look, tree, documents, mouse, recent files and macros.
pub const INTERFACE_KEY: &str = "interface";

pub trait Prefs {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&mut self, key: &str, value: String);
    /// [`Prefs::set`], and what a later version of the program had there stays
    /// under a key of its own: going back to an older one loses nothing.
    fn replace(&mut self, key: &str, value: String) {
        let there = self.get(key).unwrap_or_default();
        if let Some(aside) = kangal_core::file_version::kept_aside(key, &there, &value) {
            log::warn!("the setting {key} of a later version is kept as {aside}");
            self.set(&aside, there);
        }
        self.set(key, value);
    }
    /// Asked once at the start: where the store is kept from now on, when what
    /// is in it cannot be read. `None`: it can, or there is nothing.
    fn set_damaged_aside(&mut self) -> Option<String> {
        None
    }
    /// The settings an administrator gives to every user of this computer;
    /// `None` where there are none (a browser, tests).
    fn admin(&self) -> Option<String> {
        None
    }
}

/// Preferences in memory; clones share them (a test can hand the same store
/// to a second application, as a restart would find the file again).
#[derive(Clone, Default)]
pub struct MemoryPrefs(pub Rc<RefCell<BTreeMap<String, String>>>);

impl Prefs for MemoryPrefs {
    fn get(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }

    fn set(&mut self, key: &str, value: String) {
        self.0.borrow_mut().insert(key.to_owned(), value);
    }
}

/// The store of the platform the application was built for.
pub fn platform() -> Box<dyn Prefs> {
    Box::new(PlatformPrefs)
}

struct PlatformPrefs;

#[cfg(not(target_arch = "wasm32"))]
#[path = "prefs_file.rs"]
pub(crate) mod native;

#[cfg(not(target_arch = "wasm32"))]
impl Prefs for PlatformPrefs {
    fn get(&self, key: &str) -> Option<String> {
        native::get(key)
    }

    fn set(&mut self, key: &str, value: String) {
        native::set(key, value);
    }

    fn set_damaged_aside(&mut self) -> Option<String> {
        native::set_damaged_aside()
    }

    fn admin(&self) -> Option<String> {
        kangal_mcp::disk::admin_settings()
    }
}

#[cfg(target_arch = "wasm32")]
impl Prefs for PlatformPrefs {
    fn get(&self, key: &str) -> Option<String> {
        let storage = eframe::web_sys::window()?.local_storage().ok()??;
        storage
            .get_item(&format!("{}.{key}", kangal_core::name::WORD))
            .ok()?
    }

    fn set(&mut self, key: &str, value: String) {
        let storage = eframe::web_sys::window().and_then(|w| w.local_storage().ok().flatten());
        if let Some(storage) = storage {
            let _ = storage.set_item(&format!("{}.{key}", kangal_core::name::WORD), &value);
        }
    }
}

impl super::App {
    /// Applies the stored preferences.
    pub(super) fn load_prefs(&mut self) {
        let damaged = self.prefs.set_damaged_aside();
        let pins = self
            .prefs
            .get(RIBBON_KEY)
            .map(|t| kangal_core::ribbon::RibbonPins::from_json(&t))
            .unwrap_or_default();
        // The options: global preferences and the defaults of a new session.
        let admin = self.prefs.admin().and_then(|t| {
            let admin = kangal_core::options::Admin::from_json(&t);
            if admin.is_none() {
                log::warn!("the administrator's settings file is no JSON object");
            }
            admin
        });
        let own = self.prefs.get(kangal_core::options::OPTIONS_KEY);
        let options = kangal_core::options::Options::from_layers(
            &own.unwrap_or_default(),
            std::sync::Arc::new(admin.unwrap_or_default()),
        );
        self.session.set_options(options);
        if let Some(known) = self.prefs.get(crate::app::NOTICES_KEY) {
            self.session.set_known_notices(&known);
        }
        // The keyboard shortcuts: the user's bindings over the defaults.
        let shortcuts = self
            .prefs
            .get(kangal_core::shortcuts::SHORTCUTS_KEY)
            .map(|t| kangal_core::shortcuts::Shortcuts::from_json(&t))
            .unwrap_or_default();
        self.session.set_shortcuts(shortcuts);
        // The user's materials (Apply Material's library beside the
        // built-in catalogue).
        let library = self
            .prefs
            .get(kangal_core::material::LIBRARY_KEY)
            .map(|t| kangal_core::material::Library::from_json(&t))
            .unwrap_or_default();
        // Somebody else may have changed the file of a project library.
        #[cfg(not(target_arch = "wasm32"))]
        let library = {
            let mut library = library;
            library.refresh(|location| std::fs::read_to_string(location).ok());
            library
        };
        self.session.set_material_library(library);
        // What earlier studies took on this computer.
        if let Some(past) = self.prefs.get(kangal_core::runs::past::PAST_KEY) {
            let past = kangal_core::runs::past::History::from_json(&past);
            self.session.cx.runs.list().past = past;
        }
        self.session.ribbon = pins.clone();
        self.stored_ribbon = pins;
        let interface = self.prefs.get(INTERFACE_KEY);
        let interface = interface.map(|t| kangal_core::interface::Interface::from_json(&t));
        self.session.set_interface(interface.unwrap_or_default());
        self.settings.place = self
            .prefs
            .get(super::tool_settings::PLACE_KEY)
            .and_then(|t| super::tool_settings::SettingsWindow::place_from_json(&t));
        if let Some(kept) = damaged {
            self.tell_damaged(&kept);
        }
    }

    /// The settings were lost: said where every message is, for the person who
    /// may still take something out of the file.
    fn tell_damaged(&mut self, kept: &str) {
        use kangal_core::messages::{Kind, Source};
        let text = kangal_core::i18n::tr(self.session.lang, "prefs_damaged").replace("{}", kept);
        let now = kangal_core::platform::now_secs();
        let list = self.session.messages_mut();
        list.add(Kind::Warning, &text, Source::default(), now, false);
    }

    /// Stores the preferences when they changed (by the GUI or an agent).
    pub(super) fn store_prefs(&mut self) {
        // The document shown may be one whose tree is not up yet.
        if self.session.active_document() == self.doc_views.shown() {
            self.remember_branches();
        }
        if self.session.ribbon != self.stored_ribbon {
            self.prefs
                .replace(RIBBON_KEY, self.session.ribbon.to_json());
            self.stored_ribbon = self.session.ribbon.clone();
        }
        // Customize, the commands used last, recent files and macros.
        if let Some(text) = self.session.take_interface_change() {
            self.prefs.replace(INTERFACE_KEY, text);
        }
        // Tools > Options: stored when the dialog was accepted (by the user
        // or an agent).
        if let Some(options) = self.session.take_options_change() {
            self.prefs
                .replace(kangal_core::options::OPTIONS_KEY, options.to_json());
        }
        // Tools > Keyboard Shortcuts (or an agent): stored when applied.
        if let Some(bindings) = self.session.take_shortcuts_change() {
            self.prefs
                .replace(kangal_core::shortcuts::SHORTCUTS_KEY, bindings.to_json());
        }
        let past = self.session.cx.runs.list().past.take_change();
        if let Some(past) = past {
            self.prefs.set(kangal_core::runs::past::PAST_KEY, past);
        }
        // New Material (or an agent): stored when the library changed.
        if let Some(library) = self.session.take_material_library_change() {
            self.prefs
                .replace(kangal_core::material::LIBRARY_KEY, library.to_json());
        }
    }
}
