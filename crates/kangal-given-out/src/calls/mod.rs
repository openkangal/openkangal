// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! The functions of the standard, written from its text. Whoever calls them is
//! another program: every pointer is looked at before it is used, and
//! nothing here may panic.
#![allow(non_snake_case)]
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]

mod three;
mod two;

use crate::network::Running;
use std::ffi::{c_char, c_int, c_void, CStr};

type Pointer = *mut c_void;

const OK: c_int = 0;
const ERROR: c_int = 3;

fn told(is_good: bool) -> c_int {
    match is_good {
        true => OK,
        false => ERROR,
    }
}

unsafe fn model<'a>(m: Pointer) -> Option<&'a mut Running> {
    unsafe { m.cast::<Running>().as_mut() }
}

/// What `todo` says of the model; an error without one.
unsafe fn with(m: Pointer, todo: impl FnOnce(&mut Running) -> bool) -> c_int {
    told(unsafe { model(m) }.is_some_and(todo))
}

unsafe fn text<'a>(t: *const c_char) -> &'a str {
    match t.is_null() {
        true => "",
        false => unsafe { CStr::from_ptr(t) }.to_str().unwrap_or_default(),
    }
}

unsafe fn list<'a, T>(of: *const T, n: usize) -> Option<&'a [T]> {
    match (n, of.is_null()) {
        (0, _) => Some(&[]),
        (_, true) => None,
        _ => Some(unsafe { std::slice::from_raw_parts(of, n) }),
    }
}

unsafe fn free(m: Pointer) {
    if !m.is_null() {
        drop(unsafe { Box::from_raw(m.cast::<Running>()) });
    }
}

unsafe fn get(m: Pointer, which: *const u32, n: usize, out: *mut f64) -> c_int {
    unsafe {
        let Some(which) = list(which, n).filter(|w| w.is_empty() || !out.is_null()) else {
            return ERROR;
        };
        with(m, |own| {
            let mut all = which.iter().enumerate();
            all.all(|(i, w)| own.get(*w).map(|v| *out.add(i) = v).is_some())
        })
    }
}

unsafe fn set(m: Pointer, which: *const u32, n: usize, values: *const f64) -> c_int {
    unsafe {
        let (Some(which), Some(values)) = (list(which, n), list(values, n)) else {
            return ERROR;
        };
        with(m, |own| {
            which.iter().zip(values).all(|(w, v)| own.set(*w, *v))
        })
    }
}

// A kept state is a model of its own.

unsafe fn keep(m: Pointer, state: *mut Pointer) -> c_int {
    unsafe {
        let (Some(own), Some(state)) = (model(m), state.as_mut()) else {
            return ERROR;
        };
        match model(*state) {
            Some(kept) => kept.clone_from(own),
            None => *state = Box::into_raw(Box::new(own.clone())).cast(),
        }
    }
    OK
}

unsafe fn back(m: Pointer, state: Pointer) -> c_int {
    unsafe {
        let Some(kept) = model(state).map(|s| s.state()) else {
            return ERROR;
        };
        with(m, |own| own.back(&kept))
    }
}

unsafe fn forget(state: *mut Pointer) -> c_int {
    unsafe {
        if let Some(state) = state.as_mut() {
            free(*state);
            *state = std::ptr::null_mut();
        }
    }
    OK
}

const NUMBER: usize = size_of::<f64>();

unsafe fn size_of_state(state: Pointer, size: *mut usize) -> c_int {
    unsafe {
        let (Some(kept), Some(size)) = (model(state), size.as_mut()) else {
            return ERROR;
        };
        *size = NUMBER * kept.state().len();
    }
    OK
}

/// The numbers of the state, the lowest byte first.
unsafe fn state_to_bytes(state: Pointer, out: *mut u8, size: usize) -> c_int {
    unsafe {
        let Some(kept) = model(state) else {
            return ERROR;
        };
        let bytes: Vec<u8> = kept.state().iter().flat_map(|v| v.to_le_bytes()).collect();
        if out.is_null() || size < bytes.len() {
            return ERROR;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
    }
    OK
}

unsafe fn state_of_bytes(m: Pointer, bytes: *const u8, size: usize, state: *mut Pointer) -> c_int {
    unsafe {
        let (Some(own), Some(bytes)) = (model(m), list(bytes, size)) else {
            return ERROR;
        };
        let number = |b: &[u8]| b.try_into().map(f64::from_le_bytes).ok();
        let all: Option<Vec<f64>> = bytes.chunks(NUMBER).map(number).collect();
        let mut kept = own.clone();
        if !all.is_some_and(|v| kept.back(&v)) {
            return ERROR;
        }
        keep(std::ptr::from_mut(&mut kept).cast(), state)
    }
}
