// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flanged tee built over MCP, saved as `fixtures/flanged_tee.kpart`: a
//! shelled reducing tee with three flanges, root fillets, and Ø14 bolt holes on
//! the branch flange (Hole.1, Blind 12, patterned and mirrored) and on a run
//! flange (Hole.2, Up to next).

use kangal_core::doc::{FeatureId, FeatureKind, LimitType};
use kangal_core::session::Session;
use kangal_core::sketch::SketchEntity;

kangal_commands::install_for_tests!();

const TEE: &str = include_str!("../../kangal-core/tests/fixtures/flanged_tee.kpart");

/// The volume of the saved part.
const VOLUME: f64 = 433094.507893712;

fn volume(s: &Session) -> f64 {
    let solid = &s.cx.build.shapes[0].solid;
    kangal_core::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn feature(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

/// The bolt hole of the branch flange Up to next stops on the flange's
/// underside, as Blind 12 does at its place (0°); here at 45°. Its probe must
/// not run through the whole body, where a root fillet far beyond the flange
/// could not be decided.
#[test]
fn the_branch_flange_hole_up_to_next_stops_on_the_flange() {
    let mut s = Session::new();
    assert!(s.opened(TEE, None), "the tee opens");
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!((volume(&s) - VOLUME).abs() < 1e-5, "{}", volume(&s));
    let hole = feature(&s, "Hole.1");
    if let Some(FeatureKind::Hole(h)) = s.cx.doc.feature_mut(hole).map(|f| &mut f.kind) {
        h.limit.kind = LimitType::UpToNext;
    }
    // At 45° on the bolt circle R42.5: (30.05, 30.05).
    let sketch = feature(&s, "Sketch.9");
    let r = 42.5 / 2f64.sqrt();
    let point = s.cx.doc.sketch_mut(sketch).unwrap().elements.first_mut();
    point.unwrap().curve = SketchEntity::Point {
        p: glam::DVec2::new(r, r),
    };
    s.cx.build = kangal_core::build::build(&s.cx.doc);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!((volume(&s) - VOLUME).abs() < 1e-5, "{}", volume(&s));
}

/// The tee with `edit` applied to its document's features (JSON), every
/// feature from `from` on deactivated (the holes and patterns are slow and
/// beside the point).
fn tee_with(edit: impl Fn(&mut Vec<serde_json::Value>), from: &str) -> Session {
    let mut d: serde_json::Value = serde_json::from_str(TEE).unwrap();
    let fs = d["document"]["features"].as_array_mut().unwrap();
    edit(fs);
    let start = fs.iter().position(|f| f["name"] == from).unwrap();
    for f in &mut fs[start..] {
        f["deactivated"] = serde_json::Value::Bool(true);
    }
    let mut s = Session::new();
    assert!(s.opened(&d.to_string(), None), "the tee opens");
    s
}

fn errors(s: &Session) -> Vec<String> {
    s.cx.build
        .errors
        .iter()
        .map(|(f, _)| {
            s.cx.build
                .error_text(kangal_core::i18n::Lang::En, *f)
                .unwrap_or_default()
        })
        .collect()
}

/// The outer root filleted before the shell. The fillet is swept along the
/// sampled intersection of the two pipes (hundreds of pieces). The shell
/// builds, with the fillet's inner wall, and removes material. The fitted
/// offset of the fillet has some 2000 rows along it. The shell takes about 9 s
/// in release and the whole test about 60 s, mostly the volumes of the dense
/// face (surface-fitting.md §8).
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_tee_filleted_at_its_root_is_shelled() {
    for r in [6.0, 3.0] {
        let move_fillet = |fs: &mut Vec<serde_json::Value>| {
            let i = fs.iter().position(|f| f["name"] == "EdgeFillet.2").unwrap();
            let mut fillet = fs.remove(i);
            fillet["kind"]["EdgeFillet"]["radius"] = r.into();
            let shell = fs.iter().position(|f| f["name"] == "Shell.1").unwrap();
            fs.insert(shell, fillet);
        };
        let s = tee_with(move_fillet, "Sketch.6");
        assert!(s.cx.build.errors.is_empty(), "R{r}: {:?}", errors(&s));
        let hollow = volume(&s);
        let solid = tee_with(move_fillet, "Shell.1");
        assert!(solid.cx.build.errors.is_empty(), "{:?}", errors(&solid));
        let full = volume(&solid);
        assert!(hollow < 0.5 * full, "R{r}: {hollow} of {full}");
    }
}

/// The outer root fillet after the shell, R5 and R10 (wider than the 4 mm
/// wall). The fit check took the branch's bore, 4 mm inside the root edge but
/// behind the faces, for material the fillet would cut through.
#[test]
fn an_outer_root_fillet_wider_than_the_wall_fits() {
    let mut before = 0.0;
    for r in [1.5, 5.0, 10.0] {
        let radius = |fs: &mut Vec<serde_json::Value>| {
            let f = fs.iter_mut().find(|f| f["name"] == "EdgeFillet.2").unwrap();
            f["kind"]["EdgeFillet"]["radius"] = r.into();
        };
        let s = tee_with(radius, "Sketch.9");
        assert!(s.cx.build.errors.is_empty(), "R{r}: {:?}", errors(&s));
        // A larger concave root fillet adds more material.
        let v = volume(&s);
        assert!(v > before, "R{r}: {v} after {before}");
        before = v;
    }
}
