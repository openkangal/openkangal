// SPDX-License-Identifier: AGPL-3.0-or-later
//! The reference values, OpenKangal side: every case of
//! `tests/reference_values/cases` is built through `Session` the way a user
//! builds it (sketch tools, dialogs, OK), measured, and compared with the
//! recorded values for the same case (`tests/reference_values/reference`).
//!
//! The comparison: volume and area within 1e-6 relative, the centre of gravity
//! within 1e-4 mm, and the counts of faces, edges and vertices, the feature
//! names and the refusals exactly. A case lists the groups where OpenKangal is
//! known to differ under `expected_mismatch`, each with the number of its
//! finding; such a difference keeps the test green, and a listed group that
//! matches again fails it, so that the finding is closed.
//!
//! With `ORACLE_OUT=<dir>` the measurements are written there as JSON.

#[path = "support/parts.rs"]
mod parts;

use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::session::Session;
use kangal_core::{DVec2, DVec3};
use parts::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

kangal_commands::install_for_tests!();

const REL: f64 = 1e-6;
const COG: f64 = 1e-4;

fn values_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference_values")
}

fn load(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn p2(v: &Value) -> DVec2 {
    DVec2::new(f(&v[0]), f(&v[1]))
}

fn p3(v: &Value) -> DVec3 {
    DVec3::new(f(&v[0]), f(&v[1]), f(&v[2]))
}

/// The origin plane whose normal is the model axis `d` (+x, +y or +z).
fn normal_plane(d: DVec3) -> &'static str {
    if d == DVec3::X {
        "yz plane"
    } else if d == DVec3::Y {
        "zx plane"
    } else if d == DVec3::Z {
        "xy plane"
    } else {
        panic!("direction {d} is not +x, +y or +z")
    }
}

/// A row value; a refusal of the value is the feature's refusal.
fn set(s: &mut Session, key: &str, value: FieldValue) -> Result<(), String> {
    s.set_field(key, value);
    match s.error {
        None => Ok(()),
        Some(e) => Err(format!("{key}: {e}")),
    }
}

/// A choice row of an option OpenKangal may not have yet: its absence
/// refuses the step (the case then shows the difference).
fn option_choice(s: &mut Session, key: &str, choice: &str) -> Result<(), String> {
    if !has_row(s, key) {
        return Err(format!("no {key} row"));
    }
    choose(s, key, choice);
    Ok(())
}

/// Is `d` along an axis?
fn is_axis(d: DVec3) -> bool {
    let d = d.normalize();
    [DVec3::X, DVec3::Y, DVec3::Z]
        .iter()
        .any(|a| a.dot(d).abs() > 1.0 - 1e-12)
}

/// A reference line from the origin along `d`, through two points made for
/// it: the line feature.
fn direction_line(s: &mut Session, d: DVec3) -> FeatureId {
    let mut points = Vec::new();
    for p in [DVec3::ZERO, d] {
        s.click_empty();
        run(s, "ref_point");
        length(s, "f_pt_x", p.x);
        length(s, "f_pt_y", p.y);
        length(s, "f_pt_z", p.z);
        ok(s, "direction point");
        points.push(last(s));
    }
    s.click_empty();
    run(s, "ref_line");
    for p in points {
        s.click(p, false);
    }
    ok(s, "direction line");
    last(s)
}

/// A direction slot filled with the origin plane normal to `d` (an axis
/// direction; others are lines made before the dialog opens).
fn direction(s: &mut Session, key: &str, d: DVec3) -> Result<(), String> {
    if !has_row(s, key) {
        return Err(format!("no {key} row"));
    }
    let d = d.normalize();
    let plane = [
        (DVec3::X, "yz plane"),
        (DVec3::Y, "zx plane"),
        (DVec3::Z, "xy plane"),
    ]
    .into_iter()
    .find(|(a, _)| a.dot(d).abs() > 1.0 - 1e-12);
    match plane {
        Some((_, name)) => {
            activate_box(s, key);
            click_named(s, name);
            Ok(())
        }
        None => Err(format!(
            "{key}: only axis directions are supported by the runner"
        )),
    }
}

/// How many dialog rows start with `prefix`.
fn row_count(s: &Session, prefix: &str) -> usize {
    s.dialog().map_or(0, |rows| {
        rows.iter().filter(|f| f.key.starts_with(prefix)).count()
    })
}

/// What one step gave: its feature (none when refused) and a message.
struct Outcome {
    feature: Option<FeatureId>,
    message: String,
}

/// Builds the cases' steps through the session.
struct Builder {
    s: Session,
    /// Step index -> the feature it made.
    made: BTreeMap<usize, FeatureId>,
    /// The sketch plane of the open sketch's face, for face sketches.
    face_z: Option<f64>,
}

impl Builder {
    fn new() -> Self {
        Builder {
            s: Session::new(),
            made: BTreeMap::new(),
            face_z: None,
        }
    }

    /// A sketch point of the case in the open sketch's coordinates: as is
    /// on an origin plane (OpenKangal's xy, yz and zx planes have the
    /// reference sketch axes); on a face parallel to xy, the model x and y.
    fn pt(&self, v: &Value) -> DVec2 {
        let q = p2(v);
        match self.face_z {
            None => q,
            Some(z) => at(&self.s, DVec3::new(q.x, q.y, z)),
        }
    }

    fn sketch(&mut self, step: &Value) -> Outcome {
        if let Some(plane) = step["plane"].as_str() {
            sketch_on(&mut self.s, &format!("{plane} plane"));
            self.face_z = None;
        } else if let Some(k) = step["on"].as_u64() {
            // A plane made by an earlier `plane` step (offset from an
            // origin plane: the same sketch axes).
            let plane = parts::name(&self.s, self.made[&(k as usize)]);
            sketch_on(&mut self.s, &plane);
            self.face_z = None;
        } else {
            let p = p3(&step["face"]);
            sketch_on_face(&mut self.s, p);
            let n = plane(&self.s).normal();
            assert!(
                n.cross(DVec3::Z).length() < 1e-9,
                "face sketches are on faces parallel to xy"
            );
            self.face_z = Some(p.z);
        }
        for el in step["elements"].as_array().unwrap() {
            let (kind, val) = el.as_object().unwrap().iter().next().unwrap();
            match kind.as_str() {
                "polygon" => {
                    let pts: Vec<DVec2> =
                        val.as_array().unwrap().iter().map(|v| self.pt(v)).collect();
                    polygon(&mut self.s, &pts);
                }
                "polyline" => {
                    let pts: Vec<DVec2> =
                        val.as_array().unwrap().iter().map(|v| self.pt(v)).collect();
                    lines(&mut self.s, &pts);
                }
                "line" => {
                    let (a, b) = (self.pt(&val[0]), self.pt(&val[1]));
                    line(&mut self.s, a, b);
                }
                "circle" => {
                    let c = self.pt(&val["center"]);
                    circle(&mut self.s, c, f(&val["radius"]));
                }
                "arc" => {
                    // Centre, start, end: counterclockwise.
                    let (c, a, b) = (
                        self.pt(&val["center"]),
                        self.pt(&val["start"]),
                        self.pt(&val["end"]),
                    );
                    run(&mut self.s, "arc");
                    for p in [c, a, b] {
                        self.s.point(p, SNAP);
                    }
                }
                "axis" => {
                    let (a, b) = (self.pt(&val[0]), self.pt(&val[1]));
                    axis(&mut self.s, a, b);
                }
                other => panic!("unknown sketch element {other}"),
            }
        }
        Outcome {
            feature: Some(exit(&mut self.s)),
            message: String::new(),
        }
    }

    /// OK on the open dialog: the new feature, or the refusal. A feature
    /// that OK accepts but that fails to build is refused too, and taken
    /// away again, as the recorded values have no feature whose update failed.
    fn finish(&mut self, setup: Result<(), String>) -> Outcome {
        let refused = |message: String| Outcome {
            feature: None,
            message,
        };
        if let Err(e) = setup {
            self.s.cancel();
            return refused(e);
        }
        let before = feature_count(&self.s);
        if let Err(e) = try_ok(&mut self.s) {
            self.s.cancel();
            return refused(e);
        }
        if feature_count(&self.s) == before {
            return refused("no feature".into());
        }
        let new = last(&self.s);
        // A feature made with a warning ("removes nothing") is made.
        let build = &self.s.cx.build;
        if let Some(e) = build.error(new).filter(|_| build.failed(new)) {
            run(&mut self.s, "undo");
            return refused(e.to_string());
        }
        Outcome {
            feature: Some(new),
            message: String::new(),
        }
    }

    fn step(&mut self, i: usize, step: &Value) -> Outcome {
        let s = &mut self.s;
        let op = step["op"].as_str().unwrap();
        let out = match op {
            "sketch" => return self.sketch(step),
            "pad" | "pocket" => {
                let sk = self.made[&(i - 1)];
                // A direction off the axes is a line made first, through
                // two points (the recorded case has one too).
                let line = step
                    .get("direction")
                    .map(p3)
                    .filter(|d| !is_axis(*d))
                    .map(|d| direction_line(s, d));
                start_on(s, op, sk);
                let setup = (|| {
                    if step["through"].as_bool() == Some(true) {
                        choose(s, "f_type", "lt_up_to_last");
                    } else if step["up_to_next"].as_bool() == Some(true) {
                        choose(s, "f_type", "lt_up_to_next");
                    } else {
                        let first = step.get("length").or(step.get("depth")).unwrap();
                        set(s, "f_length", FieldValue::Length(f(first)))?;
                    }
                    if let Some(l2) = step.get("length2") {
                        set(s, "f_length2", FieldValue::Length(f(l2)))?;
                    }
                    if step["mirrored"].as_bool() == Some(true) {
                        set(s, "f_mirrored", FieldValue::Bool(true))?;
                    }
                    if step["reverse"].as_bool() == Some(true) {
                        set(s, "f_reversed", FieldValue::Bool(true))?;
                    }
                    // Only an open profile has the row; the flag does nothing
                    // on a closed one (k3_pocket_closed_reverse_side).
                    if step["reverse_side"].as_bool() == Some(true) && has_row(s, "f_reverse_side")
                    {
                        set(s, "f_reverse_side", FieldValue::Bool(true))?;
                    }
                    match (line, step.get("direction")) {
                        (Some(line), _) => {
                            activate_box(s, "f_direction");
                            s.click(line, false);
                        }
                        (None, Some(d)) => direction(s, "f_direction", p3(d))?,
                        (None, None) => {}
                    }
                    Ok(())
                })();
                self.finish(setup)
            }
            "shaft" | "groove" => {
                let sk = self.made[&(i - 1)];
                start_on(s, op, sk);
                let a = step.get("angle").map_or(360.0, f);
                let setup = set(s, "f_first_angle", FieldValue::Angle(a.to_radians()))
                    .and_then(|()| set(s, "f_second_angle", FieldValue::Angle(0.0)));
                self.finish(setup)
            }
            "hole" => {
                s.click_empty();
                run(s, "hole");
                click_face(s, p3(&step["at"]), false);
                let setup = (|| {
                    if step["type"].as_str() == Some("counterbored") {
                        choose(s, "f_hole_type", HOLE_COUNTERBORED);
                        set(
                            s,
                            "f_hole_head_diameter",
                            FieldValue::Length(f(&step["head_diameter"])),
                        )?;
                        set(
                            s,
                            "f_hole_head_depth",
                            FieldValue::Length(f(&step["head_depth"])),
                        )?;
                    }
                    if step["anchor"].as_str() == Some("middle") {
                        option_choice(s, "f_hole_anchor", "ha_middle")?;
                    }
                    if has_row(s, "f_hole_bottom") {
                        choose(s, "f_hole_bottom", "hb_flat");
                    }
                    set(
                        s,
                        "f_hole_diameter",
                        FieldValue::Length(f(&step["diameter"])),
                    )?;
                    set(s, "f_hole_depth", FieldValue::Length(f(&step["depth"])))?;
                    if let Some(d) = step.get("direction") {
                        direction(s, "f_hole_direction", p3(d))?;
                    }
                    if step["reverse"].as_bool() == Some(true) {
                        set(s, "f_reversed", FieldValue::Bool(true))?;
                    }
                    Ok(())
                })();
                self.finish(setup)
            }
            "fillet" | "chamfer" => {
                s.click_empty();
                run(
                    s,
                    if op == "fillet" {
                        "edge_fillet"
                    } else {
                        "edge_chamfer"
                    },
                );
                for p in step["edges"].as_array().unwrap() {
                    click_edge(s, p3(p), true);
                }
                let setup = if op == "fillet" {
                    set(s, "f_fillet_radius", FieldValue::Length(f(&step["radius"]))).and_then(
                        |()| match step.get("propagation").and_then(|p| p.as_str()) {
                            Some("minimal") => {
                                option_choice(s, "f_propagation", "propagation_minimal")
                            }
                            _ => Ok(()),
                        },
                    )
                } else {
                    set(
                        s,
                        "f_chamfer_length1",
                        FieldValue::Length(f(&step["length"])),
                    )
                };
                self.finish(setup)
            }
            "variable_fillet" => {
                // `radii` are imposed at the edge's own vertices, the lower
                // one (by z, then y, then x) first; a closed edge has one
                // vertex and `radii[0]` is the whole rim's radius. `points`
                // are clicks on the edge in the Points box, as a user puts a
                // point on it; one that cannot be imposed (on a closed edge) is
                // refused by the box and the fillet is made without it.
                s.click_empty();
                run(s, "variable_fillet");
                let edge = p3(&step["edge"]);
                click_edge(s, edge, true);
                for q in step["more_edges"].as_array().into_iter().flatten() {
                    click_edge(s, p3(q), true);
                }
                let radii: Vec<f64> = step["radii"].as_array().unwrap().iter().map(f).collect();
                let (body, sub) = edge_at(s, edge);
                let mut ends: Vec<DVec3> = match sub {
                    kangal_core::naming::SubRef::Edge(e) => {
                        let solid = &s.cx.build.shape(body).unwrap().solid;
                        let c = &solid.edges[e];
                        if c.is_closed() {
                            Vec::new()
                        } else {
                            vec![solid.vertices[c.start], solid.vertices[c.end]]
                        }
                    }
                    _ => unreachable!(),
                };
                ends.sort_by(|a, b| (a.z, a.y, a.x).partial_cmp(&(b.z, b.y, b.x)).unwrap());
                let mut setup = set(s, "f_fillet_radius", FieldValue::Length(radii[0]));
                if step["law"].as_str() == Some("linear") {
                    setup = setup.and_then(|()| {
                        option_choice(s, "f_fillet_variation", "w_variation_linear")
                    });
                }
                if !(ends.is_empty() && step["points"].as_array().is_none_or(|p| p.is_empty())) {
                    activate_box(s, "f_fillet_points");
                }
                let mut picked = Vec::new();
                for (k, &v) in ends.iter().enumerate() {
                    click_vertex(s, v, false);
                    picked.push(radii.get(k).copied().unwrap_or(radii[0]));
                }
                for q in step["points"].as_array().into_iter().flatten() {
                    let q = q.as_array().unwrap();
                    let at = DVec3::new(f(&q[0]), f(&q[1]), f(&q[2]));
                    let before = row_count(s, "f_fillet_point_");
                    let (b, e) = edge_at(s, at);
                    s.click_sub_at(b, e, at, false);
                    if row_count(s, "f_fillet_point_") > before {
                        picked.push(f(&q[3]));
                    }
                }
                for (k, r) in picked.into_iter().enumerate() {
                    let key = format!("f_fillet_point_{}", k + 1);
                    setup = setup.and_then(|()| set(s, &key, FieldValue::Length(r)));
                }
                self.finish(setup)
            }
            "shell" => {
                s.click_empty();
                run(s, "shell");
                let setup = set(s, "f_shell_inside", FieldValue::Length(f(&step["inside"])))
                    .and_then(|()| match step.get("outside") {
                        Some(o) => set(s, "f_shell_outside", FieldValue::Length(f(o))),
                        None => Ok(()),
                    });
                for p in step["faces"].as_array().unwrap() {
                    click_face(s, p3(p), false);
                }
                self.finish(setup)
            }
            "draft" => {
                s.click_empty();
                run(s, "draft_angle");
                let setup = set(
                    s,
                    "f_draft_angle_angle",
                    FieldValue::Angle(f(&step["angle"]).to_radians()),
                );
                activate_box(s, "f_draft_angle_neutral");
                click_face(s, p3(&step["neutral"]), false);
                activate_box(s, "f_draft_angle_faces");
                for p in step["faces"].as_array().unwrap() {
                    click_face(s, p3(p), false);
                }
                activate_box(s, "f_draft_angle_pulling");
                click_named(s, normal_plane(p3(&step["pull"])));
                // A limiting element: an origin plane, or a `plane` step.
                let setup = setup.and_then(|()| match step.get("limit") {
                    None => Ok(()),
                    Some(limit) => {
                        if !has_row(s, "f_draft_angle_limit") {
                            return Err("no f_draft_angle_limit row".into());
                        }
                        activate_box(s, "f_draft_angle_limit");
                        match limit.as_str() {
                            Some(plane) => click_named(s, &format!("{plane} plane")),
                            None => {
                                let k = limit.as_u64().unwrap() as usize;
                                s.click(self.made[&k], false);
                            }
                        }
                        set(
                            s,
                            "f_draft_angle_limit_reverse",
                            FieldValue::Bool(step["limit_reverse"].as_bool() == Some(true)),
                        )
                    }
                });
                self.finish(setup)
            }
            "rect_pattern" => {
                let src = self.made[&(step["feature"].as_u64().unwrap() as usize)];
                s.click_empty();
                s.click(src, false);
                run(s, "rect_pattern");
                activate_box(s, "f_pat_reference1");
                let d = match step["direction"].as_str().unwrap() {
                    "x" => DVec3::X,
                    "y" => DVec3::Y,
                    _ => DVec3::Z,
                };
                click_named(s, normal_plane(d));
                integer(s, "f_pat_instances1", step["count"].as_i64().unwrap());
                let setup = set(s, "f_pat_spacing1", FieldValue::Length(f(&step["spacing"])));
                self.finish(setup)
            }
            "body" => {
                s.click_empty();
                run(s, "insert_body");
                let body = s.cx.doc.in_work_body();
                return Outcome {
                    feature: body,
                    message: String::new(),
                };
            }
            "in_work" => {
                let body = match step["body"].as_str() {
                    Some("main") => s.cx.doc.main_body().unwrap(),
                    _ => self.made[&(step["body"].as_u64().unwrap() as usize)],
                };
                s.click_empty();
                s.click(body, false);
                run(s, "define_in_work_object");
                return Outcome {
                    feature: Some(body),
                    message: String::new(),
                };
            }
            "assemble" | "add" | "remove" | "intersect" => {
                let body = self.made[&(step["body"].as_u64().unwrap() as usize)];
                s.click_empty();
                run(s, &format!("boolean_{op}"));
                s.click(body, false);
                self.finish(Ok(()))
            }
            "mirror" => {
                s.click_empty();
                run(s, "part_mirror");
                activate_box(s, "f_mirror_element");
                let plane = format!("{} plane", step["plane"].as_str().unwrap());
                click_named(s, &plane);
                self.finish(Ok(()))
            }
            "surface_extrude" => {
                let sk = self.made[&(i - 1)];
                s.click_empty();
                s.click(sk, false);
                run(s, "gsd_extrude");
                let setup = set(s, "f_gsd_limit1", FieldValue::Length(f(&step["length"])))
                    .and_then(|()| match step.get("length2") {
                        Some(l) => set(s, "f_gsd_limit2", FieldValue::Length(f(l))),
                        None => Ok(()),
                    });
                self.finish(setup)
            }
            "surface_revolve" => {
                let sk = self.made[&(i - 1)];
                s.click_empty();
                s.click(sk, false);
                run(s, "gsd_revolve");
                let a = step.get("angle").map_or(360.0, f);
                let setup = set(s, "f_first_angle", FieldValue::Angle(a.to_radians()));
                self.finish(setup)
            }
            "point" => {
                let p = p3(&step["at"]);
                s.click_empty();
                run(s, "ref_point");
                let setup = set(s, "f_pt_x", FieldValue::Length(p.x))
                    .and_then(|()| set(s, "f_pt_y", FieldValue::Length(p.y)))
                    .and_then(|()| set(s, "f_pt_z", FieldValue::Length(p.z)));
                self.finish(setup)
            }
            "line" => {
                s.click_empty();
                run(s, "ref_line");
                for k in step["points"].as_array().unwrap() {
                    let p = self.made[&(k.as_u64().unwrap() as usize)];
                    self.s.click(p, false);
                }
                self.finish(Ok(()))
            }
            "translate" => {
                s.click_empty();
                run(s, "part_translation");
                choose(s, "f_tr_mode", "tr_mode_point_to_point");
                for k in step["points"].as_array().unwrap() {
                    let p = self.made[&(k.as_u64().unwrap() as usize)];
                    self.s.click(p, false);
                }
                self.finish(Ok(()))
            }
            "rotate" => {
                s.click_empty();
                run(s, "part_rotation");
                let picks: Vec<usize> = if step["mode"].as_str() == Some("three_points") {
                    choose(s, "f_rot_mode", "rot_mode_three_points");
                    step["points"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|k| k.as_u64().unwrap() as usize)
                        .collect()
                } else {
                    choose(s, "f_rot_mode", "rot_mode_two_elements");
                    std::iter::once(&step["axis"])
                        .chain(step["elements"].as_array().unwrap())
                        .map(|k| k.as_u64().unwrap() as usize)
                        .collect()
                };
                for k in picks {
                    let p = self.made[&k];
                    self.s.click(p, false);
                }
                self.finish(Ok(()))
            }
            "join" => {
                s.click_empty();
                run(s, "gsd_join");
                for k in step["elements"].as_array().unwrap() {
                    let e = self.made[&(k.as_u64().unwrap() as usize)];
                    self.s.click(e, false);
                }
                let setup = if step["simplify"].as_bool() == Some(true) {
                    set(&mut self.s, "f_gsd_simplify", FieldValue::Bool(true))
                } else {
                    Ok(())
                };
                self.finish(setup)
            }
            "remove_face" => {
                s.click_empty();
                run(s, "remove_face");
                for p in step["faces"].as_array().unwrap() {
                    click_face(s, p3(p), false);
                }
                if let Some(keep) = step.get("keep").and_then(Value::as_array) {
                    activate_box(s, "f_remove_face_keep");
                    for p in keep {
                        click_face(s, p3(p), false);
                    }
                }
                self.finish(Ok(()))
            }
            "replace_face" => {
                let surface = self.made[&(step["surface"].as_u64().unwrap() as usize)];
                let s = &mut self.s;
                s.click_empty();
                run(s, "replace_face");
                s.click(surface, false);
                for p in step["faces"].as_array().unwrap() {
                    click_face(s, p3(p), false);
                }
                let setup = set(
                    s,
                    "f_replace_face_reverse",
                    FieldValue::Bool(step["reverse"].as_bool() == Some(true)),
                );
                self.finish(setup)
            }
            "solid_combine" => {
                let at = |k: &Value| self.made[&(k.as_u64().unwrap() as usize)];
                let (first, second) = (at(&step["first"]), at(&step["second"]));
                let s = &mut self.s;
                s.click_empty();
                run(s, "solid_combine");
                s.click(first, false);
                s.click(second, false);
                self.finish(Ok(()))
            }
            "plane" => {
                s.click_empty();
                run(s, "ref_plane");
                let plane = format!("{} plane", step["plane"].as_str().unwrap());
                click_named(s, &plane);
                let setup = set(s, "f_pl_offset", FieldValue::Length(f(&step["offset"])));
                self.finish(setup)
            }
            "split" | "surface_split" | "trim" | "thick_surface" | "close_surface" => {
                let at = |k: &Value| self.made[&(k.as_u64().unwrap() as usize)];
                let flag =
                    |k: &str| FieldValue::Bool(step.get(k).and_then(Value::as_bool) == Some(true));
                let (command, picks, flags): (&str, Vec<FeatureId>, Vec<(&str, FieldValue)>) =
                    match op {
                        "split" => (
                            "pd_split",
                            vec![at(&step["cutter"])],
                            vec![("f_pd_split_other", flag("other_side"))],
                        ),
                        "surface_split" => {
                            // One cutter, or several cut in turn (`cutters`).
                            let mut picks = vec![at(&step["element"])];
                            match step.get("cutters").and_then(Value::as_array) {
                                Some(list) => picks.extend(list.iter().map(at)),
                                None => picks.push(at(&step["cutter"])),
                            }
                            (
                                "gsd_split",
                                picks,
                                vec![("f_gsd_split_other", flag("other_side"))],
                            )
                        }
                        "trim" => {
                            let e = step["elements"].as_array().unwrap();
                            let other = |n: usize| {
                                FieldValue::Bool(
                                    step["other"].get(n).and_then(Value::as_bool) == Some(true),
                                )
                            };
                            (
                                "gsd_trim",
                                vec![at(&e[0]), at(&e[1])],
                                vec![
                                    ("f_gsd_trim_other_first", other(0)),
                                    ("f_gsd_trim_other_second", other(1)),
                                ],
                            )
                        }
                        "thick_surface" => (
                            "pd_thick_surface",
                            vec![at(&step["surface"])],
                            vec![
                                (
                                    "f_pd_thick_surface_first",
                                    FieldValue::Length(f(&step["first"])),
                                ),
                                (
                                    "f_pd_thick_surface_second",
                                    FieldValue::Length(step.get("second").map_or(0.0, f)),
                                ),
                                ("f_pd_thick_surface_flip", flag("flip")),
                            ],
                        ),
                        _ => ("pd_close_surface", vec![at(&step["surface"])], vec![]),
                    };
                let s = &mut self.s;
                s.click_empty();
                run(s, command);
                for p in picks {
                    s.click(p, false);
                }
                let setup = flags
                    .into_iter()
                    .try_for_each(|(key, value)| set(s, key, value));
                self.finish(setup)
            }
            "sweep" => {
                // Explicit: the profile, the guide, then the spine (each
                // pick fills the next empty box).
                s.click_empty();
                run(s, "gsd_sweep");
                let setup = option_choice(s, "f_gsd_sweep_type", "opt_sweep_explicit");
                let at = |k: &Value| self.made[&(k.as_u64().unwrap() as usize)];
                let (profile, guide) = (at(&step["profile"]), at(&step["guide"]));
                let spine = step.get("spine").map(at);
                let s = &mut self.s;
                s.click(profile, false);
                s.click(guide, false);
                if let Some(spine) = spine {
                    activate_box(s, "f_gsd_sweep_spine");
                    s.click(spine, false);
                }
                self.finish(setup)
            }
            "multi_sections" => {
                s.click_empty();
                run(s, "gsd_multi_sections");
                let at = |k: &Value| self.made[&(k.as_u64().unwrap() as usize)];
                let sections: Vec<FeatureId> = step["sections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(at)
                    .collect();
                let guides: Vec<FeatureId> = step
                    .get("guides")
                    .and_then(Value::as_array)
                    .map(|g| g.iter().map(at).collect())
                    .unwrap_or_default();
                let s = &mut self.s;
                for f in sections {
                    s.click(f, false);
                }
                if !guides.is_empty() {
                    activate_box(s, "f_gsd_ms_guides");
                    for f in guides {
                        s.click(f, false);
                    }
                }
                self.finish(Ok(()))
            }
            "fill" => {
                s.click_empty();
                run(s, "gsd_fill");
                let at = |k: &Value| self.made[&(k.as_u64().unwrap() as usize)];
                let boundary: Vec<FeatureId> = step["boundary"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(at)
                    .collect();
                let supports: Vec<FeatureId> = step
                    .get("supports")
                    .and_then(Value::as_array)
                    .map(|g| g.iter().map(at).collect())
                    .unwrap_or_default();
                let s = &mut self.s;
                for f in boundary {
                    s.click(f, false);
                }
                let setup = if step["continuity"].as_str() == Some("tangent") {
                    option_choice(s, "f_gsd_fill_continuity", "opt_fill_tangent")
                } else {
                    Ok(())
                };
                if !supports.is_empty() {
                    activate_box(s, "f_gsd_fill_supports");
                    for f in supports {
                        s.click(f, false);
                    }
                }
                self.finish(setup)
            }
            "healing" => {
                s.click_empty();
                run(s, "gsd_healing");
                for k in step["elements"].as_array().unwrap() {
                    let e = self.made[&(k.as_u64().unwrap() as usize)];
                    self.s.click(e, false);
                }
                let setup = match step.get("distance") {
                    Some(d) => set(&mut self.s, "f_gsd_merge", FieldValue::Length(f(d))),
                    None => Ok(()),
                };
                self.finish(setup)
            }
            "parallel_curve" => {
                s.click_empty();
                run(s, "gsd_parallel");
                let curve = self.made[&(step["curve"].as_u64().unwrap() as usize)];
                let s = &mut self.s;
                s.click(curve, false);
                activate_box(s, "f_gsd_support");
                click_named(s, &format!("{} plane", step["support"].as_str().unwrap()));
                let setup = set(s, "f_gsd_offset", FieldValue::Length(f(&step["distance"])))
                    .and_then(|()| {
                        set(
                            s,
                            "f_gsd_reverse",
                            FieldValue::Bool(step["reverse"].as_bool() == Some(true)),
                        )
                    });
                self.finish(setup)
            }
            other => panic!("unknown op {other}"),
        };
        out
    }
}

/// (faces, edges, vertices) counted as topology cells are usually counted: a
/// seam edge (where a periodic face meets itself) is not an edge, and a
/// closed edge (a full circle) has no vertex. OpenKangal keeps both in its
/// B-rep for the face loops; the raw counts are written too.
fn cell_counts(sol: &kangal_core::kernel::brep::Solid) -> (usize, usize, usize) {
    let edges: Vec<_> = sol.edges.iter().filter(|e| !e.seam).collect();
    let vertices: BTreeSet<_> = edges
        .iter()
        .filter(|e| !e.is_closed())
        .flat_map(|e| [e.start, e.end])
        .collect();
    (sol.faces.len(), edges.len(), vertices.len())
}

/// Builds and measures one case: the same record as a reference file.
fn measure_case(name: &str, case: &Value) -> Value {
    let mut b = Builder::new();
    let mut features = Vec::new();
    let steps = case["steps"].as_array().unwrap();
    for (i, step) in steps.iter().enumerate() {
        let op = step["op"].as_str().unwrap();
        let out = b.step(i, step);
        let (status, fname) = match out.feature {
            Some(id) => {
                b.made.insert(i, id);
                ("ok", parts::name(&b.s, id))
            }
            None => ("refused", String::new()),
        };
        features.push(json!({
            "step": i, "op": op, "name": fname, "status": status, "message": out.message,
        }));
    }
    let s = &b.s;
    let (mut volume, mut area, mut cog) = (Value::Null, Value::Null, Value::Null);
    let (mut counts, mut raw) = ((0, 0, 0), (0, 0, 0));
    let target = if case["measure"].as_str() == Some("last") {
        // The last step's result; nothing when that step was refused.
        b.made.get(&(steps.len() - 1)).copied()
    } else {
        s.cx.doc.main_body()
    };
    if let Some(shape) = target.and_then(|t| s.cx.build.shape(t)) {
        let sol = &shape.solid;
        counts = cell_counts(sol);
        raw = parts::counts(sol);
        if case["measure"].as_str() == Some("last") {
            if let Some(p) = kangal_core::measure::sheet_properties(sol) {
                area = json!(p.area);
                cog = json!([p.centroid.x, p.centroid.y, p.centroid.z]);
            }
        } else if let Some(p) = kangal_core::measure::solid_properties(sol) {
            volume = json!(p.volume);
            area = json!(p.area);
            cog = json!([p.centroid.x, p.centroid.y, p.centroid.z]);
        }
    }
    json!({
        "case": name,
        "source": "OpenKangal",
        "features": features,
        "volume": volume,
        "area": area,
        "cog": cog,
        "counts": {"faces": counts.0, "edges": counts.1, "vertices": counts.2},
        "raw_counts": {"faces": raw.0, "edges": raw.1, "vertices": raw.2},
    })
}

fn close(a: &Value, b: &Value, rel: f64) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() <= rel * x.abs().max(y.abs()).max(1.0),
        (None, None) => true,
        _ => false,
    }
}

/// (group, what, reference, OpenKangal) where the two records differ; by the
/// rules at the top of this file.
fn differences(r: &Value, g: &Value) -> Vec<(&'static str, String, String, String)> {
    let mut out = Vec::new();
    let by_step = |v: &Value| -> BTreeMap<u64, Value> {
        v["features"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| (x["step"].as_u64().unwrap(), x.clone()))
            .collect()
    };
    let (rf, gf) = (by_step(r), by_step(g));
    let steps: BTreeSet<u64> = rf.keys().chain(gf.keys()).copied().collect();
    for k in steps {
        let (a, b) = (rf.get(&k), gf.get(&k));
        let label = format!("step {k} {}", a.or(b).unwrap()["op"].as_str().unwrap());
        let sa = a.map_or("-", |x| x["status"].as_str().unwrap());
        let sb = b.map_or("-", |x| x["status"].as_str().unwrap());
        if sa != sb {
            out.push(("status", label, sa.into(), sb.into()));
        } else if sa == "ok" && a.unwrap()["name"] != b.unwrap()["name"] {
            out.push((
                "names",
                label,
                a.unwrap()["name"].to_string(),
                b.unwrap()["name"].to_string(),
            ));
        }
    }
    for key in ["volume", "area"] {
        if !close(&r[key], &g[key], REL) {
            out.push((
                if key == "volume" { "volume" } else { "area" },
                key.into(),
                r[key].to_string(),
                g[key].to_string(),
            ));
        }
    }
    let (rc, gc) = (&r["cog"], &g["cog"]);
    let cog_differs = match (rc.as_array(), gc.as_array()) {
        (Some(a), Some(b)) => a.iter().zip(b).any(|(x, y)| (f(x) - f(y)).abs() > COG),
        (None, None) => false,
        _ => true,
    };
    if cog_differs {
        out.push((
            "cog",
            "centre of gravity".into(),
            rc.to_string(),
            gc.to_string(),
        ));
    }
    for key in ["faces", "edges", "vertices"] {
        if r["counts"][key] != g["counts"][key] {
            out.push((
                "counts",
                key.into(),
                r["counts"][key].to_string(),
                g["counts"][key].to_string(),
            ));
        }
    }
    out
}

#[test]
fn openkangal_agrees_with_the_reference_values_on_every_case() {
    let dir = values_dir();
    let only: Option<BTreeSet<String>> = std::env::var("ORACLE_CASES")
        .ok()
        .map(|v| v.split(',').map(str::to_owned).collect());
    let out_dir = std::env::var_os("ORACLE_OUT").map(PathBuf::from);
    if let Some(o) = &out_dir {
        std::fs::create_dir_all(o).unwrap();
    }
    let mut names: Vec<String> = std::fs::read_dir(dir.join("cases"))
        .unwrap()
        .filter_map(|e| {
            let n = e.unwrap().file_name().into_string().unwrap();
            n.strip_suffix(".json").map(str::to_owned)
        })
        .filter(|n| only.as_ref().is_none_or(|o| o.contains(n)))
        .collect();
    names.sort();
    assert!(
        only.is_some() || names.len() >= 25,
        "there are at least 25 cases"
    );
    let mut problems = Vec::new();
    for name in &names {
        let case = load(&dir.join("cases").join(format!("{name}.json")));
        // A case that only describes a STEP file is not built here:
        // tests/step_import.rs imports the file and compares.
        if case.get("export_step").is_some() {
            continue;
        }
        // A case with no reference values yet is listed, not failed.
        let reference_path = dir.join("reference").join(format!("{name}.json"));
        if !reference_path.exists() {
            eprintln!("{name}: no reference values yet, skipped");
            continue;
        }
        let reference = load(&reference_path);
        let got = match std::panic::catch_unwind(|| measure_case(name, &case)) {
            Ok(v) => v,
            Err(e) => {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                problems.push(format!("{name}: the case could not be built: {msg}"));
                continue;
            }
        };
        if let Some(o) = &out_dir {
            let text = serde_json::to_string_pretty(&got).unwrap() + "\n";
            std::fs::write(o.join(format!("{name}.json")), text).unwrap();
        }
        // A step the reference refuses must be refused here too: a status
        // difference fails unless a finding lists it.
        let allowed: BTreeSet<&str> = case["expected_mismatch"]
            .as_object()
            .map(|m| {
                m.values()
                    .flat_map(|g| g.as_array().unwrap().iter().map(|x| x.as_str().unwrap()))
                    .collect()
            })
            .unwrap_or_default();
        let diffs = differences(&reference, &got);
        for (group, what, a, b) in &diffs {
            if !allowed.contains(group) {
                problems.push(format!("{name}: {what}: reference {a}, OpenKangal {b}"));
            }
        }
        let seen: BTreeSet<&str> = diffs.iter().map(|d| d.0).collect();
        for group in allowed.difference(&seen) {
            problems.push(format!(
                "{name}: {group} is listed as an expected mismatch but matches now: close its finding"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "reference values:\n  {}",
        problems.join("\n  ")
    );
}
