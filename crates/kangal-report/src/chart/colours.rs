// SPDX-License-Identifier: AGPL-3.0-or-later
//! The colour scale of a picture: a strip from the lowest to the highest value.
//! Design note: docs/design/analysis-report.md.

use serde::{Deserialize, Serialize};

use super::svg::{text_width, Anchor, Svg, SOFT};
use crate::number::Numbers;
use crate::units::Quantity;

const WIDTH: f64 = 520.0;
const BAR: f64 = 14.0;
/// Pieces that make a smooth strip.
const SMOOTH: usize = 64;

/// The colours come from whoever drew the picture, so strip and picture always agree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColourScale {
    /// The field and its component.
    pub label: String,
    pub quantity: Quantity,
    pub min: f64,
    pub max: f64,
    /// From low to high at equal distances, red green blue.
    pub colours: Vec<[u8; 3]>,
    /// The number of flat bands of the picture; `None` for a smooth one.
    #[serde(default)]
    pub bands: Option<usize>,
    /// The texts at equal distances from low to high, when the caller writes them, unit in the
    /// label; empty: they are made from `min` and `max`.
    #[serde(default)]
    pub labels: Vec<String>,
}

impl ColourScale {
    /// The colour at `t` from 0 to 1.
    pub(crate) fn colour(&self, t: f64) -> [u8; 3] {
        let last = self.colours.len() - 1;
        let place = t.clamp(0.0, 1.0) * last as f64;
        let i = (place as usize).min(last.saturating_sub(1));
        let (a, b) = (self.colours[i], self.colours[(i + 1).min(last)]);
        let f = place - i as f64;
        std::array::from_fn(|k| {
            (f64::from(a[k]) + (f64::from(b[k]) - f64::from(a[k])) * f).round() as u8
        })
    }

    pub(crate) fn svg(&self, numbers: &Numbers) -> String {
        let mut svg = Svg::new(WIDTH);
        let symbol = numbers.symbol(&self.quantity);
        let title = if symbol.is_empty() {
            self.label.clone()
        } else {
            format!("{} [{symbol}]", self.label)
        };
        svg.text(0.0, 12.0, Anchor::Start, SOFT, &title);
        let show = |t: f64| numbers.computed(self.min + (self.max - self.min) * t, &self.quantity);
        let steps = match self.bands {
            _ if self.labels.len() > 1 => self.labels.len() - 1,
            Some(n) if n <= 12 => n,
            _ => 5,
        };
        // A field with one value everywhere has one label, not the same one six times.
        let labels: Vec<String> = if !self.labels.is_empty() {
            self.labels.clone()
        } else if self.min == self.max {
            vec![show(0.0)]
        } else {
            (0..=steps).map(|i| show(i as f64 / steps as f64)).collect()
        };
        let widest = labels.iter().map(|l| text_width(l)).fold(0.0, f64::max);
        // However long the labels, some of the scale is left.
        let widest = widest.min(0.9 * WIDTH);
        let left = widest / 2.0;
        let width = WIDTH - widest;

        let pieces = self.bands.unwrap_or(SMOOTH);
        for i in 0..pieces {
            let t = i as f64 / (pieces - 1).max(1) as f64;
            let [r, g, b] = self.colour(t);
            let x = left + width * i as f64 / pieces as f64;
            // Smooth pieces overlap a little, so no light lines show between them.
            let over = if self.bands.is_none() && i + 1 < pieces {
                0.6
            } else {
                0.0
            };
            let piece = width / pieces as f64 + over;
            svg.rect(x, 20.0, piece, BAR, &format!("#{r:02x}{g:02x}{b:02x}"));
        }
        let distance = width / steps as f64;
        let stride = ((widest + 8.0) / distance).ceil().max(1.0) as usize;
        let last = labels.len() - 1;
        for (i, label) in labels.iter().enumerate() {
            // Both ends are always labelled; what is too near to the high end gives way.
            if i != last && (i % stride != 0 || last - i < stride) && i != 0 {
                continue;
            }
            let x = left + distance * i as f64;
            svg.line([x, 20.0 + BAR], [x, 24.0 + BAR], SOFT, 1.0, "");
            svg.text(x, 38.0 + BAR, Anchor::Middle, SOFT, label);
        }
        let ends = format!("{title}: {} – {}", labels[0], labels[last]);
        svg.finish(BAR + 46.0, &ends)
    }
}
