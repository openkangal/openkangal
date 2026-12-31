// SPDX-License-Identifier: AGPL-3.0-or-later
//! Topological naming under edits (docs/design/naming.md): edges on faces
//! merged with coplanar faces keep their own names when a pattern's count
//! changes, an edge a later cut splits resolves to all its pieces, and a
//! reference that is lost leaves out only itself, named in the feature's note
//! (`body::Lost`), for fillets, chamfers, drafts, shells and thicknesses.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::naming::{SubName, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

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

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// A closed polygon sketched on the xy plane.
fn sketch_xy(s: &mut Session, polygon: &[DVec2]) -> FeatureId {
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
    assert!(s.run("exit_sketch"));
    id
}

fn extrude(s: &mut Session, command: &str, length: f64) -> FeatureId {
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    last(s)
}

fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

fn volume(s: &Session) -> f64 {
    let shape = &s.cx.build.shapes[0];
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    crate::measure::solid_properties(&shape.solid)
        .expect("measurable")
        .volume
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn no_errors(s: &Session) {
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(s));
}

fn errors(s: &Session) -> Vec<String> {
    s.cx.build
        .errors
        .iter()
        .map(|(f, _)| {
            s.cx.build
                .error_text(crate::i18n::Lang::En, *f)
                .unwrap_or_default()
        })
        .collect()
}

/// The edges of the first shape whose points all pass `on`.
fn edges_where(s: &Session, on: impl Fn(DVec3) -> bool) -> Vec<usize> {
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.edges.len())
        .filter(|&e| {
            let edge = &solid.edges[e];
            (0..=8).all(|k| on(edge.eval(edge.t0 + (edge.t1 - edge.t0) * f64::from(k) / 8.0)))
        })
        .collect()
}

/// The volume of the part with `feature` deactivated (the dress-up's own
/// change of volume is the difference).
fn without(s: &Session, feature: FeatureId) -> f64 {
    let mut doc = s.cx.doc.clone();
    doc.feature_mut(feature).unwrap().deactivated = true;
    let built = crate::build::build(&doc);
    crate::measure::solid_properties(&built.shapes[0].solid)
        .expect("measurable")
        .volume
}

/// A dress-up `command` (`field` = `value`) on the edges `edges` of the
/// first shape, picked one by one in the view.
fn dress(s: &mut Session, command: &str, field: &str, value: f64, edges: &[usize]) -> FeatureId {
    s.click_empty();
    assert!(s.run(command));
    let body = s.cx.build.shapes[0].feature;
    for &e in edges {
        s.click_sub(body, SubRef::Edge(e), true);
    }
    s.set_field(field, FieldValue::Length(value));
    s.ok();
    assert_eq!(s.error, None, "{command}");
    last(s)
}

const FIN_H: f64 = 20.0;

/// A small finned plate: a plate 100 x 80 x 6, a fin 2 x 80 x 20 at its -x end,
/// a rectangular pattern of `n` fins with the last one flush with the +x end
/// (spacing 98 / (n - 1)). The end fins' outer sides, and every fin's ends,
/// merge with the coplanar sides of the plate.
fn heat_sink(n: i64) -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch_xy(
        &mut s,
        &[
            v(-50.0, -40.0),
            v(50.0, -40.0),
            v(50.0, 40.0),
            v(-50.0, 40.0),
        ],
    );
    extrude(&mut s, "pad", 6.0);
    sketch_xy(
        &mut s,
        &[
            v(-50.0, -40.0),
            v(-48.0, -40.0),
            v(-48.0, 40.0),
            v(-50.0, 40.0),
        ],
    );
    let fin = extrude(&mut s, "pad", 6.0 + FIN_H);
    s.click_empty();
    s.click(fin, false);
    assert!(s.run("rect_pattern"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_pat_instances1", int(n));
    s.set_field("f_pat_spacing1", FieldValue::Length(98.0 / (n - 1) as f64));
    s.ok();
    assert_eq!(s.error, None);
    no_errors(&s);
    let pattern = last(&s);
    (s, pattern)
}

/// The four top edges of every fin.
fn fin_tops(s: &Session) -> Vec<usize> {
    edges_where(s, |p| (p.z - 6.0 - FIN_H).abs() < 1e-9)
}

fn set_fins(s: &mut Session, pattern: FeatureId, n: i64) {
    s.activate(pattern);
    s.set_field("f_pat_instances1", int(n));
    s.set_field("f_pat_spacing1", FieldValue::Length(98.0 / (n - 1) as f64));
    s.ok();
    assert_eq!(s.error, None);
}

/// The outer top edge of the last fin lies on the fin's side merged with the
/// plate's +x side. It is named by the fin's own side, so more fins (the fin no
/// longer at the end) or fewer keep it; a fillet and a chamfer on every fin's
/// top edges follow, and the fins a smaller count removes are the only edges
/// left out, named in the note.
#[test]
fn fin_edges_on_merged_sides_survive_count_changes() {
    for (command, field, value) in [
        ("edge_fillet", "f_fillet_radius", 0.5),
        ("edge_chamfer", "f_chamfer_length1", 0.5),
    ] {
        let (mut s, pattern) = heat_sink(6);
        let tops = fin_tops(&s);
        assert_eq!(tops.len(), 24);
        // The last fin's outer top edge is named by its own faces.
        let outer = edges_where(&s, |p| {
            (p.x - 50.0).abs() < 1e-9 && (p.z - 6.0 - FIN_H).abs() < 1e-9
        });
        let SubName::Edge(name) = s.cx.build.shapes[0].edge_name(outer[0]) else {
            unreachable!()
        };
        assert!(name.faces.iter().all(|f| f.feature == pattern), "{name:?}");
        let dressed = dress(&mut s, command, field, value, &tops);
        no_errors(&s);
        let per_fin = (without(&s, dressed) - volume(&s)) / 6.0;
        assert!(per_fin > 1e-3, "{command} removed material");
        // More fins: the first six keep their dress-up, the last one now
        // in the middle.
        set_fins(&mut s, pattern, 9);
        no_errors(&s);
        assert!(close(without(&s, dressed) - volume(&s), 6.0 * per_fin));
        // Fewer: fins 5 and 6 are gone; the dress-up stays on 1 to 4 and
        // names the 8 lost edges.
        set_fins(&mut s, pattern, 4);
        assert_eq!(s.cx.build.error(dressed), Some("err_ref_left_out"));
        let text =
            s.cx.build
                .error_text(crate::i18n::Lang::En, dressed)
                .unwrap();
        assert_eq!(text.matches("instance 5").count(), 8, "{text}");
        assert_eq!(text.matches("instance 6").count(), 8, "{text}");
        assert!(close(without(&s, dressed) - volume(&s), 4.0 * per_fin));
        assert_eq!(s.cx.build.errors.len(), 1);
        // Back to six: whole again; saved and opened, the same.
        set_fins(&mut s, pattern, 6);
        no_errors(&s);
        let text = s.document_text();
        let mut t = Session::new();
        assert!(t.opened(&text, None));
        no_errors(&t);
        assert!(close(volume(&t), volume(&s)));
        // Undo the count changes one by one.
        assert!(s.run("undo"));
        assert_eq!(s.cx.build.error(dressed), Some("err_ref_left_out"));
        assert!(s.run("undo"));
        no_errors(&s);
    }
}

/// A block 100 x 40 x 10, a pocket 10 x 20 x 4 deep in the middle of its
/// top, then `command` on the block's front top edge.
fn notched_block(command: &str, field: &str, value: f64) -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    sketch_xy(
        &mut s,
        &[
            v(-50.0, -20.0),
            v(50.0, -20.0),
            v(50.0, 20.0),
            v(-50.0, 20.0),
        ],
    );
    extrude(&mut s, "pad", 10.0);
    let top = edges_where(&s, |p| {
        (p.z - 10.0).abs() < 1e-9 && (p.y + 20.0).abs() < 1e-9
    });
    assert_eq!(top.len(), 1);
    let sketch = pocket_on_top(&mut s, [(-5.0, -10.0), (5.0, 10.0)], 4.0);
    let dressed = dress(&mut s, command, field, value, &top);
    no_errors(&s);
    (s, sketch, dressed)
}

/// A rectangular pocket `depth` deep from the block's top (z = 10), the
/// rectangle from corner `[lo, hi]` in x and y. Returns its sketch.
fn pocket_on_top(s: &mut Session, [lo, hi]: [(f64, f64); 2], depth: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let body = s.cx.build.shapes[0].feature;
    let face = (0..s.cx.build.shapes[0].solid.faces.len())
        .find(|&f| {
            s.cx.build.shapes[0].solid.faces[f]
                .plane()
                .is_some_and(|p| p.normal().abs_diff_eq(DVec3::Z, 1e-12) && p.origin.z > 9.0)
        })
        .unwrap();
    s.click_sub(body, SubRef::Face(face), false);
    let sketch = s.cx.active_sketch.expect("the top was accepted");
    let plane = s.cx.sketch_plane(sketch).unwrap();
    let at = |x: f64, y: f64| plane.project(DVec3::new(x, y, 10.0));
    let corners = [
        at(lo.0, lo.1),
        at(hi.0, lo.1),
        at(hi.0, hi.1),
        at(lo.0, hi.1),
    ];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: corners[i],
            b: corners[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    extrude(s, "pocket", depth);
    sketch
}

/// Moves the pocket's near side from y = `from` to `y` (in the part).
fn move_notch(s: &mut Session, sketch: FeatureId, from: f64, y: f64) {
    let plane = s.cx.sketch_plane(sketch).unwrap();
    let from = plane.project(DVec3::new(0.0, from, 10.0)).y;
    let to = plane.project(DVec3::new(0.0, y, 10.0)).y;
    s.cx.doc.checkpoint();
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for e in &mut sk.elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if (p.y - from).abs() < 1e-9 {
                    p.y = to;
                }
            }
        }
    }
    s.rebuild();
}

/// A fillet or chamfer on an edge that a cut made earlier in the tree splits
/// once it reaches the edge: both pieces are dressed, and the edge is
/// whole again when the cut moves back.
#[test]
fn an_edge_split_by_an_earlier_cut_is_dressed_on_every_piece() {
    // Removed along a length of edge: a quarter round's corner, a
    // triangle.
    for (command, field, value, area) in [
        (
            "edge_fillet",
            "f_fillet_radius",
            2.0,
            (1.0 - PI / 4.0) * 4.0,
        ),
        ("edge_chamfer", "f_chamfer_length1", 2.0, 2.0),
    ] {
        let (mut s, sketch, dressed) = notched_block(command, field, value);
        assert!(close(without(&s, dressed) - volume(&s), area * 100.0));
        // The pocket now cuts through the front face, splitting the edge.
        move_notch(&mut s, sketch, -10.0, -25.0);
        no_errors(&s);
        let pieces = edges_where(&s, |p| {
            (p.z - 10.0).abs() < 1e-9 && (p.y + 20.0).abs() < 1e-9
        });
        assert!(pieces.is_empty(), "both pieces are dressed: {pieces:?}");
        assert!(close(without(&s, dressed) - volume(&s), area * 90.0));
        // Saved and opened, the same.
        let text = s.document_text();
        let mut t = Session::new();
        assert!(t.opened(&text, None));
        no_errors(&t);
        assert!(close(volume(&t), volume(&s)));
        // Back inside: one edge again.
        move_notch(&mut s, sketch, -25.0, -10.0);
        no_errors(&s);
        assert!(close(without(&s, dressed) - volume(&s), area * 100.0));
    }
}

/// Only the pieces of the referenced edge: a dress-up on the left half of
/// an edge already split stays on it when the cut that split it widens.
#[test]
fn a_piece_of_a_split_edge_stays_one_piece_when_the_cut_changes() {
    let mut s = Session::new();
    sketch_xy(
        &mut s,
        &[
            v(-50.0, -20.0),
            v(50.0, -20.0),
            v(50.0, 20.0),
            v(-50.0, 20.0),
        ],
    );
    extrude(&mut s, "pad", 10.0);
    // A slot through the front face splits the front top edge.
    pocket_on_top(&mut s, [(-5.0, -25.0), (5.0, 0.0)], 4.0);
    let left = edges_where(&s, |p| {
        (p.z - 10.0).abs() < 1e-9 && (p.y + 20.0).abs() < 1e-9 && p.x < 0.0
    });
    assert_eq!(left.len(), 1);
    let dressed = dress(&mut s, "edge_fillet", "f_fillet_radius", 2.0, &left);
    let area = (1.0 - PI / 4.0) * 4.0;
    assert!(close(without(&s, dressed) - volume(&s), area * 45.0));
    // The right piece is still sharp.
    let right = |s: &Session| {
        edges_where(s, |p| {
            (p.z - 10.0).abs() < 1e-9 && (p.y + 20.0).abs() < 1e-9 && p.x > 0.0
        })
    };
    assert_eq!(right(&s).len(), 1);
    // A longer block: both pieces grow, the fillet stays on the left one.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    no_errors(&t);
    assert_eq!(right(&t).len(), 1);
}

/// A reference to a face of a feature that is deactivated is the only one
/// left out of a fillet, a draft, a shell and a thickness: each is made
/// with the rest and names it (the update error on an edge or face not
/// found); with every reference lost it fails.
#[test]
fn a_lost_reference_leaves_out_only_itself() {
    // A block with a boss on its top.
    let build = || {
        let mut s = Session::new();
        sketch_xy(
            &mut s,
            &[
                v(-50.0, -20.0),
                v(50.0, -20.0),
                v(50.0, 20.0),
                v(-50.0, 20.0),
            ],
        );
        let block = extrude(&mut s, "pad", 10.0);
        sketch_xy(
            &mut s,
            &[
                v(-10.0, -10.0),
                v(10.0, -10.0),
                v(10.0, 10.0),
                v(-10.0, 10.0),
            ],
        );
        let boss = extrude(&mut s, "pad", 30.0);
        (s, block, boss)
    };
    let deactivate = |s: &mut Session, f: FeatureId| {
        s.click_empty();
        s.click(f, false);
        assert!(s.run("deactivate"));
        if s.active_id().is_some() {
            // The dress-up is left active (Deactivate without its
            // children).
            s.set_field("f_deact_all", FieldValue::Bool(false));
            s.ok();
        }
        assert!(s.cx.doc.feature(f).unwrap().deactivated);
    };
    // Fillet: an edge of the block's front top and the boss's front top.
    let (mut s, _, boss) = build();
    let block_edge = edges_where(&s, |p| {
        (p.z - 10.0).abs() < 1e-9 && (p.y + 20.0).abs() < 1e-9
    });
    let boss_edge = edges_where(&s, |p| {
        (p.z - 30.0).abs() < 1e-9 && (p.y + 10.0).abs() < 1e-9
    });
    let edges = [block_edge[0], boss_edge[0]];
    let fillet = dress(&mut s, "edge_fillet", "f_fillet_radius", 1.0, &edges);
    no_errors(&s);
    deactivate(&mut s, boss);
    assert_eq!(s.cx.build.error(fillet), Some("err_ref_left_out"));
    let area = (1.0 - PI / 4.0) * 1.0;
    assert!(close(without(&s, fillet) - volume(&s), area * 100.0));
    let text =
        s.cx.build
            .error_text(crate::i18n::Lang::En, fillet)
            .unwrap();
    assert!(text.contains("Pad.2"), "{text}");
    // Only the boss's edge: everything lost, it fails.
    let (mut s, _, boss) = build();
    let boss_edge = edges_where(&s, |p| {
        (p.z - 30.0).abs() < 1e-9 && (p.y + 10.0).abs() < 1e-9
    });
    let fillet = dress(&mut s, "edge_fillet", "f_fillet_radius", 1.0, &boss_edge);
    deactivate(&mut s, boss);
    assert_eq!(s.cx.build.error(fillet), Some("err_dress_up_edges_lost"));
    // Chamfer: the same, one edge kept.
    let (mut s, _, boss) = build();
    let block_edge = edges_where(&s, |p| {
        (p.z - 10.0).abs() < 1e-9 && (p.y + 20.0).abs() < 1e-9
    });
    let boss_edge = edges_where(&s, |p| {
        (p.z - 30.0).abs() < 1e-9 && (p.y + 10.0).abs() < 1e-9
    });
    let chamfer = dress(
        &mut s,
        "edge_chamfer",
        "f_chamfer_length1",
        1.0,
        &[block_edge[0], boss_edge[0]],
    );
    deactivate(&mut s, boss);
    assert_eq!(s.cx.build.error(chamfer), Some("err_ref_left_out"));
    assert!(close(without(&s, chamfer) - volume(&s), 0.5 * 100.0));
    // Faces: the block's front and the boss's top, the boss deactivated.
    let face_where = |s: &Session, normal: DVec3, at: f64| {
        let solid = &s.cx.build.shapes[0].solid;
        (0..solid.faces.len())
            .find(|&f| {
                solid.faces[f].plane().is_some_and(|p| {
                    p.normal().abs_diff_eq(normal, 1e-12)
                        && (p.origin.dot(normal) - at).abs() < 1e-9
                })
            })
            .unwrap()
    };
    let pick = |s: &mut Session, faces: &[usize]| {
        let body = s.cx.build.shapes[0].feature;
        for &f in faces {
            s.click_sub(body, SubRef::Face(f), false);
        }
    };
    let block_only = 100.0 * 40.0 * 10.0;
    // Shell 1 thick without the front: an open box.
    let open_box = block_only - 98.0 * 39.0 * 8.0;
    let (mut s, _, boss) = build();
    let faces = [
        face_where(&s, -DVec3::Y, 20.0),
        face_where(&s, DVec3::Z, 30.0),
    ];
    s.click_empty();
    assert!(s.run("shell"));
    s.set_field("f_shell_inside", FieldValue::Length(1.0));
    pick(&mut s, &faces);
    s.ok();
    no_errors(&s);
    let shell = last(&s);
    deactivate(&mut s, boss);
    assert_eq!(s.cx.build.error(shell), Some("err_ref_left_out"));
    assert!(close(volume(&s), open_box), "{}", volume(&s));
    // Thickness 1 on the same two faces: the front alone grows.
    let (mut s, _, boss) = build();
    let faces = [
        face_where(&s, -DVec3::Y, 20.0),
        face_where(&s, DVec3::Z, 30.0),
    ];
    s.click_empty();
    assert!(s.run("thickness"));
    s.set_field("f_thickness_value", FieldValue::Length(1.0));
    pick(&mut s, &faces);
    s.ok();
    no_errors(&s);
    let thickness = last(&s);
    deactivate(&mut s, boss);
    assert_eq!(s.cx.build.error(thickness), Some("err_ref_left_out"));
    assert!(
        close(volume(&s), block_only + 100.0 * 10.0),
        "{}",
        volume(&s)
    );
    // Draft: the block's front and the boss's front, neutral the xy plane.
    let (mut s, _, boss) = build();
    let faces = [
        face_where(&s, -DVec3::Y, 20.0),
        face_where(&s, -DVec3::Y, 10.0),
    ];
    s.click_empty();
    assert!(s.run("draft_angle"));
    s.set_field(
        "f_draft_angle_neutral",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    pick(&mut s, &faces);
    s.ok();
    no_errors(&s);
    let draft = last(&s);
    deactivate(&mut s, boss);
    assert_eq!(s.cx.build.error(draft), Some("err_ref_left_out"));
    // Only the front of the block tapers: a wedge 10 high, 10 tan(5°) deep.
    let wedge = 0.5 * 10.0 * 10.0 * 5f64.to_radians().tan() * 100.0;
    assert!(
        close((block_only - volume(&s)).abs(), wedge),
        "{}",
        volume(&s)
    );
}

/// A whole part: the notched block with a 2 mm fillet
/// on its front top edge, the notch moved out through the front so the
/// edge is split (its name carries its ends).
fn whole_part() -> Session {
    let (mut s, sketch, _) = notched_block("edge_fillet", "f_fillet_radius", 2.0);
    move_notch(&mut s, sketch, -10.0, -25.0);
    no_errors(&s);
    s
}

#[test]
fn a_saved_part_keeps_the_ends_of_its_edge() {
    let t = whole_part();
    let text = t.document_text();
    assert!(text.contains("\"ends\""));
    let mut s = Session::new();
    assert!(s.opened(&text, None));
    no_errors(&s);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert!(close(volume(&s), volume(&t)));
}
