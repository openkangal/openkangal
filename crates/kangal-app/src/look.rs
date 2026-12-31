// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the window looks: colours, size, spacing, the sizes of the buttons
//! and the tooltips the user chose (docs/design/interface-customize.md,
//! "Look"; the values are `kangal_core::interface::rows`). Until something is
//! chosen, or the background asks for the light theme, nothing here touches
//! the window's style.

use super::{App, GROUP_HEIGHT, ICON_SIZE, PALETTE_ICON, RIBBON_GAP, RIBBON_ICON, RIBBON_TOOL};
use super::{PALETTE_BUTTON, TOOL_SIZE};
use eframe::egui::{self, Color32, Stroke, Theme};
use kangal_core::interface::{theme::Theme as InForce, Interface};
use std::sync::Arc;

/// Height of the name under a large button, and the width such a button has.
const CAPTION_HEIGHT: f32 = 13.0;
const CAPTION_WIDTH: f32 = 62.0;

/// The sizes of the toolbar buttons, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sizes {
    /// A button outside the ribbon and its icon.
    pub tool: f32,
    pub icon: f32,
    /// A large button of the ribbon (without its name) and its icon.
    pub large: f32,
    pub large_icon: f32,
    /// Its width: wider with a name under it.
    pub large_width: f32,
    /// Height of the name under it; 0 without names.
    pub caption: f32,
    /// A small button of the ribbon and its icon.
    pub small: f32,
    pub small_icon: f32,
}

impl Default for Sizes {
    fn default() -> Self {
        Sizes {
            tool: TOOL_SIZE,
            icon: ICON_SIZE,
            large: RIBBON_TOOL,
            large_icon: RIBBON_ICON,
            large_width: RIBBON_TOOL,
            caption: 0.0,
            small: PALETTE_BUTTON,
            small_icon: PALETTE_ICON,
        }
    }
}

impl Sizes {
    pub fn of(interface: &Interface) -> Sizes {
        let mut z = Sizes::default();
        let factor = interface.number("icon_size") as f32 / 100.0;
        if factor != 1.0 {
            z.tool = (TOOL_SIZE * factor).round();
            z.icon = (ICON_SIZE * factor).round();
            z.large = (RIBBON_TOOL * factor).round();
            z.large_icon = (RIBBON_ICON * factor).round();
            z.large_width = z.large;
            z.small = (z.large - RIBBON_GAP) / 2.0;
            z.small_icon = (PALETTE_ICON * factor).min(z.small - 2.0);
        }
        if interface.flag("captions") {
            z.caption = CAPTION_HEIGHT;
            z.large_width = z.large.max(CAPTION_WIDTH);
        }
        z
    }

    /// Height of the buttons of a ribbon group.
    pub fn row(&self) -> f32 {
        self.large + self.caption
    }

    /// Height of a ribbon group: buttons, gap, name.
    pub fn group(&self) -> f32 {
        GROUP_HEIGHT - RIBBON_TOOL + self.row()
    }
}

/// How much a tooltip says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tips {
    #[default]
    Full,
    Short,
    None,
}

/// What the window looks like now.
#[derive(Default)]
pub(super) struct Look {
    pub sizes: Sizes,
    pub tips: Tips,
    /// The revision of the interface and the theme it was made from.
    applied: (u64, InForce),
    /// The styles before the first change.
    original: Option<[Arc<egui::Style>; 2]>,
}

fn contrast(visuals: &mut egui::Visuals) {
    let line = Stroke::new(1.5, Color32::WHITE);
    visuals.override_text_color = Some(Color32::WHITE);
    visuals.panel_fill = Color32::BLACK;
    visuals.window_fill = Color32::BLACK;
    visuals.window_stroke = line;
    visuals.extreme_bg_color = Color32::BLACK;
    visuals.faint_bg_color = Color32::from_gray(30);
    visuals.hyperlink_color = Color32::YELLOW;
    visuals.selection.bg_fill = Color32::from_rgb(0, 90, 200);
    visuals.selection.stroke = line;
    let w = &mut visuals.widgets;
    for state in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        state.bg_stroke = line;
        state.fg_stroke = line;
        state.bg_fill = Color32::BLACK;
        state.weak_bg_fill = Color32::BLACK;
    }
    for state in [&mut w.hovered, &mut w.active, &mut w.open] {
        state.bg_stroke = Stroke::new(2.0, Color32::YELLOW);
        state.weak_bg_fill = Color32::from_gray(50);
    }
}

fn spaced(style: &mut egui::Style, factor: f32) {
    let s = &mut style.spacing;
    s.item_spacing *= factor;
    s.button_padding *= factor;
    s.interact_size.y *= factor;
    s.icon_width *= factor.max(0.9);
}

impl App {
    /// Follows the user's choices and the background; does nothing until one
    /// changed.
    pub(super) fn apply_look(&mut self, ctx: &egui::Context) {
        let interface = self.session.interface();
        let theme = self.session.theme();
        if (interface.revision(), theme) == self.look.applied {
            return;
        }
        self.look.applied = (interface.revision(), theme);
        self.look.sizes = Sizes::of(interface);
        self.look.tips = match interface.choice("tooltips") {
            "none" => Tips::None,
            "short" => Tips::Short,
            _ => Tips::Full,
        };
        let original = self
            .look
            .original
            .get_or_insert_with(|| [ctx.style_of(Theme::Dark), ctx.style_of(Theme::Light)]);
        let density = match interface.choice("density") {
            "compact" => 0.7,
            "relaxed" => 1.4,
            _ => 1.0,
        };
        for (i, of) in [Theme::Dark, Theme::Light].into_iter().enumerate() {
            let mut style = (*original[i]).clone();
            if density != 1.0 {
                spaced(&mut style, density);
            }
            match theme {
                InForce::HighContrast => contrast(&mut style.visuals),
                _ if of == Theme::Light => crate::ink::light(&mut style.visuals),
                _ => {}
            }
            ctx.set_style_of(of, style);
        }
        ctx.set_theme(match theme {
            InForce::Light => Theme::Light,
            InForce::Dark | InForce::HighContrast => Theme::Dark,
        });
        ctx.set_zoom_factor(interface.number("scale") as f32 / 100.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn without_a_choice_the_buttons_have_the_sizes_they_always_had() {
        let z = Sizes::of(&Interface::default());
        assert_eq!(z, Sizes::default());
        assert_eq!(z.group(), GROUP_HEIGHT);
        assert_eq!(z.small, PALETTE_BUTTON);
    }

    #[test]
    fn two_small_buttons_are_as_high_as_a_large_one_at_every_size() {
        let mut i = Interface::default();
        for percent in [70, 85, 150, 200] {
            i.set("icon_size", &json!(percent));
            let z = Sizes::of(&i);
            assert!((2.0 * z.small + RIBBON_GAP - z.large).abs() < 1e-4);
            assert!(z.small_icon < z.small && z.large_icon < z.large);
        }
        i.set("captions", &json!(true));
        let z = Sizes::of(&i);
        assert!(z.group() > z.large + RIBBON_GAP && z.large_width >= CAPTION_WIDTH);
    }
}
