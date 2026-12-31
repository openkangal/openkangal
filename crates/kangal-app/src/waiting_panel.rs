// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the window shows while the workspace is away on work that takes long
//! (docs/design/long-operations.md, "While one waits"): the last picture,
//! dimmed, and a small panel that says what is done and moves.

use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};
use kangal_core::i18n::{tr, Lang};
use kangal_core::progress::Progress;
use kangal_core::progress_words as words;
use std::time::Instant;

/// How dark the picture behind gets, of 255.
const DIM: u8 = 70;
const WIDTH: f32 = 340.0;
/// How far across the mark is, points, and how long it takes to go round (s).
const MARK: f32 = 34.0;
const ROUND: f64 = 4.0;
/// The spikes of the collar.
const SPIKES: usize = 9;

/// What the work was last heard of.
///
/// Decision: the window reads a count and looks at its own clock. The work
/// would have to ask for the time in its innermost loops otherwise.
pub(super) struct Heard {
    told: u64,
    step: Instant,
    sign: Instant,
    /// It asks whether it is to stop: then it can be stopped.
    can_stop: bool,
}

impl Heard {
    pub(super) fn new(now: Instant) -> Heard {
        Heard {
            told: 0,
            step: now,
            sign: now,
            can_stop: false,
        }
    }

    pub(super) fn listen(&mut self, progress: &Progress, now: Instant) {
        if progress.told() != self.told {
            self.told = progress.told();
            (self.step, self.sign) = (now, now);
        }
        if progress.take_asked() {
            self.sign = now;
            self.can_stop = true;
        }
    }
}

/// What the panel tells.
pub(super) struct Told<'a> {
    pub lang: Lang,
    /// The name of the command, until the work tells more.
    pub name: &'a str,
    pub progress: &'a Progress,
    pub since: Instant,
    pub heard: &'a Heard,
}

/// What came of drawing the panel.
pub(super) struct Shown {
    /// It can be seen. Not while it is only measured.
    pub seen: bool,
    /// Stop was pressed.
    pub stop: bool,
}

/// Draws the panel.
///
/// Decision: egui draws what is new once unseen, to measure it. That pass is
/// thrown away and the panel drawn at once: what is pressed from here on is
/// lost, so it must stand in this very frame.
pub(super) fn show(ctx: &egui::Context, told: &Told) -> Shown {
    let (lang, now) = (told.lang, Instant::now());
    let status = told.progress.status();
    let stopping = told.progress.is_stopping();
    let waited = |from: Instant| now.saturating_duration_since(from).as_secs();
    let (mut stop, mut seen) = (false, false);
    let mut modal = egui::Modal::new(egui::Id::unique("long_operation"));
    modal.backdrop_color = Color32::from_black_alpha(DIM);
    modal.show(ctx, |ui| {
        seen = ui.is_visible();
        ui.set_width(WIDTH);
        ui.horizontal(|ui| {
            mark(ui);
            ui.vertical(|ui| {
                let doing = words::doing(lang, &status, told.name);
                ui.add(egui::Label::new(egui::RichText::new(doing).strong()).wrap());
                if !status.document.is_empty() {
                    ui.weak(&status.document);
                }
            });
        });
        if let Some(share) = words::share(&status) {
            ui.add(egui::ProgressBar::new(share).desired_width(WIDTH));
        }
        for line in words::found(lang, &status) {
            ui.add(egui::Label::new(line).truncate());
        }
        ui.horizontal(|ui| {
            let time = words::time(waited(told.since));
            ui.label(tr(lang, "progress_time").replace("{time}", &time));
            let right = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(right, |ui| {
                if stopping {
                    ui.label(tr(lang, "progress_stopping"));
                } else if told.heard.can_stop {
                    stop = ui.button(tr(lang, "progress_stop")).clicked();
                }
            });
        });
        let (step, sign) = (waited(told.heard.step), waited(told.heard.sign));
        if let Some(line) = words::quiet_line(lang, waited(told.since), step, sign) {
            ui.weak(line);
        }
    });
    if !seen {
        ctx.request_discard("the waiting panel was measured");
    }
    Shown { seen, stop }
}

/// The spiked collar of the dog of our logo, turning.
fn mark(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(MARK), egui::Sense::hover());
    let turned = ui.input(|i| i.time) / ROUND * std::f64::consts::TAU;
    let ink = ui.visuals().text_color();
    let accent = ui.visuals().selection.bg_fill;
    let painter = ui.painter();
    let ring = 0.3 * MARK;
    painter.circle_stroke(rect.center(), ring, Stroke::new(0.12 * MARK, ink));
    for spike in spikes(rect.center(), ring, turned) {
        painter.add(egui::Shape::convex_polygon(
            spike.to_vec(),
            accent,
            Stroke::NONE,
        ));
    }
}

/// The spikes on a ring of radius `ring`, `turned` radians round.
fn spikes(centre: Pos2, ring: f32, turned: f64) -> [[Pos2; 3]; SPIKES] {
    std::array::from_fn(|k| {
        let angle = turned + std::f64::consts::TAU * k as f64 / SPIKES as f64;
        let at = |angle: f64, far: f32| centre + far * Vec2::angled(angle as f32);
        let foot = 1.15 * ring;
        [
            at(angle - 0.2, foot),
            at(angle, 1.65 * ring),
            at(angle + 0.2, foot),
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_turns_with_the_time() {
        let at = |t| spikes(Pos2::ZERO, 10.0, t);
        assert_ne!(at(0.0), at(0.05));
    }

    #[test]
    fn only_work_that_asks_can_be_stopped() {
        let progress = Progress::new();
        let mut heard = Heard::new(Instant::now());
        heard.listen(&progress, Instant::now());
        assert!(!heard.can_stop);
        progress.cancelled();
        heard.listen(&progress, Instant::now());
        assert!(heard.can_stop);
    }
}
