// SPDX-License-Identifier: AGPL-3.0-or-later
//! Helpers the tests of several workbenches share. Each test program
//! (`tests/<area>/main.rs`) takes this module in and uses a part of it.
#![allow(dead_code)]

pub(crate) mod builds;
pub(crate) mod handles;
pub(crate) mod plates;
pub(crate) mod products;
pub(crate) mod studies;
pub(crate) mod summary;
