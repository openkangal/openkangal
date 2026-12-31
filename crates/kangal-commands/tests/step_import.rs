// SPDX-License-Identifier: AGPL-3.0-or-later
//! STEP import against reference values (docs/design/import.md): the files
//! in `tests/step/` were exported by another CAD program from parts and a
//! product built there (cases `q10_step_*` and the product); what that
//! program measured on them (volume, area, centre of gravity; the instance
//! positions) is the reference.

use glam::{DMat3, DVec3};
use kangal_core::import::step;
use kangal_core::kernel::check::check_solid;
use kangal_core::kernel::measure::solid_properties;
use serde_json::Value;
use std::path::{Path, PathBuf};

kangal_commands::install_for_tests!();

/// The reference measures are of an exact solid; ours too: they agree closely.
const REL: f64 = 1e-6;
const COG: f64 = 1e-4;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../kangal-core/tests/step")
}

fn json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn vec3(v: &Value) -> DVec3 {
    DVec3::new(num(&v[0]), num(&v[1]), num(&v[2]))
}

fn near(what: &str, got: f64, want: f64) {
    near_within(what, got, want, REL);
}

fn near_within(what: &str, got: f64, want: f64, rel: f64) {
    assert!(
        (got - want).abs() <= rel * want.abs().max(1.0),
        "{what}: {got} against the reference {want}"
    );
}

/// The one solid of a part file, checked, and its measures against
/// `volume`, `area` and `cog`.
fn agrees(file: &str, volume: f64, area: f64, cog: DVec3) {
    agrees_within(file, volume, area, cog, REL, COG);
}

fn agrees_within(file: &str, volume: f64, area: f64, cog: DVec3, rel: f64, at: f64) {
    let bytes = std::fs::read(dir().join(file)).unwrap();
    let model = step::read(&bytes, file).unwrap_or_else(|e| panic!("{file}: {e:?}"));
    assert!(model.instances.is_empty(), "{file} is a part");
    assert_eq!(model.parts.len(), 1, "{file}");
    let solid = &model.parts[0].solid;
    if let Err(defects) = check_solid(solid) {
        panic!("{file}: {defects:?}");
    }
    let p = solid_properties(solid).expect("a solid");
    near_within(&format!("{file} volume"), p.volume, volume, rel);
    near_within(&format!("{file} area"), p.area, area, rel);
    assert!(
        (p.centroid - cog).length() < at * volume.cbrt(),
        "{file} centre of gravity: {:?} against the reference {cog:?}",
        p.centroid
    );
}

#[test]
fn reference_parts_import_with_reference_measures() {
    let refs = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference_values/reference");
    for (file, case) in [
        ("block_hole.stp", "q10_step_block_hole.json"),
        ("revolved.stp", "q10_step_revolved.json"),
    ] {
        let r = json(&refs.join(case));
        agrees(file, num(&r["volume"]), num(&r["area"]), vec3(&r["cog"]));
    }
}

/// Free-form parts: B-spline faces, simple and rational, in complex instances,
/// bounded by B-spline edges. Their measures are integrated numerically on
/// both sides: they agree to 1e-4.
#[test]
fn reference_free_form_parts_import_with_reference_measures() {
    let refs = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference_values/reference");
    for (file, case) in [
        ("loft.stp", "q10b_step_loft.json"),
        ("variable_fillet.stp", "q10b_step_variable_fillet.json"),
        ("sweep.stp", "q10b_step_sweep.json"),
    ] {
        let r = json(&refs.join(case));
        agrees_within(
            file,
            num(&r["volume"]),
            num(&r["area"]),
            vec3(&r["cog"]),
            1e-4,
            1e-4,
        );
    }
}

#[test]
fn a_reference_product_imports_with_its_placements() {
    let r = json(&dir().join("two_part_product.json"));
    let bytes = std::fs::read(dir().join("two_part_product.stp")).unwrap();
    let model = step::read(&bytes, "two_part_product.stp").unwrap();
    assert_eq!(model.name, r["product"].as_str().unwrap());
    // Each part's own solid, in its own frame.
    let parts = r["parts"].as_object().unwrap();
    assert_eq!(model.parts.len(), parts.len());
    for part in &model.parts {
        let want = &parts[&part.name];
        assert!(check_solid(&part.solid).is_ok(), "{}", part.name);
        let p = solid_properties(&part.solid).unwrap();
        near(&part.name, p.volume, num(&want["volume"]));
        near(&part.name, p.area, num(&want["area"]));
        assert!((p.centroid - vec3(&want["cog"])).length() < 1e-6);
    }
    // Every instance where the reference has it: axes by columns, then the origin.
    let instances = r["instances"].as_array().unwrap();
    assert_eq!(model.instances.len(), instances.len());
    for want in instances {
        let name = want["name"].as_str().unwrap();
        let got = model
            .instances
            .iter()
            .find(|i| i.name == name)
            .unwrap_or_else(|| panic!("no instance {name}"));
        assert_eq!(
            model.parts[got.part].name,
            want["part"].as_str().unwrap(),
            "{name}"
        );
        let c: Vec<f64> = want["position"]
            .as_array()
            .unwrap()
            .iter()
            .map(num)
            .collect();
        let rot = DMat3::from_cols(
            DVec3::new(c[0], c[1], c[2]),
            DVec3::new(c[3], c[4], c[5]),
            DVec3::new(c[6], c[7], c[8]),
        );
        let origin = DVec3::new(c[9], c[10], c[11]);
        for p in [
            DVec3::ZERO,
            DVec3::X,
            DVec3::Y,
            DVec3::Z,
            DVec3::new(3.0, -2.0, 7.0),
        ] {
            let want = rot * p + origin;
            assert!(
                (got.placement.point(p) - want).length() < 1e-9,
                "{name}: {p:?} goes to {:?}, reference {want:?}",
                got.placement.point(p)
            );
        }
    }
}
