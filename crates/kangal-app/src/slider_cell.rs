// SPDX-License-Identifier: AGPL-3.0-or-later
//! The slider of a dialog (`FieldValue::Slider`): a value between two
//! limits, moved with the mouse or typed (docs/design/kinematics.md).

use eframe::egui;
use kangal_core::command::FieldValue;
use kangal_core::units::NumberFormat;

/// Draws the slider of `field` in the units of `f`; the value it was moved
/// to, if it was.
pub(crate) fn slider_cell(
    ui: &mut egui::Ui,
    field: FieldValue,
    f: &NumberFormat,
) -> Option<FieldValue> {
    let FieldValue::Slider {
        value,
        min,
        max,
        unit,
    } = field
    else {
        return None;
    };
    let q = unit.quantity();
    let mut shown = f.to_display(q, value);
    let slider = egui::Slider::new(&mut shown, f.to_display(q, min)..=f.to_display(q, max))
        .suffix(f.suffix(q))
        .custom_formatter(|v, _| f.display_number(q, v))
        .custom_parser(|text| Some(f.to_display(q, f.parse_quantity(q, text).ok()?)));
    let resp = ui
        .scope(|ui| {
            ui.spacing_mut().slider_width = 220.0;
            ui.add(slider)
        })
        .inner;
    resp.changed().then(|| FieldValue::Slider {
        value: f.from_display(q, shown).clamp(min, max),
        min,
        max,
        unit,
    })
}
