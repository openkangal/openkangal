// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fonts of the application: Roboto Regular (Apache-2.0), bundled from
//! `assets/fonts/` (see the README there). egui's own default fonts are turned
//! off (feature `default_fonts`), so this is the only font data compiled in; the
//! desktop app, the web app and the test harnesses all go through [`install`].
//!
//! The UI has no real use for a monospace face (formula cells and a few help
//! snippets), so the monospace family uses Roboto as well. Characters Roboto
//! lacks fall back to the system fonts where the platform offers them
//! (eframe's `system_fonts` feature); the tests below pin that every character
//! the UI draws is in the bundled font itself.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use std::sync::Arc;

const ROBOTO: &[u8] = include_bytes!("../assets/fonts/Roboto-Regular.ttf");

/// Key of the font data in `FontDefinitions`.
const ROBOTO_NAME: &str = "Roboto-Regular";

/// The definitions: Roboto for both families.
pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert(
        ROBOTO_NAME.to_owned(),
        Arc::new(FontData::from_static(ROBOTO)),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push(ROBOTO_NAME.to_owned());
    }
    fonts
}

/// In the program a character nothing can draw (a file, a name or a text of
/// the user may hold any) is a box, never an end of the program. Tests keep
/// their own rule: there a missing one fails.
pub fn draw_missing_as_boxes(ctx: &egui::Context) {
    ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
}

/// Installs the fonts in `ctx`; does nothing when they already are, so it is
/// safe to call every frame.
pub fn install(ctx: &egui::Context) {
    let id = egui::Id::unique("program_fonts_installed");
    if ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, true));
    ctx.set_fonts(definitions());
}

#[cfg(test)]
#[path = "fonts_literals_tests.rs"]
mod literals_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::registry::registry;

    /// Characters the application code draws as literals (not through the
    /// i18n tables): degree, superscripts, the breadcrumb and bullet marks,
    /// dots, multiplication, plus-minus, dashes, minus, ellipsis, and the
    /// Turkish letters.
    const LITERALS: &str = "°²³›•·×±…–—−çÇöÖüÜğĞıİşŞ";

    /// A context whose fonts are installed and applied.
    pub(super) fn context() -> egui::Context {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut output = ctx.run_ui(Default::default(), |_| {});
        output.textures_delta.clear();
        ctx
    }

    pub(super) fn missing(ctx: &egui::Context, text: &str) -> Vec<char> {
        let mut gone: Vec<char> = Vec::new();
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let id = egui::FontId::new(14.0, family);
            for c in text.chars().filter(|c| !c.is_control() && *c != ' ') {
                if !ctx.fonts_mut(|f| f.has_glyph(&id, c)) && !gone.contains(&c) {
                    gone.push(c);
                }
            }
        }
        gone
    }

    #[test]
    fn the_bundled_font_has_every_character_the_ui_draws() {
        let ctx = context();
        let r = registry();
        let mut all = String::from(LITERALS);
        for key in r.string_keys() {
            let (en, tr) = r.text(key).unwrap();
            all.push_str(en);
            all.push_str(tr);
        }
        let gone = missing(&ctx, &all);
        assert!(gone.is_empty(), "no glyph in the bundled font for {gone:?}");
    }

    #[test]
    fn a_character_no_font_has_is_a_box_in_the_program() {
        let ctx = context();
        ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Panic);
        draw_missing_as_boxes(&ctx);
        let text = "Bracket \u{2192} \u{6f22}\u{5b57} \u{1f527}";
        assert!(!missing(&ctx, text).is_empty());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let font = egui::FontId::new(14.0, family);
            let color = egui::Color32::WHITE;
            let drawn = ctx.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font, color));
            assert!(drawn.size().x > 0.0);
        }
    }

    #[test]
    fn only_our_font_is_registered() {
        // Ubuntu-Light and Hack would be here with the `default_fonts` feature.
        assert_eq!(definitions().font_data.len(), 1);
    }
}
