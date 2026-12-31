// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts as users draw them must mesh with the settings the Mesh dialog
//! proposes, at a coarse, the usual and a fine size: free-form, thin-walled,
//! with blades, fillets and many holes (docs/design/mesher-robustness.md, "Real
//! parts").

#[path = "common/threaded_cap.rs"]
mod threaded_cap;

use kangal_analysis::{MeshSpec, Meshed, Stage, Watch};
use kangal_core::build::build;
use kangal_core::doc::Document;
use kangal_kernel::brep::{BodyKind, Solid};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// What the size proposed is multiplied by.
const SIZES: [f64; 3] = [2.0, 1.0, 0.6];

fn stored(folder: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kangal-core/tests")
        .join(folder)
}

/// The largest solid of the part in `file`.
fn solid_of(file: &Path) -> Option<Solid> {
    let text = std::fs::read_to_string(file).unwrap();
    let doc = Document::read(&text).unwrap_or_else(|_| panic!("{file:?} is read"));
    let built = build(&doc);
    let solids = built.shapes.iter().filter(|s| !s.is_mesh());
    solids
        .map(|s| &s.solid)
        .filter(|s| s.kind() == Some(BodyKind::Solid))
        .max_by(|a, b| volume(a).total_cmp(&volume(b)))
        .cloned()
}

fn volume(s: &Solid) -> f64 {
    let of = kangal_kernel::measure::solid_properties(s);
    of.map_or(0.0, |p| p.volume)
}

/// Meshes `solid` at `factor` of the size proposed; says why it cannot, or
/// what is wrong with the mesh.
fn try_mesh(solid: &Solid, factor: f64) -> Result<(Meshed, f64), String> {
    let usual = MeshSpec::of(solid).size;
    let spec = MeshSpec::of_size(usual * factor);
    let mut watch = Watch {
        stage: &mut |_: Stage| true,
        stopped: || false,
    };
    let clock = Instant::now();
    let made = kangal_analysis::mesh(solid, &spec, &mut watch);
    let seconds = clock.elapsed().as_secs_f64();
    let meshed = made.map_err(|e| e.to_string())?;
    // The chords of a coarse mesh cut a little off a round part.
    let off = (meshed.volume() / volume(solid) - 1.0).abs();
    if off > 0.03 {
        return Err(format!("the volume is off by {off:.3}"));
    }
    Ok((meshed, seconds))
}

/// One line of the table of a part at one size.
fn line(name: &str, factor: f64, made: &Result<(Meshed, f64), String>) -> String {
    match made {
        Ok((m, seconds)) => {
            let s = m.stats();
            let stages = s.seconds.map(|v| format!("{v:.1}")).join(" ");
            let notes = s.notes.join("; ");
            format!(
                "on {name} x{factor}: {} elements, {:.1}..{:.1} deg, jac {:.2}, {seconds:.1} s ({stages}) {notes}",
                m.elements(),
                s.min_dihedral,
                s.max_dihedral,
                s.min_jacobian_ratio,
            )
        }
        Err(why) => format!("on {name} x{factor}: REFUSED {why}"),
    }
}

/// Meshes the parts of `folder` whose name holds `filter`; the refusals.
fn survey(folder: &str, filter: &str, sizes: &[f64]) -> Vec<String> {
    let files = std::fs::read_dir(stored(folder)).unwrap();
    let mut files: Vec<PathBuf> = files.map(|f| f.unwrap().path()).collect();
    files.retain(|f| f.extension().is_some_and(|e| e == "kpart"));
    files.retain(|f| f.to_string_lossy().contains(filter));
    files.sort();
    let mut refused = Vec::new();
    for file in &files {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let Some(solid) = solid_of(file) else {
            println!("on {name}: no solid");
            continue;
        };
        refused.extend(at_sizes(&name, &solid, sizes));
    }
    refused
}

/// Meshes `solid` at every size; the refusals.
fn at_sizes(name: &str, solid: &Solid, sizes: &[f64]) -> Vec<String> {
    let mut refused = Vec::new();
    for &factor in sizes {
        let made = try_mesh(solid, factor);
        let text = line(name, factor, &made);
        println!("{text}");
        if made.is_err() {
            refused.push(text);
        }
    }
    refused
}

#[test]
fn a_cap_with_a_thread_in_its_bore_is_meshed() {
    let refused = at_sizes("threaded cap", &threaded_cap::threaded_cap(), &[2.0, 1.0]);
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}

/// A housing with many holes and fillets, and a wheel with blades.
#[test]
fn drawn_parts_mesh_at_the_size_proposed() {
    for part in ["gearbox_housing", "impeller"] {
        let refused = survey("fixtures", part, &[1.0]);
        assert!(refused.is_empty(), "{}", refused.join("\n"));
    }
}

#[test]
#[ignore = "long: every fixture and sample part at three sizes; PART=<name> and SIZE=<factor> take some"]
fn table_of_all_parts() {
    let filter = std::env::var("PART").unwrap_or_default();
    let only: Option<f64> = std::env::var("SIZE").ok().and_then(|v| v.parse().ok());
    let sizes = only.map_or(SIZES.to_vec(), |s| vec![s]);
    let mut refused = survey("fixtures", &filter, &sizes);
    refused.extend(survey("samples", &filter, &[1.0]));
    assert!(refused.is_empty(), "{}", refused.join("\n"));
}
