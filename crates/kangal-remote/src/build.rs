// SPDX-License-Identifier: AGPL-3.0-or-later
//! What two programs must share to understand each other's jobs: the version
//! and the source they were built from. The encoding of a job may differ
//! between two builds of one version.

use std::sync::OnceLock;

static SOURCE: OnceLock<String> = OnceLock::new();

/// The program says the hash of its source, which its build script made
/// (`source_hash.rs`).
pub fn says_source(hash: &str) {
    let _ = SOURCE.set(format!("source {hash}"));
}

/// The source of this program. One that never said it goes by the hash of
/// its own file, which only the same file has.
pub fn source() -> &'static str {
    SOURCE.get_or_init(|| {
        let own = std::env::current_exe().and_then(std::fs::read);
        match own {
            Ok(bytes) => {
                let short = &crate::hash(&bytes)[..16];
                format!("file {}", crate::friends::in_hex(short))
            }
            Err(_) => "unknown".into(),
        }
    })
}

/// The kind of processor with what counts for the last digits: the solvers
/// choose their instructions by it.
pub fn processor() -> String {
    let kind = std::env::consts::ARCH;
    let system = std::env::consts::OS;
    #[cfg(target_arch = "x86_64")]
    let has = match () {
        () if std::arch::is_x86_feature_detected!("avx512f") => " avx512",
        () if std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("fma") =>
        {
            " avx2"
        }
        () => "",
    };
    #[cfg(not(target_arch = "x86_64"))]
    let has = "";
    format!("{system} {kind}{has}")
}
