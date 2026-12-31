// SPDX-License-Identifier: AGPL-3.0-or-later
//! Colours that are read on the theme in force (docs/design/interface-customize.md,
//! "Theme"). The fixed colours of marks, wires and notes were chosen on the
//! dark window; on the light one they are darkened until they stand out from
//! it, and keep their hue. The dark window has them as they are.

use eframe::egui::{Color32, Visuals};

/// What a text needs against its ground, and what a line or a sign does.
const TEXT: f32 = 4.5;
const LINE: f32 = 3.0;

/// The darkest ground of the light theme that carries text: a button under
/// the mouse is a little darker than the panels.
const LIGHT_GROUND: Color32 = Color32::from_gray(230);

/// How light an opaque colour is, 0 to 1.
fn luminance(c: Color32) -> f32 {
    let of = |v: u8| {
        let v = f32::from(v) / 255.0;
        match v <= 0.04045 {
            true => v / 12.92,
            false => ((v + 0.055) / 1.055).powf(2.4),
        }
    };
    0.2126 * of(c.r()) + 0.7152 * of(c.g()) + 0.0722 * of(c.b())
}

/// How well two opaque colours are told apart: 1 to 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `c` darkened until it reaches `ratio` on `ground`, a light colour.
fn darkened(c: Color32, ground: Color32, ratio: f32) -> Color32 {
    let part = |k: u8| {
        let of = |v: u8| (u16::from(v) * u16::from(k) / 20) as u8;
        Color32::from_rgb(of(c.r()), of(c.g()), of(c.b()))
    };
    let tried = (0..=20).rev().map(part);
    let mut good = tried.filter(|c| contrast(*c, ground) >= ratio);
    good.next().unwrap_or(Color32::BLACK)
}

fn on(c: Color32, dark_mode: bool, ratio: f32) -> Color32 {
    match dark_mode {
        true => c,
        false => darkened(c, LIGHT_GROUND, ratio),
    }
}

/// `c` for words.
pub fn text(c: Color32, visuals: &Visuals) -> Color32 {
    on(c, visuals.dark_mode, TEXT)
}

/// `c` for lines, dots and signs.
pub fn line(c: Color32, visuals: &Visuals) -> Color32 {
    on(c, visuals.dark_mode, LINE)
}

/// The colour of words on the fill of what is selected.
pub fn on_selection(visuals: &Visuals) -> Color32 {
    match visuals.dark_mode {
        true => Color32::WHITE,
        false => visuals.selection.stroke.color,
    }
}

/// Is `ink` drawn on a light ground? Icons get the colour of the text
/// beside them and nothing else.
pub fn is_dark(ink: Color32) -> bool {
    luminance(ink.to_opaque()) < 0.18
}

/// How much is left of the colours of a button that cannot be used now.
pub fn faded(ink: Color32) -> f32 {
    match is_dark(ink) {
        true => 0.55,
        false => 0.35,
    }
}

/// What the light theme needs beyond egui's own: weak text, warnings and
/// links that are read on a white and on a grey ground.
pub fn light(visuals: &mut Visuals) {
    visuals.weak_text_color = Some(Color32::from_gray(96));
    visuals.warn_fg_color = crate::tree_icons::warned_text(false);
    visuals.error_fg_color = crate::tree_icons::failed_text(false);
    visuals.hyperlink_color = crate::icons::accent(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Visuals;

    fn light_theme() -> Visuals {
        let mut v = Visuals::light();
        light(&mut v);
        v
    }

    /// The grounds the light window writes on.
    fn grounds(v: &Visuals) -> [Color32; 5] {
        [
            v.panel_fill,
            v.window_fill,
            v.extreme_bg_color,
            v.widgets.inactive.weak_bg_fill,
            LIGHT_GROUND,
        ]
    }

    #[test]
    fn words_of_the_light_theme_are_read_on_all_its_grounds() {
        let v = light_theme();
        for ground in grounds(&v) {
            for (what, c) in [
                ("text", v.text_color()),
                ("weak", v.weak_text_color()),
                ("warning", v.warn_fg_color),
                ("error", v.error_fg_color),
                ("link", v.hyperlink_color),
                ("orange", text(Color32::from_rgb(235, 140, 50), &v)),
                ("yellow", text(Color32::from_rgb(255, 230, 40), &v)),
            ] {
                let k = contrast(c, ground);
                assert!(k >= TEXT, "{what} on {ground:?}: {k:.2}");
            }
        }
        let k = contrast(on_selection(&v), v.selection.bg_fill);
        assert!(k >= TEXT, "a chosen row: {k:.2}");
    }

    #[test]
    fn a_colour_keeps_its_hue_and_the_dark_theme_its_colours() {
        let orange = Color32::from_rgb(235, 140, 50);
        assert_eq!(text(orange, &Visuals::dark()), orange);
        assert_eq!(line(orange, &Visuals::dark()), orange);
        let v = light_theme();
        let c = line(orange, &v);
        assert!(c.r() > c.g() && c.g() > c.b(), "{c:?}");
        assert!(contrast(c, LIGHT_GROUND) >= LINE);
        // One that is dark enough stays.
        let navy = Color32::from_rgb(0, 40, 90);
        assert_eq!(text(navy, &v), navy);
    }

    #[test]
    fn a_button_that_cannot_be_used_is_still_seen() {
        for v in [Visuals::dark(), light_theme()] {
            let ink = v.text_color();
            assert_eq!(is_dark(ink), !v.dark_mode);
            let left = faded(ink);
            let mix = |a: u8, b: u8| (f32::from(a) * left + f32::from(b) * (1.0 - left)) as u8;
            let grey = Color32::from_gray(mix(ink.r(), v.panel_fill.r()));
            let k = contrast(grey, v.panel_fill);
            assert!(k >= 1.6 && grey != ink, "{k:.2}");
        }
    }
}
