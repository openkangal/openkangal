// SPDX-License-Identifier: AGPL-3.0-or-later
//! A browser reaches no other computer.

use kangal_simjob::Launch;

pub(crate) fn names() -> Vec<String> {
    Vec::new()
}

pub(crate) fn launch_on(_friend: &str, _label: &str, _memory: usize) -> Option<Launch> {
    None
}
