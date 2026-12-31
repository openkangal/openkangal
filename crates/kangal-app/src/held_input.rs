// SPDX-License-Identifier: AGPL-3.0-or-later
//! Keys pressed faster than the window draws. A frame that takes long (the
//! part is computed again) leaves several key presses to the next one, and
//! egui moves the keyboard to another field before any field reads its
//! text: of `30`, Tab in one frame the 30 is lost. So a frame gets the
//! events up to the first Tab or Enter only, that key a frame of its own,
//! and the rest waits for the next frame. Every field of every window
//! works then as it does when the keys come slowly.
//!
//! What is pressed while a preview is computed waits in the same way, clicks
//! and the wheel too, until the workspace is back (long_ops.rs). So does what
//! is pressed while anything else runs, up to the moment a panel says so. A
//! second OK is no more than the first: it goes nowhere.

use eframe::egui::{Event, Key, Rect};

/// The events that wait for a later frame.
#[derive(Default)]
pub(super) struct HeldInput {
    waiting: Vec<Event>,
    /// Mouse buttons are among them: each press and release gets a frame of
    /// its own too, so that what is typed after a click finds the field the
    /// click went to.
    buttons: bool,
    /// The OK of the dialog that stood here is under way, and nothing else
    /// was pressed since.
    answered: Option<Rect>,
}

/// Is a button or a key let go?
fn released(e: &Event) -> bool {
    matches!(
        e,
        Event::Key { pressed: false, .. } | Event::PointerButton { pressed: false, .. }
    )
}

/// Whether the button or key that `release` lets go is down after `events`.
fn is_down(events: &[Event], release: &Event) -> bool {
    let state = |e: &Event| match (e, release) {
        (Event::Key { key, pressed, .. }, Event::Key { key: own, .. }) if key == own => {
            Some(*pressed)
        }
        (
            Event::PointerButton {
                button, pressed, ..
            },
            Event::PointerButton { button: own, .. },
        ) if button == own => Some(*pressed),
        _ => None,
    };
    events.iter().rev().find_map(state) == Some(true)
}

/// Does `e` move the keyboard on, or end what is typed?
fn moves_on(e: &Event) -> bool {
    matches!(
        e,
        Event::Key {
            key: Key::Tab | Key::Enter,
            pressed: true,
            ..
        }
    )
}

/// Is `e` something the user does, beyond moving the mouse?
fn done(e: &Event) -> bool {
    matches!(
        e,
        Event::Key { .. }
            | Event::Text(_)
            | Event::Ime(_)
            | Event::Paste(_)
            | Event::Copy
            | Event::Cut
            | Event::PointerButton { .. }
            | Event::MouseWheel { .. }
            | Event::Zoom(_)
            | Event::Touch { .. }
    )
}

/// Does `e` ask for something (letting go of a key does not)?
pub(super) fn asks(e: &Event) -> bool {
    done(e) && !matches!(e, Event::Key { pressed: false, .. })
}

impl HeldInput {
    /// Whether something waits for a later frame.
    pub(super) fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Takes out of `events` all that is typed and clicked, for a later
    /// frame, and the ways of the mouse after the first of it.
    pub(super) fn keep(&mut self, events: &mut Vec<Event>) {
        for e in std::mem::take(events) {
            let moved = matches!(e, Event::PointerMoved(_));
            if done(&e) || (moved && !self.waiting.is_empty()) {
                self.buttons |= matches!(e, Event::PointerButton { .. });
                self.waiting.push(e);
            } else {
                events.push(e);
            }
        }
    }

    /// The panel stands: `events` are for it alone. Only the release of what
    /// waits as pressed waits with it, or the button would stay down.
    pub(super) fn keep_releases(&mut self, events: &mut Vec<Event>) {
        for e in std::mem::take(events) {
            if released(&e) && is_down(&self.waiting, &e) {
                self.waiting.push(e);
            } else {
                events.push(e);
            }
        }
    }

    /// Nothing that waits is done any more. The release of a button that went
    /// down before still comes.
    pub(super) fn forget(&mut self) {
        let old = std::mem::take(&mut self.waiting);
        let comes = |i: &usize| released(&old[*i]) && !is_down(&old[..*i], &old[*i]);
        self.waiting = (0..old.len())
            .filter(comes)
            .map(|i| old[i].clone())
            .collect();
    }

    /// The OK of the dialog in `rect` is under way.
    pub(super) fn answered(&mut self, rect: Rect) {
        self.answered = Some(rect);
    }

    /// Takes out what presses that OK again: Enter, and clicks where the
    /// dialog stood, until something else is pressed. `over`: the workspace is
    /// back, and `events` are the last that were pressed before it was seen.
    pub(super) fn answer_once(&mut self, events: &mut Vec<Event>, over: bool) {
        for list in [&mut self.waiting, events] {
            list.retain(|e| {
                let Some(rect) = self.answered else {
                    return true;
                };
                let again = match e {
                    Event::Key {
                        key: Key::Enter,
                        pressed,
                        ..
                    } => *pressed,
                    Event::PointerButton { pos, .. } => rect.contains(*pos),
                    _ => false,
                };
                if !again && asks(e) {
                    self.answered = None;
                }
                !again
            });
        }
        if over {
            self.answered = None;
        }
    }

    /// Leaves in `events` those of this frame. True while some wait: the
    /// window draws again at once.
    pub(super) fn split(&mut self, events: &mut Vec<Event>) -> bool {
        let mut all = std::mem::take(&mut self.waiting);
        all.append(events);
        let buttons = self.buttons;
        let alone =
            |e: &Event| moves_on(e) || (buttons && matches!(e, Event::PointerButton { .. }));
        // A key and then the mouse: what the key runs is asked for at the end
        // of its frame (long_ops.rs), and the click must not come before it.
        let pressed = |e: &Event| matches!(e, Event::Key { pressed: true, .. });
        let key = all.iter().position(pressed);
        let clicks = |e: &Event| matches!(e, Event::PointerButton { pressed: true, .. });
        let click = key.and_then(|k| Some(k + all[k..].iter().position(clicks)?));
        let first = all.iter().position(alone);
        let end = match first.into_iter().chain(click).min() {
            Some(0) => 1,
            // Something before it that a field may read.
            Some(at) => at,
            None => all.len(),
        };
        self.waiting = all.split_off(end);
        self.buttons &= !self.waiting.is_empty();
        *events = all;
        !self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Modifiers;

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn a_second_ok_goes_nowhere_but_what_follows_it_does() {
        use eframe::egui::{pos2, vec2, PointerButton};
        let click = |x| Event::PointerButton {
            pos: pos2(x, 5.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let mut held = HeldInput::default();
        held.answered(Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0)));
        let seven = || Event::Text("7".into());
        let mut events = vec![key(Key::Enter), click(5.0)];
        held.answer_once(&mut events, false);
        assert!(events.is_empty());
        // The Enter after the 7 is for what comes next.
        let mut events = vec![key(Key::Enter), seven(), key(Key::Enter)];
        held.answer_once(&mut events, false);
        assert_eq!(events, [seven(), key(Key::Enter)]);
        // Beside the dialog, and once the workspace is back.
        held.answered(Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0)));
        let mut events = vec![click(50.0)];
        held.answer_once(&mut events, true);
        assert_eq!(events, [click(50.0)]);
        let mut events = vec![key(Key::Enter)];
        held.answer_once(&mut events, true);
        assert_eq!(events, [key(Key::Enter)]);
    }

    #[test]
    fn a_button_never_stays_down() {
        use eframe::egui::{pos2, PointerButton};
        let button = |pressed| Event::PointerButton {
            pos: pos2(5.0, 6.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut held = HeldInput::default();
        held.keep(&mut vec![button(true)]);
        // Let go under the panel, with a key that is for the panel.
        let mut events = vec![button(false), key(Key::Escape)];
        held.keep_releases(&mut events);
        assert_eq!(events, [key(Key::Escape)]);
        assert_eq!(held.waiting, [button(true), button(false)]);
        held.forget();
        assert!(!held.waits());
        // Pressed before the work began.
        held.keep(&mut vec![button(false), button(true)]);
        held.forget();
        assert_eq!(held.waiting, [button(false)]);
    }

    #[test]
    fn a_click_after_a_key_has_a_frame_of_its_own() {
        use eframe::egui::{pos2, PointerButton};
        let click = Event::PointerButton {
            pos: pos2(5.0, 6.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let mut held = HeldInput::default();
        let mut events = vec![key(Key::F), click.clone()];
        assert!(held.split(&mut events));
        assert_eq!(events, [key(Key::F)]);
        events.clear();
        assert!(!held.split(&mut events));
        assert_eq!(events, [click]);
    }

    #[test]
    fn a_click_kept_comes_before_what_is_typed_after_it() {
        use eframe::egui::{pos2, PointerButton};
        let button = |pressed| Event::PointerButton {
            pos: pos2(5.0, 6.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let moved = |x| Event::PointerMoved(pos2(x, 6.0));
        let mut held = HeldInput::default();
        // The way to the click is seen at once, what follows it waits.
        let mut events = vec![moved(5.0), button(true), button(false), moved(9.0)];
        held.keep(&mut events);
        assert_eq!(events, [moved(5.0)]);
        let mut events = vec![Event::Text("7".into())];
        held.keep(&mut events);
        assert!(events.is_empty());
        let mut frames = Vec::new();
        loop {
            let more = held.split(&mut events);
            frames.push(std::mem::take(&mut events));
            if !more {
                break;
            }
        }
        assert_eq!(
            frames,
            [
                vec![button(true)],
                vec![button(false)],
                vec![moved(9.0), Event::Text("7".into())],
            ]
        );
        // Later clicks come as they are again.
        let mut events = vec![button(true), button(false)];
        assert!(!held.split(&mut events));
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn typing_and_the_key_that_ends_it_come_in_frames_of_their_own() {
        let text = |t: &str| Event::Text(t.into());
        let typed = vec![
            text("2"),
            key(Key::Tab),
            text("3"),
            text("0"),
            key(Key::Tab),
            key(Key::Enter),
        ];
        let mut held = HeldInput::default();
        let mut frames = Vec::new();
        let mut events = typed;
        loop {
            let more = held.split(&mut events);
            frames.push(std::mem::take(&mut events));
            if !more {
                break;
            }
        }
        assert_eq!(
            frames,
            [
                vec![text("2")],
                vec![key(Key::Tab)],
                vec![text("3"), text("0")],
                vec![key(Key::Tab)],
                vec![key(Key::Enter)],
            ]
        );
        // Nothing to split: the frame gets all of it, and what comes while
        // some waits keeps its place.
        let mut events = vec![text("a"), text("b")];
        assert!(!held.split(&mut events));
        assert_eq!(events.len(), 2);
        let mut events = vec![key(Key::Tab), text("1")];
        assert!(held.split(&mut events));
        let mut events = vec![text("2")];
        assert!(!held.split(&mut events));
        assert_eq!(events, [text("1"), text("2")]);
    }
}
