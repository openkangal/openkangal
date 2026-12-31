// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a command's button shows besides its state: the icon, or the
//! initials of a command that has none (any command can be put on a toolbar,
//! macros too); and its name under a large button
//! (docs/design/interface-customize.md).

use crate::icons;
use eframe::egui::{self, Align2, Color32, Rect};

/// The first letters of the first two words of `name`, digits whole.
fn initials(name: &str) -> String {
    let words = name.split(|c: char| !c.is_alphanumeric());
    let start = |w: &str| -> String {
        if w.starts_with(|c: char| c.is_ascii_digit()) {
            return w.chars().take(2).collect();
        }
        w.chars().take(1).flat_map(char::to_uppercase).collect()
    };
    words.filter(|w| !w.is_empty()).take(2).map(start).collect()
}

/// The icon of `id` in `rect`, or the initials of `name` in a frame.
pub(super) fn paint(ui: &egui::Ui, id: &str, name: &str, rect: Rect, fg: Color32, enabled: bool) {
    if icons::paint(id, ui.painter(), rect, fg, enabled) {
        return;
    }
    let color = if enabled {
        fg
    } else {
        fg.gamma_multiply(crate::ink::faded(fg))
    };
    let stroke = egui::Stroke::new(1.0, color.gamma_multiply(0.6));
    ui.painter()
        .rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initials(name),
        egui::FontId::proportional(rect.height() * 0.55),
        color,
    );
}

/// The name under the icon of a large button `rect`, cut where the button
/// ends.
pub(super) fn caption(
    ui: &egui::Ui,
    rect: Rect,
    height: f32,
    name: &str,
    fg: Color32,
    enabled: bool,
) {
    let color = if enabled {
        fg
    } else {
        fg.gamma_multiply(crate::ink::faded(fg))
    };
    let font = egui::FontId::proportional(9.5);
    let name = name.trim_end_matches("...");
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0);
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.bottom() - height,
    );
    ui.painter().galley(at, galley, color);
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn a_command_without_an_icon_shows_its_initials() {
        assert_eq!(initials("Command List..."), "CL");
        assert_eq!(initials("Macro 10"), "M10");
        assert_eq!(initials("export"), "E");
        assert_eq!(initials(""), "");
    }
}
