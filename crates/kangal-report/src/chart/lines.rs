// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draws a line chart.
//! Design note: docs/design/analysis-report.md.

use super::axis::Scale;
use super::legend::{self, Mark};
use super::svg::{c, fit, text_width, Anchor, Svg, GRID, LINE, SOFT};
use super::{LineChart, DASHES, PALETTE};
use crate::number::Numbers;

const WIDTH: f64 = 680.0;
const HEIGHT: f64 = 250.0;
/// About this many marks on a line among several; a single line is marked only when all fit.
const MARKS: usize = 12;
const MARKS_ALONE: usize = 24;

pub(crate) fn draw(chart: &LineChart, numbers: &Numbers) -> String {
    let (xu, yu) = (
        chart.x.quantity.unit(numbers.system),
        chart.y.quantity.unit(numbers.system),
    );
    let points = || chart.series.iter().flat_map(|s| &s.points);
    let x = Scale::over(points().map(|p| xu.show(p[0])), chart.x.log, false, 7);
    let levels = chart.references.iter().map(|r| r.value);
    let y = Scale::over(
        points().map(|p| p[1]).chain(levels).map(|v| yu.show(v)),
        chart.y.log,
        false,
        5,
    );

    let mut svg = Svg::new(WIDTH);
    let names: Vec<&str> = chart.series.iter().map(|s| s.name.as_str()).collect();
    let legend = legend::draw(
        &mut svg,
        WIDTH,
        Mark::Line,
        &names,
        &chart.references,
        &chart.y,
        numbers,
    );
    let widest = |s: &Scale| {
        let widths = s.ticks.iter().map(|(_, label)| text_width(label));
        widths.fold(0.0, f64::max)
    };
    let left = widest(&y) + 12.0;
    let right = WIDTH - 12.0 - widest(&x) / 2.0;
    let top = legend + 28.0;
    let bottom = top + HEIGHT;
    let px = |v: f64| left + x.at(v) * (right - left);
    let py = |v: f64| bottom - y.at(v) * HEIGHT;

    let title = fit(&y.title(&chart.y, numbers), WIDTH);
    svg.text(0.0, legend + 12.0, Anchor::Start, SOFT, &title);
    for (v, label) in &y.ticks {
        svg.line([left, py(*v)], [right, py(*v)], GRID, 1.0, "");
        svg.text(left - 8.0, py(*v) + 4.0, Anchor::End, SOFT, label);
    }
    svg.line([left, bottom], [right, bottom], LINE, 1.0, "");
    for (v, label) in &x.ticks {
        svg.line([px(*v), bottom], [px(*v), bottom + 4.0], LINE, 1.0, "");
        svg.text(px(*v), bottom + 18.0, Anchor::Middle, SOFT, label);
    }
    let title = fit(&x.title(&chart.x, numbers), right - left);
    let middle = (left + right) / 2.0;
    svg.text(middle, bottom + 38.0, Anchor::Middle, SOFT, &title);

    for (i, r) in chart.references.iter().enumerate() {
        let at = py(yu.show(r.value));
        let dash = DASHES[i % DASHES.len()];
        svg.line([left, at], [right, at], SOFT, 1.5, dash);
    }
    let place = |p: &[f64; 2]| [px(xu.show(p[0])), py(yu.show(p[1]))];
    for (i, s) in chart.series.iter().enumerate() {
        let mut path = String::new();
        let mut before = String::new();
        for p in &s.points {
            let [a, b] = place(p);
            let step = format!("{} {}", c(a), c(b));
            // Points that fall on the last one add nothing to the picture.
            if step != before {
                path.push(if path.is_empty() { 'M' } else { 'L' });
                path.push_str(&step);
                before = step;
            }
        }
        svg.trace(&path, PALETTE[i % PALETTE.len()]);
    }
    let alone = chart.series.len() == 1;
    for (i, s) in chart.series.iter().enumerate() {
        let count = s.points.len();
        if alone && count > MARKS_ALONE {
            continue;
        }
        let stride = if alone {
            1
        } else {
            count.div_ceil(MARKS).max(1)
        };
        for p in s.points.iter().step_by(stride) {
            let [a, b] = place(p);
            let shown = |v: f64, axis: &super::Axis| {
                numbers.with_unit(numbers.computed(v, &axis.quantity), &axis.quantity)
            };
            let hint = format!(
                "{}: {}, {}",
                s.name,
                shown(p[0], &chart.x),
                shown(p[1], &chart.y)
            );
            svg.marker(i, a, b, PALETTE[i % PALETTE.len()], &hint);
        }
    }
    svg.finish(bottom + 46.0, &chart.caption)
}
