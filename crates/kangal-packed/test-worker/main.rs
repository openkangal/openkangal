// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program `tests/foreign.rs` starts: a worker that runs packages.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use kangal_simjob::{serve_if_asked, Registry};
    let jobs = Registry::new().with::<kangal_packed::worker::RunPackage>();
    serve_if_asked(&jobs).unwrap_or(std::process::ExitCode::FAILURE)
}

#[cfg(target_arch = "wasm32")]
fn main() {}
