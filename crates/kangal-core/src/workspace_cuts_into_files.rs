// SPDX-License-Identifier: AGPL-3.0-or-later
//! The holes of a product put into the files of its parts
//! (docs/design/product-cuts.md, "Into the files"): each part gets an ordinary
//! Hole where the product had drilled it, and the product no longer drills it.
//! All parts or none.

use super::Workspace;
use crate::command::FieldValue;
use crate::doc::{FeatureId, HoleType, LimitType};
use crate::naming::SubRef;
use crate::product_cuts::{CutTarget, PartHere, ProductCut};
use crate::variant::document_of;
use glam::DVec3;
use kangal_kernel::geom::Ray;

/// A hole to make in a part, in its own frame.
#[derive(Clone, Debug)]
struct Hole {
    body: FeatureId,
    face: usize,
    at: DVec3,
    target: CutTarget,
}

/// Two holes this close, mm, are the same.
const SAME: f64 = 1e-6;

impl Hole {
    fn is(&self, other: &Hole) -> bool {
        let (a, b) = (&self.target, &other.target);
        self.at.distance(other.at) <= SAME
            && self.face == other.face
            && self.body == other.body
            && (a.diameter, a.depth, a.head) == (b.diameter, b.depth, b.head)
    }
}

/// The holes `target` asks for in `part`. Refused where the drill does not
/// begin square on a flat face: a hole of a part begins on one.
fn holes(part: &PartHere, cut: &ProductCut, target: &CutTarget) -> Result<Vec<Hole>, &'static str> {
    let back = part.at.inverse();
    let dir = back.vector(cut.dir()).normalize();
    let mut out = Vec::new();
    for p in &cut.points {
        let ray = Ray {
            origin: back.point(DVec3::from_array(*p)) - dir,
            dir,
        };
        let hits = part.shapes.iter().filter_map(|s| {
            let (t, tri) = s.index.raycast(&s.mesh, &ray)?;
            Some((t, s, s.mesh.tri(tri).face as usize))
        });
        let Some((_, shape, face)) = hits.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            continue;
        };
        let surface = &shape.solid.faces[face];
        let plane = surface.plane().ok_or("err_pcut_face")?;
        let out_of = plane.normal();
        if out_of.cross(dir).length() > 1e-9 {
            return Err("err_pcut_face");
        }
        let way = (plane.origin - ray.origin).dot(dir);
        out.push(Hole {
            body: shape.feature,
            face,
            at: ray.origin + dir * way,
            target: target.clone(),
        });
    }
    match out.is_empty() {
        true => Err("err_pcut_missed"),
        false => Ok(out),
    }
}

impl Workspace {
    /// Cuts asked to go into the files, carried out once the products show
    /// them. True when something was asked for.
    pub(super) fn apply_cuts_into_files(&mut self) -> bool {
        let mut asked = false;
        for j in 0..self.docs.len() {
            let live = &mut self.docs[j].session.cx.constraints;
            let Some(id) = live.cut_into_files.take() else {
                continue;
            };
            asked = true;
            let product = self.docs[j].session.cx.doc.product();
            let Some(cut) = product.and_then(|p| p.cut(id)).cloned() else {
                continue;
            };
            match self.cut_into_files(j, &cut) {
                Ok(names) => {
                    let s = &mut self.docs[j].session;
                    s.cx.doc.checkpoint();
                    if let Some(p) = s.cx.doc.product_mut() {
                        p.remove_cuts(&[id]);
                    }
                    s.cx.selection.clear();
                    s.cx.note = Some(("note_pcut_in_files", names.join(", ")));
                    s.take_note();
                    s.product_edited(None);
                }
                // The product keeps its hole.
                Err(why) => self.docs[j].session.error = Some(why),
            }
        }
        asked
    }

    /// The names of the parts that got holes.
    fn cut_into_files(&mut self, j: usize, cut: &ProductCut) -> Result<Vec<String>, &'static str> {
        let here = self.docs[j].session.cx.constraints.here.clone();
        // What each document gets, asked for by every instance of it alike.
        let mut wanted: Vec<(usize, Vec<Hole>)> = Vec::new();
        let mut names = Vec::new();
        for target in &cut.targets {
            let part = here.iter().find(|h| h.path == target.path);
            let part = part.ok_or("err_pcut_not_open")?;
            // What a row or a version of a file shows is not a file.
            if crate::variant::is_variant(&part.document) {
                return Err("err_pcut_variant");
            }
            let k = self
                .index_permanent(&part.document)
                .ok_or("err_pcut_not_open")?;
            let holes = holes(part, cut, target)?;
            names.push(part.name.clone());
            match wanted.iter().find(|w| w.0 == k) {
                None => wanted.push((k, holes)),
                Some((_, before)) => {
                    let alike = before.len() == holes.len()
                        && holes.iter().all(|h| before.iter().any(|b| b.is(h)));
                    if !alike {
                        return Err("err_pcut_two_ways");
                    }
                }
            }
        }
        let drilled = |h: &PartHere| cut.targets.iter().any(|t| t.path == h.path);
        for (k, _) in &wanted {
            let id = &self.docs[*k].session.cx.doc.meta.id;
            if here
                .iter()
                .any(|h| document_of(&h.document) == id && !drilled(h))
            {
                return Err("err_pcut_two_ways");
            }
        }
        for (k, _) in &wanted {
            let s = &mut self.docs[*k].session;
            if s.refuses_edit() {
                s.error = None;
                return Err("err_pcut_read_only");
            }
            if s.active_id().is_some() || s.cx.active_sketch.is_some() {
                return Err("err_pcut_busy");
            }
        }
        let mut done: Vec<usize> = Vec::new();
        for (k, list) in &wanted {
            for hole in list {
                if self.make_hole(*k, hole) {
                    done.push(*k);
                    continue;
                }
                for k in done.iter().rev() {
                    self.docs[*k].session.run("undo");
                }
                return Err("err_pcut_hole");
            }
        }
        Ok(names)
    }

    /// Makes `hole` in document `k` with the Hole command, one undo step.
    fn make_hole(&mut self, k: usize, hole: &Hole) -> bool {
        let s = &mut self.docs[k].session;
        s.click_empty();
        if !s.run("hole") {
            return false;
        }
        // The number a face has may have changed with the hole before.
        let face = s.cx.build.shapes.iter().find(|x| x.feature == hole.body);
        let face = face.and_then(|x| {
            let on = |f: &usize| {
                let of = &x.solid.faces[*f];
                of.plane().is_some_and(|p| {
                    let away = (hole.at - p.origin).dot(p.normal());
                    away.abs() <= SAME
                })
            };
            Some(hole.face)
                .filter(on)
                .or_else(|| (0..x.solid.faces.len()).find(on))
        });
        let Some(face) = face else {
            s.cancel();
            return false;
        };
        s.click_sub_at(hole.body, SubRef::Face(face), hole.at, false);
        let pick = |selected| FieldValue::Choice {
            options: &[],
            selected,
        };
        let kind = |k: HoleType| HoleType::ALL.iter().position(|x| *x == k).unwrap_or(0);
        let limit = |k: LimitType| LimitType::ALL.iter().position(|x| *x == k).unwrap_or(0);
        let t = &hole.target;
        s.set_field("f_hole_type", pick(kind(HoleType::Simple)));
        s.set_field("f_hole_screw", pick(0));
        s.set_field("f_hole_diameter", FieldValue::Length(t.diameter));
        if let Some([wide, deep]) = t.head {
            s.set_field("f_hole_type", pick(kind(HoleType::Counterbored)));
            s.set_field("f_hole_head_diameter", FieldValue::Length(wide));
            s.set_field("f_hole_head_depth", FieldValue::Length(deep));
        }
        match t.depth {
            Some(depth) => {
                s.set_field("f_hole_extension", pick(limit(LimitType::Dimension)));
                s.set_field("f_hole_depth", FieldValue::Length(depth));
                // The point of a drill.
                s.set_field("f_hole_bottom", pick(1));
                let point = 118f64.to_radians();
                s.set_field("f_hole_bottom_angle", FieldValue::Angle(point));
            }
            None => s.set_field("f_hole_extension", pick(limit(LimitType::UpToLast))),
        }
        s.ok();
        let made = s.error.is_none() && s.active_id().is_none();
        if !made {
            s.cancel();
            s.error = None;
        }
        made
    }
}
