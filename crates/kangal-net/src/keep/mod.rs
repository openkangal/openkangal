// SPDX-License-Identifier: AGPL-3.0-or-later
//! Keeps a sign-in in the store of the system for passwords (docs/design/
//! site.md, "The account"), under the name of the program and the address of
//! the site. Never anywhere else: where there is no store it lives until the
//! program ends.

#[cfg(target_arch = "wasm32")]
mod none;
#[cfg(not(target_arch = "wasm32"))]
mod thread;

// The store of each system: `look`, `keep` and `forget`.
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;
#[cfg(all(unix, not(target_os = "macos")))]
#[path = "secret_service.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

use kangal_core::site::Store;

/// The store of this system.
pub fn store() -> Box<dyn Store> {
    #[cfg(target_arch = "wasm32")]
    return Box::<none::Nowhere>::default();
    #[cfg(not(target_arch = "wasm32"))]
    return Box::<thread::Beside>::default();
}
