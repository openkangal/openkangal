// SPDX-License-Identifier: AGPL-3.0-or-later
//! What building the registry of the commands costs at the start of the
//! program (docs/design/registry.md).

use kangal_core::registry::Registrar;
use std::time::Instant;

#[test]
#[ignore = "timing: run in an optimized build"]
fn building_the_registry() {
    let start = Instant::now();
    let n = 20;
    for _ in 0..n {
        std::hint::black_box(Registrar::build(crate::modules::BUILTIN));
    }
    println!("one build: {:?}", start.elapsed() / n);
}
