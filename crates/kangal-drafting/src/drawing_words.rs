// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the values of a whole drawing are written (docs/design/
//! shop-notes.md): decimals, decimal sign, a second unit, the usual arrow.
//! What a dimension says for itself comes first, then this, then what is
//! built in. Heights and widths are those of `drawing_style`.

use crate::drafting_symbols::Style;
use crate::drawing::View;
use crate::drawing_dim::StoredArrow;
use crate::drawing_dim_look::MAX_DECIMALS;
use serde::{Deserialize, Serialize};

fn is_false(b: &bool) -> bool {
    !*b
}

/// The words of a drawing; the default changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DrawingWords {
    /// Decimals of values; absent: those of the units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    /// Trailing zeros are written.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_zeros: bool,
    /// The decimal sign is a comma.
    ///
    /// Decision: a drawing has a sign of its own, apart from the one the
    /// person chose for the window. It is paper for a workshop: its numbers
    /// must stay as they were checked and signed, whoever opens or prints it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub comma: bool,
    /// Lengths in inches too, in brackets, with this many decimals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inches: Option<u8>,
    /// The arrow of the dimensions that say none of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<StoredArrow>,
    /// Paper mm between the outline and an extension line; absent: as the
    /// letters are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Paper mm an extension line runs past the dimension line; absent: as the
    /// letters are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overrun: Option<f64>,
}

impl DrawingWords {
    pub fn is_default(&self) -> bool {
        *self == DrawingWords::default()
    }

    /// Can it be drawn with?
    pub fn is_valid(&self) -> bool {
        let size = |v: Option<f64>| v.is_none_or(|v| (0.0..=50.0).contains(&v));
        size(self.gap) && size(self.overrun)
    }

    /// `style` of the paper, in the units of the drawing, with these.
    pub fn on(&self, style: Style) -> Style {
        let step = |d: u8| 10f64.powi(-i32::from(d.min(MAX_DECIMALS)));
        let step = self.decimals.map(step);
        Style {
            precision: step.unwrap_or(style.precision),
            angle_precision: step.unwrap_or(style.angle_precision),
            keep_zeros: style.keep_zeros || self.keep_zeros,
            decimal: if self.comma { ',' } else { style.decimal },
            extension_gap: self.gap.unwrap_or(style.extension_gap),
            extension_overshoot: self.overrun.unwrap_or(style.extension_overshoot),
            second: self.inches.map(|d| d.min(MAX_DECIMALS)),
            arrow: self.arrow.map(StoredArrow::kind),
            ..style
        }
    }
}

impl View {
    /// What a value of this view is written with, on paper.
    pub fn words(&self) -> Style {
        let paper = crate::drawing_style::dimensions(self.drawn.as_ref());
        self.house.on(paper.written_in(self.units))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::ViewCache;

    #[test]
    fn words_are_of_paper_size_at_every_scale() {
        let mut v = crate::test_view::view(ViewCache::default());
        v.scale = 0.5;
        let plain = v.style();
        assert_eq!(plain, crate::drawing_dim::view_style(0.5));
        v.house = DrawingWords {
            decimals: Some(1),
            keep_zeros: true,
            comma: true,
            gap: Some(1.0),
            ..Default::default()
        };
        let half = v.style();
        assert_eq!(half.extension_gap, 2.0);
        assert_eq!(half.text_height, plain.text_height);
        assert_eq!(half.length(25.0), "25,0");
    }
}
