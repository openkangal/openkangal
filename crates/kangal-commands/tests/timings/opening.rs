// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long opening a part takes and where the time goes, for the files named
//! in `KANGAL_OPEN_FILES` (separated by `;`).

use kangal_core::kept_geometry::{KeptGeometry, MemoryStore};
use kangal_core::session::Session;
use std::time::Instant;

fn report(s: &Session, ms: f64) {
    let t = &s.cx.build.timings;
    let watch = Instant::now();
    let shapes = &s.cx.build.shapes;
    let valid = shapes
        .iter()
        .all(|x| kangal_kernel::check_body(&x.solid).is_ok());
    let check = watch.elapsed().as_secs_f64() * 1000.0;
    println!("  checked in {check:.0} ms: {valid}");
    println!("  opened in {ms:.0} ms, {} features ran", s.update_runs());
    for (stage, ms) in &t.stages {
        println!("    {stage}: {ms:.0} ms");
    }
    let mut slow: Vec<_> = t.features.iter().filter(|f| f.ms >= 50.0).collect();
    slow.sort_by(|a, b| b.ms.total_cmp(&a.ms));
    for f in slow.iter().take(12) {
        let name = s.cx.doc.feature(f.feature).map_or("?", |x| x.name.as_str());
        println!("    {name}: {:.0} ms", f.ms);
    }
}

/// Opens the file twice: computed, then from what the first time kept.
#[test]
#[ignore = "reads the files KANGAL_OPEN_FILES names"]
fn opening_the_named_files() {
    let files = std::env::var("KANGAL_OPEN_FILES").unwrap_or_default();
    for file in files.split(';').filter(|f| !f.is_empty()) {
        let text = std::fs::read_to_string(file).expect(file);
        println!("{file}: {} bytes", text.len());
        let memory = MemoryStore::default();
        for _ in 0..2 {
            let kept = KeptGeometry::new(memory.clone());
            let mut s = Session::new();
            s.set_kept_geometry(Some(kept.clone()));
            let watch = Instant::now();
            assert!(s.opened(&text, Some(file.to_owned())));
            report(&s, watch.elapsed().as_secs_f64() * 1000.0);
            let watch = Instant::now();
            kept.finish();
            let size: usize = memory.held().values().map(|(_, b)| b.len()).sum();
            let ms = watch.elapsed().as_secs_f64() * 1000.0;
            println!("    kept {size} bytes, written in {ms:.0} ms");
            for shape in &s.cx.build.shapes {
                println!(
                    "    {} faces, {} edges, {} triangles",
                    shape.solid.faces.len(),
                    shape.solid.edges.len(),
                    shape.mesh.tris.len()
                );
            }
        }
    }
}
