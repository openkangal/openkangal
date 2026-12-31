// SPDX-License-Identifier: AGPL-3.0-or-later
// For the build scripts of the programs, which take this file in with
// `include!`: a hash of all sources a program is built from, as
// `KANGAL_SOURCE_HASH`. It only tells two builds apart and guards nothing, so
// 128 bits of FNV-1a do. The ends of lines do not count: git may change them.

fn source_hash() {
    fn walk(folder: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() {
                if name != "target" && name != "tests" {
                    walk(&path, out);
                }
            } else {
                out.push(path);
            }
        }
    }
    let own = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let crates = own.join("..");
    let lock = own.join("..").join("..").join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", crates.display());
    println!("cargo:rerun-if-changed={}", lock.display());
    let mut all = Vec::new();
    walk(&crates, &mut all);
    // By their names below the folder, alike on every system.
    let named = |p: std::path::PathBuf| {
        let name = p.strip_prefix(&crates).unwrap_or(&p).to_string_lossy();
        (name.replace('\\', "/"), p)
    };
    let mut all: Vec<_> = all.into_iter().map(named).collect();
    all.sort();
    all.push(("Cargo.lock".into(), lock));
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    let mut take = |bytes: &[u8]| {
        for b in bytes.iter().filter(|b| **b != b'\r') {
            hash ^= u128::from(*b);
            hash = hash.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    };
    for (name, path) in all {
        take(name.as_bytes());
        take(&[0]);
        take(&std::fs::read(path).unwrap_or_default());
        take(&[0]);
    }
    println!("cargo:rustc-env=KANGAL_SOURCE_HASH={hash:032x}");
}
