// SPDX-License-Identifier: AGPL-3.0-or-later
//! The calls of version 2.0. Truth values are `int` there.

use super::sorts::{fitting, no_number};
use super::{c_text, done, function, hear, judge, not_taken, Calls, Words, DISCARD};
use crate::alone::Plan;
use crate::description::{Description, Sort};
use crate::together::Went;
use crate::PackedError;
use libloading::Library;
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::Path;
use std::ptr::null_mut;

type Model = *mut c_void;
type State = *mut c_void;

/// The standard has it with any number of arguments after `message`, to be
/// put into it. Rust can be called so but cannot read them, so a line is
/// written down as it is, without its numbers. By the text of C the two types differ;
/// on the systems 2.0 has names for (`platform::of`: 64-bit x86) the arguments with a
/// name are passed alike in both and the caller clears up, so nothing goes wrong.
type Logger = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const c_char, *const c_char);

#[repr(C)]
struct Callbacks {
    logger: Logger,
    allocate: unsafe extern "C" fn(usize, usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    /// For steps that end later; there are none.
    step_finished: Option<unsafe extern "C" fn(*mut c_void, c_int)>,
    environment: *mut c_void,
}

type Instantiate = unsafe extern "C" fn(
    *const c_char,
    c_int,
    *const c_char,
    *const c_char,
    *const Callbacks,
    c_int,
    c_int,
) -> Model;
type Setup = unsafe extern "C" fn(Model, c_int, f64, f64, c_int, f64) -> c_int;
type Plain = unsafe extern "C" fn(Model) -> c_int;
type Free = unsafe extern "C" fn(Model);
type Get<T> = unsafe extern "C" fn(Model, *const u32, usize, *mut T) -> c_int;
type Set<T> = unsafe extern "C" fn(Model, *const u32, usize, *const T) -> c_int;
type DoStep = unsafe extern "C" fn(Model, f64, f64, c_int) -> c_int;
type Ask = unsafe extern "C" fn(Model, c_int, *mut c_int) -> c_int;
type StateAt = unsafe extern "C" fn(Model, *mut State) -> c_int;
type ToState = unsafe extern "C" fn(Model, State) -> c_int;

const IN_STEP: c_int = 1;
/// The question whether the model wanted the end.
const TERMINATED: c_int = 3;

pub struct Two {
    model: Model,
    state: State,
    _texts: [CString; 3],
    setup: Setup,
    enter: Plain,
    exit: Plain,
    terminate: Plain,
    free: Free,
    get_real: Get<f64>,
    get_whole: Get<c_int>,
    get_truth: Get<c_int>,
    set_real: Set<f64>,
    set_whole: Set<c_int>,
    set_truth: Set<c_int>,
    do_step: DoStep,
    ask: Option<Ask>,
    states: Option<(StateAt, ToState, StateAt)>,
    /// It is past its start and has not failed.
    runs: bool,
    /// It said that nothing of it can be called any more.
    lost: Cell<bool>,
}

impl Two {
    /// # Safety
    /// `library` is that of a package described by `of` and stays longer than
    /// what is made here, as `words` do.
    pub unsafe fn new(
        library: &Library,
        of: &Description,
        resources: Option<&Path>,
        words: &Words,
    ) -> Result<Two, PackedError> {
        // The library keeps the pointer; never given back, as `Instance::words`.
        let callbacks: &'static Callbacks = Box::leak(Box::new(Callbacks {
            logger,
            allocate,
            free: release,
            step_finished: None,
            environment: std::ptr::from_ref(words).cast_mut().cast(),
        }));
        let texts = [
            c_text(&of.name)?,
            c_text(&of.token)?,
            c_text(&resources.map(address).unwrap_or_default())?,
        ];
        // Each of them has the type the standard gives the function.
        let mut out = unsafe {
            Two {
                model: null_mut(),
                state: null_mut(),
                setup: function(library, "fmi2SetupExperiment")?,
                enter: function(library, "fmi2EnterInitializationMode")?,
                exit: function(library, "fmi2ExitInitializationMode")?,
                terminate: function(library, "fmi2Terminate")?,
                free: function(library, "fmi2FreeInstance")?,
                get_real: function(library, "fmi2GetReal")?,
                get_whole: function(library, "fmi2GetInteger")?,
                get_truth: function(library, "fmi2GetBoolean")?,
                set_real: function(library, "fmi2SetReal")?,
                set_whole: function(library, "fmi2SetInteger")?,
                set_truth: function(library, "fmi2SetBoolean")?,
                do_step: function(library, "fmi2DoStep")?,
                ask: function(library, "fmi2GetBooleanStatus").ok(),
                states: states(library).ok(),
                runs: false,
                lost: Cell::new(false),
                _texts: texts,
            }
        };
        let instantiate: Instantiate = unsafe { function(library, "fmi2Instantiate")? };
        let [name, token, resources] = &out._texts;
        out.model = unsafe {
            instantiate(
                name.as_ptr(),
                IN_STEP,
                token.as_ptr(),
                resources.as_ptr(),
                callbacks,
                0,
                0,
            )
        };
        match out.model.is_null() {
            true => Err(PackedError::Run("it does not start".into())),
            false => Ok(out),
        }
    }
}

/// Getting, setting and giving back a state.
unsafe fn states(library: &Library) -> Result<(StateAt, ToState, StateAt), PackedError> {
    unsafe {
        Ok((
            function(library, "fmi2GetFMUstate")?,
            function(library, "fmi2SetFMUstate")?,
            function(library, "fmi2FreeFMUstate")?,
        ))
    }
}

impl Calls for Two {
    fn begin(&mut self, plan: &Plan, starts: &[(Sort, u32, f64)]) -> Result<(), PackedError> {
        for (sort, reference, value) in starts {
            self.set(*sort, *reference, *value)?;
        }
        let (has, tolerance) = (plan.tolerance.is_some(), plan.tolerance.unwrap_or(0.0));
        let (start, stop) = (plan.steps.start, plan.steps.stop);
        let m = self.model;
        let status = unsafe { (self.setup)(m, has.into(), tolerance, start, 1, stop) };
        done(&self.lost, "fmi2SetupExperiment", status)?;
        done(&self.lost, "fmi2EnterInitializationMode", unsafe {
            (self.enter)(m)
        })?;
        done(&self.lost, "fmi2ExitInitializationMode", unsafe {
            (self.exit)(m)
        })?;
        self.runs = true;
        Ok(())
    }

    fn set(&mut self, sort: Sort, reference: u32, value: f64) -> Result<(), PackedError> {
        let sort = match sort {
            // The numbers of a list of names are `int` here.
            Sort::Enumeration => Sort::Int32,
            sort => sort,
        };
        let value = fitting(sort, value)?;
        let (m, r) = (self.model, &raw const reference);
        // It fits, so nothing is cut off.
        let whole = value as c_int;
        match sort {
            Sort::Float64 => done(&self.lost, "fmi2SetReal", unsafe {
                (self.set_real)(m, r, 1, &value)
            }),
            Sort::Int32 => done(&self.lost, "fmi2SetInteger", unsafe {
                (self.set_whole)(m, r, 1, &whole)
            }),
            Sort::Boolean => done(&self.lost, "fmi2SetBoolean", unsafe {
                (self.set_truth)(m, r, 1, &whole)
            }),
            _ => Err(no_number()),
        }
    }

    fn get(&mut self, sort: Sort, reference: u32) -> Result<f64, PackedError> {
        let (m, r) = (self.model, &raw const reference);
        let (mut value, mut whole) = (0.0, 0);
        match sort {
            Sort::Float64 => {
                let status = unsafe { (self.get_real)(m, r, 1, &mut value) };
                done(&self.lost, "fmi2GetReal", status)?;
                return Ok(value);
            }
            Sort::Int32 | Sort::Enumeration => {
                let status = unsafe { (self.get_whole)(m, r, 1, &mut whole) };
                done(&self.lost, "fmi2GetInteger", status)?;
            }
            Sort::Boolean => {
                let status = unsafe { (self.get_truth)(m, r, 1, &mut whole) };
                done(&self.lost, "fmi2GetBoolean", status)?;
            }
            _ => return Err(no_number()),
        }
        Ok(f64::from(whole))
    }

    fn step(&mut self, t: f64, h: f64) -> Result<Went, PackedError> {
        // Nobody goes back behind this step unless the state is kept.
        let forward = c_int::from(self.state.is_null());
        let status = unsafe { (self.do_step)(self.model, t, h, forward) };
        let status = judge(&self.lost, "fmi2DoStep", status).inspect_err(|_| self.runs = false)?;
        if status != DISCARD {
            return Ok(Went::On);
        }
        // So 2.0 says that it wants the end.
        let mut ended = 0;
        let asked = self
            .ask
            .map(|ask| unsafe { ask(self.model, TERMINATED, &mut ended) });
        match asked == Some(0) && ended != 0 {
            true => Ok(Went::Ended),
            false => Err(not_taken(t, h)),
        }
    }

    fn keep(&mut self) -> Result<(), PackedError> {
        let (keep, ..) = self.states.ok_or_else(no_states)?;
        // The same place is used again.
        let status = unsafe { keep(self.model, &mut self.state) };
        done(&self.lost, "fmi2GetFMUstate", status)
    }

    fn go_back(&mut self) -> Result<(), PackedError> {
        let (_, back, _) = self.states.ok_or_else(no_states)?;
        if self.state.is_null() {
            return Err(no_states());
        }
        done(&self.lost, "fmi2SetFMUstate", unsafe {
            back(self.model, self.state)
        })
    }
}

fn no_states() -> PackedError {
    PackedError::Unfit("the model cannot go back a step".into())
}

impl Drop for Two {
    fn drop(&mut self) {
        if self.model.is_null() || self.lost.get() {
            return;
        }
        unsafe {
            if let Some((.., free)) = self.states.filter(|_| !self.state.is_null()) {
                free(self.model, &mut self.state);
            }
            if self.runs {
                (self.terminate)(self.model);
            }
            (self.free)(self.model);
        }
    }
}

unsafe extern "C" fn logger(
    environment: *mut c_void,
    _name: *const c_char,
    status: c_int,
    _category: *const c_char,
    message: *const c_char,
) {
    unsafe { hear(environment.cast_const().cast(), status, message) }
}

/// What stands before the memory a model gets: its size. 16 bytes, so that
/// what follows lies as any value needs it.
const HEAD: usize = 16;

/// Zeroed memory for `count` times `size` bytes; null when there is none.
unsafe extern "C" fn allocate(count: usize, size: usize) -> *mut c_void {
    let all = count.checked_mul(size).and_then(|n| n.checked_add(HEAD));
    let Some(layout) = all.and_then(|n| Layout::from_size_align(n, HEAD).ok()) else {
        return null_mut();
    };
    unsafe {
        let start = alloc_zeroed(layout);
        if start.is_null() {
            return null_mut();
        }
        start.cast::<usize>().write(layout.size());
        start.add(HEAD).cast()
    }
}

unsafe extern "C" fn release(memory: *mut c_void) {
    if memory.is_null() {
        return;
    }
    unsafe {
        let start = memory.cast::<u8>().sub(HEAD);
        let size = start.cast::<usize>().read();
        dealloc(start, Layout::from_size_align_unchecked(size, HEAD));
    }
}

/// The folder as an address of the web, as 2.0 wants it.
fn address(folder: &Path) -> String {
    let text = folder.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !text.starts_with('/') {
        out.push('/');
    }
    for b in text.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => out.push(char::from(b)),
            b'/' | b':' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(b)),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_becomes_an_address() {
        assert_eq!(address(Path::new("/a b/ş")), "file:///a%20b/%C5%9F");
        assert_eq!(address(Path::new("C:/x_1.y")), "file:///C:/x_1.y");
    }

    #[test]
    fn memory_for_a_model_is_empty_and_goes_back() {
        unsafe {
            let own = allocate(3, 8).cast::<u64>();
            assert_eq!(std::slice::from_raw_parts(own, 3), [0, 0, 0]);
            assert_eq!(own as usize % HEAD, 0);
            own.write(7);
            release(own.cast());
            release(null_mut());
            assert!(allocate(usize::MAX, 2).is_null());
        }
    }
}
