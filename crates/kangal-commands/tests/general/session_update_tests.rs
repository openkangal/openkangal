// SPDX-License-Identifier: AGPL-3.0-or-later
//! The incremental update and Update Diagnosis (docs/design/features.md
//! §14): the incremental result equals a from-scratch build after any
//! sequence of edits, the work is counted, the cache is bounded, and the
//! diagnosis window opens on new failures only.

use crate::build::build;
use crate::command::{FieldValue, SelItem};
use crate::common::builds::compare;
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::session::Session;
use crate::sketch::{ConstraintKind, Ref, SketchEntity};
use crate::update::UpdateCache;
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn selected(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

/// A sketch on the xy plane: a closed polygon and circles, each circle
/// with a radius dimension.
fn sketch(s: &mut Session, polygon: &[DVec2], circles: &[(DVec2, f64)]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for i in 0..polygon.len() {
        sk.add(SketchEntity::Line {
            a: polygon[i],
            b: polygon[(i + 1) % polygon.len()],
        });
    }
    for &(center, radius) in circles {
        let c = sk.add(SketchEntity::Circle { center, radius });
        sk.constrain(ConstraintKind::Radius {
            circle: Ref::curve(c),
            value: radius,
        });
    }
    assert!(s.run("exit_sketch"));
    id
}

/// Pads (or pockets) the sketch just made: `first` along +z (a pocket's
/// depth below the sketch), `second` the other way.
fn extrude(s: &mut Session, command: &str, first: f64, second: f64) -> FeatureId {
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(first));
    s.set_field("f_length2", FieldValue::Length(second));
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    selected(s)
}

/// A block [x0, x1] x [y0, y1] x [z0, z1].
fn block(
    s: &mut Session,
    (x0, y0): (f64, f64),
    (x1, y1): (f64, f64),
    z0: f64,
    z1: f64,
) -> FeatureId {
    sketch(s, &[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)], &[]);
    extrude(s, "pad", z1, -z0)
}

fn round_pocket(s: &mut Session, c: DVec2, radius: f64, depth: f64) -> FeatureId {
    sketch(s, &[], &[(c, radius)]);
    extrude(s, "pocket", depth, 0.0)
}

fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

/// Redefines `feature` with the dialog: `rows` set, then OK (Cancel when
/// OK is refused).
fn redefine(s: &mut Session, feature: FeatureId, rows: &[(&str, FieldValue)]) {
    s.activate(feature);
    for (key, value) in rows {
        s.set_field(key, *value);
    }
    s.ok();
    if s.active_id().is_some() {
        s.cancel();
    }
}

/// A refresh that changes nothing (a view command).
fn refresh(s: &mut Session) {
    assert!(s.run("fit_all"));
}

/// The incremental build equals a from-scratch build of the same document.
fn assert_same(s: &Session, what: &str) {
    let fresh = build(&s.cx.doc);
    if let Err(e) = compare(&s.cx.build, &fresh) {
        panic!("after {what}: the incremental update differs from a full build: {e}");
    }
}

/// A small deterministic generator (an LCG; no dependency).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * (self.next() % 1000) as f64 / 1000.0
    }
}

fn features_where(s: &Session, keep: impl Fn(&FeatureKind) -> bool) -> Vec<FeatureId> {
    s.cx.doc
        .state
        .features
        .iter()
        .filter(|f| keep(&f.kind))
        .map(|f| f.id)
        .collect()
}

/// PartBody: a 60 x 40 x 10 block, a round pocket with a radius dimension,
/// a 3 x 1 pattern of it.
fn start_part() -> Session {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (60.0, 40.0), -10.0, 0.0);
    let pocket = round_pocket(&mut s, v(10.0, 10.0), 3.0, 5.0);
    s.click(pocket, false);
    assert!(s.run("rect_pattern"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_pat_instances1", int(3));
    s.set_field("f_pat_spacing1", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s
}

/// One random edit; returns what it was.
fn random_edit(s: &mut Session, rng: &mut Lcg) -> String {
    match rng.below(19) {
        16 => {
            // A reference plane: offset from the xy plane, a reference plane
            // or a planar face of a displayed solid, in a geometrical set
            // (made the In Work Object for it, then the main body again) or in
            // the body in work. The In Work Object first: it changes what is
            // shown.
            let in_set = rng.below(2) == 0;
            s.click_empty();
            if in_set {
                match s.cx.doc.sets().first() {
                    Some(&set) => {
                        s.click(set, false);
                        assert!(s.run("define_in_work_object"));
                    }
                    None => {
                        assert!(s.run("insert_geometrical_set"));
                        s.ok();
                    }
                }
            }
            let mut supports: Vec<(FeatureId, Option<usize>)> = vec![(id_of(s, "xy plane"), None)];
            supports.extend(
                features_where(s, |k| matches!(k, FeatureKind::RefPlane(_)))
                    .into_iter()
                    .map(|id| (id, None)),
            );
            for sh in &s.cx.build.shapes {
                for f in 0..sh.solid.faces.len() {
                    if sh.solid.faces[f].plane().is_some() {
                        supports.push((sh.feature, Some(f)));
                    }
                }
            }
            let support = supports[rng.below(supports.len())];
            s.click_empty();
            assert!(s.run("ref_plane"));
            match support {
                (id, None) => s.click(id, false),
                (body, Some(f)) => s.click_sub(body, crate::naming::SubRef::Face(f), false),
            }
            let offset = rng.range(-20.0, 40.0);
            s.set_field("f_pl_offset", FieldValue::Length(offset));
            s.ok();
            let done = s.active_id().is_none();
            if !done {
                s.cancel();
            }
            if in_set {
                let main = s.cx.doc.main_body().unwrap();
                s.click_empty();
                s.click(main, false);
                assert!(s.run("define_in_work_object"));
            }
            format!("reference plane offset {offset} (set: {in_set}, done: {done})")
        }
        17 => {
            // A reference plane's offset changed.
            let ids = features_where(s, |k| matches!(k, FeatureKind::RefPlane(_)));
            if ids.is_empty() {
                return "no reference plane".into();
            }
            let id = ids[rng.below(ids.len())];
            let offset = rng.range(-20.0, 40.0);
            redefine(s, id, &[("f_pl_offset", FieldValue::Length(offset))]);
            format!("reference offset {offset} of {id:?}")
        }
        18 => {
            // A boss sketched on a reference plane, into the body in work.
            let ids = features_where(s, |k| matches!(k, FeatureKind::RefPlane(_)));
            let Some(&plane) = ids.get(rng.below(ids.len().max(1))) else {
                return "no reference plane".into();
            };
            if s.cx.build.resolved(plane).is_none() {
                return "the plane failed".into();
            }
            s.click_empty();
            assert!(s.run("sketch"));
            s.click(plane, false);
            let Some(sketch) = s.cx.active_sketch else {
                s.cancel();
                return "plane refused".into();
            };
            let c = v(rng.range(-5.0, 5.0), rng.range(-5.0, 5.0));
            let sk = s.cx.doc.sketch_mut(sketch).unwrap();
            let e = sk.add(SketchEntity::Circle {
                center: c,
                radius: 2.0,
            });
            sk.constrain(ConstraintKind::Radius {
                circle: Ref::curve(e),
                value: 2.0,
            });
            assert!(s.run("exit_sketch"));
            assert!(s.run("pad"));
            s.set_field("f_length", FieldValue::Length(rng.range(1.0, 5.0)));
            s.ok();
            if s.active_id().is_some() {
                s.cancel();
            }
            format!("boss on reference plane {plane:?}")
        }
        12 => {
            // Deactivate or activate a feature, with or without its children /
            // parents.
            let ids: Vec<FeatureId> = features_where(s, |_| true)
                .into_iter()
                .filter(|&id| s.cx.doc.can_deactivate(id))
                .collect();
            if ids.is_empty() {
                return "nothing to deactivate".into();
            }
            let id = ids[rng.below(ids.len())];
            let off = s.cx.doc.feature(id).is_some_and(|f| f.deactivated);
            let command = if off { "activate" } else { "deactivate" };
            let all = rng.below(2) == 0;
            s.click_empty();
            s.click(id, false);
            assert!(s.run(command));
            if s.active_id().is_some() {
                let key = if off { "f_act_all" } else { "f_deact_all" };
                s.set_field(key, FieldValue::Bool(all));
                s.ok();
                if s.active_id().is_some() {
                    s.cancel();
                }
            }
            format!("{command} {id:?} (all: {all})")
        }
        13 => {
            // Reorder a feature after another feature or a body.
            let movable: Vec<FeatureId> = features_where(s, |k| {
                matches!(k, FeatureKind::Sketch(_))
                    || k.is_solid_feature()
                    || k.is_reference_element()
            });
            let targets: Vec<FeatureId> =
                features_where(s, |k| !matches!(k, FeatureKind::Plane(_)));
            if movable.is_empty() || targets.is_empty() {
                return "nothing to reorder".into();
            }
            let id = movable[rng.below(movable.len())];
            let after = targets[rng.below(targets.len())];
            s.click_empty();
            assert!(s.run("reorder"));
            let slot = |f: FeatureId| FieldValue::Slot {
                filled: Some(crate::command::Pick::Feature(f)),
                active: false,
            };
            s.set_field("f_reorder_feature", slot(id));
            s.set_field("f_reorder_after", slot(after));
            s.ok();
            let done = s.active_id().is_none();
            if !done {
                s.cancel();
            }
            format!("reorder {id:?} after {after:?} (done: {done})")
        }
        14 => {
            // Copy a feature and paste it into a body.
            let ids: Vec<FeatureId> = features_where(s, |k| {
                matches!(k, FeatureKind::Sketch(_))
                    || (k.is_solid_feature() && k.boolean().is_none())
            });
            if ids.is_empty() {
                return "nothing to copy".into();
            }
            let id = ids[rng.below(ids.len())];
            s.click_empty();
            s.click(id, false);
            assert!(s.run("copy"));
            let bodies = s.cx.doc.bodies();
            let body = bodies[rng.below(bodies.len())];
            s.click_empty();
            s.click(body, false);
            assert!(s.run("paste"));
            format!("copy {id:?}, paste into {body:?}")
        }
        15 => {
            // Define In Work Object on a body or a feature of one.
            let ids: Vec<FeatureId> = features_where(s, |k| !matches!(k, FeatureKind::Plane(_)))
                .into_iter()
                .filter(|&id| s.cx.doc.body_of(id).is_some())
                .collect();
            let id = ids[rng.below(ids.len())];
            s.click_empty();
            s.click(id, false);
            assert!(s.run("define_in_work_object"));
            format!("in work {id:?}")
        }
        11 => {
            // A boss sketched on a planar face of a displayed solid: the
            // sketch reads the face in its body as it is at that point.
            let faces: Vec<(FeatureId, usize)> =
                s.cx.build
                    .shapes
                    .iter()
                    .flat_map(|sh| {
                        (0..sh.solid.faces.len())
                            .filter(|&i| sh.solid.faces[i].plane().is_some())
                            .map(|i| (sh.feature, i))
                    })
                    .collect();
            if faces.is_empty() {
                return "no face".into();
            }
            let (body, face) = faces[rng.below(faces.len())];
            s.click_empty();
            assert!(s.run("sketch"));
            s.click_sub(body, crate::naming::SubRef::Face(face), false);
            let Some(sketch) = s.cx.active_sketch else {
                s.cancel();
                return "face refused".into();
            };
            let c = v(rng.range(-5.0, 5.0), rng.range(-5.0, 5.0));
            let sk = s.cx.doc.sketch_mut(sketch).unwrap();
            let e = sk.add(SketchEntity::Circle {
                center: c,
                radius: 2.0,
            });
            sk.constrain(ConstraintKind::Radius {
                circle: Ref::curve(e),
                value: 2.0,
            });
            assert!(s.run("exit_sketch"));
            assert!(s.run("pad"));
            s.set_field("f_length", FieldValue::Length(rng.range(1.0, 5.0)));
            s.ok();
            if s.active_id().is_some() {
                s.cancel();
            }
            format!("boss on face {face} of {body:?}")
        }
        0 | 1 => {
            // A dimension of a sketch.
            let sketches = features_where(
                s,
                |k| matches!(k, FeatureKind::Sketch(sk) if sk.constraints.iter().any(|c| matches!(c.kind, ConstraintKind::Radius { .. }))),
            );
            if sketches.is_empty() {
                return "no dimension".into();
            }
            let id = sketches[rng.below(sketches.len())];
            let r = rng.range(1.0, 4.0);
            s.cx.doc.checkpoint();
            let sk = s.cx.doc.sketch_mut(id).unwrap();
            for c in &mut sk.constraints {
                if let ConstraintKind::Radius { value, .. } = &mut c.kind {
                    *value = r;
                }
            }
            crate::constrain::solve(sk, &[]);
            refresh(s);
            format!("radius {r} in {id:?}")
        }
        2 => {
            // A pad's or pocket's length.
            let ids = features_where(s, |k| {
                matches!(k, FeatureKind::Pad(_) | FeatureKind::Pocket(_))
            });
            if ids.is_empty() {
                return "no extrusion".into();
            }
            let id = ids[rng.below(ids.len())];
            let length = rng.range(1.0, 14.0);
            redefine(s, id, &[("f_length", FieldValue::Length(length))]);
            format!("length {length} of {id:?}")
        }
        3 | 4 => {
            // A pattern's count, or a new pattern of a pocket.
            let ids = features_where(s, |k| k.is_pattern());
            if ids.is_empty() || rng.below(3) == 0 {
                let pockets = features_where(s, |k| matches!(k, FeatureKind::Pocket(_)));
                if pockets.is_empty() {
                    return "nothing to pattern".into();
                }
                let pocket = pockets[rng.below(pockets.len())];
                s.click_empty();
                s.click(pocket, false);
                assert!(s.run("rect_pattern"));
                let zx = id_of(s, "zx plane");
                s.click(zx, false);
                s.set_field("f_pat_instances1", int(2));
                s.set_field("f_pat_spacing1", FieldValue::Length(12.0));
                s.ok();
                if s.active_id().is_some() {
                    s.cancel();
                }
                return format!("pattern of {pocket:?}");
            }
            let id = ids[rng.below(ids.len())];
            let n = 1 + rng.below(4) as i64;
            redefine(s, id, &[("f_pat_instances1", int(n))]);
            format!("{n} instances of {id:?}")
        }
        5 => {
            let ids: Vec<FeatureId> = features_where(s, |k| !matches!(k, FeatureKind::Plane(_)))
                .into_iter()
                .filter(|&id| s.cx.doc.deletable(id))
                .collect();
            if ids.is_empty() {
                return "nothing to delete".into();
            }
            let id = ids[rng.below(ids.len())];
            s.click_empty();
            s.click(id, false);
            assert!(s.run("delete"));
            // Others depend on it: the Delete dialog, children kept or not.
            let all = rng.below(2) == 0;
            if s.active_id() == Some("delete") {
                s.set_field("f_delete_all", FieldValue::Bool(all));
                s.ok();
            }
            format!("delete {id:?} (children: {all})")
        }
        6 => {
            s.run("undo");
            "undo".into()
        }
        7 => {
            s.run("redo");
            "redo".into()
        }
        8 => {
            // A new body with a block, added to (or removed from) PartBody.
            s.click_empty();
            assert!(s.run("insert_body"));
            let body = selected(s);
            let x = rng.range(-10.0, 50.0);
            let y = rng.range(-10.0, 30.0);
            block(s, (x, y), (x + 20.0, y + 15.0), -5.0, 5.0);
            let command = if rng.below(2) == 0 {
                "boolean_add"
            } else {
                "boolean_remove"
            };
            s.click_empty();
            s.click(body, false);
            assert!(s.run(command));
            s.ok();
            if s.active_id().is_some() {
                s.cancel();
            }
            format!("{command} of a block at ({x}, {y})")
        }
        _ => {
            let c = v(rng.range(5.0, 55.0), rng.range(5.0, 35.0));
            let depth = rng.range(1.0, 12.0);
            s.click_empty();
            sketch(s, &[], &[(c, 2.0)]);
            assert!(s.run("pocket"));
            s.set_field("f_length", FieldValue::Length(depth));
            s.ok();
            if s.active_id().is_some() {
                s.cancel();
            }
            format!("pocket at {c} depth {depth}")
        }
    }
}

#[test]
fn after_random_edits_the_incremental_update_equals_a_full_build() {
    let mut all = Vec::new();
    for seed in [1u64, 7, 42, 2026] {
        let mut s = start_part();
        let mut rng = Lcg(seed);
        let mut done = Vec::new();
        for _ in 0..40 {
            let edit = random_edit(&mut s, &mut rng);
            done.push(edit);
            assert_same(&s, &format!("seed {seed}: {}", done.join("; ")));
        }
        all.extend(done);
    }
    // The tree operations took part.
    for what in [
        "deactivate",
        "activate",
        "(done: true)",
        "paste into",
        "in work",
        "(children: false)",
        "reference plane offset",
        "(set: true, done: true)",
        "reference offset",
        "boss on reference plane",
    ] {
        assert!(
            all.iter().any(|e| e.contains(what)),
            "no edit '{what}' in {all:#?}"
        );
    }
}

/// PartBody with about 30 features: a block and 14 round pockets, each
/// with its own sketch on the xy plane.
fn thirty_features() -> (Session, FeatureId, Vec<FeatureId>) {
    let mut s = Session::new();
    let pad = block(&mut s, (0.0, 0.0), (80.0, 40.0), -10.0, 0.0);
    let mut pockets = Vec::new();
    for i in 0..14 {
        let c = v(6.0 + 10.0 * (i % 7) as f64, 10.0 + 20.0 * (i / 7) as f64);
        pockets.push(round_pocket(&mut s, c, 2.0, 4.0));
    }
    let count = s.cx.doc.state.features.len() - 4;
    assert_eq!(count, 30, "features besides the planes and PartBody");
    assert!(s.cx.build.errors.is_empty());
    (s, pad, pockets)
}

#[test]
fn an_edit_runs_only_the_features_that_depend_on_it() {
    let (mut s, pad, pockets) = thirty_features();
    // The last feature: only it runs.
    let before = s.update_runs();
    redefine(
        &mut s,
        pockets[13],
        &[("f_length", FieldValue::Length(6.0))],
    );
    assert_eq!(s.update_runs() - before, 1, "the last pocket alone");
    assert_same(&s, "the last pocket");
    // The first solid feature: it and the 14 pockets after it (the
    // sketches stand on the xy plane and do not depend on it).
    let before = s.update_runs();
    redefine(&mut s, pad, &[("f_length2", FieldValue::Length(12.0))]);
    assert_eq!(s.update_runs() - before, 15);
    assert_same(&s, "the pad");
    // Undo then redo: everything comes from the cache.
    let before = s.update_runs();
    assert!(s.run("undo"));
    assert_same(&s, "undo");
    assert!(s.run("redo"));
    assert_same(&s, "redo");
    assert_eq!(s.update_runs() - before, 0, "undo and redo run nothing");
    // Setting a value back hits the cache too.
    let before = s.update_runs();
    redefine(&mut s, pad, &[("f_length2", FieldValue::Length(10.0))]);
    assert_eq!(s.update_runs() - before, 0, "the earlier value was kept");
    // Hiding the body changes no key.
    let before = s.update_runs();
    s.click(pad, false);
    assert!(s.run("hide_show"));
    assert_eq!(s.update_runs() - before, 0);
}

#[test]
fn an_edit_in_body_2_reruns_partbody_only_through_a_boolean() {
    let (mut s, _, pockets) = thirty_features();
    s.click_empty();
    assert!(s.run("insert_body"));
    let body2 = selected(&s);
    let pad2 = block(&mut s, (70.0, 10.0), (100.0, 30.0), -5.0, 5.0);
    // Body.2 alone: its pad runs, no PartBody feature.
    let before = s.update_runs();
    redefine(&mut s, pad2, &[("f_length", FieldValue::Length(8.0))]);
    assert_eq!(s.update_runs() - before, 1);
    assert_same(&s, "Body.2's pad");
    // Joined to PartBody by Add.1: the pad and the boolean run, the
    // PartBody features before it do not.
    s.click_empty();
    s.click(body2, false);
    assert!(s.run("boolean_add"));
    s.ok();
    assert_eq!(s.error, None);
    let add = selected(&s);
    assert!(s.cx.build.error(add).is_none());
    let before = s.update_runs();
    redefine(&mut s, pad2, &[("f_length", FieldValue::Length(6.0))]);
    assert_eq!(s.update_runs() - before, 2, "Pad.2 and Add.1");
    assert_same(&s, "Body.2's pad after the Add");
    // A PartBody pocket before the Add reruns the Add as well.
    let before = s.update_runs();
    redefine(
        &mut s,
        pockets[13],
        &[("f_length", FieldValue::Length(3.0))],
    );
    assert_eq!(s.update_runs() - before, 2, "Pocket.14 and Add.1");
    assert_same(&s, "the last pocket after the Add");
}

#[test]
fn the_cache_is_bounded_and_keeps_the_current_results() {
    let (mut s, pad, _) = thirty_features();
    s.update.cache = UpdateCache::with_capacity(8, 2);
    refresh(&mut s);
    for i in 0..6 {
        redefine(
            &mut s,
            pad,
            &[("f_length2", FieldValue::Length(5.0 + i as f64))],
        );
        let (steps, shapes) = s.update_cache().len();
        // The 29 results of the current document (the sketches, the pad,
        // the pockets) are kept whatever the bound; older ones beyond 8 go.
        assert!(steps <= 29 + 8, "{steps} results kept");
        assert!(shapes <= 1 + 2, "{shapes} shapes kept");
    }
    // The results of the document as it is are still there.
    let before = s.update_runs();
    s.click(pad, false);
    assert!(s.run("hide_show"));
    assert_eq!(s.update_runs() - before, 0);
    assert_same(&s, "the bounded cache");
}

// ---- Update Diagnosis -----------------------------------------------------------------

/// A 60 x 40 block 10 deep under the xy plane, and a pocket over all of it
/// 5 deep: thinning the block to 3 makes the pocket remove everything.
pub(super) fn pocket_over_block() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    let pad = block(&mut s, (0.0, 0.0), (60.0, 40.0), -10.0, 0.0);
    sketch(
        &mut s,
        &[
            v(-10.0, -10.0),
            v(70.0, -10.0),
            v(70.0, 50.0),
            v(-10.0, 50.0),
        ],
        &[],
    );
    let pocket = extrude(&mut s, "pocket", 5.0, 0.0);
    assert!(s.cx.build.errors.is_empty());
    (s, pad, pocket)
}

pub(super) fn thin_the_block(s: &mut Session, pad: FeatureId) {
    redefine(s, pad, &[("f_length2", FieldValue::Length(3.0))]);
}

fn volume_of(s: &Session, body: FeatureId) -> f64 {
    s.cx.build
        .shapes
        .iter()
        .find(|sh| sh.feature == body)
        .and_then(|sh| crate::measure::solid_properties(&sh.solid))
        .map_or(0.0, |p| p.volume)
}

/// A failure stops its body. What comes after it there is not updated, the body
/// shows the result of its last good feature, and another body that does not
/// read it still updates. Deactivating the failure from Update Diagnosis
/// updates the rest.
#[test]
fn the_update_stops_at_a_failure_and_other_bodies_go_on() {
    let (mut s, pad, pocket) = pocket_over_block();
    let after = block(&mut s, (100.0, 0.0), (120.0, 20.0), -10.0, 0.0);
    assert!(s.run("insert_body"));
    let body2 = s.cx.doc.in_work_body().unwrap();
    let other = block(&mut s, (0.0, 100.0), (10.0, 110.0), 0.0, 10.0);
    assert_eq!(s.cx.doc.body_of(other), Some(body2));
    assert!(s.cx.build.errors.is_empty() && s.cx.build.not_updated.is_empty());
    thin_the_block(&mut s, pad);
    assert_eq!(s.failed_features(), vec![pocket]);
    // The block after the failure, its sketch included (it comes after the
    // failure in the body, see `what_reads_a_failure_is_not_updated`).
    let after_sketch = match &s.cx.doc.feature(after).unwrap().kind {
        FeatureKind::Pad(p) => p.sketch,
        other => panic!("not a pad: {other:?}"),
    };
    assert_eq!(s.cx.build.not_updated, vec![after_sketch, after]);
    assert_eq!(s.not_updated_features(), vec![after_sketch, after]);
    assert_eq!(s.cx.build.error(after), None);
    // The main body is the thin block alone; the other body is made.
    let main = s.cx.doc.main_body().unwrap();
    assert!((volume_of(&s, main) - 60.0 * 40.0 * 3.0).abs() < 1e-6);
    assert!((volume_of(&s, body2) - 1000.0).abs() < 1e-6);
    assert_same(&s, "a failure that stops its body");
    // Update Diagnosis lists the failure only; Deactivate mends the rest.
    let d = s.update_diagnosis().expect("the window opened");
    assert_eq!(d.rows, vec![pocket]);
    // Review R11: the window's Deactivate is journaled with the click that
    // selects its feature, so a replay deactivates the same one even when
    // something else is selected.
    s.click(pad, false);
    let steps = s.journal().steps.len();
    assert!(s.diagnosis_deactivate());
    assert!(
        matches!(
            &s.journal().steps[steps..],
            [crate::journal::Step::Click { feature, .. }, crate::journal::Step::Run { command, .. }, ..]
                if *feature == pocket && command == "deactivate"
        ),
        "{:?}",
        &s.journal().steps[steps..]
    );
    if s.active_id().is_some() {
        s.ok();
    }
    assert!(s.failed_features().is_empty());
    assert!(s.cx.build.not_updated.is_empty());
    assert!(volume_of(&s, main) > 60.0 * 40.0 * 3.0 + 1.0);
    assert_same(&s, "the failure deactivated");
}

/// A feature of another body that reads a feature that is not updated is not
/// updated either, and a sketch that is not updated stops what is made from it.
#[test]
fn what_reads_a_failure_is_not_updated() {
    let (mut s, pad, pocket) = pocket_over_block();
    let after = block(&mut s, (100.0, 0.0), (120.0, 20.0), -10.0, 0.0);
    let after_sketch = match &s.cx.doc.feature(after).unwrap().kind {
        FeatureKind::Pad(p) => p.sketch,
        other => panic!("not a pad: {other:?}"),
    };
    // Another body padded from the main body's sketch after the failure.
    assert!(s.run("insert_body"));
    s.click(after_sketch, false);
    let reader = extrude(&mut s, "pad", 5.0, 0.0);
    assert_ne!(s.cx.doc.body_of(reader), s.cx.doc.main_body());
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    thin_the_block(&mut s, pad);
    assert_eq!(s.failed_features(), vec![pocket]);
    for f in [after_sketch, after, reader] {
        assert!(s.cx.build.not_updated.contains(&f), "{f:?}");
        assert_eq!(s.cx.build.error(f), None);
    }
    assert_same(&s, "a reader of a not updated feature");
}

#[test]
fn the_window_opens_on_a_new_failure_and_lists_it_with_its_reason() {
    let (mut s, pad, pocket) = pocket_over_block();
    assert!(!s.enabled("update_diagnosis"));
    assert_eq!(
        crate::tool_search::unavailable_reason(&s, "update_diagnosis").as_deref(),
        Some(tr(Lang::En, "search_why_no_failures"))
    );
    assert!(s.update_diagnosis().is_none());
    thin_the_block(&mut s, pad);
    assert_eq!(s.failed_features(), vec![pocket]);
    let d = s.update_diagnosis().expect("the window opened");
    assert_eq!(d.rows, vec![pocket]);
    let rows = s.diagnosis_rows();
    assert_eq!(rows[0].name, "Pocket.1");
    assert_eq!(rows[0].reason, tr(Lang::En, "err_pocket_empty"));
    assert!(rows[0].editable && rows[0].deletable);
    // Written in the session's language when shown.
    s.lang = Lang::Tr;
    assert_eq!(
        s.diagnosis_rows()[0].reason,
        tr(Lang::Tr, "err_pocket_empty")
    );
    s.lang = Lang::En;
    // Closed, it does not open again for the same failures.
    s.diagnosis_close();
    refresh(&mut s);
    s.click(pad, false);
    assert!(s.run("hide_show"));
    assert!(s.update_diagnosis().is_none());
    // The command opens it on demand.
    assert!(s.enabled("update_diagnosis"));
    assert!(s.run("update_diagnosis"));
    assert_eq!(s.update_diagnosis().unwrap().rows, vec![pocket]);
}

#[test]
fn the_window_never_opens_while_a_dialog_is_open_or_in_the_sketcher() {
    let (mut s, pad, pocket) = pocket_over_block();
    // A dialog is open while the document changes underneath (as a sticky
    // command's commit would): no window until the dialog ends.
    assert!(s.run("pad"));
    s.cx.doc.checkpoint();
    if let Some(FeatureKind::Pad(p)) = s.cx.doc.feature_mut(pad).map(|f| &mut f.kind) {
        p.second = crate::doc::Limit::dimension(3.0);
    }
    s.set_field("f_length", FieldValue::Length(20.0));
    assert_eq!(s.failed_features(), vec![pocket]);
    assert!(
        s.update_diagnosis().is_none(),
        "not while the dialog is open"
    );
    s.cancel();
    refresh(&mut s);
    assert!(s.update_diagnosis().is_some(), "once it is closed");
    s.diagnosis_close();
    // Undo (the pocket works again), then in the Sketcher the block's sketch
    // shrinks so that the pocket fails: the window waits for the exit.
    assert!(s.run("undo"));
    assert!(s.failed_features().is_empty());
    let sketch = id_of(&s, "Sketch.1");
    s.activate(sketch);
    assert_eq!(s.cx.active_sketch, Some(sketch));
    s.cx.doc.checkpoint();
    s.cx.doc.sketch_mut(sketch).unwrap().elements.clear();
    refresh(&mut s);
    assert!(!s.failed_features().is_empty());
    assert!(s.update_diagnosis().is_none(), "not in the Sketcher");
    assert!(s.run("exit_sketch"));
    assert!(s.update_diagnosis().is_some(), "after leaving the sketch");
}

#[test]
fn edit_redefines_the_feature_and_delete_deletes_it() {
    let (mut s, pad, pocket) = pocket_over_block();
    thin_the_block(&mut s, pad);
    assert!(s.diagnosis_select(pocket));
    assert!(!s.diagnosis_select(pad), "not a row");
    assert!(s.diagnosis_edit());
    assert!(s.update_diagnosis().is_none(), "Edit closes the window");
    assert_eq!(s.active_id(), Some("pocket"));
    assert_eq!(s.editing(), Some(pocket));
    s.cancel();
    // Delete through the ordinary delete: one undo step.
    assert!(s.run("update_diagnosis"));
    assert!(s.diagnosis_delete());
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(pocket).is_none());
    assert!(s.update_diagnosis().is_none(), "no failure is left");
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(pocket).is_some());
    // The failure is back: it is new again.
    assert_eq!(s.update_diagnosis().unwrap().rows, vec![pocket]);
}

#[test]
fn the_window_opens_after_reading_a_file_with_a_failing_feature() {
    let (mut s, pad, pocket) = pocket_over_block();
    thin_the_block(&mut s, pad);
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.update_diagnosis().unwrap().rows, vec![pocket]);
    // A new document closes it.
    t.diagnosis_close();
    assert!(t.opened(&text, None));
    assert!(t.update_diagnosis().is_some(), "each opening reports again");
    assert!(t.run("new"));
    assert!(t.update_diagnosis().is_none());
}

#[test]
fn opening_the_diagnosis_window_is_not_recorded_but_edit_and_delete_are() {
    use crate::journal::Step;
    let (mut s, pad, pocket) = pocket_over_block();
    thin_the_block(&mut s, pad);
    s.diagnosis_close();
    let before = s.journal().steps.len();
    // A window that changes nothing in the document: no step.
    assert!(s.run("update_diagnosis"));
    assert!(s.update_diagnosis().is_some());
    assert_eq!(s.journal().steps.len(), before, "{:?}", s.journal().steps);
    // Delete from the window changes the document: the selection and the
    // delete are steps, so a replay deletes the same feature (the helper builds
    // the part outside the journal, so the replay itself is not run here).
    assert!(s.diagnosis_select(pocket));
    assert!(s.diagnosis_delete());
    s.ok();
    let steps = s.journal().steps;
    assert!(
        matches!(
            &steps[before..],
            [Step::Click { feature, .. }, Step::Run { command, .. }, Step::Ok]
                if *feature == pocket && command == "delete"
        ),
        "{:?}",
        &steps[before..]
    );
    assert!(s.cx.doc.feature(pocket).is_none());
    // Edit from the window opens the feature's definition: an Activate step.
    let (mut s, pad, pocket) = pocket_over_block();
    thin_the_block(&mut s, pad);
    let before = s.journal().steps.len();
    assert!(s.diagnosis_select(pocket));
    assert!(s.diagnosis_edit());
    assert!(matches!(
        &s.journal().steps[before..],
        [Step::Activate { feature }] if *feature == pocket
    ));
}

// ---- Manual update ---------------------------------------------------------

fn manual(s: &mut Session, on: bool) {
    let mut o = s.options().clone();
    o.manual_update = on;
    s.set_options(o);
}

/// The top of a body's shown solid.
fn top(s: &Session, feature: FeatureId) -> f64 {
    let shape = s.cx.build.shape(feature).expect("a shape");
    shape.mesh.bounds().expect("a mesh").1.z
}

#[test]
fn manual_update_marks_what_a_change_touches_and_update_runs_it() {
    let mut s = Session::new();
    let pad = block(&mut s, (0.0, 0.0), (40.0, 20.0), 0.0, 10.0);
    let pocket = round_pocket(&mut s, v(30.0, 10.0), 4.0, 5.0);
    let other = sketch(&mut s, &[v(60.0, 0.0), v(70.0, 0.0), v(70.0, 10.0)], &[]);
    manual(&mut s, true);
    assert!(!s.needs_update());
    assert!(!s.enabled("update"), "nothing to update");
    let runs = s.update_runs();
    // A changed length: the pad and the pocket after it wait, the shape
    // shown is the last one built.
    redefine(&mut s, pad, &[("f_length", FieldValue::Length(25.0))]);
    assert_eq!(s.update_runs(), runs, "nothing ran");
    assert!(s.needs_update());
    assert_eq!(s.to_update(), &[pad, pocket]);
    assert!(
        !s.to_update().contains(&other),
        "an unrelated sketch is not marked"
    );
    assert!((top(&s, pad) - 10.0).abs() < 1e-9);
    assert!(s.enabled("update"));
    // Hide / Show reads nothing: it changes no mark.
    s.click(other, false);
    assert!(s.run("hide_show"));
    assert_eq!(s.to_update(), &[pad, pocket]);
    // Saving now saves the definitions; the file reads back up to date.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!((top(&t, pad) - 25.0).abs() < 1e-9);
    // Update runs it.
    assert!(s.run("update"));
    assert!(!s.needs_update());
    assert!((top(&s, pad) - 25.0).abs() < 1e-9);
    assert_same(&s, "update");
    assert!(s.update_runs() > runs);
}

#[test]
fn undo_back_to_the_built_state_clears_the_marks_and_automatic_runs_at_once() {
    let mut s = Session::new();
    let pad = block(&mut s, (0.0, 0.0), (40.0, 20.0), 0.0, 10.0);
    manual(&mut s, true);
    redefine(&mut s, pad, &[("f_length", FieldValue::Length(25.0))]);
    assert!(s.needs_update());
    assert!(s.run("undo"));
    assert!(!s.needs_update(), "the document is the one built");
    assert!(s.run("redo"));
    assert!(s.needs_update());
    // Back to Automatic: the change is updated at once.
    manual(&mut s, false);
    assert!(s.run("fit_all"));
    assert!(!s.needs_update());
    assert!((top(&s, pad) - 25.0).abs() < 1e-9);
}

#[test]
fn a_new_feature_updates_at_once_in_manual_mode() {
    let mut s = Session::new();
    let pad = block(&mut s, (0.0, 0.0), (40.0, 20.0), 0.0, 10.0);
    manual(&mut s, true);
    redefine(&mut s, pad, &[("f_length", FieldValue::Length(25.0))]);
    assert!(s.needs_update());
    // A new sketch and pocket: the structure changed, the update runs.
    // The block stands on the plane of the sketch: the pocket goes up.
    sketch(&mut s, &[], &[(v(30.0, 10.0), 4.0)]);
    let pocket = extrude(&mut s, "pocket", 0.0, 5.0);
    assert!(!s.needs_update());
    assert!(s.cx.build.error(pocket).is_none());
    assert!((top(&s, pad) - 25.0).abs() < 1e-9);
    assert_same(&s, "a new feature");
}

#[test]
fn the_update_command_is_greyed_with_a_reason_when_nothing_waits() {
    let s = Session::new();
    assert!(!s.enabled("update"));
    assert_eq!(
        crate::tool_search::unavailable_reason(&s, "update").as_deref(),
        Some(tr(Lang::En, "search_why_up_to_date"))
    );
}

// ---- An interrupted update (long-operations.md) -------------------------------------

/// Opening the thirty-feature plate while Cancel is pressed as the update
/// reaches the pad: the update stops at the next feature boundary (the pad
/// itself is not cut short), the features after it are not updated and
/// nothing failed or changed in the document; Update finishes it, and the
/// result equals a full update.
#[test]
fn an_interrupted_update_leaves_the_rest_not_updated_and_update_finishes_it() {
    use crate::progress::{install, Progress};
    use std::sync::Arc;
    use std::time::Duration;
    let (s, pad, pockets) = thirty_features();
    let text = s.document_text();
    let pad_name = s.cx.doc.feature(pad).unwrap().name.clone();
    // A pause before each feature: Cancel lands while the pad is reached.
    let progress = Arc::new(Progress::paced(Duration::from_millis(30)));
    let watch = progress.clone();
    let canceller = std::thread::spawn(move || {
        while watch.status().feature != pad_name {
            std::thread::sleep(Duration::from_millis(1));
        }
        watch.cancel();
    });
    let mut t = Session::new();
    {
        let _installed = install(progress.clone());
        assert!(t.opened(&text, None));
    }
    canceller.join().unwrap();
    assert!(progress.interrupted());
    assert!(t.update_interrupted());
    assert!(
        t.cx.build.members.iter().any(|m| m.0 == pad),
        "the pad updated"
    );
    let waiting = t.not_updated_features();
    for p in &pockets {
        assert!(waiting.contains(p), "{p:?} waits for Update");
    }
    assert!(t.cx.build.errors.is_empty(), "no failure");
    assert!(!t.cx.doc.is_modified(), "the document did not change");
    let status = progress.status();
    assert_eq!(status.document, t.cx.doc.state.name);
    assert!(status.total >= 30, "{status:?}");
    // Update is offered; a view command changes nothing.
    assert!(t.needs_update());
    assert!(t.enabled("update"));
    refresh(&mut t);
    assert!(t.update_interrupted());
    // Update finishes it (no progress installed: nothing stops it).
    assert!(t.run("update"));
    assert!(!t.update_interrupted());
    assert!(t.not_updated_features().is_empty());
    assert!(!t.needs_update());
    assert_same(&t, "Update after an interrupted update");
}
