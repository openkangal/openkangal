// SPDX-License-Identifier: AGPL-3.0-or-later
//! A library of models as others make them, for `tests/foreign.rs`: both
//! versions of the calls over a few known models, chosen by the token. Written
//! from the text of the standard, apart from the side that calls them.
//!
//! * `decay`: `x' = -k x`, by Euler with 0.1 s.
//! * `ball`: falls and jumps, by Euler with 1 ms; at rest below 0.1 m/s.
//! * `stair`: counts up each second and wants the end at 10.
//! * `deaf` never comes back from a step, `crash` ends its process.
#![allow(non_snake_case)]
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]

use std::ffi::{c_char, c_int, c_void, CStr};

type Texts = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *const c_char, *const c_char);

#[repr(C)]
pub struct Callbacks {
    logger: Texts,
    allocate: unsafe extern "C" fn(usize, usize) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    step_finished: *const c_void,
    environment: *mut c_void,
}

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Decay,
    Ball,
    Stair,
    Deaf,
    Crash,
}

/// Value 0 and 1 are the states, 2 and 3 parameters, 4 a whole number.
#[derive(Clone, Copy)]
pub struct Model {
    sort: Sort,
    x: [f64; 4],
    count: i32,
    time: f64,
    rests: bool,
    before: f64,
    ready: bool,
}

impl Model {
    fn new(token: &str) -> Option<Model> {
        let (sort, x) = match token {
            "decay" => (Sort::Decay, [1.0, 0.0, 1.0, 0.0]),
            "ball" => (Sort::Ball, [1.0, 0.0, -9.81, 0.7]),
            "stair" => (Sort::Stair, [0.0; 4]),
            "deaf" => (Sort::Deaf, [0.0; 4]),
            "crash" => (Sort::Crash, [0.0; 4]),
            _ => return None,
        };
        Some(Model {
            sort,
            x,
            count: 1,
            time: 0.0,
            rests: false,
            before: 1.0,
            ready: false,
        })
    }

    /// Whether it wants the end.
    fn go(&mut self, t: f64, h: f64) -> bool {
        let steps = |inner: f64| (h / inner).round() as usize;
        match self.sort {
            Sort::Decay => {
                for _ in 0..steps(0.1) {
                    self.x[0] -= 0.1 * self.x[2] * self.x[0];
                }
            }
            Sort::Ball => (0..steps(1e-3)).for_each(|_| self.fall(1e-3)),
            Sort::Stair => {
                self.count = 1 + (t + h + 1e-9).floor() as i32;
            }
            Sort::Deaf => std::thread::sleep(std::time::Duration::from_secs(3600)),
            Sort::Crash => std::process::abort(),
        }
        self.time = t + h;
        self.sort == Sort::Stair && self.count >= 10
    }

    fn fall(&mut self, h: f64) {
        if self.rests {
            return;
        }
        let v = self.x[1];
        self.x[0] += h * v;
        self.x[1] += h * self.x[2];
        // The change of a sign is what is seen of a hit.
        if (self.x[0] <= 0.0) != (self.before <= 0.0) && self.x[0] <= 0.0 && self.x[1] < 0.0 {
            self.x[0] = f64::MIN_POSITIVE;
            self.x[1] *= -self.x[3];
            if self.x[1] < 0.1 {
                self.x[1] = 0.0;
                self.rests = true;
            }
        }
        self.before = self.x[0];
    }
}

unsafe fn model<'a>(m: *mut c_void) -> &'a mut Model {
    unsafe { &mut *m.cast::<Model>() }
}

unsafe fn text<'a>(t: *const c_char) -> &'a str {
    unsafe { CStr::from_ptr(t) }.to_str().unwrap_or_default()
}

unsafe fn made(token: *const c_char) -> *mut c_void {
    match Model::new(unsafe { text(token) }) {
        Some(own) => Box::into_raw(Box::new(own)).cast(),
        None => std::ptr::null_mut(),
    }
}

unsafe fn read(m: *mut c_void, which: *const u32, n: usize, out: *mut f64) -> c_int {
    let own = unsafe { model(m) };
    for i in 0..n {
        unsafe {
            match own.x.get(*which.add(i) as usize) {
                Some(v) => *out.add(i) = *v,
                None => return 3,
            }
        }
    }
    0
}

unsafe fn write(m: *mut c_void, which: *const u32, n: usize, values: *const f64) -> c_int {
    let own = unsafe { model(m) };
    for i in 0..n {
        unsafe {
            match own.x.get_mut(*which.add(i) as usize) {
                Some(v) => *v = *values.add(i),
                None => return 3,
            }
        }
    }
    0
}

unsafe fn keep(m: *mut c_void, state: *mut *mut c_void) -> c_int {
    unsafe {
        let own = *model(m);
        match (*state).is_null() {
            true => *state = Box::into_raw(Box::new(own)).cast(),
            false => *(*state).cast::<Model>() = own,
        }
    }
    0
}

unsafe fn back(m: *mut c_void, state: *mut c_void) -> c_int {
    unsafe { *model(m) = *state.cast::<Model>() };
    0
}

unsafe fn forget(state: *mut *mut c_void) -> c_int {
    unsafe {
        drop(Box::from_raw((*state).cast::<Model>()));
        *state = std::ptr::null_mut();
    }
    0
}

/// A step is refused before the initialization is over, or at another time.
unsafe fn begins_wrong(m: *mut c_void, t: f64) -> bool {
    let own = unsafe { model(m) };
    !own.ready || (t - own.time).abs() > 1e-9
}

// Version 2.0.

#[no_mangle]
pub unsafe extern "C" fn fmi2Instantiate(
    name: *const c_char,
    kind: c_int,
    token: *const c_char,
    resources: *const c_char,
    callbacks: *const Callbacks,
    _visible: c_int,
    _logging: c_int,
) -> *mut c_void {
    unsafe {
        let own = &*callbacks;
        let word = (own.allocate)(1, 8).cast::<c_char>();
        *word = b'x' as c_char;
        // What is not written is 0: a text of one letter.
        (own.logger)(own.environment, name, 1, c"category".as_ptr(), word);
        (own.free)(word.cast());
        if kind != 1 || !text(resources).starts_with("file:///") {
            return std::ptr::null_mut();
        }
        made(token)
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetupExperiment(
    m: *mut c_void,
    _has: c_int,
    _tolerance: f64,
    start: f64,
    _stops: c_int,
    _stop: f64,
) -> c_int {
    unsafe { model(m) }.time = start;
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi2EnterInitializationMode(_m: *mut c_void) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi2ExitInitializationMode(m: *mut c_void) -> c_int {
    unsafe { model(m) }.ready = true;
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi2Terminate(_m: *mut c_void) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi2FreeInstance(m: *mut c_void) {
    drop(unsafe { Box::from_raw(m.cast::<Model>()) });
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetReal(
    m: *mut c_void,
    which: *const u32,
    n: usize,
    out: *mut f64,
) -> c_int {
    unsafe { read(m, which, n, out) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetReal(
    m: *mut c_void,
    which: *const u32,
    n: usize,
    values: *const f64,
) -> c_int {
    unsafe { write(m, which, n, values) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetInteger(
    m: *mut c_void,
    _which: *const u32,
    _n: usize,
    out: *mut c_int,
) -> c_int {
    unsafe { *out = model(m).count };
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetInteger(
    _m: *mut c_void,
    _which: *const u32,
    _n: usize,
    _values: *const c_int,
) -> c_int {
    3
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetBoolean(
    m: *mut c_void,
    _which: *const u32,
    _n: usize,
    out: *mut c_int,
) -> c_int {
    unsafe { *out = c_int::from(model(m).rests) };
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetBoolean(
    _m: *mut c_void,
    _which: *const u32,
    _n: usize,
    _values: *const c_int,
) -> c_int {
    3
}

#[no_mangle]
pub unsafe extern "C" fn fmi2DoStep(m: *mut c_void, t: f64, h: f64, _forward: c_int) -> c_int {
    unsafe {
        match begins_wrong(m, t) {
            true => 3,
            // It wants the end: the step is not taken to its end.
            false => 2 * c_int::from(model(m).go(t, h)),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetBooleanStatus(
    m: *mut c_void,
    kind: c_int,
    out: *mut c_int,
) -> c_int {
    unsafe { *out = c_int::from(kind == 3 && model(m).count >= 10) };
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi2GetFMUstate(m: *mut c_void, state: *mut *mut c_void) -> c_int {
    unsafe { keep(m, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2SetFMUstate(m: *mut c_void, state: *mut c_void) -> c_int {
    unsafe { back(m, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi2FreeFMUstate(_m: *mut c_void, state: *mut *mut c_void) -> c_int {
    unsafe { forget(state) }
}

// Version 3.0.

#[no_mangle]
pub unsafe extern "C" fn fmi3InstantiateCoSimulation(
    _name: *const c_char,
    token: *const c_char,
    resources: *const c_char,
    _visible: bool,
    _logging: bool,
    events: bool,
    early: bool,
    _between: *const u32,
    _count: usize,
    _environment: *mut c_void,
    _logger: *const c_void,
    _update: *const c_void,
) -> *mut c_void {
    unsafe {
        let is_folder = |t: &str| t.ends_with(std::path::MAIN_SEPARATOR);
        if events || early || (!resources.is_null() && !is_folder(text(resources))) {
            return std::ptr::null_mut();
        }
        made(token)
    }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3EnterInitializationMode(
    m: *mut c_void,
    _has: bool,
    _tolerance: f64,
    start: f64,
    _stops: bool,
    _stop: f64,
) -> c_int {
    unsafe { model(m) }.time = start;
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi3ExitInitializationMode(m: *mut c_void) -> c_int {
    unsafe { model(m) }.ready = true;
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi3Terminate(_m: *mut c_void) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi3FreeInstance(m: *mut c_void) {
    drop(unsafe { Box::from_raw(m.cast::<Model>()) });
}

#[no_mangle]
pub unsafe extern "C" fn fmi3DoStep(
    m: *mut c_void,
    t: f64,
    h: f64,
    _forward: bool,
    event: *mut bool,
    ended: *mut bool,
    early: *mut bool,
    last: *mut f64,
) -> c_int {
    unsafe {
        if begins_wrong(m, t) {
            return 3;
        }
        *event = false;
        *early = false;
        *ended = model(m).go(t, h);
        *last = t + h;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn fmi3GetFMUState(m: *mut c_void, state: *mut *mut c_void) -> c_int {
    unsafe { keep(m, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3SetFMUState(m: *mut c_void, state: *mut c_void) -> c_int {
    unsafe { back(m, state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3FreeFMUState(_m: *mut c_void, state: *mut *mut c_void) -> c_int {
    unsafe { forget(state) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3GetFloat64(
    m: *mut c_void,
    which: *const u32,
    n: usize,
    out: *mut f64,
    _all: usize,
) -> c_int {
    unsafe { read(m, which, n, out) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3SetFloat64(
    m: *mut c_void,
    which: *const u32,
    n: usize,
    values: *const f64,
    _all: usize,
) -> c_int {
    unsafe { write(m, which, n, values) }
}

#[no_mangle]
pub unsafe extern "C" fn fmi3GetInt32(
    m: *mut c_void,
    _which: *const u32,
    _n: usize,
    out: *mut i32,
    _all: usize,
) -> c_int {
    unsafe { *out = model(m).count };
    0
}

/// A sort these models have no value of: the functions are there all the
/// same, as 3.0 asks for.
macro_rules! none {
    ($($get:ident $set:ident $sort:ty;)*) => {$(
        #[no_mangle]
        pub unsafe extern "C" fn $get(
            _m: *mut c_void,
            _which: *const u32,
            _n: usize,
            _out: *mut $sort,
            _all: usize,
        ) -> c_int {
            3
        }

        #[no_mangle]
        pub unsafe extern "C" fn $set(
            _m: *mut c_void,
            _which: *const u32,
            _n: usize,
            _values: *const $sort,
            _all: usize,
        ) -> c_int {
            3
        }
    )*};
}

none! {
    fmi3GetFloat32 fmi3SetFloat32 f32;
    fmi3GetInt8 fmi3SetInt8 i8;
    fmi3GetUInt8 fmi3SetUInt8 u8;
    fmi3GetInt16 fmi3SetInt16 i16;
    fmi3GetUInt16 fmi3SetUInt16 u16;
    fmi3GetUInt32 fmi3SetUInt32 u32;
    fmi3GetInt64 fmi3SetInt64 i64;
    fmi3GetUInt64 fmi3SetUInt64 u64;
    fmi3GetBoolean fmi3SetBoolean bool;
}

#[no_mangle]
pub unsafe extern "C" fn fmi3SetInt32(
    _m: *mut c_void,
    _which: *const u32,
    _n: usize,
    _values: *const i32,
    _all: usize,
) -> c_int {
    3
}
