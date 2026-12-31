// SPDX-License-Identifier: AGPL-3.0-or-later
//! The calls of version 3.0. Truth values are those of C there. The model is
//! run without telling of its events: it deals with them itself and always
//! comes to the end of the step.

use super::sorts::{fitting, no_number};
use super::{c_text, done, function, hear, judge, not_taken, Calls, Words, DISCARD};
use crate::alone::Plan;
use crate::description::{Description, Sort};
use crate::together::Went;
use crate::PackedError;
use libloading::Library;
use std::cell::Cell;
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::Path;
use std::ptr::{null, null_mut};

type Model = *mut c_void;
type State = *mut c_void;
type Logger = unsafe extern "C" fn(*mut c_void, c_int, *const c_char, *const c_char);

type Instantiate = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    *const c_char,
    bool,
    bool,
    bool,
    bool,
    *const u32,
    usize,
    *mut c_void,
    Logger,
    // Values asked for within a step: none are.
    *const c_void,
) -> Model;
type Enter = unsafe extern "C" fn(Model, bool, f64, f64, bool, f64) -> c_int;
type Plain = unsafe extern "C" fn(Model) -> c_int;
type Free = unsafe extern "C" fn(Model);
type Get<T> = unsafe extern "C" fn(Model, *const u32, usize, *mut T, usize) -> c_int;
type Set<T> = unsafe extern "C" fn(Model, *const u32, usize, *const T, usize) -> c_int;
type DoStep =
    unsafe extern "C" fn(Model, f64, f64, bool, *mut u8, *mut u8, *mut u8, *mut f64) -> c_int;
type StateAt = unsafe extern "C" fn(Model, *mut State) -> c_int;
type ToState = unsafe extern "C" fn(Model, State) -> c_int;

/// The two calls for one sort.
struct Pair<T> {
    get: Get<T>,
    set: Set<T>,
}

impl<T: Copy + Default> Pair<T> {
    /// `name` is that of the sort in the calls.
    unsafe fn of(library: &Library, name: &str) -> Result<Pair<T>, PackedError> {
        unsafe {
            Ok(Pair {
                get: function(library, &format!("fmi3Get{name}"))?,
                set: function(library, &format!("fmi3Set{name}"))?,
            })
        }
    }

    unsafe fn read(&self, of: (Model, &Cell<bool>), reference: u32) -> Result<T, PackedError> {
        let mut out = T::default();
        let status = unsafe { (self.get)(of.0, &reference, 1, &mut out, 1) };
        done(of.1, "reading a value", status).map(|()| out)
    }

    unsafe fn write(
        &self,
        of: (Model, &Cell<bool>),
        reference: u32,
        v: T,
    ) -> Result<(), PackedError> {
        let status = unsafe { (self.set)(of.0, &reference, 1, &v, 1) };
        done(of.1, "setting a value", status)
    }
}

struct Values {
    f64: Pair<f64>,
    f32: Pair<f32>,
    i8: Pair<i8>,
    u8: Pair<u8>,
    i16: Pair<i16>,
    u16: Pair<u16>,
    i32: Pair<i32>,
    u32: Pair<u32>,
    i64: Pair<i64>,
    u64: Pair<u64>,
    /// One byte in C. It is read as a number: one that is neither 0 nor 1 must not become
    /// a `bool`.
    truth: Pair<u8>,
}

pub struct Three {
    model: Model,
    state: State,
    /// The library may keep pointers to them.
    _texts: [CString; 3],
    values: Values,
    enter: Enter,
    exit: Plain,
    terminate: Plain,
    free: Free,
    do_step: DoStep,
    keep: StateAt,
    back: ToState,
    free_state: StateAt,
    runs: bool,
    /// It said that nothing of it can be called any more.
    lost: Cell<bool>,
}

impl Three {
    /// # Safety
    /// As for `Two::new`.
    pub unsafe fn new(
        library: &Library,
        of: &Description,
        resources: Option<&Path>,
        words: &Words,
    ) -> Result<Three, PackedError> {
        // With the sign between folders at its end.
        let folder = resources.map(|r| r.join("").to_string_lossy().into_owned());
        let texts = [
            c_text(&of.name)?,
            c_text(&of.token)?,
            c_text(folder.as_deref().unwrap_or_default())?,
        ];
        // A library of 3.0 has all functions, also those it does not do.
        let mut out = unsafe {
            Three {
                model: null_mut(),
                state: null_mut(),
                values: Values {
                    f64: Pair::of(library, "Float64")?,
                    f32: Pair::of(library, "Float32")?,
                    i8: Pair::of(library, "Int8")?,
                    u8: Pair::of(library, "UInt8")?,
                    i16: Pair::of(library, "Int16")?,
                    u16: Pair::of(library, "UInt16")?,
                    i32: Pair::of(library, "Int32")?,
                    u32: Pair::of(library, "UInt32")?,
                    i64: Pair::of(library, "Int64")?,
                    u64: Pair::of(library, "UInt64")?,
                    truth: Pair::of(library, "Boolean")?,
                },
                enter: function(library, "fmi3EnterInitializationMode")?,
                exit: function(library, "fmi3ExitInitializationMode")?,
                terminate: function(library, "fmi3Terminate")?,
                free: function(library, "fmi3FreeInstance")?,
                do_step: function(library, "fmi3DoStep")?,
                keep: function(library, "fmi3GetFMUState")?,
                back: function(library, "fmi3SetFMUState")?,
                free_state: function(library, "fmi3FreeFMUState")?,
                runs: false,
                lost: Cell::new(false),
                _texts: texts,
            }
        };
        let instantiate: Instantiate = unsafe { function(library, "fmi3InstantiateCoSimulation")? };
        let [name, token, path] = &out._texts;
        let path = match folder {
            Some(_) => path.as_ptr(),
            None => null(),
        };
        out.model = unsafe {
            instantiate(
                name.as_ptr(),
                token.as_ptr(),
                path,
                false,
                false,
                false,
                false,
                null(),
                0,
                std::ptr::from_ref(words).cast_mut().cast(),
                logger,
                null(),
            )
        };
        match out.model.is_null() {
            true => Err(PackedError::Run("it does not start".into())),
            false => Ok(out),
        }
    }
}

impl Calls for Three {
    fn begin(&mut self, plan: &Plan, starts: &[(Sort, u32, f64)]) -> Result<(), PackedError> {
        for (sort, reference, value) in starts {
            self.set(*sort, *reference, *value)?;
        }
        let (has, tolerance) = (plan.tolerance.is_some(), plan.tolerance.unwrap_or(0.0));
        let (start, stop) = (plan.steps.start, plan.steps.stop);
        let m = self.model;
        let status = unsafe { (self.enter)(m, has, tolerance, start, true, stop) };
        done(&self.lost, "fmi3EnterInitializationMode", status)?;
        done(&self.lost, "fmi3ExitInitializationMode", unsafe {
            (self.exit)(m)
        })?;
        self.runs = true;
        Ok(())
    }

    // The casts lose nothing: `fitting` refused what they would change.
    fn set(&mut self, sort: Sort, reference: u32, value: f64) -> Result<(), PackedError> {
        let v = fitting(sort, value)?;
        let (m, r, of) = ((self.model, &self.lost), reference, &self.values);
        unsafe {
            match sort {
                Sort::Float64 => of.f64.write(m, r, v),
                Sort::Float32 => of.f32.write(m, r, v as f32),
                Sort::Int8 => of.i8.write(m, r, v as i8),
                Sort::UInt8 => of.u8.write(m, r, v as u8),
                Sort::Int16 => of.i16.write(m, r, v as i16),
                Sort::UInt16 => of.u16.write(m, r, v as u16),
                Sort::Int32 => of.i32.write(m, r, v as i32),
                Sort::UInt32 => of.u32.write(m, r, v as u32),
                Sort::Int64 | Sort::Enumeration => of.i64.write(m, r, v as i64),
                Sort::UInt64 => of.u64.write(m, r, v as u64),
                Sort::Boolean => of.truth.write(m, r, u8::from(v != 0.0)),
                Sort::String | Sort::Binary | Sort::Clock => Err(no_number()),
            }
        }
    }

    fn get(&mut self, sort: Sort, reference: u32) -> Result<f64, PackedError> {
        let (m, r, of) = ((self.model, &self.lost), reference, &self.values);
        Ok(unsafe {
            match sort {
                Sort::Float64 => of.f64.read(m, r)?,
                Sort::Float32 => f64::from(of.f32.read(m, r)?),
                Sort::Int8 => f64::from(of.i8.read(m, r)?),
                Sort::UInt8 => f64::from(of.u8.read(m, r)?),
                Sort::Int16 => f64::from(of.i16.read(m, r)?),
                Sort::UInt16 => f64::from(of.u16.read(m, r)?),
                Sort::Int32 => f64::from(of.i32.read(m, r)?),
                Sort::UInt32 => f64::from(of.u32.read(m, r)?),
                Sort::Int64 | Sort::Enumeration => of.i64.read(m, r)? as f64,
                Sort::UInt64 => of.u64.read(m, r)? as f64,
                Sort::Boolean => f64::from(u8::from(of.truth.read(m, r)? != 0)),
                Sort::String | Sort::Binary | Sort::Clock => return Err(no_number()),
            }
        })
    }

    fn step(&mut self, t: f64, h: f64) -> Result<Went, PackedError> {
        let forward = self.state.is_null();
        let (mut event, mut ended, mut early, mut last) = (0u8, 0u8, 0u8, t);
        let status = unsafe {
            (self.do_step)(
                self.model, t, h, forward, &mut event, &mut ended, &mut early, &mut last,
            )
        };
        let status = judge(&self.lost, "fmi3DoStep", status).inspect_err(|_| self.runs = false)?;
        if ended != 0 {
            return Ok(Went::Ended);
        }
        match status == DISCARD || early != 0 {
            true => Err(not_taken(t, h)),
            false => Ok(Went::On),
        }
    }

    fn keep(&mut self) -> Result<(), PackedError> {
        let status = unsafe { (self.keep)(self.model, &mut self.state) };
        done(&self.lost, "fmi3GetFMUState", status)
    }

    fn go_back(&mut self) -> Result<(), PackedError> {
        if self.state.is_null() {
            return Err(PackedError::Unfit("no state was kept".into()));
        }
        let status = unsafe { (self.back)(self.model, self.state) };
        done(&self.lost, "fmi3SetFMUState", status)
    }
}

impl Drop for Three {
    fn drop(&mut self) {
        if self.model.is_null() || self.lost.get() {
            return;
        }
        unsafe {
            if !self.state.is_null() {
                (self.free_state)(self.model, &mut self.state);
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
    status: c_int,
    _category: *const c_char,
    message: *const c_char,
) {
    unsafe { hear(environment.cast_const().cast(), status, message) }
}
