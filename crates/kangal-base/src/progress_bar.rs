// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a long operation may say of how far it is
//! (docs/design/long-operations.md, "What is known and what is not").
//!
//! Decision: the rule stands here, where every step passes, and not in the
//! commands: a total is one only while it stays, the bar never goes back, and
//! where the whole is not known there is no bar.

use crate::progress::Status;

/// The steps inside what is worked on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub kind: PartKind,
    /// The one running now, from 1.
    pub at: usize,
    /// How many there are; 0: nobody knows.
    pub of: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartKind {
    /// Like steps: the instances of a pattern.
    Steps,
    /// A stage with a name, a text key; the work was begun anew so many times.
    Stage { name: &'static str, tried: usize },
    /// Of a hundred.
    Percent,
    /// A round of a search whose end is not known: how much is off after it
    /// and how much may be, as shares; not a number where nobody can say.
    Round { left: f64, aim: f64 },
}

impl Part {
    fn is_like(&self, other: &Part) -> bool {
        std::mem::discriminant(&self.kind) == std::mem::discriminant(&other.kind)
    }
}

/// How far the bar is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    /// In thousandths of the whole.
    far: u16,
    /// There was something to show.
    shown: bool,
    /// The whole is not known: no bar until the end of the operation.
    off: bool,
    /// The steps inside began again: they say no more how far it is.
    again: bool,
}

impl Status {
    /// How much of the whole is done, in thousandths; `None`: not known. It
    /// never falls.
    pub fn done(&self) -> Option<u16> {
        (self.bar.shown && !self.bar.off).then_some(self.bar.far)
    }

    /// Whether the total stands: it was known when the work began.
    pub fn is_counted(&self) -> bool {
        self.total > 0 && !self.open
    }

    /// Work begins; `total`: `None` when nobody knows it.
    pub(crate) fn begin(&mut self, line: &'static str, total: Option<usize>) {
        if self.line != line {
            self.found = Default::default();
        }
        self.line = line;
        self.index = 0;
        self.beside = false;
        self.total = total.unwrap_or(0);
        self.open = total.is_none();
        self.bar.off |= total.is_none();
        self.bar.again = false;
        self.part = None;
        let far = self.far();
        self.bar.off |= far.unwrap_or(0) < self.bar.far;
        self.settle();
    }

    /// Item `index` (from 1) is worked on.
    pub(crate) fn reach(&mut self, name: &str, index: usize) {
        self.feature = name.to_owned();
        self.index = index;
        if self.total > 0 && index > self.total {
            self.not_counted();
        }
        self.part = None;
        self.bar.again = false;
        self.settle();
    }

    /// The total was none.
    pub(crate) fn not_counted(&mut self) {
        self.open = true;
        self.bar.off = true;
    }

    /// The steps inside; the only one of its kind says nothing.
    pub(crate) fn inside(&mut self, mut part: Part) {
        if part.of == 1 {
            self.part = None;
            return;
        }
        if let Some(old) = self.part {
            let again = !part.is_like(&old) || (part.at == 1 && old.at > 1);
            if again {
                self.not_whole();
            } else if part.of != old.of {
                part.of = 0;
                self.not_whole();
            }
        }
        self.part = Some(part);
        self.settle();
    }

    /// The steps inside do not lead to the end of what is worked on.
    fn not_whole(&mut self) {
        self.bar.again = true;
        self.bar.off |= self.total <= 1;
    }

    fn far(&self) -> Option<u16> {
        let inside = (self.part).filter(|p| p.of > 1 && !self.bar.again);
        let inside = inside.map(|p| (p.at - 1).min(p.of) as f64 / p.of as f64);
        let share = match self.total {
            0 => inside?,
            n if self.beside => self.index as f64 / n as f64,
            1 => inside?,
            n => (self.index.saturating_sub(1) as f64 + inside.unwrap_or(0.0)) / n as f64,
        };
        Some((1000.0 * share).clamp(0.0, 1000.0) as u16)
    }

    pub(crate) fn settle(&mut self) {
        if let Some(far) = self.far() {
            self.bar.shown = true;
            self.bar.far = self.bar.far.max(far);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::Progress;

    const LINE: &str = "progress_clash";

    fn steps(s: &mut Status, at: usize, of: usize) {
        let kind = PartKind::Steps;
        s.inside(Part { kind, at, of });
    }

    #[test]
    fn a_total_that_grows_is_none() {
        let mut s = Status::default();
        s.begin("", Some(1));
        s.reach("Mesh", 1);
        steps(&mut s, 1, 5);
        steps(&mut s, 5, 5);
        assert_eq!(s.done(), Some(800));
        // The sixth of ten: the five were not the whole.
        steps(&mut s, 6, 10);
        assert_eq!(s.done(), None);
        assert_eq!(s.part.unwrap().of, 0);
        steps(&mut s, 7, 10);
        assert_eq!((s.done(), s.part.unwrap().of), (None, 0));

        let p = Progress::new();
        p.step(LINE, "A", 0, 3);
        p.step(LINE, "B", 1, 3);
        assert_eq!(p.status().done(), Some(333));
        p.step(LINE, "C", 2, 4);
        assert!(!p.status().is_counted() && p.status().done().is_none());
    }

    #[test]
    fn more_than_the_total_is_no_total() {
        let mut s = Status::default();
        s.begin("", Some(2));
        s.reach("A", 1);
        s.reach("B", 2);
        assert_eq!((s.is_counted(), s.done()), (true, Some(500)));
        s.reach("C", 3);
        assert_eq!((s.is_counted(), s.done()), (false, None));
    }

    /// Whatever is told in whatever order, the bar rises or goes.
    #[test]
    fn the_bar_never_goes_back() {
        let mut s = Status::default();
        s.begin("", Some(4));
        let mut far = 0;
        for (index, at, of) in [
            (1, 1, 4),
            (1, 4, 4),
            (1, 1, 9),
            (1, 8, 9),
            (2, 1, 3),
            (2, 3, 3),
            (1, 1, 3),
            (4, 2, 3),
        ] {
            s.reach("A", index);
            steps(&mut s, at, of);
            let now = s.done().expect("four, all along");
            assert!(now >= far, "{now} after {far}");
            far = now;
        }
        // Another work after it: how long both take was not known.
        s.begin(LINE, Some(7));
        assert_eq!(s.done(), None);
        assert!(s.is_counted(), "its own number is true");
    }

    #[test]
    fn steps_that_begin_again_do_not_lead_to_the_end() {
        let mut s = Status::default();
        s.begin("", Some(1));
        s.reach("A", 1);
        steps(&mut s, 3, 4);
        steps(&mut s, 1, 4);
        assert_eq!(s.done(), None);
        // One of several: what is before it still counts.
        let mut s = Status::default();
        s.begin("", Some(2));
        s.reach("A", 1);
        steps(&mut s, 3, 4);
        steps(&mut s, 1, 4);
        assert_eq!(s.done(), Some(250));
        s.reach("B", 2);
        assert_eq!(s.done(), Some(500));
    }

    #[test]
    fn work_whose_end_is_not_known_has_no_bar() {
        let mut s = Status::default();
        s.begin("", None);
        s.reach("A", 1);
        steps(&mut s, 2, 4);
        assert_eq!(s.done(), None);
    }
}
