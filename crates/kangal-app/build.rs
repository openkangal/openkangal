// SPDX-License-Identifier: AGPL-3.0-or-later
//! Windows only: links the icon resource (`assets/logo/openkangal.res`, made by
//! `assets/logo/make.py`) into `openkangal.exe`, so Explorer and the taskbar
//! show the logo. The MSVC linker takes a `.res` file as it is, so no resource
//! compiler (`rc.exe`) and no build dependency is needed. Other targets,
//! including wasm, do nothing.
//!
//! Every target: the commit the program is built from, for bug reports
//! (`KANGAL_GIT_HASH`, docs/design/diagnostics.md). A release build may
//! set the variable itself; without git it is `unknown`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// `git <args>` in the crate's folder, its output trimmed (`None` without git).
fn git(args: &[&str]) -> Option<String> {
    let dir = std::env::var("CARGO_MANIFEST_DIR").ok()?;
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Sets `KANGAL_GIT_HASH` and asks to run again when HEAD moves (only
/// files that exist: a missing one would rebuild every time).
fn git_hash() {
    println!("cargo:rerun-if-env-changed=KANGAL_GIT_HASH");
    let hash = std::env::var("KANGAL_GIT_HASH")
        .ok()
        .filter(|h| !h.is_empty())
        .or_else(|| git(&["rev-parse", "--short=12", "HEAD"]))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=KANGAL_GIT_HASH={hash}");
    let mut watch: Vec<PathBuf> = Vec::new();
    if let Some(dir) = git(&["rev-parse", "--git-dir"]) {
        watch.push(Path::new(&dir).join("HEAD"));
    }
    if let Some(common) = git(&["rev-parse", "--git-common-dir"]) {
        let common = PathBuf::from(common);
        if let Some(head) = git(&["symbolic-ref", "-q", "HEAD"]) {
            watch.push(common.join(head));
        }
        watch.push(common.join("packed-refs"));
    }
    let base = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    for path in watch {
        let path = if path.is_absolute() {
            path
        } else {
            base.join(path)
        };
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

// `source_hash`: what tells two builds apart that compute for each other
// (docs/design/other-computers.md).
include!("../kangal-remote/source_hash.rs");

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    git_hash();
    source_hash();
    println!("cargo:rerun-if-changed=../../assets/logo/openkangal.res");
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    let res = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("../../assets/logo/openkangal.res");
    if windows_msvc && res.exists() {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
    // The window must live on the main thread, whose stack on Windows is 1 MB
    // unless the program asks for more: as much as the other threads have.
    if windows_msvc {
        println!("cargo:rustc-link-arg-bins=/STACK:67108864");
    }
}
