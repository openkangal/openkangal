// SPDX-License-Identifier: AGPL-3.0-or-later
//! What floats over the view for some seconds: new messages, and once the question of
//! the first start. Nothing here waits for a press; the panel keeps it all.

use super::{colour, shown, App, WIDTH};
use eframe::egui::{self, pos2, vec2, Rect, Vec2};
use kangal_core::i18n::tr;
use kangal_core::messages::{Kind, Messages};
use std::time::Duration;

/// So many stand there at a time.
const MOST: usize = 3;
/// A pause between two frames counts as this at the most, in seconds: what the window
/// did not draw nobody could read.
const STEP: f64 = 0.5;
const LOOK_AGAIN: Duration = Duration::from_millis(250);
/// The longest text, in characters: about four lines. The panel has all of it.
const LONGEST: usize = 260;
/// From the edges of the view, and from what lies on it.
const MARGIN: f32 = 16.0;
const GAP: f32 = 4.0;
/// How far they are lifted to stand clear of a toolbar, and how often.
const LIFT: f32 = 40.0;
const LIFTS: u8 = 6;

/// How long a message stands, in seconds: what was not done matters most.
fn stands(kind: Kind) -> f64 {
    match kind {
        Kind::Error => 12.0,
        Kind::Warning => 8.0,
        Kind::Done | Kind::News => 5.0,
    }
}

/// Twice the time its three sentences take to read.
const QUESTION: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// May the program ask the site once a day?
    Question,
    Message(u64),
}

struct Float {
    what: What,
    /// Seconds.
    left: f64,
}

#[derive(Default)]
pub(super) struct Floats {
    /// The newest last.
    standing: Vec<Float>,
    /// The time of the frame before.
    last: Option<f64>,
    /// The messages up to this number stood here, or were read before they could.
    known: u64,
}

impl Floats {
    fn begin(&mut self, what: What, left: f64) {
        self.standing.push(Float { what, left });
        if self.standing.len() > MOST {
            let oldest = self.standing.iter().position(|f| f.what != What::Question);
            self.standing.remove(oldest.unwrap_or(0));
        }
    }

    pub(super) fn has_message(&self) -> bool {
        self.standing.iter().any(|f| f.what != What::Question)
    }

    /// Takes up what is new in `list` and drops what is no longer there or read.
    fn follow(&mut self, list: &Messages) {
        let unread = |n: u64| list.get(n).is_some_and(|m| !m.read);
        self.standing.retain(|f| match f.what {
            What::Question => true,
            What::Message(n) => unread(n),
        });
        let known = self.known;
        let new = list.iter().take_while(|m| m.number > known);
        let mut new: Vec<_> = new.filter(|m| !m.read).take(MOST).collect();
        new.reverse();
        for m in new {
            self.begin(What::Message(m.number), stands(m.kind));
        }
        self.known = list.iter().next().map_or(known, |m| m.number.max(known));
    }

    /// A frame at `now`. `held`: no time counts. While they are not `seen` for lack
    /// of room the question waits; a message does not, or old ones would come up when
    /// the dialog over them closes.
    fn pass(&mut self, now: f64, held: bool, seen: bool) {
        let before = self.last.replace(now);
        let since = before.map_or(0.0, |b| (now - b).clamp(0.0, STEP));
        if held {
            return;
        }
        for f in &mut self.standing {
            if seen || f.what != What::Question {
                f.left -= since;
            }
        }
        self.standing.retain(|f| f.left > 0.0);
    }

    fn end(&mut self, what: What) {
        self.standing.retain(|f| f.what != what);
    }
}

/// Where something of `size` lies on `view` without touching one of `others`: at the
/// lower right, else lifted, else the same at the left.
fn free_place(view: Rect, size: Vec2, others: &[Rect]) -> Option<Rect> {
    let room = view.shrink(MARGIN);
    let sides = [room.right() - size.x, room.left()];
    let mut places = sides.into_iter().flat_map(|x| {
        (0..=LIFTS).map(move |n| {
            let y = room.bottom() - size.y - f32::from(n) * LIFT;
            Rect::from_min_size(pos2(x, y), size)
        })
    });
    places.find(|place| {
        let around = place.expand(GAP);
        room.expand(1.0).contains_rect(*place) && !others.iter().any(|o| o.intersects(around))
    })
}

/// The toolbars, dialogs and windows that lie on `view`, but for `own`. One that is as
/// large as the view is what the view shows.
fn on_the_view(ctx: &egui::Context, view: Rect, own: egui::Id) -> Vec<Rect> {
    ctx.memory(|m| {
        let layers = m.areas().visible_layer_ids().into_iter();
        let layers = layers.filter(|l| {
            l.id != own && matches!(l.order, egui::Order::Background | egui::Order::Middle)
        });
        let rects = layers.filter_map(|l| m.area_rect(l.id));
        rects.filter(|r| !r.contains_rect(view)).collect()
    })
}

enum Pressed {
    Details,
    Dismiss(u64),
}

impl App {
    pub(super) fn message_floats(&mut self, ctx: &egui::Context) {
        let floats = &mut self.messages.floats;
        floats.follow(self.session.messages());
        if self.session.notices_open() || !self.session.has_to_tell_of_notices() {
            floats.end(What::Question);
        }
        let begins = self.session.first_word_is_due();
        if floats.standing.is_empty() && !begins {
            floats.last = None;
            return;
        }
        ctx.request_repaint_after(LOOK_AGAIN);
        let id = egui::Id::unique("message_floats");
        let view = self.viewport.rect();
        let before = ctx.memory(|m| m.area_rect(id));
        let size = before.map_or(vec2(WIDTH, 100.0), |r| r.size());
        // Behind a question of the program nobody reads them.
        let behind = ctx.memory(|m| m.top_modal_layer().is_some());
        let place = free_place(view, size, &on_the_view(ctx, view, id)).filter(|_| !behind);
        let (now, focused) = ctx.input(|i| (i.time, i.focused));
        let Some(place) = place else {
            self.messages.floats.pass(now, !focused, false);
            return;
        };
        if begins {
            self.messages.floats.begin(What::Question, QUESTION);
            self.session.first_word_stands();
        }
        let mut pressed = None;
        let area = egui::Area::new(id).fixed_pos(place.min).show(ctx, |ui| {
            let standing = self.messages.floats.standing.iter().map(|f| f.what);
            for what in standing.collect::<Vec<_>>() {
                egui::Frame::popup(ui.style()).show(ui, |ui| match what {
                    What::Question => self.first_question(ui, egui::Sense::CLICK),
                    What::Message(n) => pressed = self.one_float(ui, n).or(pressed.take()),
                });
            }
        });
        match pressed {
            Some(Pressed::Details) => self.session.open_notices(),
            Some(Pressed::Dismiss(n)) => self.messages.floats.end(What::Message(n)),
            None => {}
        }
        let held = !focused || area.response.contains_pointer();
        self.messages.floats.pass(now, held, true);
    }

    /// Its buttons sense clicks only, so that the Tab key does not stop there.
    fn one_float(&self, ui: &mut egui::Ui, number: u64) -> Option<Pressed> {
        let message = self.session.messages().get(number)?;
        let lang = self.session.lang;
        ui.set_width(WIDTH);
        let mut text = shown(message, &self.session);
        if text.chars().count() > LONGEST {
            text = text.chars().take(LONGEST).chain("...".chars()).collect();
        }
        let text = egui::RichText::new(text).color(colour(ui, message.kind));
        ui.add(egui::Label::new(text).wrap().selectable(false));
        let mut pressed = None;
        ui.horizontal(|ui| {
            let mut button = |key: &str, what: Pressed| {
                let button = egui::Button::new(tr(lang, key)).small();
                if ui.add(button.sense(egui::Sense::CLICK)).clicked() {
                    pressed = Some(what);
                }
            };
            button("msg_details", Pressed::Details);
            button("msg_dismiss", Pressed::Dismiss(number));
        });
        pressed
    }

    /// All that floats has `seconds` left.
    #[cfg(test)]
    pub(in crate::app) fn set_floats_left(&mut self, seconds: f64) {
        for f in &mut self.messages.floats.standing {
            f.left = seconds;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::messages::Source;

    fn told(list: &mut Messages, kind: Kind, text: &str) {
        list.add(kind, text, Source::default(), None, false);
    }

    /// Frames four times a second.
    fn wait(floats: &mut Floats, seconds: f64, held: bool, seen: bool) {
        for _ in 0..(4.0 * seconds) as usize {
            let now = floats.last.unwrap_or(0.0) + 0.25;
            floats.pass(now, held, seen);
        }
    }

    fn texts<'a>(floats: &Floats, list: &'a Messages) -> Vec<&'a str> {
        let numbers = floats.standing.iter().filter_map(|f| match f.what {
            What::Message(n) => Some(n),
            What::Question => None,
        });
        numbers.map(|n| &*list.get(n).unwrap().text).collect()
    }

    #[test]
    fn a_message_goes_after_its_time_and_an_error_later() {
        let (mut list, mut floats) = (Messages::default(), Floats::default());
        told(&mut list, Kind::Error, "error");
        told(&mut list, Kind::Done, "done");
        floats.follow(&list);
        wait(&mut floats, 60.0, true, true);
        assert_eq!(texts(&floats, &list), ["error", "done"], "held");
        wait(&mut floats, 6.0, false, true);
        assert_eq!(texts(&floats, &list), ["error"]);
        wait(&mut floats, 7.0, false, true);
        assert!(!floats.has_message());
        // It is not taken up a second time, but when it is said again.
        floats.follow(&list);
        assert!(!floats.has_message());
        told(&mut list, Kind::Error, "error");
        floats.follow(&list);
        assert!(floats.has_message());
    }

    #[test]
    fn three_at_a_time_and_nothing_that_is_read() {
        let (mut list, mut floats) = (Messages::default(), Floats::default());
        floats.begin(What::Question, QUESTION);
        for text in ["a", "b", "c", "d"] {
            told(&mut list, Kind::News, text);
        }
        floats.follow(&list);
        assert_eq!(texts(&floats, &list), ["c", "d"], "the question stays");
        list.mark_read();
        floats.follow(&list);
        assert!(!floats.has_message() && floats.standing.len() == 1);
        list.add(Kind::Error, "seen", Source::default(), None, true);
        floats.follow(&list);
        assert!(!floats.has_message());
    }

    #[test]
    fn without_room_only_the_question_waits() {
        let (mut list, mut floats) = (Messages::default(), Floats::default());
        told(&mut list, Kind::Error, "error");
        floats.follow(&list);
        floats.begin(What::Question, QUESTION);
        wait(&mut floats, 60.0, false, false);
        assert!(!floats.has_message() && floats.standing.len() == 1);
        wait(&mut floats, 13.0, false, true);
        assert!(floats.standing.is_empty());
    }

    #[test]
    fn a_long_pause_does_not_eat_the_time() {
        let mut floats = Floats::default();
        floats.begin(What::Question, QUESTION);
        floats.pass(0.0, false, true);
        floats.pass(3600.0, false, true);
        assert_eq!(floats.standing[0].left, QUESTION - STEP);
    }

    #[test]
    fn they_lie_beside_what_is_on_the_view() {
        let view = Rect::from_min_size(pos2(0.0, 100.0), vec2(1200.0, 600.0));
        let size = vec2(420.0, 100.0);
        let place = |others: &[Rect]| free_place(view, size, others);
        let corner = place(&[]).unwrap();
        assert_eq!(corner.max, pos2(1184.0, 684.0));
        // A bar along the lower edge, then a dialog at the right as well.
        let bar = Rect::from_min_max(pos2(200.0, 650.0), pos2(1000.0, 690.0));
        let above = place(&[bar]).unwrap();
        assert!(!above.intersects(bar) && above.right() == corner.right());
        let dialog = Rect::from_min_max(pos2(850.0, 110.0), pos2(1190.0, 690.0));
        let left = place(&[bar, dialog]).unwrap();
        assert!(!left.intersects(bar) && left.left() == 16.0);
        // No room at all, and a view smaller than what is to stand there.
        assert_eq!(place(&[view.shrink(1.0)]), None);
        let small = Rect::from_min_size(view.min, size);
        assert_eq!(free_place(small, size, &[]), None);
    }
}
