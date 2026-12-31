// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draws a bar chart: upright when the names of the categories fit below, lying otherwise.
//! Design note: docs/design/analysis-report.md.

use super::axis::Scale;
use super::legend::{self, Mark};
use super::svg::{c, fit, text_width, Anchor, Svg, GRID, INK, LINE, SOFT};
use super::{BarChart, DASHES, PALETTE};
use crate::number::Numbers;

const WIDTH: f64 = 680.0;
/// Height of the plot of upright bars.
const HEIGHT: f64 = 250.0;
/// The most height of the plot of lying bars, so that the chart stays on one page.
const MAX_HEIGHT: f64 = 780.0;
/// The most width kept for the names beside lying bars.
const NAMES: f64 = 240.0;
/// Clear space between touching bars.
const GAP: f64 = 2.0;

pub(crate) fn draw(chart: &BarChart, numbers: &Numbers) -> String {
    let unit = chart.value.quantity.unit(numbers.system);
    let values = chart.series.iter().flat_map(|s| &s.values).flatten();
    let levels = chart.references.iter().map(|r| &r.value);
    let shown = values.chain(levels).map(|v| unit.show(*v));
    let scale = Scale::over(shown, false, true, 5);

    let mut svg = Svg::new(WIDTH);
    let names: Vec<&str> = chart.series.iter().map(|s| s.name.as_str()).collect();
    let legend = legend::draw(
        &mut svg,
        WIDTH,
        Mark::Bar,
        &names,
        &chart.references,
        &chart.value,
        numbers,
    );
    let slot = (WIDTH - 60.0) / chart.categories.len() as f64;
    let widest = widest(chart.categories.iter());
    let height = if chart.bins || widest + 8.0 <= slot {
        upright(chart, numbers, &scale, &mut svg, legend)
    } else {
        lying(chart, numbers, &scale, &mut svg, legend)
    };
    svg.finish(height, &chart.caption)
}

fn widest<'a>(texts: impl Iterator<Item = &'a String>) -> f64 {
    texts.map(|t| text_width(t)).fold(0.0, f64::max)
}

/// One bar: its category, its series, its value as given and as shown, and its label.
struct Bar {
    category: usize,
    series: usize,
    shown: f64,
    label: String,
    hint: String,
}

fn bars(chart: &BarChart, numbers: &Numbers) -> Vec<Bar> {
    let q = &chart.value.quantity;
    let unit = q.unit(numbers.system);
    let mut out = Vec::new();
    for (series, s) in chart.series.iter().enumerate() {
        for (category, value) in s.values.iter().enumerate() {
            let Some(value) = value else { continue };
            let label = numbers.short(*value, q);
            let hint = format!(
                "{}, {}: {}",
                chart.categories[category],
                s.name,
                numbers.with_unit(label.clone(), q)
            );
            out.push(Bar {
                category,
                series,
                shown: unit.show(*value),
                label,
                hint,
            });
        }
    }
    out
}

fn upright(chart: &BarChart, numbers: &Numbers, scale: &Scale, svg: &mut Svg, legend: f64) -> f64 {
    let bars = bars(chart, numbers);
    let left = widest(scale.ticks.iter().map(|(_, label)| label)) + 12.0;
    let slot = (WIDTH - left) / chart.categories.len() as f64;
    let count = chart.series.len() as f64;
    // Values stand on the bars only when each has room; the axis carries them otherwise.
    let labels = count == 1.0 && widest(bars.iter().map(|b| &b.label)) + 4.0 <= slot;
    let room = if labels { 14.0 } else { 0.0 };
    let below = if labels && scale.lo < 0.0 { 14.0 } else { 0.0 };
    let top = legend + 28.0 + room;
    let bottom = top + HEIGHT;
    let py = |v: f64| bottom - scale.at(v) * HEIGHT;

    let title = fit(&scale.title(&chart.value, numbers), WIDTH);
    svg.text(0.0, legend + 12.0, Anchor::Start, SOFT, &title);
    for (v, label) in &scale.ticks {
        svg.line([left, py(*v)], [WIDTH, py(*v)], GRID, 1.0, "");
        svg.text(left - 8.0, py(*v) + 4.0, Anchor::End, SOFT, label);
    }
    let thick = ((slot * 0.8) / count - GAP).clamp(1.0, 24.0);
    let group = count * (thick + GAP) - GAP;
    for b in &bars {
        let middle = left + (b.category as f64 + 0.5) * slot;
        let x = middle - group / 2.0 + b.series as f64 * (thick + GAP);
        let (y0, y1) = (py(0.0), py(b.shown));
        if y0 != y1 {
            let sign = (y0 - y1).signum();
            let r = sign * f64::min(4.0, thick / 2.0).min((y0 - y1).abs());
            let round = r.abs();
            let path = format!(
                "M{x0} {y0}V{side}Q{x0} {y1} {x1} {y1}H{x2}Q{x3} {y1} {x3} {side}V{y0}Z",
                x0 = c(x),
                x1 = c(x + round),
                x2 = c(x + thick - round),
                x3 = c(x + thick),
                y0 = c(y0),
                y1 = c(y1),
                side = c(y1 + r),
            );
            svg.shape(&path, PALETTE[b.series % PALETTE.len()], &b.hint);
        }
        if labels {
            let y = if b.shown < 0.0 { y1 + 14.0 } else { y1 - 5.0 };
            svg.text(middle, y, Anchor::Middle, INK, &b.label);
        }
    }
    svg.line([left, py(0.0)], [WIDTH, py(0.0)], LINE, 1.0, "");
    for (i, r) in chart.references.iter().enumerate() {
        let y = py(chart.value.quantity.unit(numbers.system).show(r.value));
        svg.line([left, y], [WIDTH, y], SOFT, 1.5, DASHES[i % DASHES.len()]);
    }
    let stride = if chart.bins {
        let needed = widest(chart.categories.iter()) + 8.0;
        (needed / slot).ceil().max(1.0) as usize
    } else {
        1
    };
    let base = bottom + below;
    for (i, name) in chart.categories.iter().enumerate().step_by(stride) {
        let x = left + (i as f64 + 0.5) * slot;
        svg.text(x, base + 18.0, Anchor::Middle, SOFT, name);
    }
    let middle = (left + WIDTH) / 2.0;
    let title = fit(&chart.category, WIDTH - left);
    svg.text(middle, base + 38.0, Anchor::Middle, SOFT, &title);
    base + 46.0
}

fn lying(chart: &BarChart, numbers: &Numbers, scale: &Scale, svg: &mut Svg, legend: f64) -> f64 {
    let bars = bars(chart, numbers);
    let left = widest(chart.categories.iter()).min(NAMES) + 12.0;
    let labels = chart.series.len() == 1;
    let label_width = widest(bars.iter().map(|b| &b.label)) + 8.0;
    let tick_width = widest(scale.ticks.iter().map(|(_, label)| label)) / 2.0;
    let right = WIDTH
        - if labels {
            label_width.max(tick_width)
        } else {
            tick_width
        };
    // A negative bar has its value on the left, where the names stand.
    let start = if labels && scale.lo < 0.0 {
        left + label_width
    } else {
        left + tick_width
    };
    let count = chart.series.len() as f64;
    let row = (MAX_HEIGHT / chart.categories.len() as f64).min(count * (14.0 + GAP) + 10.0);
    let thick = ((row * 0.8) / count - GAP).clamp(1.0, 14.0);
    let group = count * (thick + GAP) - GAP;
    let top = legend + 24.0;
    let bottom = top + row * chart.categories.len() as f64;
    let px = |v: f64| start + scale.at(v) * (right - start);

    let title = fit(&chart.category, WIDTH);
    svg.text(0.0, legend + 12.0, Anchor::Start, SOFT, &title);
    for (v, label) in &scale.ticks {
        svg.line([px(*v), top], [px(*v), bottom], GRID, 1.0, "");
        svg.text(px(*v), bottom + 18.0, Anchor::Middle, SOFT, label);
    }
    for (i, name) in chart.categories.iter().enumerate() {
        let y = top + (i as f64 + 0.5) * row + 4.0;
        svg.text(left - 8.0, y, Anchor::End, INK, &fit(name, NAMES));
    }
    for b in &bars {
        let middle = top + (b.category as f64 + 0.5) * row;
        let y = middle - group / 2.0 + b.series as f64 * (thick + GAP);
        let (x0, x1) = (px(0.0), px(b.shown));
        if x0 != x1 {
            let sign = (x1 - x0).signum();
            let r = sign * f64::min(4.0, thick / 2.0).min((x1 - x0).abs());
            let round = r.abs();
            let path = format!(
                "M{x0} {y0}H{side}Q{x1} {y0} {x1} {y1}V{y2}Q{x1} {y3} {side} {y3}H{x0}Z",
                y0 = c(y),
                y1 = c(y + round),
                y2 = c(y + thick - round),
                y3 = c(y + thick),
                x0 = c(x0),
                x1 = c(x1),
                side = c(x1 - r),
            );
            svg.shape(&path, PALETTE[b.series % PALETTE.len()], &b.hint);
        }
        if labels {
            let (x, anchor) = if b.shown < 0.0 {
                (x1 - 5.0, Anchor::End)
            } else {
                (x1 + 5.0, Anchor::Start)
            };
            svg.text(x, middle + 4.0, anchor, INK, &b.label);
        }
    }
    svg.line([px(0.0), top], [px(0.0), bottom], LINE, 1.0, "");
    for (i, r) in chart.references.iter().enumerate() {
        let x = px(chart.value.quantity.unit(numbers.system).show(r.value));
        svg.line([x, top], [x, bottom], SOFT, 1.5, DASHES[i % DASHES.len()]);
    }
    let title = fit(&scale.title(&chart.value, numbers), right - start);
    let middle = (start + right) / 2.0;
    svg.text(middle, bottom + 38.0, Anchor::Middle, SOFT, &title);
    bottom + 46.0
}
