// SPDX-License-Identifier: AGPL-3.0-or-later
//! The closed room of macOS: the worker closes it around itself before it
//! reads its job (Seatbelt, `sandbox_init`; no rights of an administrator).
//! The system has no limit on the memory of a process that holds, so the
//! program looks at it from outside and ends a worker that takes too much.

use std::ffi::{c_char, c_int, CString, OsStr, OsString};
use std::io;
use std::path::Path;

use super::{surroundings, Room};
use crate::process::started::Started;

extern "C" {
    /// In the library every program has; marked as old for years, and still
    /// what programs that close themselves in use.
    fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
}

pub fn is_offered() -> Result<(), String> {
    Ok(())
}

/// The room is closed from inside.
pub struct Walls;

impl Walls {
    pub fn make(_: &Room, _: &Path) -> io::Result<Walls> {
        Ok(Walls)
    }

    pub fn start(&self, program: &OsStr, args: &[OsString], folder: &Path) -> io::Result<Started> {
        let mut command = std::process::Command::new(program);
        command.args(args).env_clear().envs(surroundings(folder));
        Started::by(command)
    }
}

/// Everything is forbidden but what is named: its folder, the libraries of
/// the system, itself.
fn profile(folder: &str) -> String {
    format!(
        "(version 1)\n(deny default)\n\
         (allow file-read* file-write* (subpath \"{folder}\"))\n\
         (allow file-read* (subpath \"/usr/lib\") (subpath \"/System/Library\") \
         (literal \"/dev/urandom\") (literal \"/dev/null\"))\n\
         (allow file-read-metadata (literal \"/\") (literal \"/var\") (literal \"/tmp\"))\n\
         (allow sysctl-read)\n\
         (allow process-info* (target self))\n\
         (allow signal (target self))\n"
    )
}

/// Nothing of a room outlives its worker here.
pub fn clean(_: &Path) {}

pub fn enter(room: &Room, folder: &Path) -> Result<(), String> {
    let refused = |what: &str| format!("{what}: {}", io::Error::last_os_error());
    let own = folder.canonicalize().map_err(|e| e.to_string())?;
    // It stands between quotes there.
    let own = own.to_str().filter(|p| !p.contains(['"', '\\']));
    let own = own.ok_or("the path of its folder has signs a room cannot take")?;
    let time = libc::rlimit {
        rlim_cur: room.processor(),
        rlim_max: room.processor(),
    };
    let none = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: both are given a whole structure that is only read.
    let limited = unsafe {
        libc::setrlimit(libc::RLIMIT_CPU, &time) == 0
            && libc::setrlimit(libc::RLIMIT_CORE, &none) == 0
    };
    if !limited {
        return Err(refused("no limit on its time"));
    }
    let text = CString::new(profile(own)).map_err(|e| e.to_string())?;
    let mut error = std::ptr::null_mut();
    // SAFETY: a text that ends with 0, no flags, and a place for a message,
    // which is left to the process that ends now.
    match unsafe { sandbox_init(text.as_ptr(), 0, &mut error) } {
        0 => Ok(()),
        _ => Err("the system closed no room".into()),
    }
}

/// Bytes the process `pid` has of the memory.
pub fn memory_of(pid: u32) -> Option<u64> {
    let pid = c_int::try_from(pid).ok()?;
    // SAFETY: plain numbers; all zero is one of its values.
    let mut own: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    let to = std::ptr::from_mut(&mut own).cast::<libc::rusage_info_t>();
    // SAFETY: `own` is the structure this kind of question fills.
    let asked = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, to) };
    (asked == 0).then_some(own.ri_phys_footprint)
}
