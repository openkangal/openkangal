// SPDX-License-Identifier: AGPL-3.0-or-later
//! The library of a package, loaded and called. Its code is not ours: all of
//! this belongs into a process of its own (`worker.rs`). `two.rs` and
//! `three.rs` have the calls of the two versions, by the text of the
//! standard.
//!
//! The order of the calls is what the standard asks for: values of the start,
//! initialization, then again and again inputs, step, outputs.

mod sorts;
mod three;
mod two;

use crate::alone::Plan;
use crate::description::{Description, Role, Sort, Version};
use crate::together::{Member, Went};
use crate::{Package, PackedError};
use libloading::Library;
use std::cell::Cell;
use std::ffi::{c_char, CStr};
use std::mem::ManuallyDrop;
use std::path::Path;
use std::sync::Mutex;

/// How a call ended, by the numbers of the standard.
const WARNING: i32 = 1;
const DISCARD: i32 = 2;
const ERROR: i32 = 3;

/// Lines of the model kept; one that writes at every step says no more after
/// that.
const MOST_LINES: usize = 100;
/// Characters of a line that are kept.
const LONGEST_LINE: usize = 2000;

/// What the model says. The library is given a pointer to it.
type Words = Mutex<Vec<String>>;

/// The calls both versions have, with values as `f64`.
trait Calls {
    /// Up to the end of the initialization, with the values of the start.
    fn begin(&mut self, plan: &Plan, starts: &[(Sort, u32, f64)]) -> Result<(), PackedError>;
    fn set(&mut self, sort: Sort, reference: u32, value: f64) -> Result<(), PackedError>;
    fn get(&mut self, sort: Sort, reference: u32) -> Result<f64, PackedError>;
    fn step(&mut self, t: f64, h: f64) -> Result<Went, PackedError>;
    fn keep(&mut self) -> Result<(), PackedError>;
    fn go_back(&mut self) -> Result<(), PackedError>;
}

/// One model at work.
pub struct Instance {
    calls: Box<dyn Calls>,
    /// Never given back, as the library: a thread of the model can still write a line
    /// after its end. The process they are in ends soon after the run.
    words: &'static Words,
    /// Sort and reference of each variable.
    values: Vec<(Sort, u32)>,
    keeps_state: bool,
}

impl Instance {
    /// Loads the library of `package`, which was unpacked into `folder`, and
    /// takes the model through its start.
    ///
    /// # Safety
    /// This runs code of the package with every right of this process.
    pub unsafe fn start(
        package: &Package,
        folder: &Path,
        plan: &Plan,
    ) -> Result<Instance, PackedError> {
        let of = &package.description;
        // Never unloaded: a thread the model left behind would run in memory that is gone.
        let library = ManuallyDrop::new(load(&folder.join(package.library()?))?);
        let resources = Some(folder.join("resources")).filter(|r| r.is_dir());
        let words: &'static Words = Box::leak(Box::default());
        let resources = resources.as_deref();
        let calls = match of.version {
            Version::Two => two::Two::new(&library, of, resources, words)
                .map(|own| Box::new(own) as Box<dyn Calls>),
            Version::Three => three::Three::new(&library, of, resources, words)
                .map(|own| Box::new(own) as Box<dyn Calls>),
        };
        let calls = calls.map_err(|e| with_words(e, words))?;
        let mut out = Instance {
            calls,
            words,
            values: of.variables.iter().map(|v| (v.sort, v.reference)).collect(),
            keeps_state: of.in_step.as_ref().is_some_and(|k| k.keeps_state),
        };
        let starts = out.starts(of, plan);
        match out.calls.begin(plan, &starts) {
            Ok(()) => Ok(out),
            Err(e) => Err(with_words(e, out.words)),
        }
    }

    /// Only what was asked for: the model has its own start values already.
    /// Inputs are all given, as whoever runs a model has to.
    fn starts(&self, of: &Description, plan: &Plan) -> Vec<(Sort, u32, f64)> {
        let mut out = Vec::new();
        for (place, v) in of.variables.iter().enumerate() {
            let asked = plan.starts.iter().find(|(p, _)| *p == place).map(|s| s.1);
            let own = v.start_number().filter(|_| v.role == Role::Input);
            if let Some(value) = asked.or(own) {
                out.push((v.sort, v.reference, value));
            }
        }
        out
    }

    /// What the model said so far; it is said once.
    pub fn words(&self) -> Vec<String> {
        let mut own = self.words.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *own)
    }
}

impl Member for Instance {
    fn set(&mut self, input: usize, value: f64, _slope: f64) -> Result<(), PackedError> {
        let (sort, reference) = self.values[input];
        self.calls.set(sort, reference, value)
    }

    fn get(&mut self, output: usize) -> Result<f64, PackedError> {
        let (sort, reference) = self.values[output];
        self.calls.get(sort, reference)
    }

    fn step(&mut self, t: f64, h: f64) -> Result<Went, PackedError> {
        self.calls.step(t, h)
    }

    fn keep(&mut self) -> Result<(), PackedError> {
        match self.keeps_state {
            true => self.calls.keep(),
            false => Err(PackedError::Unfit("the model cannot go back a step".into())),
        }
    }

    fn go_back(&mut self) -> Result<(), PackedError> {
        self.calls.go_back()
    }
}

/// The reason with the last the model said, which is often the better one.
fn with_words(e: PackedError, words: &Words) -> PackedError {
    let own = words.lock().unwrap_or_else(|e| e.into_inner());
    match (e, own.last()) {
        (PackedError::Run(why), Some(last)) => PackedError::Run(format!("{why}: {last}")),
        (e, _) => e,
    }
}

/// Loads a library with those beside it that it needs.
unsafe fn load(path: &Path) -> Result<Library, PackedError> {
    let failed = |e: libloading::Error| PackedError::Unfit(format!("its library: {e}"));
    #[cfg(windows)]
    {
        use libloading::os::windows::{Library as Own, LOAD_WITH_ALTERED_SEARCH_PATH};
        let own = unsafe { Own::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) };
        own.map(Library::from).map_err(failed)
    }
    #[cfg(not(windows))]
    {
        let own = unsafe { Library::new(path) };
        own.map_err(failed)
    }
}

/// The function `name` of the library.
///
/// # Safety
/// `T` must be the type of a pointer to that function, and it is not to be called once
/// the library is gone.
unsafe fn function<T: Copy>(library: &Library, name: &str) -> Result<T, PackedError> {
    // A name can be there and lead to nothing; a pointer to a function is never null.
    let found = unsafe { library.get::<Option<T>>(name.as_bytes()) };
    let found = found.ok().and_then(|f| *f);
    found.ok_or_else(|| PackedError::Unfit(format!("its library has no {name}")))
}

/// Looks at how call `name` ended. A step that is not taken is no error here:
/// it is told by [`DISCARD`]. `lost` becomes true when the model is not to be called
/// again.
fn judge(lost: &Cell<bool>, name: &str, status: i32) -> Result<i32, PackedError> {
    lost.set(lost.get() || is_lost(status));
    match status {
        0..=DISCARD => Ok(status),
        _ => Err(PackedError::Run(format!("{name} failed ({status})"))),
    }
}

/// May the model still be called after a call that ended so? After the last of the
/// numbers its memory is spoilt, and the standard allows no call, not even the one that
/// ends it. A number of its own means nothing good either.
fn is_lost(status: i32) -> bool {
    !(0..=ERROR).contains(&status)
}

/// Every other call has to be done.
fn done(lost: &Cell<bool>, name: &str, status: i32) -> Result<(), PackedError> {
    match judge(lost, name, status)? {
        0 | WARNING => Ok(()),
        _ => Err(PackedError::Run(format!("{name} was not done"))),
    }
}

fn not_taken(t: f64, h: f64) -> PackedError {
    let why = format!("it does not take the step of {h} s at {t} s; try a shorter one");
    PackedError::Run(why)
}

/// Writes down a line of the model. Called by foreign code, from any thread.
///
/// # Safety
/// `words` is what the library was given; the text ends with a 0 or is null.
unsafe fn hear(words: *const Words, status: i32, text: *const c_char) {
    if words.is_null() || text.is_null() {
        return;
    }
    let text = unsafe { CStr::from_ptr(text) }.to_bytes();
    // Four bytes at most for a character.
    let text = String::from_utf8_lossy(&text[..text.len().min(4 * LONGEST_LINE)]);
    let text: String = text.trim_end().chars().take(LONGEST_LINE).collect();
    let sort = match status {
        0 => "",
        WARNING => "warning: ",
        DISCARD => "step: ",
        _ => "error: ",
    };
    let words = unsafe { &*words };
    let mut own = words.lock().unwrap_or_else(|e| e.into_inner());
    if own.len() < MOST_LINES {
        own.push(format!("{sort}{text}"));
    }
}

/// A text for the library.
fn c_text(text: &str) -> Result<std::ffi::CString, PackedError> {
    let bad = |_| PackedError::Description("a text in it holds a 0".into());
    std::ffi::CString::new(text).map_err(bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_the_model_is_kept_and_cut() {
        let words = Words::default();
        let say = |status, text: &str| {
            let text = c_text(text).unwrap();
            unsafe { hear(&words, status, text.as_ptr()) }
        };
        say(WARNING, "warm\n");
        say(0, &"x".repeat(100_000));
        unsafe { hear(&words, 0, std::ptr::null()) };
        unsafe { hear(std::ptr::null(), 0, std::ptr::null()) };
        let own = words.lock().unwrap();
        assert_eq!(own[0], "warning: warm");
        assert_eq!((own.len(), own[1].len()), (2, LONGEST_LINE));
    }

    #[test]
    fn after_the_worst_nothing_is_called_any_more() {
        for (status, lost) in [
            (0, false),
            (DISCARD, false),
            (ERROR, false),
            (4, true),
            (-1, true),
        ] {
            assert_eq!(is_lost(status), lost, "{status}");
        }
    }
}
