// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thread of the hole in the Hole dialog
//! (docs/design/thread-table.md, "A thread belongs to its hole"): a new
//! hole starts with the thread of the last one, fitted to its own diameter or
//! switched off, and the note row says which. A thread that cannot be cut is
//! refused with its tap drill. A size that was chosen stays the size: the
//! hole for an M6 screw becomes an M6 thread when Threaded is ticked, and the
//! other way round.

use crate::body::{Detail, Failure};
use crate::command::ToolMemory;
use crate::doc::{Hole, LimitType, Thread, ThreadStandard};
use crate::screw_holes::{self, Fit, ScrewSize, SCREWS};
use crate::thread;

/// How the values of the thread come about while the dialog is open.
#[derive(Clone, Debug)]
pub struct ThreadRows {
    /// With no standard, the thread follows the hole diameter
    /// (`thread::custom_default`: M10 x 1.5 in an 8.5 mm hole) until the user
    /// types its diameter or pitch or picks a standard; a redefinition keeps
    /// its values (as Thread/Tap).
    follow: bool,
    /// The thread of the last hole, until the user sets this one's.
    kept: Option<Thread>,
    /// The thread depth before it is shortened to the depth of the hole;
    /// none once it was typed.
    depth: Option<f64>,
    /// The nominal diameter the user chose by a size: another standard takes
    /// its size nearest to it, not to that of the standard in between.
    nominal: Option<f64>,
    /// The fit of the screw the hole was for before it was threaded.
    fit: Fit,
    /// What the note row says of the thread.
    note: Option<Failure>,
}

impl ThreadRows {
    /// Of a new hole with the default values.
    pub fn new(hole: &Hole) -> ThreadRows {
        ThreadRows {
            follow: true,
            kept: None,
            depth: Some(hole.thread.depth),
            nominal: None,
            fit: Fit::Normal,
            note: None,
        }
    }

    /// Of a new hole that starts with the values of the last one.
    pub fn from_memory(memory: &ToolMemory) -> Option<ThreadRows> {
        let hole = memory.hole.as_ref()?;
        let t = &hole.thread;
        let default = thread::custom_default(hole.diameter, true) == (t.diameter, t.pitch);
        Some(ThreadRows {
            follow: !t.threaded && t.standard == ThreadStandard::Custom && default,
            kept: t.threaded.then_some(*t),
            ..ThreadRows::new(hole)
        })
    }

    /// Of a hole that is redefined: its values stay as they are.
    pub fn stored() -> ThreadRows {
        ThreadRows {
            follow: false,
            kept: None,
            depth: None,
            nominal: None,
            fit: Fit::Normal,
            note: None,
        }
    }

    /// The diameter or the pitch was typed: the thread is of no size.
    pub fn typed(&mut self, hole: &mut Hole) {
        hole.thread.standard = ThreadStandard::Custom;
        hole.screw = None;
        self.nominal = None;
        self.follow = false;
        self.kept = None;
    }

    /// The size in row `row` of the standard was picked.
    pub fn pick_size(&mut self, hole: &mut Hole, row: usize) {
        hole.set_thread_size(row);
        hole.screw = screw_holes::into(&hole.thread).map(|s| s.name.to_owned());
        screw_holes::head_for_thread(hole);
        self.nominal = Some(hole.thread.diameter);
        self.follow = false;
        self.kept = None;
    }

    pub fn depth_typed(&mut self) {
        self.depth = None;
    }

    /// The hole was made one for a screw to pass: no thread is offered.
    pub fn for_a_screw(&mut self) {
        self.kept = None;
    }

    /// Threaded, set by the user. A hole for a screw becomes the thread of
    /// that size and back; else a thread that does not go with the hole is
    /// replaced by one that does.
    pub fn switch(&mut self, hole: &mut Hole, on: bool) {
        self.kept = None;
        let screw = screw_holes::chosen(hole);
        hole.thread.threaded = on;
        if !on {
            return self.clear_for_screw(hole);
        }
        if let Some((i, fit)) = screw {
            if self.tap_for(hole, &SCREWS[i]) {
                self.fit = fit;
                return;
            }
        }
        if thread::of_hole(hole).is_none() {
            return;
        }
        match thread::fitted(&hole.thread, hole.diameter) {
            Some(t) => hole.thread = t,
            None => {
                hole.thread.standard = ThreadStandard::Custom;
                self.follow = true;
            }
        }
    }

    /// Gives the hole the thread of `size`, of its standard where that has
    /// it, else metric coarse. `false`: there is no such thread.
    fn tap_for(&mut self, hole: &mut Hole, size: &ScrewSize) -> bool {
        let coarse = thread::table(ThreadStandard::MetricCoarse);
        let Some(nominal) = coarse.iter().find(|s| s.name == size.name) else {
            return false;
        };
        let row = |standard: ThreadStandard| {
            let same = |s: &thread::ThreadSize| (s.diameter - nominal.diameter).abs() < 1e-9;
            thread::table(standard).iter().position(same)
        };
        let own = Some(hole.thread.standard).filter(|s| s.is_metric());
        let found = own
            .into_iter()
            .chain([ThreadStandard::MetricCoarse])
            .find_map(|standard| Some((standard, row(standard)?)));
        if let Some((standard, row)) = found {
            hole.thread.standard = standard;
            self.pick_size(hole, row);
        }
        found.is_some()
    }

    /// The hole is threaded no more: while it is drilled for the thread of the
    /// size it was given, that screw is to pass through it now.
    fn clear_for_screw(&mut self, hole: &mut Hole) {
        let size =
            screw_holes::into(&hole.thread).filter(|s| hole.screw.as_deref() == Some(s.name));
        if let Some(size) = size.filter(|_| drilled_for_thread(hole)) {
            screw_holes::apply(size, hole, self.fit);
        }
    }

    /// Takes the standard the user picked, with the size nearest the
    /// diameter chosen before; none after a standard keeps that size's
    /// values.
    pub fn set_standard(&mut self, hole: &mut Hole, standard: ThreadStandard) {
        self.kept = None;
        self.follow &= standard == hole.thread.standard;
        hole.thread.standard = standard;
        if standard != ThreadStandard::Custom {
            let nominal = *self.nominal.get_or_insert(hole.thread.diameter);
            hole.set_thread_size(thread::nearest_row(standard, nominal));
            hole.screw = screw_holes::into(&hole.thread).map(|s| s.name.to_owned());
        }
    }

    /// Brings the thread up to date with the hole, and the note with both.
    pub fn sync(&mut self, hole: &mut Hole) {
        let known = hole.diameter.is_finite() && hole.diameter > 0.0;
        let changed = match &self.kept {
            Some(kept) if known => fit_kept(kept, hole),
            _ => None,
        };
        let t = &mut hole.thread;
        if self.follow && known && t.standard == ThreadStandard::Custom {
            (t.diameter, t.pitch) = thread::custom_default(hole.diameter, true);
            self.nominal = None;
        }
        let blind = hole.limit.kind == LimitType::Dimension;
        let deepest = hole.limit.length;
        if let Some(depth) = self.depth {
            t.depth = if blind && deepest > 0.0 {
                depth.min(deepest)
            } else {
                depth
            };
        }
        let too_deep = t.threaded && blind && t.depth > deepest + 1e-9;
        self.note = thread::of_hole(hole)
            .map(|m| m.why)
            .or(changed)
            .or_else(|| too_deep.then(|| "note_thread_deeper_than_hole".into()));
    }

    pub fn note(&self) -> Option<&Failure> {
        self.note.as_ref()
    }
}

/// Is the hole the tap drill of its thread's size?
fn drilled_for_thread(hole: &Hole) -> bool {
    thread::row_of(&hole.thread).is_some_and(|row| {
        let drill = thread::table(hole.thread.standard)[row].tap_drill();
        (drill - hole.diameter).abs() < 1e-9
    })
}

/// Fits the thread `kept` of the last hole to `hole`, or switches it off;
/// says so when it is another one now.
fn fit_kept(kept: &Thread, hole: &mut Hole) -> Option<Failure> {
    let fitted = thread::fitted(kept, hole.diameter);
    let t = &mut hole.thread;
    t.threaded = fitted.is_some();
    let now = fitted.unwrap_or(*kept);
    (t.diameter, t.pitch, t.standard) = (now.diameter, now.pitch, now.standard);
    let (key, text) = match fitted {
        Some(f) if f == *kept => return None,
        Some(f) => (
            "note_thread_fitted",
            format!("{}, now {}", thread::name_of(kept), thread::name_of(&f)),
        ),
        None => ("note_thread_off", thread::name_of(kept)),
    };
    Some(Failure {
        key,
        detail: Some(Detail::raw(text)),
    })
}

/// Why the thread of `hole` cannot be made: a value that is no size, or a
/// thread that cannot be cut in such a hole.
pub fn fault(hole: &Hole) -> Option<Failure> {
    let t = &hole.thread;
    let typed = |v: &f64| v.is_finite() && *v > 0.0;
    if t.threaded && ![t.diameter, t.depth, t.pitch].iter().all(typed) {
        return Some("err_hole_thread".into());
    }
    thread::of_hole(hole).filter(|m| m.refused).map(|m| m.why)
}
