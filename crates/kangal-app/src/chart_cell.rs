// SPDX-License-Identifier: AGPL-3.0-or-later
//! A chart in a dialog (`FieldValue::Chart`): lines over two axes, each
//! linear or logarithmic, with the value under the mouse. Points a command
//! offers can be dragged, and named ones clicked.

use super::App;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke};
use kangal_core::command::{number_text, Axis, Chart, Dot};
use kangal_core::units::Style;

const SIZE: egui::Vec2 = egui::vec2(440.0, 220.0);
/// Kept for the numbers of the axes.
const LEFT: f32 = 58.0;
const BOTTOM: f32 = 34.0;
const EDGE: f32 = 10.0;
/// Kept for the name of the upright axis and those of the lines.
const TOP: f32 = 16.0;
/// A line of more points than this is drawn without its dots.
const DOTTED: usize = 24;
/// How near the mouse must be to a point to read it.
const REACH: f32 = 12.0;

/// Lines told apart also by those who do not see red and green alike.
const COLOURS: [Color32; 4] = [
    Color32::from_rgb(46, 134, 222),
    Color32::from_rgb(230, 126, 34),
    Color32::from_rgb(22, 160, 133),
    Color32::from_rgb(155, 89, 182),
];

/// How near to a point the mouse must be to take it.
const GRIP: f32 = 14.0;

/// The span of an axis and how it is divided.
#[derive(Clone, Copy)]
struct Scale {
    logarithmic: bool,
    lo: f64,
    hi: f64,
}

impl Scale {
    /// The scale that holds `values`; `None` without any that can be shown.
    fn of(axis: &Axis, values: impl Iterator<Item = f64>) -> Option<Scale> {
        let shown = values.filter(|v| v.is_finite() && (!axis.logarithmic || *v > 0.0));
        let read = |v: f64| if axis.logarithmic { v.log10() } else { v };
        let (lo, hi) = shown
            .map(read)
            .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        if lo > hi {
            return None;
        }
        let gap = match hi - lo {
            0.0 if lo == 0.0 => 1.0,
            0.0 => lo.abs() * 0.1,
            span => span * 0.06,
        };
        Some(Scale {
            logarithmic: axis.logarithmic,
            lo: lo - gap,
            hi: hi + gap,
        })
    }

    /// The share of the axis at `v`.
    fn share(&self, v: f64) -> f32 {
        let v = if self.logarithmic { v.log10() } else { v };
        ((v - self.lo) / (self.hi - self.lo)) as f32
    }

    /// The value at a share of the axis.
    fn value(&self, share: f32) -> f64 {
        let v = self.lo + (self.hi - self.lo) * f64::from(share);
        if self.logarithmic {
            10f64.powf(v)
        } else {
            v
        }
    }

    /// The numbers written along the axis.
    fn marks(&self) -> Vec<f64> {
        let raw = (self.hi - self.lo) / 4.0;
        let ten = 10f64.powf(raw.log10().floor());
        let steps = [1.0, 2.0, 5.0, 10.0].map(|s| s * ten);
        let mut step = steps.into_iter().find(|s| *s >= raw).unwrap_or(ten);
        if self.logarithmic {
            step = step.max(1.0).round();
        }
        let first = (self.lo / step).ceil() as i64;
        let last = (self.hi / step).floor() as i64;
        let at = (first..=last).map(|i| i as f64 * step);
        at.map(|v| if self.logarithmic { 10f64.powf(v) } else { v })
            .collect()
    }
}

/// A number of an axis: short, large and small ones as powers of ten.
fn short(v: f64, style: Style) -> String {
    let size = v.abs();
    if size != 0.0 && !(1e-3..1e6).contains(&size) {
        return style.figure(&format!("{v:.1e}").replace(".0e", "e"));
    }
    style.figure(&number_text(v, 4))
}

/// A point being dragged, with the axes as they were when it was taken: they
/// stand still under the mouse.
#[derive(Clone, Copy)]
struct Dragged {
    at: usize,
    x: Scale,
    y: Scale,
}

impl App {
    /// The chart of row `key` of the open dialog and its dragged point.
    pub(super) fn chart_row(&mut self, ui: &mut egui::Ui, key: &str) {
        let handles = self.session.chart_handles(key);
        let dots = self.session.chart_dots(key);
        let style = self.session.number_format().style;
        match chart_cell(ui, &self.session.chart(key), &handles, &dots, style) {
            Some(Taken::Dragged(at, [x, y])) => self
                .session
                .set_field_text(&format!("{key}[#{at}]"), &format!("{x}; {y}")),
            Some(Taken::Clicked(at)) => {
                let point = format!("{key}[#{at}]");
                self.event(super::long_ops::Kind::Command, "", move |ws| {
                    ws.set_field_text(&point, "");
                });
            }
            None => {}
        }
    }
}

/// What the mouse did to a point.
enum Taken {
    /// The handle with this number, and where to.
    Dragged(usize, [f64; 2]),
    /// The dot with this number.
    Clicked(usize),
}

/// Draws `chart`; without a point there is only its frame. Returns the one
/// of `handles` that was dragged, or of `dots` that was clicked.
fn chart_cell(
    ui: &mut egui::Ui,
    chart: &Chart,
    handles: &[[f64; 2]],
    dots: &[Dot],
    style: Style,
) -> Option<Taken> {
    let sense = match (handles.is_empty(), dots.is_empty()) {
        (false, _) => egui::Sense::click_and_drag(),
        (true, false) => egui::Sense::click(),
        (true, true) => egui::Sense::hover(),
    };
    let (rect, resp) = ui.allocate_exact_size(SIZE, sense);
    let title = format!("{} / {}", chart.y.title, chart.x.title);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &title));
    let visuals = ui.visuals();
    let (text, weak) = (visuals.text_color(), visuals.weak_text_color());
    let grid = Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color);
    let plot = Rect::from_min_max(
        rect.min + egui::vec2(LEFT, TOP),
        rect.max - egui::vec2(EDGE, BOTTOM),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(plot, 0.0, visuals.extreme_bg_color);
    let all = || {
        let lines = chart.series.iter().flat_map(|s| s.points.iter());
        lines.chain(dots.iter().map(|d| &d.at))
    };
    let scales = (
        Scale::of(&chart.x, all().map(|p| p[0])),
        Scale::of(&chart.y, all().map(|p| p[1])),
    );
    let dragged: Option<Dragged> = ui.data(|d| d.get_temp(resp.id));
    let scales = match dragged {
        Some(d) => (Some(d.x), Some(d.y)),
        None => scales,
    };
    let small = FontId::proportional(10.0);
    painter.text(
        Pos2::new(plot.center().x, rect.max.y),
        Align2::CENTER_BOTTOM,
        style.said(&chart.x.title),
        small.clone(),
        weak,
    );
    painter.text(
        plot.min - egui::vec2(0.0, 2.0),
        Align2::LEFT_BOTTOM,
        style.said(&chart.y.title),
        small.clone(),
        weak,
    );
    let (Some(x), Some(y)) = scales else {
        return None;
    };
    let across = |v: f64| plot.min.x + plot.width() * x.share(v);
    let up = |v: f64| plot.max.y - plot.height() * y.share(v);
    for v in x.marks() {
        painter.vline(across(v), plot.y_range(), grid);
        let at = Pos2::new(across(v), plot.max.y + 3.0);
        painter.text(at, Align2::CENTER_TOP, short(v, style), small.clone(), text);
    }
    for v in y.marks() {
        painter.hline(plot.x_range(), up(v), grid);
        let at = Pos2::new(plot.min.x - 4.0, up(v));
        painter.text(
            at,
            Align2::RIGHT_CENTER,
            short(v, style),
            small.clone(),
            text,
        );
    }
    let mouse = resp.hover_pos();
    let mut near: Option<(f32, Pos2, String)> = None;
    for (i, series) in chart.series.iter().enumerate() {
        let colour = COLOURS[i % COLOURS.len()];
        let can_show = |p: &&[f64; 2]| {
            p.iter().all(|v| v.is_finite())
                && (!x.logarithmic || p[0] > 0.0)
                && (!y.logarithmic || p[1] > 0.0)
        };
        let place = |p: &[f64; 2]| Pos2::new(across(p[0]), up(p[1]));
        for run in series.points.split(|p| !can_show(&p)) {
            let line: Vec<Pos2> = run.iter().map(place).collect();
            painter.line(line, Stroke::new(2.0, crate::ink::line(colour, visuals)));
        }
        let dotted = series.points.len() <= DOTTED;
        for value in series.points.iter().filter(can_show) {
            let at = place(value);
            if dotted {
                painter.circle_filled(at, 3.0, crate::ink::line(colour, visuals));
            }
            let away = mouse.map_or(f32::MAX, |m| m.distance(at));
            if away < REACH && near.as_ref().is_none_or(|n| away < n.0) {
                let name = match series.name.is_empty() {
                    true => String::new(),
                    false => format!("{}: ", style.said(&series.name)),
                };
                let value = value.map(|v| style.figure(&number_text(v, 6)));
                near = Some((away, at, format!("{name}{}; {}", value[0], value[1])));
            }
        }
        if chart.series.len() > 1 {
            let at = plot.right_top() + egui::vec2(-4.0, 2.0 + 12.0 * i as f32);
            let ink = crate::ink::text(colour, visuals);
            painter.text(
                at,
                Align2::RIGHT_TOP,
                style.said(&series.name),
                small.clone(),
                ink,
            );
        }
    }
    let mut pointed = None;
    for (n, dot) in dots.iter().enumerate() {
        let at = Pos2::new(across(dot.at[0]), up(dot.at[1]));
        let colour = crate::ink::line(COLOURS[dot.series % COLOURS.len()], visuals);
        painter.circle_filled(at, 3.0, colour);
        if dot.is_chosen {
            painter.circle_stroke(at, 6.0, Stroke::new(2.0, text));
        }
        let away = mouse.map_or(f32::MAX, |m| m.distance(at));
        if away < REACH && near.as_ref().is_none_or(|n| away < n.0) {
            let value = dot.at.map(|v| style.figure(&number_text(v, 6)));
            let named = format!("{}: {}; {}", dot.name, value[0], value[1]);
            near = Some((away, at, named));
            pointed = Some(n);
        }
    }
    let clicked = pointed.filter(|_| resp.clicked()).map(Taken::Clicked);
    for p in handles {
        let at = Pos2::new(across(p[0]), up(p[1]));
        painter.circle(at, 5.0, visuals.extreme_bg_color, Stroke::new(2.0, text));
    }
    let moved = drag(ui, &resp, plot, handles, [x, y]);
    if let Some((_, at, value)) = near.filter(|_| dragged.is_none()) {
        painter.circle_stroke(at, 5.0, Stroke::new(1.5, text));
        resp.on_hover_text_at_pointer(value);
    }
    let moved = moved.map(|(at, to)| Taken::Dragged(at, to));
    moved.or(clicked)
}

/// Follows the point the mouse has taken: its number and its new place.
fn drag(
    ui: &egui::Ui,
    resp: &egui::Response,
    plot: Rect,
    handles: &[[f64; 2]],
    [x, y]: [Scale; 2],
) -> Option<(usize, [f64; 2])> {
    if resp.drag_started() {
        let from = ui.input(|i| i.pointer.press_origin())?;
        let place = |p: &[f64; 2]| {
            let (a, b) = (x.share(p[0]), 1.0 - y.share(p[1]));
            plot.min + egui::vec2(a * plot.width(), b * plot.height())
        };
        let far = handles.iter().map(|p| place(p).distance(from)).enumerate();
        let (at, far) = far.min_by(|a, b| a.1.total_cmp(&b.1))?;
        if far < GRIP {
            ui.data_mut(|d| d.insert_temp(resp.id, Some(Dragged { at, x, y })));
        }
    }
    let taken = ui.data(|d| d.get_temp::<Option<Dragged>>(resp.id))??;
    if resp.drag_stopped() || !resp.dragged() {
        ui.data_mut(|d| d.remove_temp::<Option<Dragged>>(resp.id));
        return None;
    }
    let mouse = plot.clamp(resp.interact_pointer_pos()?);
    let across = (mouse.x - plot.min.x) / plot.width();
    let up = (plot.max.y - mouse.y) / plot.height();
    let to = [taken.x.value(across), taken.y.value(up)];
    (resp.drag_delta() != egui::Vec2::ZERO).then_some((taken.at, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(logarithmic: bool, values: &[f64]) -> Option<Scale> {
        let axis = Axis {
            title: String::new(),
            logarithmic,
        };
        Scale::of(&axis, values.iter().copied())
    }

    #[test]
    fn axes_are_marked_at_round_numbers_inside_the_span() {
        const POINT: Style = Style {
            trailing_zeros: false,
            comma: false,
            fraction: 0,
            large: 0,
            small: 0,
        };
        let linear = scale(false, &[20.0, 600.0]).unwrap();
        assert_eq!(linear.marks(), [0.0, 200.0, 400.0, 600.0]);
        let cycles = scale(true, &[1e4, 1e8]).unwrap();
        assert_eq!(cycles.marks(), [1e4, 1e6, 1e8]);
        // One value, nothing, and what a logarithm cannot show.
        assert!(scale(false, &[5.0]).unwrap().share(5.0) == 0.5);
        // The value at a share is the one that has it.
        for s in [&linear, &cycles] {
            let v = s.value(0.3);
            assert!((s.share(v) - 0.3).abs() < 1e-6, "{v}");
        }
        assert!(scale(false, &[]).is_none() && scale(true, &[-1.0, 0.0]).is_none());
        assert_eq!(
            (short(210_000.0, POINT), short(2e8, POINT)),
            ("210000".into(), "2e8".into())
        );
        let comma = Style {
            comma: true,
            ..POINT
        };
        assert_eq!(
            (&*short(0.25, comma), &*short(1.5e-4, comma)),
            ("0,25", "1,5e-4")
        );
    }
}
