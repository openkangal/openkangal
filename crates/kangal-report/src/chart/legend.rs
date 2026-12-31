// SPDX-License-Identifier: AGPL-3.0-or-later
//! The legend of a chart: series by mark and name, reference lines by dash, name and value.
//! Design note: docs/design/analysis-report.md.

use super::svg::{fit, text_width, Anchor, Svg, INK, SOFT};
use super::{Axis, Reference, DASHES, PALETTE};
use crate::number::Numbers;

const ROW: f64 = 20.0;
const KEY: f64 = 28.0;
const GAP: f64 = 18.0;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Mark {
    Line,
    Bar,
}

/// Draws the legend at the top and returns its height: 0 for one series without reference lines,
/// which the caption names already.
pub(crate) fn draw(
    svg: &mut Svg,
    width: f64,
    mark: Mark,
    series: &[&str],
    references: &[Reference],
    axis: &Axis,
    numbers: &Numbers,
) -> f64 {
    if series.len() < 2 && references.is_empty() {
        return 0.0;
    }
    let mut names: Vec<String> = series.iter().map(|s| s.to_string()).collect();
    names.extend(references.iter().map(|r| {
        let value = numbers.given(r.value, &axis.quantity);
        format!("{} {}", r.name, numbers.with_unit(value, &axis.quantity))
    }));
    let (mut x, mut y) = (0.0, 0.0);
    for (i, name) in names.iter().enumerate() {
        let name = fit(name, width - KEY);
        let needed = KEY + text_width(&name);
        if x > 0.0 && x + needed > width {
            x = 0.0;
            y += ROW;
        }
        let middle = y + 9.0;
        match (i.checked_sub(series.len()), mark) {
            (Some(r), _) => {
                let dash = DASHES[r % DASHES.len()];
                svg.line([x, middle], [x + 22.0, middle], SOFT, 1.5, dash);
            }
            (None, Mark::Line) => {
                let colour = PALETTE[i % PALETTE.len()];
                svg.line([x, middle], [x + 22.0, middle], colour, 2.0, "");
                svg.marker(i, x + 11.0, middle, colour, "");
            }
            (None, Mark::Bar) => {
                svg.rect(x + 6.0, y + 3.0, 12.0, 12.0, PALETTE[i % PALETTE.len()]);
            }
        }
        svg.text(x + KEY, y + 13.0, Anchor::Start, INK, &name);
        x += needed + GAP;
    }
    y + ROW + 4.0
}
