// SPDX-License-Identifier: AGPL-3.0-or-later
//! A list or a dialog that is cut off shows its scroll bar all the time: else
//! nothing tells that there is more below.

use eframe::egui::{style::ScrollStyle, Ui};

/// Gives the next scroll area of `ui` a bar that is seen without the pointer on
/// it. Returns the style there was, for what stands inside that area.
pub(super) fn show_bar(ui: &mut Ui) -> ScrollStyle {
    let usual = ui.spacing().scroll;
    ui.spacing_mut().scroll = ScrollStyle {
        floating_width: 4.0,
        dormant_handle_opacity: 0.6,
        ..usual
    };
    usual
}
