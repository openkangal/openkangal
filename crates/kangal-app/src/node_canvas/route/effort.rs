// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much looking for ways one frame allows (docs/design/canvas-wires.md,
//! "How long it may take").

/// Places looked at in a frame in which something moved: about a hundredth of
/// a second.
const AT_FIRST: usize = 60_000;
/// When nothing moves any more it doubles from frame to frame, up to this.
const AT_MOST: usize = 960_000;

/// What a frame allows and what is left of it.
#[derive(Debug)]
pub(super) struct Effort {
    whole: usize,
    left: usize,
    ran_out: bool,
}

impl Default for Effort {
    fn default() -> Effort {
        Effort::of(AT_FIRST)
    }
}

impl Effort {
    pub fn of(whole: usize) -> Effort {
        Effort {
            whole,
            left: whole,
            ran_out: false,
        }
    }

    /// Of the next frame, when this one was not enough.
    pub fn more(&self) -> Effort {
        Effort::of((2 * self.whole).min(AT_MOST))
    }

    /// Takes one step; `false`: there is none left.
    pub fn step(&mut self) -> bool {
        match self.left.checked_sub(1) {
            Some(left) => self.left = left,
            None => self.ran_out = true,
        }
        !self.ran_out
    }

    /// Is all of it there, and will there never be more? Who does not get
    /// done with it never does.
    pub fn is_the_most(&self) -> bool {
        self.whole >= AT_MOST && self.left == self.whole
    }

    /// Did something end for want of it?
    pub fn ran_out(&self) -> bool {
        self.ran_out
    }
}
