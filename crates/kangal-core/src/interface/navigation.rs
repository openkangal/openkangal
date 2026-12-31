// SPDX-License-Identifier: AGPL-3.0-or-later
//! What dragging with the mouse or a finger does to the view, for each
//! navigation style (docs/design/interface-customize.md, "Mouse"). The first
//! style is OpenKangal's own and the default; the others are named by what
//! their buttons do.

use super::Interface;

/// What a drag does to the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Pan,
    Rotate,
    Zoom,
}

/// The buttons and keys held during a drag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub left: bool,
    pub middle: bool,
    pub right: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// The gesture of `held` in `style` (a word of the row `navigation`); `None`
/// when the drag is not one of the view's.
pub fn gesture(style: &str, held: Held) -> Option<Gesture> {
    // On a trackpad or a two-button mouse, in every style.
    let with_alt = held.alt && !held.middle;
    if with_alt && held.left {
        return Some(Gesture::Rotate);
    }
    if with_alt && held.right {
        return Some(Gesture::Pan);
    }
    match style {
        "middle_rotate" if held.middle => Some(match (held.shift, held.ctrl) {
            (true, _) => Gesture::Pan,
            (_, true) => Gesture::Zoom,
            _ => Gesture::Rotate,
        }),
        "right_rotate" if held.middle => Some(match held.shift || held.ctrl {
            true => Gesture::Zoom,
            false => Gesture::Pan,
        }),
        "right_rotate" if held.right => Some(match held.shift {
            true => Gesture::Pan,
            false => Gesture::Rotate,
        }),
        "middle_rotate" | "right_rotate" => None,
        _ if held.middle && (held.left || held.right) => Some(Gesture::Rotate),
        _ if held.middle && held.ctrl => Some(Gesture::Zoom),
        _ if held.middle => Some(Gesture::Pan),
        _ => None,
    }
}

impl Interface {
    /// What `held` does to the view in the style the user chose.
    pub fn gesture(&self, held: Held) -> Option<Gesture> {
        gesture(self.choice("navigation"), held)
    }

    /// What dragging one finger over the view does; `None`: what the left
    /// button does.
    pub fn touch_gesture(&self) -> Option<Gesture> {
        match self.choice("touch_drag") {
            "rotate" => Some(Gesture::Rotate),
            "pan" => Some(Gesture::Pan),
            _ => None,
        }
    }

    /// By how much a turn of the wheel counts (its direction is an option of
    /// the view, `Options::zoom_sign`).
    pub fn wheel_factor(&self) -> f64 {
        self.number("wheel_step") / 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(buttons: &str) -> Held {
        let has = |c: char| buttons.contains(c);
        Held {
            left: has('l'),
            middle: has('m'),
            right: has('r'),
            shift: has('s'),
            ctrl: has('c'),
            alt: has('a'),
        }
    }

    #[test]
    fn the_standard_style_is_the_one_the_view_always_had() {
        let g = |b| gesture("middle_pan", held(b));
        assert_eq!(g("m"), Some(Gesture::Pan));
        assert_eq!(g("ml"), Some(Gesture::Rotate));
        assert_eq!(g("mr"), Some(Gesture::Rotate));
        assert_eq!(g("mc"), Some(Gesture::Zoom));
        assert_eq!(g("mlc"), Some(Gesture::Rotate));
        assert_eq!(g("la"), Some(Gesture::Rotate));
        assert_eq!(g("ra"), Some(Gesture::Pan));
        assert_eq!(g("l"), None);
        assert_eq!(g("r"), None);
    }

    #[test]
    fn every_style_can_pan_rotate_and_zoom() {
        let combos = ["m", "ml", "mr", "mc", "ms", "r", "rs"];
        let row = crate::interface::rows::row("navigation").unwrap();
        let crate::interface::rows::Kind::Choice(styles) = row.kind else {
            panic!("navigation is a list");
        };
        for (style, _) in styles {
            for want in [Gesture::Pan, Gesture::Rotate, Gesture::Zoom] {
                assert!(
                    combos.iter().any(|b| gesture(style, held(b)) == Some(want)),
                    "{style}: {want:?}"
                );
            }
            // The left button alone always selects.
            assert_eq!(gesture(style, held("l")), None, "{style}");
        }
    }
}
