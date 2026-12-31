// SPDX-License-Identifier: AGPL-3.0-or-later
//! Patterns apply instances that are apart in batches, one boolean each
//! (`pattern::batches`, features.md §13 "Batches"). These tests build every
//! part twice, once with every instance applied by its own boolean (the
//! sequential path) and once with batches, and check that each body comes
//! out as the same solid: volume, box, counts, validity and the same
//! persistent name at the same place for every face, edge and vertex.
//! Later features (fillets and chamfers on instances, sketches on instance
//! faces) and update failures must match too.

#[path = "support/complex.rs"]
mod complex;
#[path = "support/grip.rs"]
mod grip;
#[path = "support/parts.rs"]
mod parts;

use complex::*;
use grip::{all_round, slotted_sleeve};
use kangal_core::doc::FeatureId;
use kangal_core::pattern::set_batching;
use kangal_core::session::Session;
use parts::*;

kangal_commands::install_for_tests!();

/// One step of building or editing a part.
type Step = Box<dyn Fn(&mut Session)>;

/// The part made by `steps`, sequentially and in batches; `check` runs
/// after each step on both sessions.
fn both(steps: &[&dyn Fn(&mut Session)]) {
    let mut seq = Session::new();
    let mut bat = Session::new();
    for (k, step) in steps.iter().enumerate() {
        set_batching(false);
        step(&mut seq);
        set_batching(true);
        step(&mut bat);
        same(&seq, &bat, &format!("step {k}"));
    }
}

/// Every face, edge and vertex of every body: its persistent name and a
/// point of it (a face's mean boundary point, an edge's middle, the
/// vertex), sorted by name, then by point. Two batches of a pattern may
/// list faces in another order (an instance applied earlier, its faces
/// earlier); what later features see is the name and where it is.
type Named = Vec<(String, kangal_core::DVec3)>;

fn names(s: &Session) -> Vec<(FeatureId, Named, Named, Named)> {
    let sorted = |mut v: Named| {
        v.sort_by(|a, b| {
            a.0.cmp(&b.0).then_with(|| {
                (0..3)
                    .map(|k| a.1[k].total_cmp(&b.1[k]))
                    .find(|o| o.is_ne())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
        v
    };
    s.cx.build
        .shapes
        .iter()
        .map(|sh| {
            let sol = &sh.solid;
            (
                sh.feature,
                sorted(
                    (0..sol.faces.len())
                        .map(|f| {
                            (
                                format!("{:?}", sh.face_name(f)),
                                kangal_core::body::face_center(sol, f),
                            )
                        })
                        .collect(),
                ),
                sorted(
                    (0..sol.edges.len())
                        .map(|e| {
                            let ed = &sol.edges[e];
                            (
                                format!("{:?}", sh.edge_name(e)),
                                ed.eval((ed.t0 + ed.t1) / 2.0),
                            )
                        })
                        .collect(),
                ),
                sorted(
                    (0..sol.vertices.len())
                        .map(|v| (format!("{:?}", sh.vertex_name(v)), sol.vertices[v]))
                        .collect(),
                ),
            )
        })
        .collect()
}

fn same_named(a: &Named, b: &Named, what: &str) {
    assert_eq!(a.len(), b.len(), "{what}");
    for (x, y) in a.iter().zip(b) {
        assert_eq!(x.0, y.0, "{what}: names");
        assert!(
            x.1.distance(y.1) < 1e-6,
            "{what}: {} at {} vs {}",
            x.0,
            x.1,
            y.1
        );
    }
}

/// The two sessions hold the same bodies with the same names, and fail in
/// the same features for the same reasons.
fn same(seq: &Session, bat: &Session, what: &str) {
    eprintln!(
        "{what}: {} features, errors {:?}, faces {:?}",
        bat.cx.doc.state.features.len(),
        errors(bat),
        bat.cx
            .build
            .shapes
            .iter()
            .map(|sh| sh.solid.faces.len())
            .collect::<Vec<_>>()
    );
    assert_eq!(seq.cx.build.errors, bat.cx.build.errors, "{what}: errors");
    assert_eq!(
        seq.cx.build.shapes.len(),
        bat.cx.build.shapes.len(),
        "{what}: bodies"
    );
    for (a, b) in seq.cx.build.shapes.iter().zip(&bat.cx.build.shapes) {
        assert_eq!(a.feature, b.feature, "{what}");
        assert_eq!(counts(&a.solid), counts(&b.solid), "{what}: counts");
        if b.solid.faces.is_empty() {
            continue; // a wire, as the centre of a slot
        }
        if let Err(d) = kangal_core::kernel::check_solid(&b.solid) {
            panic!("{what}: batched result fails check_solid: {d:?}");
        }
        let va = kangal_core::measure::solid_properties(&a.solid).map(|p| p.volume);
        let vb = kangal_core::measure::solid_properties(&b.solid).map(|p| p.volume);
        match (va, vb) {
            (Some(x), Some(y)) => assert!(rel_close(x, y, 1e-9), "{what}: volume {x} vs {y}"),
            (x, y) => assert_eq!(x.is_some(), y.is_some(), "{what}: volume"),
        }
        let (la, ha) = bbox(&a.solid);
        let (lb, hb) = bbox(&b.solid);
        assert!(
            la.distance(lb) < 1e-9 && ha.distance(hb) < 1e-9,
            "{what}: box {la} {ha} vs {lb} {hb}"
        );
    }
    let (na, nb) = (names(seq), names(bat));
    for (a, b) in na.iter().zip(&nb) {
        same_named(&a.1, &b.1, &format!("{what}: faces"));
        same_named(&a.2, &b.2, &format!("{what}: edges"));
        same_named(&a.3, &b.3, &format!("{what}: vertices"));
    }
}

fn set_param(s: &mut Session, name: &str, text: &str) {
    let r = s.resolve_param(name).expect("the parameter");
    // Bad values fail in both sessions alike; `same` compares that.
    let _ = s.set_parameter(&r, text);
}

/// Edits rows of a feature through its dialog; a refused OK is cancelled.
fn edit(s: &mut Session, f: FeatureId, set: impl FnOnce(&mut Session)) {
    s.click_empty();
    s.activate(f);
    set(s);
    if let Err(e) = try_ok(s) {
        eprintln!("edit refused: {e}");
        s.cancel();
    }
}

fn find(s: &Session, kind: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name.starts_with(kind))
        .unwrap_or_else(|| panic!("no {kind}"))
        .id
}

fn nth(s: &Session, kind: &str, n: usize) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .filter(|f| f.name.starts_with(kind))
        .nth(n)
        .unwrap_or_else(|| panic!("no {kind} {n}"))
        .id
}

/// A Rectangular Pattern of `objects` (none: the current solid) along x
/// and y.
fn rect(s: &mut Session, objects: &[FeatureId], n1: i64, d1: f64, n2: i64, d2: f64) -> FeatureId {
    s.click_empty();
    for (k, o) in objects.iter().enumerate() {
        s.click(*o, k > 0);
    }
    run(s, "rect_pattern");
    activate_box(s, "f_pat_reference1");
    click_named(s, "yz plane");
    integer(s, "f_pat_instances1", n1);
    length(s, "f_pat_spacing1", d1);
    integer(s, "f_pat_instances2", n2);
    if n2 > 1 {
        length(s, "f_pat_spacing2", d2);
        activate_box(s, "f_pat_reference2");
        click_named(s, "zx plane");
    }
    match try_ok(s) {
        Ok(()) => last(s),
        Err(e) => {
            s.cancel();
            panic!("rect pattern: {e}")
        }
    }
}

// ---- the parametric plate: disjoint, touching, overlapping, outside ---------------

#[test]
fn plate_parameters_including_overlapping_and_failing_values() {
    let steps: Vec<Step> = vec![
        Box::new(|s| {
            plate(s);
        }),
        Box::new(|s| set_param(s, "N", "6")),
        Box::new(|s| set_param(s, "W", "200")),
        // Holes d 20 at a spacing of 20 (N = 10 over 180): touching.
        Box::new(|s| set_param(s, "D", "20")),
        Box::new(|s| set_param(s, "N", "10")),
        // Overlapping holes, the pocket and the plate's edges.
        Box::new(|s| set_param(s, "D", "30")),
        Box::new(|s| set_param(s, "D", "90")),
        Box::new(|s| set_param(s, "D", "8")),
        // Holes partly outside the plate (M < D / 2) and wholly outside.
        Box::new(|s| set_param(s, "M", "2")),
        Box::new(|s| set_param(s, "M", "-20")),
        Box::new(|s| set_param(s, "M", "10")),
        Box::new(|s| set_param(s, "T", "0")),
        Box::new(|s| set_param(s, "T", "3")),
        Box::new(|s| set_param(s, "H", "300")),
        Box::new(|s| set_param(s, "H", "80")),
    ];
    let refs: Vec<&dyn Fn(&mut Session)> = steps.iter().map(|b| b.as_ref()).collect();
    both(&refs);
}

/// A chamfer on an instance's edge and a sketch on the plate's top face
/// with an instance edge projected, a pocket from it: what later features
/// read of the instances is the same.
#[test]
fn plate_features_on_instances() {
    both(&[
        &|s| {
            plate(s);
        },
        &|s| {
            // The hole of instance 2 (x = 10 + 100 / 3 at N = 4).
            let x = 10.0 + 100.0 / 3.0;
            chamfer(s, &[v3(x + 4.0, 10.0, 10.0)], 0.5).expect("chamfer on an instance");
        },
        &|s| {
            sketch_on_face(s, v3(5.0, 40.0, 10.0));
            let x = 10.0 + 200.0 / 3.0;
            project_edges(s, &[v3(x - 4.0, 70.0, 10.0)]);
            let c = at(s, v3(x, 55.0, 10.0));
            circle(s, c, 3.0);
            let sk = exit(s);
            pocket(s, sk, 2.0);
        },
        &|s| set_param(s, "N", "5"),
        &|s| set_param(s, "D", "6"),
    ]);
}

// ---- the flange: circular, crowns, removed instances --------------------------------

#[test]
fn flange_counts_crowns_and_removed_instances() {
    both(&[
        &|s| {
            flange(s);
        },
        &|s| {
            let p = find(s, "CircPattern");
            edit(s, p, |s| integer(s, "f_cp_instances", 8));
        },
        &|s| {
            let p = find(s, "CircPattern");
            edit(s, p, |s| {
                integer(s, "f_cp_circles", 2);
                length(s, "f_cp_circle_spacing", 8.0);
            });
        },
        // Crowns closer than a hole: instances of one ray overlap.
        &|s| {
            let p = find(s, "CircPattern");
            edit(s, p, |s| length(s, "f_cp_circle_spacing", 6.0));
        },
        &|s| {
            let p = find(s, "CircPattern");
            edit(s, p, |s| {
                integer(s, "f_pat_instance", 3);
                s.press("f_pat_skip");
            });
        },
        // Bolt holes that run into each other (d 9 at r 45, 40 of them).
        &|s| {
            let p = find(s, "CircPattern");
            edit(s, p, |s| {
                integer(s, "f_cp_circles", 1);
                integer(s, "f_cp_instances", 40);
            });
        },
    ]);
}

// ---- the housing: pads (Add), user pattern, thin walls, keep specifications --------

#[test]
fn housing_bosses_holes_and_windows() {
    both(&[
        &|s| {
            housing(s);
        },
        // Bosses r 5 at a spacing of 10: touching; of 6: overlapping.
        &|s| {
            let p = find(s, "RectPattern");
            edit(s, p, |s| length(s, "f_pat_spacing1", 10.0));
        },
        &|s| {
            let p = find(s, "RectPattern");
            edit(s, p, |s| length(s, "f_pat_spacing1", 6.0));
        },
        &|s| {
            let p = find(s, "RectPattern");
            edit(s, p, |s| {
                length(s, "f_pat_spacing1", 80.0);
                flag(s, "f_pat_keep_specs", true);
            });
        },
        // The window through the front wall, patterned along x: pockets
        // through a thin wall, the last ones partly beyond the box.
        &|s| {
            let w = find(s, "Pocket.2");
            rect(s, &[w], 3, 45.0, 1, 0.0);
        },
        &|s| {
            let u = find(s, "UserPattern");
            edit(s, u, |s| {
                integer(s, "f_pat_instance", 3);
                s.press("f_pat_skip");
            });
        },
    ]);
}

// ---- several features, the current solid, mirror -----------------------------------

#[test]
fn bracket_patterns_of_several_features_of_the_body_and_mirror() {
    both(&[
        &|s| {
            bracket(s);
        },
        // Both counterbored holes, copied 1 mm along x: overlapping copies.
        &|s| {
            let (h1, h2) = (nth(s, "Hole", 0), nth(s, "Hole", 1));
            let p = rect(s, &[h1, h2], 1, 0.0, 1, 0.0);
            edit(s, p, |s| {
                integer(s, "f_pat_instances1", 2);
                length(s, "f_pat_spacing1", 1.0);
            });
        },
        // The rib, a pad: apart (12), touching (6), overlapping (4).
        &|s| {
            let rib = find(s, "Pad.2");
            let _ = rect(s, &[rib], 1, 0.0, 1, 0.0);
        },
        &|s| {
            let p = nth(s, "RectPattern", 1);
            edit(s, p, |s| {
                integer(s, "f_pat_instances2", 3);
                length(s, "f_pat_spacing2", 12.0);
                activate_box(s, "f_pat_reference2");
                click_named(s, "xy plane");
            });
        },
        &|s| {
            let p = nth(s, "RectPattern", 1);
            edit(s, p, |s| length(s, "f_pat_spacing2", 6.0));
        },
        &|s| {
            let p = nth(s, "RectPattern", 1);
            edit(s, p, |s| length(s, "f_pat_spacing2", 4.0));
        },
        // The slot pocket and a hole mirrored together about z = 12.
        &|s| {
            let plane = offset_plane(s, "xy plane", 12.0);
            let slot = find(s, "Pocket.1");
            let hole = nth(s, "Hole", 0);
            s.click_empty();
            s.click(slot, false);
            s.click(hole, true);
            run(s, "part_mirror");
            activate_box(s, "f_mirror_element");
            s.click(plane, false);
            if try_ok(s).is_err() {
                s.cancel();
            }
        },
        // The current solid, side by side along x: apart, then touching.
        &|s| {
            s.click_empty();
            run(s, "rect_pattern");
            s.click(id(s, "yz plane"), false);
            integer(s, "f_pat_instances1", 2);
            length(s, "f_pat_spacing1", 100.0);
            if try_ok(s).is_err() {
                s.cancel();
            }
        },
        &|s| {
            let p = s.cx.doc.state.features.last().unwrap().id;
            edit(s, p, |s| length(s, "f_pat_spacing1", 80.0));
        },
    ]);
}

// ---- seeded random small patterns ------------------------------------------------

/// A small linear congruential generator: the run is the same every time.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() * (hi - lo + 1) as f64) as i64
    }
}

#[test]
fn random_small_patterns_on_the_realistic_parts() {
    let mut rng = Lcg(0x0b1b_e7c4);
    for round in 0..4 {
        // Counts and spacings around the feature's size: apart, touching
        // and overlapping all come up.
        let n1 = rng.int(2, 4);
        let n2 = rng.int(1, 3);
        let d1 = [4.0, 8.0, 9.0, 15.0, 30.0][rng.int(0, 4) as usize];
        let d2 = [5.0, 8.0, 12.0, 25.0][rng.int(0, 3) as usize];
        let part = round % 3;
        eprintln!("round {round}: part {part}, {n1} x {n2}, {d1} / {d2}");
        both(&[
            &|s| match part {
                0 => {
                    plate(s);
                }
                1 => {
                    housing_shell(s);
                }
                _ => {
                    bracket(s);
                }
            },
            &|s| {
                let object = match part {
                    0 => find(s, "Pocket"),
                    1 => find(s, "Hole"),
                    _ => nth(s, "Hole", 1),
                };
                s.click_empty();
                s.click(object, false);
                run(s, "rect_pattern");
                activate_box(s, "f_pat_reference1");
                click_named(s, "yz plane");
                integer(s, "f_pat_instances1", n1);
                length(s, "f_pat_spacing1", d1);
                integer(s, "f_pat_instances2", n2);
                if n2 > 1 {
                    length(s, "f_pat_spacing2", d2);
                    activate_box(s, "f_pat_reference2");
                    click_named(s, if part == 2 { "xy plane" } else { "zx plane" });
                }
                if try_ok(s).is_err() {
                    s.cancel();
                }
            },
        ]);
    }
}

/// Copies that reach into each other are united on their own before they meet
/// the part: round bosses whose tops are one face, then bosses that only
/// touch their neighbours, then bosses apart.
#[test]
fn a_chain_of_overlapping_bosses() {
    let spaced = |s: &mut Session, by: f64| {
        let p = find(s, "RectPattern");
        edit(s, p, |s| length(s, "f_pat_spacing1", by));
    };
    both(&[
        &|s| {
            sketch_on(s, "xy plane");
            rectangle(s, v2(0.0, 0.0), v2(160.0, 40.0));
            let base = exit(s);
            pad(s, base, 10.0);
            sketch_on(s, "xy plane");
            circle(s, v2(15.0, 20.0), 8.0);
            let round = exit(s);
            let boss = pad(s, round, 24.0);
            rect(s, &[boss], 9, 13.0, 1, 0.0);
            assert!(errors(s).is_empty(), "{:?}", errors(s));
        },
        &|s| spaced(s, 16.0),
        &|s| spaced(s, 11.0),
        &|s| spaced(s, 17.0),
    ]);
}

/// Helical slots side by side: their boxes meet, they do not.
#[test]
fn helical_slots_of_a_sleeve() {
    both(&[
        &|s| {
            let slot = slotted_sleeve(s);
            s.cx.doc.add("CircPattern", all_round(slot, 5));
            s.refresh();
            assert!(errors(s).is_empty(), "{:?}", errors(s));
        },
        // An edit of the pattern comes out the same too.
        &|s| {
            let pattern = last(s);
            let slot = id(s, "Slot.1");
            if let Some(f) = s.cx.doc.feature_mut(pattern) {
                f.kind = all_round(slot, 3);
            }
            s.refresh();
        },
    ]);
}
