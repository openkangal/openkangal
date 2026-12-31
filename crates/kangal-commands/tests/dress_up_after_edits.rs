// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dress-ups that keep their edges when the part is edited, and rounds before a
//! shell.

use kangal_core::doc::FeatureId;
use kangal_core::params::{ParamId, ParamRef};
use kangal_core::session::Session;

kangal_commands::install_for_tests!();

const T34: &str = include_str!("../../kangal-core/tests/fixtures/heat_sink.kpart");

fn open(text: &str) -> Session {
    let mut s = Session::new();
    assert!(s.opened(text, None), "the part opens");
    assert!(s.cx.build.errors.is_empty(), "{}", errors(&s));
    s
}

fn errors(s: &Session) -> String {
    s.cx.build
        .errors
        .iter()
        .map(|(f, _)| {
            let name =
                s.cx.doc
                    .feature(*f)
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
            format!(
                "{name}: {}",
                s.cx.build
                    .error_text(kangal_core::i18n::Lang::En, *f)
                    .unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn feature(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap()
        .id
}

fn set_user(s: &mut Session, id: u64, value: f64) {
    s.set_parameter_value(&ParamRef::User(ParamId(id)), value)
        .expect("taken");
}

/// Picks the edges of `fillet` again, as a user re-selecting them would:
/// each stored name is resolved in the fillet's input and replaced by the
/// name the edge has now (with its ends, merged faces named as their own).
fn repick(s: &mut Session, fillet: FeatureId) {
    use kangal_core::doc::{ChamferObject, FeatureKind};
    use kangal_core::naming::SubName;
    let body = s.cx.build.input(&s.cx.doc, Some(fillet)).expect("an input");
    let Some(FeatureKind::EdgeFillet(f)) = s.cx.doc.feature(fillet).map(|f| f.kind.clone()) else {
        panic!("a fillet")
    };
    let mut objects = Vec::new();
    for o in &f.objects {
        let ChamferObject::Edge(m) = o else { continue };
        for e in body.resolve_edge_pieces(m).expect("resolves") {
            let SubName::Edge(name) = body.edge_name(e) else {
                unreachable!()
            };
            objects.push(ChamferObject::Edge(name));
        }
    }
    if let Some(FeatureKind::EdgeFillet(f)) = s.cx.doc.feature_mut(fillet).map(|f| &mut f.kind) {
        f.objects = objects;
    }
    s.cx.build = kangal_core::build::build(&s.cx.doc);
    assert!(s.cx.build.errors.is_empty(), "{}", errors(s));
}

fn volume(s: &Session) -> f64 {
    kangal_core::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .expect("measurable")
        .volume
}

fn error(s: &Session, name: &str) -> Option<&'static str> {
    s.cx.build.error(feature(s, name))
}

fn text(s: &Session, name: &str) -> String {
    s.cx.build
        .error_text(kangal_core::i18n::Lang::En, feature(s, name))
        .unwrap_or_default()
}

/// The fins' edge fillet follows the fin count (user parameter N) up and down.
#[test]
fn the_fin_fillet_follows_the_fin_count() {
    let mut s = open(T34);
    let fillet = feature(&s, "EdgeFillet.1");
    repick(&mut s, fillet);
    let start = volume(&s);
    set_user(&mut s, 6, 12.0);
    assert!(s.cx.build.errors.is_empty(), "{}", errors(&s));
    set_user(&mut s, 6, 10.0);
    assert!(s.cx.build.errors.is_empty(), "{}", errors(&s));
    assert!((volume(&s) - start).abs() < 1e-6 * start);
    // Fewer fins: the edges of the copies 9 and 10 are gone; the fillet is
    // made on the others and names what it left out.
    set_user(&mut s, 6, 8.0);
    assert_eq!(error(&s, "EdgeFillet.1"), Some("err_ref_left_out"));
    let left_out = text(&s, "EdgeFillet.1");
    assert!(
        left_out.contains("instance 9") && left_out.contains("instance 10"),
        "{left_out}"
    );
    assert!(!left_out.contains("instance 8"), "{left_out}");
}

/// Two edges on faces merged with the plate's sides are not found any more at
/// N = 12: the fillet is made without them and names them.
#[test]
fn a_fillet_names_the_edges_it_cannot_find() {
    let mut s = open(T34);
    set_user(&mut s, 6, 12.0);
    assert_eq!(
        error(&s, "EdgeFillet.1"),
        Some("err_ref_left_out"),
        "{}",
        errors(&s)
    );
    assert!(s.cx.build.errors.len() == 1, "{}", errors(&s));
}

/// A longer plate (L) splits the fins' end edges at the hole notches; every
/// piece is found, and the fillet runs across the notches.
#[test]
fn a_longer_plate_finds_every_piece_of_a_split_edge() {
    let mut s = open(T34);
    let fillet = feature(&s, "EdgeFillet.1");
    repick(&mut s, fillet);
    let pieces = |s: &Session| {
        use kangal_core::doc::{ChamferObject, FeatureKind};
        let body = s.cx.build.input(&s.cx.doc, Some(fillet)).expect("an input");
        let Some(FeatureKind::EdgeFillet(f)) = s.cx.doc.feature(fillet).map(|f| &f.kind) else {
            panic!("a fillet")
        };
        f.objects
            .iter()
            .map(|o| {
                let ChamferObject::Edge(m) = o else { return 0 };
                body.resolve_edge_pieces(m)
                    .expect("every edge is found")
                    .len()
            })
            .collect::<Vec<_>>()
    };
    assert!(pieces(&s).iter().all(|&n| n == 1));
    set_user(&mut s, 1, 110.0);
    let split = pieces(&s);
    assert!(split.iter().any(|&n| n > 1), "{split:?}");
    // The holes notch the fins' top edges less deeply than the radius; both pieces are
    // filleted, so the fillet runs across each notch (kernel
    // `a_fin_edge_notched_by_a_hole_is_filleted_across_the_notch`).
    assert_eq!(error(&s, "EdgeFillet.1"), None, "{}", errors(&s));
    let before = s.cx.build.input(&s.cx.doc, Some(fillet)).unwrap();
    let vol =
        |b: &kangal_kernel::brep::Solid| kangal_core::measure::solid_properties(b).unwrap().volume;
    assert!(vol(&before.solid) > volume(&s) + 1.0);
}

/// The length of edge `e` along its curve.
fn edge_length(solid: &kangal_kernel::brep::Solid, e: usize) -> f64 {
    let edge = &solid.edges[e];
    let pts: Vec<_> = (0..=16)
        .map(|k| edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 16.0))
        .collect();
    pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The material a round of radius `r` takes off the top edges of the drafted
/// outline (`input`, top face at z = `top`): the section is the corner of
/// interior angle `alpha` minus the ball, run along the two lines (prisms
/// ending ⟂ at the tangent joints) and turned about the two cone axes (Pappus
/// at the section's centroid).
fn round_removes(input: &kangal_kernel::brep::Solid, top: f64, alpha: f64, r: f64) -> f64 {
    use kangal_kernel::brep::Curve;
    let half = alpha / 2.0;
    let d = r / half.tan();
    let dc = r / half.sin();
    let beta = (std::f64::consts::PI - alpha) / 2.0;
    let (kite, sector) = (d * r, beta * r * r);
    let area = kite - sector;
    // The centroid's distance from the corner along the bisector.
    let xk = (d * half.cos() + dc) / 3.0;
    let xs = dc - 2.0 * r * beta.sin() / (3.0 * beta);
    let x = (kite * xk - sector * xs) / area;
    // The bisector's inward radial part: the top face goes in, the side
    // goes down and out by the draft (alpha − 90 deg).
    let s = (alpha - std::f64::consts::FRAC_PI_2).sin();
    let inward = ((1.0 - s) / 2.0).sqrt();
    let mut removed = 0.0;
    for e in &input.edges {
        let (a, b) = (e.eval(e.t0), e.eval(e.t1));
        if (a.z - top).abs() > 1e-9 || (b.z - top).abs() > 1e-9 {
            continue;
        }
        removed += match &e.curve {
            Curve::Line(_) => area * a.distance(b),
            Curve::Circle(c) => area * (e.t1 - e.t0) * (c.radius - x * inward),
            other => panic!("unexpected top edge {other:?}"),
        };
    }
    removed
}

/// A drafted box with its R4 round before the shell: the outline's round has a
/// stub edge about a micrometre long where a line meets an arc tangentially.
/// The booleans placed the point where the solid's tangent edge grazes the
/// round (and the round's joint grazes the side) a little off the vertex
/// already there; a grazing hit now takes that vertex (booleans.md §16). The
/// round leaves no short edge, removes what the hand integral says, and the 3
/// mm shell builds over it.
#[test]
fn a_round_before_the_shell_leaves_no_stub() {
    let text = include_str!("../../kangal-core/tests/fixtures/round_before_shell.kpart");
    let mut s = Session::new();
    s.opened(text, None);
    let (fillet, shell) = (feature(&s, "EdgeFillet.1"), feature(&s, "Shell.1"));
    for r in [3.2, 3.5, 4.0, 4.5, 5.0] {
        if let Some(kangal_core::doc::FeatureKind::EdgeFillet(f)) =
            s.cx.doc.feature_mut(fillet).map(|f| &mut f.kind)
        {
            f.radius = r;
        }
        s.cx.build = kangal_core::build::build(&s.cx.doc);
        assert_eq!(s.cx.build.error(fillet), None, "R{r}: {}", errors(&s));
        let before = s.cx.build.input(&s.cx.doc, Some(fillet)).unwrap();
        let after = s.cx.build.input(&s.cx.doc, Some(shell)).unwrap();
        let shortest = (0..after.solid.edges.len())
            .map(|e| edge_length(&after.solid, e))
            .fold(f64::MAX, f64::min);
        assert!(shortest > 1e-3, "R{r}: an edge {shortest:e} mm long");
        let vol = |b: &kangal_kernel::brep::Solid| {
            kangal_core::measure::solid_properties(b).unwrap().volume
        };
        let removed = vol(&before.solid) - vol(&after.solid);
        let alpha = std::f64::consts::FRAC_PI_2 + 3f64.to_radians();
        let expected = round_removes(&before.solid, 16.0, alpha, r);
        assert!(
            (removed - expected).abs() <= 1e-6 * expected,
            "R{r}: {removed} against {expected}"
        );
        if r <= 4.0 {
            assert_eq!(s.cx.build.error(shell), None, "R{r}: {}", errors(&s));
        }
    }
}

/// The same box with an R3.5 round before the 3 mm shell: the shell builds, its
/// inner rounds (tori) lie under the boss beside the floor. For Pad.2 Up to
/// next a torus limits like a cylinder; as the boss spans the floor and several
/// rounds, the message says a limit of several faces is not built yet and names
/// them.
#[test]
fn up_to_next_over_inner_rounds_names_the_faces() {
    let text = include_str!("../../kangal-core/tests/fixtures/thin_round_before_shell.kpart");
    let mut s = Session::new();
    s.opened(text, None);
    assert_eq!(
        s.cx.build.error(feature(&s, "Shell.1")),
        None,
        "{}",
        errors(&s)
    );
    let pad = feature(&s, "Pad.2");
    assert_eq!(
        s.cx.build.error(pad),
        Some("err_limit_several"),
        "{}",
        errors(&s)
    );
    let text =
        s.cx.build
            .error_text(kangal_core::i18n::Lang::En, pad)
            .unwrap();
    assert!(text.contains(r"Shell.1\EndCap.1"), "{text}");
}
