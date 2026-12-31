// SPDX-License-Identifier: AGPL-3.0-or-later
//! `KANGAL_KERNEL_FINGERPRINT`: a digest of the sources that take part in
//! computing geometry (docs/design/kept-geometry.md, "Which kernel"). Kept
//! results name it, so a program whose geometry may come out otherwise does
//! not use them. What counts: fingerprint.rs.

mod fingerprint;

use std::path::PathBuf;

fn main() {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let sources = fingerprint::Sources::of(here.parent().unwrap_or(&here));
    // A digest without one of them would take old geometry for new.
    assert!(
        sources.missing.is_empty(),
        "dependencies neither in crates/ nor in Cargo.lock: {:?}",
        sources.missing
    );
    for name in ["build.rs", "fingerprint.rs"] {
        println!("cargo:rerun-if-changed={name}");
    }
    for path in &sources.watched {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    println!(
        "cargo:rustc-env=KANGAL_KERNEL_FINGERPRINT={}",
        sources.digest()
    );
}
