// SPDX-License-Identifier: AGPL-3.0-or-later
//! `openkangal-mcp`: what `openkangal --mcp` does, built without the window, for
//! development and tests ([`kangal_mcp::headless`]). It is in no package.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    kangal_mcp::headless::start()
}

/// There is no stdio on the web: the binary does nothing there. (Web hosts use
/// the library's `Handler` directly.)
#[cfg(target_arch = "wasm32")]
fn main() {}
