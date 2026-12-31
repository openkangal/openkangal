// SPDX-License-Identifier: AGPL-3.0-or-later
//! The kitchen faucet body built over MCP, saved as
//! `fixtures/faucet_body.kpart`: a Shaft body with an R8 corner and
//! a cone top, a shank, a spout Rib, a 2 mm Shell open at the shank and nozzle
//! ends, a lever pad with a 3 deg draft, an R3 fillet on the lever top (saved
//! deactivated), Thread M24 on the shank and a custom tap M17 x 1 in the
//! nozzle.

use kangal_core::command::Pick;
use kangal_core::doc::FeatureKind;
use kangal_core::naming::FaceName;
use kangal_core::session::Session;

kangal_commands::install_for_tests!();

const FAUCET: &str = include_str!("../../kangal-core/tests/fixtures/faucet_body.kpart");

/// The volume of the saved part.
const VOLUME: f64 = 71082.617376;

fn volume(s: &Session) -> f64 {
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_core::kernel::check_solid(solid), Ok(()));
    kangal_core::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn open(text: &str) -> Session {
    let mut s = Session::new();
    assert!(s.opened(text, None), "the faucet opens");
    s
}

fn feature(s: &Session, name: &str) -> kangal_core::doc::FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

/// The tap in the nozzle sits on the inner wall the shell made from a piece of
/// the rib's side; its box names that face in words, not as an internal
/// "instance 1", and the tap builds on it.
#[test]
fn the_nozzle_tap_names_the_shell_inner_wall_in_words() {
    let s = open(FAUCET);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!((volume(&s) - VOLUME).abs() < 1e-5, "{}", volume(&s));
    let tap = feature(&s, "Thread.2");
    let FeatureKind::ThreadTap(t) = &s.cx.doc.feature(tap).unwrap().kind else {
        panic!("Thread.2 is a thread");
    };
    let face: FaceName = match &t.lateral {
        Some(kangal_core::doc::Reference::Sub(kangal_core::naming::SubName::Face(f))) => *f,
        other => panic!("the lateral face: {other:?}"),
    };
    let label = s.pick_name(&Pick::Face(face));
    assert_eq!(label, r"Shell.1\Side.1[5] (inner wall of Rib.1)");
    assert!(!label.contains("instance"));
}

/// The R3 fillet on the drafted lever's top runs along two lines between planes
/// and two arcs between the top and the drafted ends, which are cones. The file
/// holds it deactivated. Activated, it builds and takes off the material of the
/// rounded rim. By hand: the 3 deg draft opens the top edge to 93 deg, so the
/// corner section is A = 9 (cot 46.5 deg - 87 deg / 2) = 1.70772 with its
/// centroid 0.59809 inside the edge; the two 70 mm lines take 140 A, the two
/// half circles at the top radius 7 - 10 tan 3 deg one ring 2 pi (6.47594 -
/// 0.59809) A (Pappus): 302.1489 mm3 in all.
#[test]
fn the_lever_top_fillet_runs_over_the_drafted_cone_ends() {
    let text = FAUCET.replacen("\"deactivated\": true", "\"deactivated\": false", 1);
    let s = open(&text);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let removed = VOLUME - volume(&s);
    assert!((removed - 302.1489).abs() < 1e-3, "removed {removed}");
    // The two half circles are rounded by tori, the lines by cylinders.
    let tori = |s: &Session| {
        s.cx.build.shapes[0]
            .solid
            .faces
            .iter()
            .filter(|f| matches!(f.surface, kangal_core::kernel::surface::Surface::Torus(_)))
            .count()
    };
    assert_eq!(tori(&s), tori(&open(FAUCET)) + 2);
}

/// The ring where the spout meets the body runs over the body's cylinder, its
/// R8 round and its cone, and over both half faces of the spout: on each side
/// the faces change across tangent edges. Filleting such a loop is not
/// supported yet; the refusal says so instead of "the loop runs along the same
/// face twice".
#[test]
fn the_spout_junction_fillet_says_why_it_is_refused() {
    let s = open(FAUCET);
    let solid = &s.cx.build.shapes[0].solid;
    // The spout's outer tube: radius 8 about the line y = 0, z = 95; the
    // junction lies outside the body's cone top (radius 18) and before
    // the bend.
    let ring: Vec<usize> = (0..solid.edges.len())
        .filter(|&e| {
            let ed = &solid.edges[e];
            (0..=8).all(|k| {
                let p = ed.curve.eval(ed.t0 + (ed.t1 - ed.t0) * k as f64 / 8.0);
                let d = (p.y * p.y + (p.z - 95.0) * (p.z - 95.0)).sqrt();
                (d - 8.0).abs() < 1e-6 && p.x.hypot(p.y) > 15.0 && p.x < 40.0
            })
        })
        .collect();
    assert_eq!(ring.len(), 8);
    for r in [1.0, 3.0] {
        let err = kangal_core::kernel::fillet::fillet(solid, &ring, r).unwrap_err();
        let text = err.to_string();
        assert!(text.contains("change smoothly"), "{text}");
        assert!(!text.contains("same face twice"), "{text}");
    }
}
