// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! Version 2.0, in step: each function its header names, those too for which
//! this model has no use.

use super::*;
use crate::folder::{of_address, open};
use std::path::Path;

type Logger =
    unsafe extern "C" fn(Pointer, *const c_char, c_int, *const c_char, *const c_char, ...);

/// What the calling program lends; only the first and the last are used.
#[repr(C)]
pub struct Callbacks {
    logger: Option<Logger>,
    allocate: *const c_void,
    free: *const c_void,
    step_finished: *const c_void,
    environment: Pointer,
}

const IN_STEP: c_int = 1;

#[no_mangle]
pub extern "C" fn fmi2GetTypesPlatform() -> *const c_char {
    c"default".as_ptr()
}

#[no_mangle]
pub extern "C" fn fmi2GetVersion() -> *const c_char {
    c"2.0".as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn fmi2Instantiate(
    name: *const c_char,
    kind: c_int,
    token: *const c_char,
    resources: *const c_char,
    callbacks: *const Callbacks,
    _visible: c_int,
    _logging: c_int,
) -> Pointer {
    unsafe {
        let made = match (kind, of_address(text(resources))) {
            (IN_STEP, Some(folder)) => open(Path::new(&folder), text(token)),
            (IN_STEP, None) => Err("the folder of its data is not told"),
            _ => Err("it runs in step only"),
        };
        let why = match made {
            Ok(own) => return Box::into_raw(Box::new(own)).cast(),
            Err(why) => why,
        };
        if let Some((own, logger)) = callbacks.as_ref().and_then(|c| Some((c, c.logger?))) {
            let why = std::ffi::CString::new(why).unwrap_or_default();
            let category = c"logStatusError".as_ptr();
            logger(
                own.environment,
                name,
                ERROR,
                category,
                c"%s".as_ptr(),
                why.as_ptr(),
            );
        }
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2FreeInstance(m: Pointer) {
    unsafe { free(m) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetDebugLogging(
    _m: Pointer,
    _on: c_int,
    _count: usize,
    _categories: *const *const c_char,
) -> c_int {
    OK
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetupExperiment(
    m: Pointer,
    _has_tolerance: c_int,
    _tolerance: f64,
    start: f64,
    _stops: c_int,
    _stop: f64,
) -> c_int {
    unsafe { with(m, |own| own.begin_at(start)) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2EnterInitializationMode(m: Pointer) -> c_int {
    unsafe { with(m, |_| true) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2ExitInitializationMode(m: Pointer) -> c_int {
    unsafe { with(m, |own| own.go()) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2Terminate(m: Pointer) -> c_int {
    unsafe { with(m, |_| true) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2Reset(m: Pointer) -> c_int {
    unsafe {
        with(m, |own| {
            own.reset();
            true
        })
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetReal(
    m: Pointer,
    which: *const u32,
    n: usize,
    out: *mut f64,
) -> c_int {
    unsafe { get(m, which, n, out) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetReal(
    m: Pointer,
    which: *const u32,
    n: usize,
    values: *const f64,
) -> c_int {
    unsafe { set(m, which, n, values) }
}

/// Sorts this model has no value of: asked for none it says yes.
macro_rules! none {
    ($($get:ident $set:ident $sort:ty;)*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $get(
            _m: Pointer,
            _which: *const u32,
            n: usize,
            _out: *mut $sort,
        ) -> c_int {
            told(n == 0)
        }

        #[no_mangle]
        pub unsafe extern "C" fn $set(
            _m: Pointer,
            _which: *const u32,
            n: usize,
            _values: *const $sort,
        ) -> c_int {
            told(n == 0)
        }
    )*};
}

none! {
    fmi2GetInteger fmi2SetInteger c_int;
    fmi2GetBoolean fmi2SetBoolean c_int;
    fmi2GetString fmi2SetString *const c_char;
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetFMUstate(m: Pointer, state: *mut Pointer) -> c_int {
    unsafe { keep(m, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetFMUstate(m: Pointer, state: Pointer) -> c_int {
    unsafe { back(m, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2FreeFMUstate(_m: Pointer, state: *mut Pointer) -> c_int {
    unsafe { forget(state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SerializedFMUstateSize(
    _m: Pointer,
    state: Pointer,
    size: *mut usize,
) -> c_int {
    unsafe { size_of_state(state, size) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SerializeFMUstate(
    _m: Pointer,
    state: Pointer,
    bytes: *mut u8,
    size: usize,
) -> c_int {
    unsafe { state_to_bytes(state, bytes, size) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2DeSerializeFMUstate(
    m: Pointer,
    bytes: *const u8,
    size: usize,
    state: *mut Pointer,
) -> c_int {
    unsafe { state_of_bytes(m, bytes, size, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetDirectionalDerivative(
    _m: Pointer,
    _unknown: *const u32,
    _unknowns: usize,
    _known: *const u32,
    _knowns: usize,
    _along: *const f64,
    _out: *mut f64,
) -> c_int {
    ERROR
}

/// Calls of a model that tells its slopes to a solver from outside, which this
/// one does not. They stand here since a program may look for every name.
macro_rules! refused {
    ($($name:ident($($sort:ty),*);)*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $name(_m: Pointer $(, _: $sort)*) -> c_int {
            ERROR
        }
    )*};
}

refused! {
    fmi2EnterEventMode();
    // What it writes is a structure of the header; nothing is written.
    fmi2NewDiscreteStates(*mut c_void);
    fmi2EnterContinuousTimeMode();
    fmi2CompletedIntegratorStep(c_int, *mut c_int, *mut c_int);
    fmi2SetTime(f64);
    fmi2SetContinuousStates(*const f64, usize);
    fmi2GetDerivatives(*mut f64, usize);
    fmi2GetEventIndicators(*mut f64, usize);
    fmi2GetContinuousStates(*mut f64, usize);
    fmi2GetNominalsOfContinuousStates(*mut f64, usize);
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetRealInputDerivatives(
    _m: Pointer,
    _which: *const u32,
    n: usize,
    _order: *const c_int,
    _values: *const f64,
) -> c_int {
    told(n == 0)
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetRealOutputDerivatives(
    _m: Pointer,
    _which: *const u32,
    n: usize,
    _order: *const c_int,
    _out: *mut f64,
) -> c_int {
    told(n == 0)
}

#[no_mangle]
pub unsafe extern "C" fn fmi2DoStep(m: Pointer, t: f64, h: f64, _forward: c_int) -> c_int {
    unsafe { with(m, |own| own.step(t, h)) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2CancelStep(_m: Pointer) -> c_int {
    ERROR
}

// Only for a step that ends later or was not taken; there is none.

/// How each question about the state of a step ends: it is not answered.
macro_rules! unasked {
    ($($name:ident $sort:ty;)*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $name(_m: Pointer, _what: c_int, _out: *mut $sort) -> c_int {
            DISCARD
        }
    )*};
}

const DISCARD: c_int = 2;

unasked! {
    fmi2GetStatus c_int;
    fmi2GetRealStatus f64;
    fmi2GetIntegerStatus c_int;
    fmi2GetBooleanStatus c_int;
    fmi2GetStringStatus *const c_char;
}
