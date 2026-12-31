// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! Version 3.0, in step: each function its header names, those too for which
//! this model has no use.

use super::*;
use crate::folder::open;
use std::path::Path;

type Logger = unsafe extern "C" fn(Pointer, c_int, *const c_char, *const c_char);

unsafe fn say(logger: Option<Logger>, environment: Pointer, why: &str) {
    if let Some(logger) = logger {
        let why = std::ffi::CString::new(why).unwrap_or_default();
        let category = c"logStatusError".as_ptr();
        unsafe { logger(environment, ERROR, category, why.as_ptr()) }
    }
}

#[no_mangle]
pub extern "C" fn fmi3GetVersion() -> *const c_char {
    c"3.0".as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn fmi3InstantiateCoSimulation(
    _name: *const c_char,
    token: *const c_char,
    resources: *const c_char,
    _visible: bool,
    _logging: bool,
    events: bool,
    _early: bool,
    _between: *const u32,
    _count: usize,
    environment: Pointer,
    logger: Option<Logger>,
    _update: *const c_void,
) -> Pointer {
    unsafe {
        let folder = text(resources);
        let made = match (events, folder) {
            (true, _) => Err("it has no events"),
            (_, "") => Err("the folder of its data is not told"),
            _ => open(Path::new(folder), text(token)),
        };
        match made {
            Ok(own) => Box::into_raw(Box::new(own)).cast(),
            Err(why) => {
                say(logger, environment, why);
                std::ptr::null_mut()
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3InstantiateModelExchange(
    _name: *const c_char,
    _token: *const c_char,
    _resources: *const c_char,
    _visible: bool,
    _logging: bool,
    environment: Pointer,
    logger: Option<Logger>,
) -> Pointer {
    unsafe { say(logger, environment, "it runs in step only") };
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn fmi3InstantiateScheduledExecution(
    _name: *const c_char,
    _token: *const c_char,
    _resources: *const c_char,
    _visible: bool,
    _logging: bool,
    environment: Pointer,
    logger: Option<Logger>,
    _clock: *const c_void,
    _lock: *const c_void,
    _unlock: *const c_void,
) -> Pointer {
    unsafe { say(logger, environment, "it runs in step only") };
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn fmi3FreeInstance(m: Pointer) {
    unsafe { free(m) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3SetDebugLogging(
    _m: Pointer,
    _on: bool,
    _count: usize,
    _categories: *const *const c_char,
) -> c_int {
    OK
}

#[no_mangle]
pub unsafe extern "C" fn fmi3EnterInitializationMode(
    m: Pointer,
    _has_tolerance: bool,
    _tolerance: f64,
    start: f64,
    _stops: bool,
    _stop: f64,
) -> c_int {
    unsafe { with(m, |own| own.begin_at(start)) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3ExitInitializationMode(m: Pointer) -> c_int {
    unsafe { with(m, |own| own.go()) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3Terminate(m: Pointer) -> c_int {
    unsafe { with(m, |_| true) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3Reset(m: Pointer) -> c_int {
    unsafe {
        with(m, |own| {
            own.reset();
            true
        })
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3DoStep(
    m: Pointer,
    t: f64,
    h: f64,
    _forward: bool,
    event: *mut bool,
    ended: *mut bool,
    early: *mut bool,
    last: *mut f64,
) -> c_int {
    unsafe {
        for flag in [event, ended, early] {
            if let Some(flag) = flag.as_mut() {
                *flag = false;
            }
        }
        let status = with(m, |own| own.step(t, h));
        if let (Some(own), Some(last)) = (model(m), last.as_mut()) {
            *last = own.time();
        }
        status
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3GetFloat64(
    m: Pointer,
    which: *const u32,
    n: usize,
    out: *mut f64,
    all: usize,
) -> c_int {
    match all >= n {
        true => unsafe { get(m, which, n, out) },
        false => ERROR,
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3SetFloat64(
    m: Pointer,
    which: *const u32,
    n: usize,
    values: *const f64,
    all: usize,
) -> c_int {
    match all >= n {
        true => unsafe { set(m, which, n, values) },
        false => ERROR,
    }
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
            _all: usize,
        ) -> c_int {
            told(n == 0)
        }

        #[no_mangle]
        pub unsafe extern "C" fn $set(
            _m: Pointer,
            _which: *const u32,
            n: usize,
            _values: *const $sort,
            _all: usize,
        ) -> c_int {
            told(n == 0)
        }
    )*};
}

none! {
    fmi3GetFloat32 fmi3SetFloat32 f32;
    fmi3GetInt8 fmi3SetInt8 i8;
    fmi3GetUInt8 fmi3SetUInt8 u8;
    fmi3GetInt16 fmi3SetInt16 i16;
    fmi3GetUInt16 fmi3SetUInt16 u16;
    fmi3GetInt32 fmi3SetInt32 i32;
    fmi3GetUInt32 fmi3SetUInt32 u32;
    fmi3GetInt64 fmi3SetInt64 i64;
    fmi3GetUInt64 fmi3SetUInt64 u64;
    fmi3GetBoolean fmi3SetBoolean bool;
    fmi3GetString fmi3SetString *const c_char;
}

/// Calls about something this model has not: sorts with sizes, clocks, events,
/// slopes. They stand here since a program may look for every name.
macro_rules! refused {
    ($($name:ident($($sort:ty),*);)*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $name(_m: Pointer $(, _: $sort)*) -> c_int {
            ERROR
        }
    )*};
}

refused! {
    fmi3GetBinary(*const u32, usize, *mut usize, *mut *const u8, usize);
    fmi3SetBinary(*const u32, usize, *const usize, *const *const u8, usize);
    fmi3GetClock(*const u32, usize, *mut bool);
    fmi3SetClock(*const u32, usize, *const bool);
    fmi3GetNumberOfVariableDependencies(u32, *mut usize);
    fmi3GetVariableDependencies(u32, *mut usize, *mut u32, *mut usize, *mut c_int, usize);
    fmi3GetDirectionalDerivative(
        *const u32, usize, *const u32, usize, *const f64, usize, *mut f64, usize
    );
    fmi3GetAdjointDerivative(
        *const u32, usize, *const u32, usize, *const f64, usize, *mut f64, usize
    );
    fmi3EnterConfigurationMode();
    fmi3ExitConfigurationMode();
    fmi3GetIntervalDecimal(*const u32, usize, *mut f64, *mut c_int);
    fmi3GetIntervalFraction(*const u32, usize, *mut u64, *mut u64, *mut c_int);
    fmi3GetShiftDecimal(*const u32, usize, *mut f64);
    fmi3GetShiftFraction(*const u32, usize, *mut u64, *mut u64);
    fmi3SetIntervalDecimal(*const u32, usize, *const f64);
    fmi3SetIntervalFraction(*const u32, usize, *const u64, *const u64);
    fmi3SetShiftDecimal(*const u32, usize, *const f64);
    fmi3SetShiftFraction(*const u32, usize, *const u64, *const u64);
    fmi3EvaluateDiscreteStates();
    fmi3UpdateDiscreteStates(*mut bool, *mut bool, *mut bool, *mut bool, *mut bool, *mut f64);
    fmi3EnterEventMode();
    fmi3EnterContinuousTimeMode();
    fmi3CompletedIntegratorStep(bool, *mut bool, *mut bool);
    fmi3SetTime(f64);
    fmi3SetContinuousStates(*const f64, usize);
    fmi3GetContinuousStateDerivatives(*mut f64, usize);
    fmi3GetEventIndicators(*mut f64, usize);
    fmi3GetContinuousStates(*mut f64, usize);
    fmi3GetNominalsOfContinuousStates(*mut f64, usize);
    fmi3GetNumberOfEventIndicators(*mut usize);
    fmi3GetNumberOfContinuousStates(*mut usize);
    fmi3ActivateModelPartition(u32, f64);
    fmi3EnterStepMode();
    fmi3GetOutputDerivatives(*const u32, usize, *const i32, *mut f64, usize);
}

#[no_mangle]
pub unsafe extern "C" fn fmi3GetFMUState(m: Pointer, state: *mut Pointer) -> c_int {
    unsafe { keep(m, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3SetFMUState(m: Pointer, state: Pointer) -> c_int {
    unsafe { back(m, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3FreeFMUState(_m: Pointer, state: *mut Pointer) -> c_int {
    unsafe { forget(state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3SerializedFMUStateSize(
    _m: Pointer,
    state: Pointer,
    size: *mut usize,
) -> c_int {
    unsafe { size_of_state(state, size) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3SerializeFMUState(
    _m: Pointer,
    state: Pointer,
    bytes: *mut u8,
    size: usize,
) -> c_int {
    unsafe { state_to_bytes(state, bytes, size) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3DeserializeFMUState(
    m: Pointer,
    bytes: *const u8,
    size: usize,
    state: *mut Pointer,
) -> c_int {
    unsafe { state_of_bytes(m, bytes, size, state) }
}
