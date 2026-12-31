// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cuts near tangency, patterns and lofts on a cone hub, a hole after a saddle
//! fillet. The tests sweep the value at which each part is hardest and its
//! neighbours.

use kangal_core::doc::{AngularMode, FeatureId, FeatureKind};
use kangal_core::params::{ParamId, ParamRef};
use kangal_core::session::Session;

kangal_commands::install_for_tests!();

const T26: &str = include_str!("../../kangal-core/tests/fixtures/gearbox_housing.kpart");
const T28: &str = include_str!("../../kangal-core/tests/fixtures/impeller.kpart");
const T29: &str = include_str!("../../kangal-core/tests/fixtures/manifold.kpart");
const T33: &str = include_str!("../../kangal-core/tests/fixtures/tee_fitting.kpart");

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
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn set_user(s: &mut Session, id: u64, value: f64) {
    s.set_parameter_value(&ParamRef::User(ParamId(id)), value)
        .expect("the value is taken");
}

fn volume(s: &Session) -> f64 {
    let solid = &s.cx.build.shapes[0].solid;
    kangal_core::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

/// Builds at `value` of user parameter `id` without a failed feature, and
/// the volume changes with it (the edit reached the solid).
fn sweep(s: &mut Session, id: u64, values: &[f64], what: &str) {
    let mut last = volume(s);
    for &v in values {
        set_user(s, id, v);
        assert!(s.cx.build.errors.is_empty(), "{what} {v}: {}", errors(s));
        let now = volume(s);
        assert!(now.is_finite() && now > 0.0, "{what} {v}: volume {now}");
        assert!(
            (now - last).abs() > 1e-6,
            "{what} {v}: the solid did not change"
        );
        last = now;
    }
}

/// The flat bottom of a hole tangent to a crossing hole (Cz = 56): it has
/// hardly an interior point off the tangent line.
#[test]
fn a_hole_bottom_tangent_to_a_crossing_hole() {
    let mut s = open(T29);
    sweep(&mut s, 3, &[52.0, 55.0, 56.0, 57.0], "Cz");
}

/// A boss tangent to a face along an existing edge (Rb1 = 39) must not tie two
/// uses of a non-manifold edge.
#[test]
fn a_boss_tangent_along_an_edge() {
    let mut s = open(T26);
    sweep(&mut s, 26, &[38.0, 39.0, 40.0, 41.0], "Rb1");
}

/// With the saddle fillet before the second branch and its hole (Up to last),
/// the part builds and is the same solid as with the fillet last; edits keep
/// both orders equal.
#[test]
fn a_hole_after_a_saddle_fillet() {
    let mut last = open(T33);
    let mut first = open(T33);
    let original = volume(&first);
    let fillet = feature(&first, "EdgeFillet.1");
    let pad2 = feature(&first, "Pad.2");
    let features = &mut first.cx.doc.state.features;
    let i = features.iter().position(|f| f.id == fillet).unwrap();
    let f = features.remove(i);
    let j = features.iter().position(|f| f.id == pad2).unwrap();
    features.insert(j + 1, f);
    first.cx.build = kangal_core::build::build(&first.cx.doc);
    assert!(first.cx.build.errors.is_empty(), "{}", errors(&first));
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(1.0);
    assert!(
        close(volume(&first), original),
        "{} {original}",
        volume(&first)
    );
    for (id, v) in [(1, 44.0), (2, 120.0)] {
        set_user(&mut first, id, v);
        set_user(&mut last, id, v);
        assert!(
            first.cx.build.errors.is_empty(),
            "{id}={v}: {}",
            errors(&first)
        );
        assert!(
            last.cx.build.errors.is_empty(),
            "{id}={v}: {}",
            errors(&last)
        );
        let (a, b) = (volume(&first), volume(&last));
        assert!(close(a, b), "{id}={v}: fillet first {a}, last {b}");
    }
}

/// A circular pattern of a lofted blade on a cone hub: the cone must cut the
/// blade's small end face at every angle.
#[test]
fn a_blade_pattern_on_a_cone_hub_at_any_angle() {
    let mut s = open(T28);
    let pattern = feature(&s, "CircPattern.1");
    let mut volumes = Vec::new();
    for deg in [15.0, 22.5, 37.0, 72.0, 120.0] {
        if let Some(FeatureKind::CircPattern(p)) =
            s.cx.doc.feature_mut(pattern).map(|f| &mut f.kind)
        {
            p.mode = AngularMode::InstancesAngle;
            p.instances = 3;
            p.angle = f64::to_radians(deg);
        }
        s.cx.build = kangal_core::build::build(&s.cx.doc);
        assert!(s.cx.build.errors.is_empty(), "angle {deg}: {}", errors(&s));
        volumes.push(volume(&s));
    }
    // Three blades that do not overlap add the same volume at any angle.
    let (lo, hi) = volumes
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    assert!(hi - lo <= 1e-4 * hi, "{volumes:?}");
}

/// The Multi-sections follows the hub height, from 30 to 31 too.
#[test]
fn loft_on_a_cone_hub_at_any_hub_height() {
    let mut s = open(T28);
    sweep(&mut s, 4, &[26.0, 30.0, 31.0, 34.0], "Hh");
}
