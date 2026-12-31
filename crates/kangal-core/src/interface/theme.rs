// SPDX-License-Identifier: AGPL-3.0-or-later
//! The theme of the window (docs/design/interface-customize.md, "Theme"):
//! the row `theme` holds what the user chose, [`Session::theme`] what is in
//! force. Until one is chosen the window is light on a light background of
//! the 3D view and dark on a dark one. The Options window shows the same
//! setting: the options carry a copy (`Options::theme`), never stored.

use crate::options::{Background, Options, Refused, RowValue};
use crate::session::Session;
use serde_json::json;

/// The word for a window that follows the background.
pub const AS_BACKGROUND: &str = "background";

/// The words of the row, in its order, and the keys of their names.
pub const NAMES: &[&str] = &[AS_BACKGROUND, "dark", "light", "high_contrast"];
pub const LABELS: &[&str] = &[
    "if_theme_background",
    "if_theme_dark",
    "if_theme_light",
    "if_theme_contrast",
];

/// The command that chooses each, in the same order.
const COMMANDS: [&str; 4] = [
    "theme_background",
    "theme_dark",
    "theme_light",
    "theme_high_contrast",
];

/// The commands that choose a ready-made background, which stand below those
/// of the theme.
const BACKGROUNDS: [(&str, Background); 2] = [
    ("background_dark", Background::Gradient),
    ("background_light", Background::Light),
];

/// The colours the window has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    HighContrast,
}

impl Theme {
    /// The theme `word` stands for on a light or a dark background.
    pub fn of(word: &str, background_is_light: bool) -> Theme {
        match word {
            "dark" => Theme::Dark,
            "light" => Theme::Light,
            "high_contrast" => Theme::HighContrast,
            _ if background_is_light => Theme::Light,
            _ => Theme::Dark,
        }
    }
}

/// The word the command `id` chooses.
pub(super) fn chosen_by(id: &str) -> Option<&'static str> {
    let at = COMMANDS.iter().position(|c| *c == id)?;
    Some(NAMES[at])
}

/// The background the command `id` chooses.
pub(super) fn background_of(id: &str) -> Option<Background> {
    BACKGROUNDS.iter().find(|b| b.0 == id).map(|b| b.1)
}

/// Reads and writes the row of the Options window.
pub(crate) fn read(o: &Options) -> RowValue {
    let at = NAMES.iter().position(|n| *n == o.theme);
    RowValue::Choice(at.unwrap_or(0))
}

pub(crate) fn write(o: &mut Options, value: &RowValue) {
    if let RowValue::Choice(i) = value {
        o.theme = NAMES.get(*i).copied().unwrap_or(AS_BACKGROUND);
    }
}

impl Session {
    /// The theme in force. Front ends ask this and not the setting.
    pub fn theme(&self) -> Theme {
        let light = self.cx.options.background_is_light();
        Theme::of(self.interface.choice("theme"), light)
    }

    /// Gives the 3D view a ready-made background at once.
    pub(super) fn choose_background(&mut self, background: Background) {
        self.sync_view();
        let mut o = self.cx.options.clone();
        o.background = background;
        o.enforce();
        if o.background == background {
            self.change_options(o);
        } else {
            self.error = Some(Refused::Locked.key());
        }
    }

    /// Takes the theme the interface holds into the options, unless a
    /// change made there is still to be applied.
    pub(crate) fn show_theme_in_options(&mut self) {
        if self.cx.options.theme == self.options_applied.theme {
            self.adopt_theme();
        }
    }

    pub(crate) fn adopt_theme(&mut self) {
        let now = self.interface.choice("theme");
        self.cx.options.theme = now;
        self.options_applied.theme = now;
    }

    /// The theme was changed in the options: the interface keeps it.
    pub(crate) fn keep_theme(&mut self, name: &str) {
        self.interface.set("theme", &json!(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::rows::{row, Kind};

    fn on(background: Background, colours: [[u8; 3]; 2]) -> bool {
        background.is_light(colours)
    }

    #[test]
    fn the_window_is_as_light_as_the_background() {
        let none = [[0; 3]; 2];
        for (background, colours, want) in [
            (Background::Gradient, none, Theme::Dark),
            (Background::Light, none, Theme::Light),
            (Background::Single, [[0; 3], [250, 240, 160]], Theme::Light),
            (Background::Single, [[255; 3], [110, 16, 22]], Theme::Dark),
            (Background::Two, [[255; 3], [150; 3]], Theme::Light),
            (Background::Two, [[120; 3], [10; 3]], Theme::Dark),
        ] {
            let light = on(background, colours);
            assert_eq!(Theme::of(AS_BACKGROUND, light), want, "{background:?}");
            // One chosen by hand stays, whatever is behind the model.
            assert_eq!(Theme::of("dark", light), Theme::Dark);
            assert_eq!(Theme::of("light", light), Theme::Light);
            assert_eq!(Theme::of("high_contrast", light), Theme::HighContrast);
        }
    }

    #[test]
    fn the_row_and_the_options_have_the_same_choices() {
        let Kind::Choice(words) = row("theme").unwrap().kind else {
            panic!("a list");
        };
        let of_row: Vec<(&str, &str)> = words.to_vec();
        let here = NAMES.iter().copied().zip(LABELS.iter().copied());
        assert_eq!(of_row, here.collect::<Vec<_>>());
    }
}
