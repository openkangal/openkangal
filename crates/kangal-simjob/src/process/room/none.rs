// SPDX-License-Identifier: AGPL-3.0-or-later
//! A system on which we know no closed room.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;

use super::Room;
use crate::process::started::Started;

fn none() -> String {
    "this system has no closed room for work of others".into()
}

pub fn is_offered() -> Result<(), String> {
    Err(none())
}

pub struct Walls;

impl Walls {
    pub fn make(_: &Room, _: &Path) -> io::Result<Walls> {
        Err(io::Error::other(none()))
    }

    pub fn start(&self, _: &OsStr, _: &[OsString], _: &Path) -> io::Result<Started> {
        Err(io::Error::other(none()))
    }
}

/// Nothing of a room outlives its worker here.
pub fn clean(_: &Path) {}

pub fn enter(_: &Room, _: &Path) -> Result<(), String> {
    Err(none())
}

pub fn memory_of(_: u32) -> Option<u64> {
    None
}
