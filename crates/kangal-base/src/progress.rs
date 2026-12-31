// SPDX-License-Identifier: AGPL-3.0-or-later
//! Progress and interruption of long operations (docs/design/long-operations.md).
//!
//! A front end that runs a long operation (opening a file, Update, the OK
//! of a feature) away from its window installs a [`Progress`] on the
//! thread that runs it. The update reports each feature it reaches
//! ([`feature`]) and stops at a feature boundary once the front end asked
//! for it ([`Progress::cancel`]): the features left are not updated, as in an
//! interrupted update, and the document stays as it was. A feature
//! that takes long, or a dialog's preview, runs in [`stoppable`] and stops
//! inside, in the middle of a boolean.
//!
//! Without an installed progress (MCP, tests, the web build) everything
//! here does nothing and the update runs to the end.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::progress_bar::Bar;
pub use crate::progress_bar::{Part, PartKind};
pub use kangal_geom::interrupt::Stopped;

/// Where a long operation stands, as the progress dialog shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// The document being updated (its name), empty before the update starts.
    pub document: String,
    /// The feature being updated now (its name in the tree).
    pub feature: String,
    /// Its place in the update, from 1; of works side by side how many are done.
    pub index: usize,
    /// Several are worked on at once ([`crate::progress_beside`]).
    pub beside: bool,
    /// How many features the update walks; 0: not known.
    pub total: usize,
    /// The total grew or was never known: it is none.
    pub open: bool,
    /// The text key of the line that says so, for an operation other than
    /// an update; empty: `progress_feature`.
    pub line: &'static str,
    /// Where the work inside what is worked on stands.
    pub part: Option<Part>,
    /// How far the bar is ([`Status::done`]).
    pub bar: Bar,
    /// What was found up to now, by an operation that tells it.
    pub found: Found,
}

/// What a running operation found: how much, and the last of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub count: usize,
    /// The text key of what it is and what is said of it, the last one last.
    pub last: Vec<(&'static str, String)>,
}

/// So many are shown while the work goes on; all are in its result.
const SHOWN: usize = 6;

/// The shared state of one long operation: where it stands, and whether
/// the front end asked it to stop.
#[derive(Debug, Default)]
pub struct Progress {
    status: Mutex<Status>,
    cancel: AtomicBool,
    /// Set once an update stopped for the cancel.
    interrupted: AtomicBool,
    /// How many steps were told: who waits sees that the work goes on.
    told: AtomicU64,
    /// The work asked whether it is to stop, since [`Progress::take_asked`].
    asked: AtomicBool,
    /// The operation this one is a part of: its Cancel stops this one, and
    /// an update stopped here is one stopped there.
    whole: Option<Arc<Progress>>,
    /// A pause before each feature (tests: makes a short update long
    /// enough to watch and interrupt).
    pace: Option<std::time::Duration>,
}

impl Progress {
    pub fn new() -> Progress {
        Progress::default()
    }

    /// A progress that waits `pace` before each feature it reports, so a
    /// test can watch and interrupt a short update.
    pub fn paced(pace: std::time::Duration) -> Progress {
        Progress {
            pace: Some(pace),
            ..Progress::default()
        }
    }

    /// One of several works of `whole` done side by side: it stops with it,
    /// and what it reports stays its own.
    pub fn part_of(whole: Arc<Progress>) -> Progress {
        Progress {
            pace: whole.pace,
            whole: Some(whole),
            ..Progress::default()
        }
    }

    /// An update stopped because of the cancel.
    fn stopped(&self) {
        self.interrupted.store(true, Ordering::SeqCst);
        if let Some(w) = &self.whole {
            w.stopped();
        }
    }

    /// Where the operation stands now.
    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Asks the operation to stop as soon as it can.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Whether a stop was asked for. The work asks this, which is a sign of its
    /// life; whoever watches it asks [`Progress::is_stopping`].
    pub fn cancelled(&self) -> bool {
        // Read first: many threads ask, and seldom is anything to write.
        if !self.asked.load(Ordering::Relaxed) {
            self.asked.store(true, Ordering::Relaxed);
        }
        self.cancel.load(Ordering::SeqCst) || self.whole.as_ref().is_some_and(|w| w.cancelled())
    }

    /// Whether a stop was asked for, for whoever watches the work.
    pub fn is_stopping(&self) -> bool {
        self.cancel.load(Ordering::SeqCst) || self.whole.as_ref().is_some_and(|w| w.is_stopping())
    }

    /// How many steps the work told up to now, with those of its parts.
    pub fn told(&self) -> u64 {
        self.told.load(Ordering::Relaxed)
    }

    /// Whether the work asked since the last call if it is to stop.
    pub fn take_asked(&self) -> bool {
        self.asked.swap(false, Ordering::Relaxed)
    }

    fn tells(&self) {
        self.told.fetch_add(1, Ordering::Relaxed);
        if let Some(w) = &self.whole {
            w.tells();
        }
    }

    /// Whether an update stopped because of the cancel.
    pub fn interrupted(&self) -> bool {
        self.interrupted.load(Ordering::SeqCst)
    }

    /// An operation other than an update (the pairs of a clash check) works
    /// on `item`, `done` of `total` being finished; `line` is the text key
    /// that says so. One after the other; several at once: [`Progress::beside`].
    pub fn step(&self, line: &'static str, item: &str, done: usize, total: usize) {
        self.set(|s| {
            let changed = s.total != total;
            // The next of several works begins at its own first item.
            if s.line != line || s.beside || (changed && done == 0) {
                s.begin(line, Some(total));
            } else if changed {
                s.total = total;
                s.not_counted();
            }
            s.feature = item.to_owned();
            s.index = s.index.max((done + 1).min(total));
            s.settle();
        });
    }

    /// Works side by side: `done` of `total` are, `running` is one of the
    /// others ([`crate::progress_beside::Beside`] counts them).
    pub fn beside(&self, line: &'static str, running: Option<&str>, done: usize, total: usize) {
        self.set(|s| {
            // The next of several works begins at its own none.
            if s.line != line || !s.beside || s.total != total || done < s.index {
                s.begin(line, Some(total));
                s.beside = true;
            }
            if let Some(name) = running {
                s.feature = name.to_owned();
            }
            s.index = done.min(total);
            s.settle();
        });
    }

    /// The operation found something: `kind` is the text key of what it is.
    pub fn found(&self, kind: &'static str, what: &str) {
        self.set(|s| {
            let found = &mut s.found;
            found.count += 1;
            if found.last.len() == SHOWN {
                found.last.remove(0);
            }
            found.last.push((kind, what.to_owned()));
        });
    }

    fn set(&self, f: impl FnOnce(&mut Status)) {
        self.tells();
        if let Ok(mut s) = self.status.lock() {
            f(&mut s);
        }
    }
}

/// The commands a front end runs as long operations: they may update
/// every feature of a part (Update, Update of a product, Finish Sketch), or
/// mesh one (Make Mesh), judge every element of a solution (Solution
/// Quality), or run the rounds of a design graph.
/// The OK and Preview of a dialog are long operations too.
pub fn is_long_command(id: &str) -> bool {
    matches!(
        id,
        "update"
            | "compute_again"
            | "asm_update"
            | "exit_sketch"
            | "ana_make_mesh"
            | "ana_solution_quality"
            | "graph_run"
            | "graph_run_once"
    )
}

/// The dialog buttons a front end runs as long operations (their keys):
/// Apply of the clash check, Compute of the distance and the volume of a
/// motion, Find of a test strip, the stiffness of a filling, Find of the connections of an analysis, Make
/// Mesh and the sizes from the smallest features or for the study in the dialog of a mesh, Judge and Is this peak real of a solution; Compute, Find the Value and Give to the
/// Model of a parameter study, and what it says of parts that scatter or were measured; Compare of two shapes;
/// Find the Chain of a gap; Find a Way Out of a part of a product;
/// Show what is left of Small Detail; Find the best fit of Align
/// Mesh, Fit of Patch from Mesh, Pull of Pull to Mesh; Write of all drawings;
/// Search of Find Sizes.
pub fn is_long_button(key: &str) -> bool {
    matches!(
        key,
        "f_clash_apply"
            | "f_kin_gap_run"
            | "f_kin_swept_run"
            | "f_ana_find"
            | "f_ana_make_mesh"
            | "f_ana_by_features"
            | "f_ana_by_study"
            | "f_ana_judge"
            | "f_ana_peak_try"
            | "f_ana_vary_compute"
            | "f_ana_vary_search"
            | "f_ana_vary_finer"
            | "f_ana_vary_apply"
            | "f_ana_scatter_read"
            | "f_ana_robust_find"
            | "f_ana_robust_compute"
            | "f_ana_measured_find"
            | "f_ana_measured_compute"
            | "f_ana_strip_find"
            | "f_ana_sizes_ask"
            | "f_size_search"
            | "f_vd_compare"
            | "f_shc_compare"
            | "f_chain_find"
            | "f_apart_way"
            | "f_detail_try"
            | "f_align_find"
            | "f_patch_fit"
            | "f_pull_pull"
            | "f_dwo_write"
            | "f_pf_open"
            | "f_pnv_take"
    )
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<Progress>>> = const { RefCell::new(None) };
}

/// Installs `progress` on this thread until the guard is dropped.
pub fn install(progress: Arc<Progress>) -> Installed {
    let before = CURRENT.with(|c| c.replace(Some(progress)));
    Installed { before }
}

/// Keeps a progress installed (see [`install`]).
pub struct Installed {
    before: Option<Arc<Progress>>,
}

impl Drop for Installed {
    fn drop(&mut self) {
        let before = self.before.take();
        CURRENT.with(|c| {
            c.replace(before);
        });
    }
}

/// The progress installed on this thread, for the threads that work for it.
pub fn current() -> Option<Arc<Progress>> {
    CURRENT.with(|c| c.borrow().clone())
}

/// Runs `f`, one of several like works of the operation on this thread, so
/// that Cancel stops it but its own steps do not show.
#[doc(hidden)]
pub fn apart<T>(f: impl FnOnce() -> T) -> T {
    let _installed = current().map(|whole| install(Arc::new(Progress::part_of(whole))));
    f()
}

fn with<T>(f: impl FnOnce(&Progress) -> T) -> Option<T> {
    CURRENT.with(|c| c.borrow().as_deref().map(f))
}

/// Whether the front end asked the operation running on this thread to
/// stop: long work inside one feature (an Artisan graph's nodes) reads it
/// to stop early. False with nothing installed.
#[doc(hidden)]
pub fn cancelled() -> bool {
    with(Progress::cancelled).unwrap_or(false)
}

/// Runs `f`, the work of one feature or of one event of a dialog, so that
/// the front end's Cancel stops it in the middle of a kernel operation: then
/// there is no result, and whatever `f` was changing is to be thrown away or
/// put back.
#[doc(hidden)]
pub fn stoppable<T>(f: impl FnOnce() -> T) -> Result<T, Stopped> {
    let check =
        current().map(|p| -> kangal_geom::interrupt::Check { Arc::new(move || p.cancelled()) });
    let done = kangal_geom::interrupt::run(check, f);
    if done.is_err() {
        stopped_inside();
    }
    done
}

/// Before the features are updated: the dialog named `item` of `document`
/// computes what it makes.
#[doc(hidden)]
pub fn computing(document: &str, item: &str) {
    with(|p| {
        p.set(|s| {
            s.document = document.to_owned();
            s.feature = item.to_owned();
            s.begin("progress_computing", Some(0));
        })
    });
}

/// The steps inside what is worked on, as they are.
#[doc(hidden)]
pub fn inside(part: Part) {
    with(|p| p.set(|s| s.inside(part)));
}

/// What is worked on is at its step `k` (from 0) of `n`; `n` 0: nobody knows
/// how many there are.
#[doc(hidden)]
pub fn part(k: usize, n: usize) {
    let kind = PartKind::Steps;
    inside(Part {
        kind,
        at: k + 1,
        of: n,
    });
}

/// So much of what is worked on, 0 to 1, is done: of the time that is
/// followed, of the load that is put on.
#[doc(hidden)]
pub fn percent(share: f64) {
    let at = (100.0 * share).clamp(0.0, 100.0) as usize;
    // 0 % is the first of the steps, as 0 of n is.
    inside(Part {
        kind: PartKind::Percent,
        at: at + 1,
        of: 100,
    });
}

/// Round `number` of a search whose end nobody knows is done: `left` is off,
/// `aim` may be, both as shares.
#[doc(hidden)]
pub fn round(number: usize, left: f64, aim: f64) {
    inside(Part {
        kind: PartKind::Round { left, aim },
        at: number.max(1),
        of: 0,
    });
}

/// Marks the update on this thread as stopped for the cancel, inside a
/// feature (its work stopped before its end): the feature is left not
/// updated like those after it.
#[doc(hidden)]
pub fn stopped_inside() {
    with(Progress::stopped);
}

/// An update of `document` starts, walking `total` features.
#[doc(hidden)]
pub fn begin_update(document: &str, total: usize) {
    begin_work(document, "", Some(total));
}

/// Work on `document` starts that is no update; `line` is the text key that
/// says so, and `total` how many items [`feature`] will reach, when that is
/// known.
#[doc(hidden)]
pub fn begin_work(document: &str, line: &'static str, total: Option<usize>) {
    with(|p| {
        p.set(|s| {
            s.document = document.to_owned();
            s.feature.clear();
            s.begin(line, total);
        })
    });
}

/// The update reaches feature `index` (from 0) named `name`. False: stop
/// here, the front end asked for it (the caller leaves this feature and
/// those after it not updated).
#[doc(hidden)]
pub fn feature(index: usize, name: &str) -> bool {
    with(|p| {
        if p.cancelled() {
            p.stopped();
            return false;
        }
        p.set(|s| {
            s.reach(name, index + 1);
        });
        if let Some(pace) = p.pace {
            pause(pace);
        }
        true
    })
    .unwrap_or(true)
}

#[cfg(not(target_arch = "wasm32"))]
fn pause(pace: std::time::Duration) {
    std::thread::sleep(pace);
}

#[cfg(target_arch = "wasm32")]
fn pause(_: std::time::Duration) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_found_is_told_the_last_of_it_only() {
        let p = Progress::new();
        p.step("progress_clash", "A - B", 0, 9);
        for k in 0..8 {
            p.found("clash_kind_contact", &k.to_string());
        }
        // The next step leaves it, other work begins without it.
        p.step("progress_clash", "A - C", 1, 9);
        let found = p.status().found;
        assert_eq!((found.count, found.last.len()), (8, SHOWN));
        assert_eq!(found.last[SHOWN - 1].1, "7");
        p.step("progress_open_parts", "A", 0, 2);
        assert_eq!(p.status().found, Found::default());
    }

    #[test]
    fn nothing_installed_never_stops() {
        assert!(feature(0, "Pad.1"));
    }

    #[test]
    fn an_installed_progress_reports_and_stops_on_cancel() {
        let p = Arc::new(Progress::new());
        {
            let _g = install(p.clone());
            begin_update("Bracket", 3);
            assert!(feature(0, "Pad.1"));
            let s = p.status();
            assert_eq!((&*s.document, &*s.feature), ("Bracket", "Pad.1"));
            assert_eq!((s.index, s.total, s.line, s.part), (1, 3, "", None));
            p.cancel();
            assert!(!feature(1, "Pocket.1"));
            assert!(p.interrupted());
        }
        // Uninstalled with the guard.
        assert_eq!(stoppable(|| 5), Ok(5), "nothing installed: never stops");
        assert!(feature(2, "Fillet.1"));
    }
}
