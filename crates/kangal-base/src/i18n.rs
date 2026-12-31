// SPDX-License-Identifier: AGPL-3.0-or-later
//! User-visible text. Code refers to text by key only.
//!
//! Command and feature names stay in their usual English CAD terms in every language,
//! so documentation and habits carry over; prompts and labels are translated.
//!
//! The program is English only: every key needs English; the Turkish column is
//! optional and frozen (an empty one falls back to English). Translations are
//! finished last.
//!
//! The texts live with the modules that own them (`kangal_commands::modules`): each
//! registers its `(key, English, Turkish)` table.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Tr,
}

/// Where the texts are looked up: the English and Turkish text of a key.
type Texts = fn(&str) -> Option<(&'static str, &'static str)>;

static TEXTS: OnceLock<Texts> = OnceLock::new();

/// Says where the texts are; the registry does it once, when the program's
/// commands are installed. A second call changes nothing.
pub fn set_texts(texts: Texts) {
    let _ = TEXTS.set(texts);
}

fn text(key: &str) -> Option<(&'static str, &'static str)> {
    let texts = TEXTS.get().unwrap_or_else(|| panic!("{}", NO_COMMANDS));
    texts(key)
}

/// What a program is told that forgot to install its commands: without
/// them there is no ribbon, no text and nothing to run.
pub const NO_COMMANDS: &str =
    "no commands are installed: call `kangal_commands::install()` once at program start \
     (a test program: `kangal_commands::install_for_tests!();` in its root file)";

/// Translation of `key`; unknown keys are returned unchanged. The texts are
/// registered by the modules that own them (`kangal_commands::modules`); the window
/// shell's own texts are in `kangal_commands::modules::shell`.
pub fn tr(lang: Lang, key: &str) -> &str {
    match text(key) {
        Some((en, tr)) => match lang {
            Lang::En => en,
            // Translations are optional for now: fall back to English.
            Lang::Tr if tr.is_empty() => en,
            Lang::Tr => tr,
        },
        None => key,
    }
}

/// The title of the dialog of the command `id`: its `<id>_title` text,
/// else the command's own name, so a window never shows a bare key.
pub fn dialog_title(lang: Lang, id: &str) -> String {
    let key = format!("{id}_title");
    match text(&key) {
        Some(_) => tr(lang, &key).to_string(),
        None => tr(lang, id).to_string(),
    }
}
