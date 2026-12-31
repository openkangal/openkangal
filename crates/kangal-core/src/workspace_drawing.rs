// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawings in the workspace (docs/design/drafting.md): File > New
//! Drawing, keeping every drawing's view of the open parts and products
//! current (their solids and fingerprints, `drawing_source.rs`), looking
//! for the documents its views show that are not open, handing a plane
//! picked in a 3D window to the drawing's Front View (going back to
//! the drawing once the plane is picked), and writing where the shown
//! documents are into the drawing when it is saved.

use super::assembly::link_of;
use super::variants::to_document;
use super::{DocumentId, Workspace};
use crate::command::Pick;
use crate::drawing::{Link, LinkKind};
use crate::drawing_source::{Picked, Resolved, Sources};
use crate::product;
use crate::transformation::{item_geometry, Geometry};
use std::sync::Arc;

/// The cosmetic threads of a part's update: its Thread/Tap features and
/// the copies patterns made of them, then the threads of its threaded
/// holes (`hole_threads`).
pub(super) fn threads_of(
    doc: &crate::doc::Document,
    build: &crate::build::Build,
) -> Vec<kangal_kernel::hlr::ThreadCylinder> {
    let mut out = tap_threads(build);
    out.extend(hole_threads(doc, build));
    out
}

/// The extent of face `index` of `solid` along `(origin, axis)`.
fn face_extent(
    solid: &kangal_kernel::brep::Solid,
    index: usize,
    origin: glam::DVec3,
    axis: glam::DVec3,
) -> (f64, f64) {
    let found = kangal_kernel::extents::faces_along(solid, &[index], &[axis]);
    let [lo, hi] = found.map_or([0.0; 2], |(spans, _)| spans[0]);
    let from = origin.dot(axis);
    (lo - from, hi - from)
}

/// The threads of the threaded holes of a part: a hole keeps its thread as
/// data only (no 3D thread geometry), so each wall cylinder the hole made, its
/// own and the copies patterns and mirrors made of it, carries a thread of the
/// hole's diameter and pitch from the top of the hole down to the thread depth
/// (at most the wall's length). The wall is found by its name, so a hole that
/// is moved, patterned or cut in pieces keeps its thread.
fn hole_threads(
    doc: &crate::doc::Document,
    build: &crate::build::Build,
) -> Vec<kangal_kernel::hlr::ThreadCylinder> {
    use crate::doc::FeatureKind;
    use kangal_kernel::brep::Surface;
    use std::collections::BTreeMap;
    let mut out = Vec::new();
    for f in &doc.state.features {
        let FeatureKind::Hole(h) = &f.kind else {
            continue;
        };
        if !h.thread.threaded || !(h.thread.depth > 0.0 && h.thread.pitch > 0.0) {
            continue;
        }
        // One that cannot be cut there: the part says so on the hole.
        if crate::thread::of_hole(h).is_some_and(|m| m.refused) {
            continue;
        }
        // Every wall piece of the hole and its copies, by copy (None: the
        // hole itself): axis origin, unit axis and extent along it. A copy
        // of a hole at several points has a wall at each: one per axis.
        type Wall = (glam::DVec3, glam::DVec3, f64, f64);
        let mut walls: BTreeMap<Option<u32>, Vec<Wall>> = BTreeMap::new();
        for shape in &build.shapes {
            for (i, name) in shape.faces.iter().enumerate() {
                let copy = match name.instance {
                    None if name.feature == f.id => None,
                    Some(inst) if inst.of == f.id => Some(inst.number),
                    _ => continue,
                };
                if name.element != crate::hole::WALL || name.role != crate::naming::Role::Side {
                    continue;
                }
                let Surface::Cylinder(c) = shape.solid.faces[i].surface else {
                    continue;
                };
                let z = c.frame.z.normalize_or_zero();
                if z == glam::DVec3::ZERO {
                    continue;
                }
                let (lo, hi) = face_extent(&shape.solid, i, c.frame.origin, z);
                let known = walls.entry(copy).or_default();
                let coaxial = |w: &Wall| {
                    let d = c.frame.origin - w.0;
                    d.cross(w.1).length() < 1e-6 && z.cross(w.1).length() < 1e-9
                };
                let Some(w) = known.iter_mut().find(|w| coaxial(w)) else {
                    known.push((c.frame.origin, z, lo, hi));
                    continue;
                };
                // Pieces of one wall share its axis: the extent grows.
                let shift = (c.frame.origin - w.0).dot(w.1);
                let s = z.dot(w.1).signum();
                let (a, b) = (shift + s * lo, shift + s * hi);
                w.2 = w.2.min(a.min(b));
                w.3 = w.3.max(a.max(b));
            }
        }
        // Which end of the wall is the top, and how far below the hole's
        // top it starts: from the hole itself, the same for its copies.
        let Some(&(o, z, lo, hi)) = walls.get(&None).and_then(|w| w.first()) else {
            continue;
        };
        let top = crate::hole::placement(doc, build, h)
            .map(|(plane, c)| plane.point(c, 0.0))
            .unwrap_or(o + z * lo);
        let at = (top - o).dot(z);
        let down = (at - lo).abs() <= (at - hi).abs();
        let below = if down { lo - at } else { at - hi }.max(0.0);
        for (o, z, lo, hi) in walls.values().flatten().copied() {
            let (start, axis) = if down { (lo, z) } else { (hi, -z) };
            let length = (h.thread.depth - below).min(hi - lo);
            if length <= 1e-9 {
                continue;
            }
            out.push(kangal_kernel::hlr::ThreadCylinder {
                origin: o + z * start,
                axis,
                length,
                diameter: h.thread.diameter,
                pitch: h.thread.pitch,
                internal: true,
            });
        }
    }
    out
}

/// The threads of the Thread/Tap features and the copies patterns made,
/// as hidden-line removal takes them.
fn tap_threads(build: &crate::build::Build) -> Vec<kangal_kernel::hlr::ThreadCylinder> {
    let one = |g: &crate::thread_tap::ThreadGeometry| kangal_kernel::hlr::ThreadCylinder {
        origin: g.origin + g.direction * g.lead_in,
        axis: g.direction,
        length: (g.depth - g.lead_in).max(0.0),
        // The nominal diameter: a tap's Thread Diameter, a shaft's face.
        diameter: if g.tap {
            g.diameter
        } else {
            g.support_diameter
        },
        pitch: g.pitch,
        internal: g.tap,
    };
    build
        .threads
        .iter()
        .map(|(_, g)| one(g))
        .chain(build.thread_copies.iter().map(|c| one(&c.geometry)))
        .collect()
}

impl Workspace {
    /// File > New Drawing: a new drawing (Drawing1, Drawing2, ...) with one
    /// sheet, made active; its New Drawing dialog asks for the standard,
    /// the paper format and the orientation.
    pub fn new_drawing(&mut self) -> DocumentId {
        let mut s = self.fresh_session();
        self.drawings_made += 1;
        let doc = crate::doc::Document::new_drawing(format!("Drawing{}", self.drawings_made));
        s.load_with_snapshot(doc, None);
        s.begin_in_units(self.units_beside_active());
        s.cx.drawing.last = self.active_shape();
        let id = self.insert(s);
        self.sync_drawings();
        self.holder_mut().run("drw_new_drawing");
        id
    }

    /// The permanent id of the active document if it is a part or product.
    fn active_shape(&self) -> Option<String> {
        let doc = &self.docs.get(self.active?)?.session.cx.doc;
        (doc.is_part() || doc.is_product()).then(|| doc.meta.id.clone())
    }

    /// Brings what every open drawing knows of the parts and products up
    /// to date, asks for the documents its views show that are not open,
    /// and hands a plane picked in a 3D window to a waiting Front View.
    /// Cheap when nothing changed; `sync_products` calls it.
    pub(super) fn sync_drawings(&mut self) {
        let drawings: Vec<usize> = (0..self.docs.len())
            .filter(|&i| self.docs[i].session.cx.doc.is_drawing())
            .collect();
        if drawings.is_empty() {
            return;
        }
        let shapes: Vec<usize> = (0..self.docs.places())
            .filter(|&i| {
                let doc = &self.docs[i].session.cx.doc;
                doc.is_part() || doc.is_product()
            })
            .collect();
        let active = self.active_shape();
        for &d in &drawings {
            let mut sources = std::mem::take(&mut self.docs[d].session.cx.drawing);
            if active.is_some() {
                sources.last = active.clone();
            }
            let units = self.docs[d].session.cx.doc.units();
            if sources.units != units {
                // The texts taken from the documents are written anew.
                sources.units = units;
                sources.resolved.values_mut().for_each(|r| r.key = (0, 0));
            }
            self.refresh_sources(&shapes, &mut sources);
            // The documents the views show that are not open are looked for.
            let location = self.docs[d].session.location.clone();
            let links: Vec<Link> = self.docs[d]
                .session
                .cx
                .doc
                .drawing()
                .map(|dr| dr.documents.clone())
                .unwrap_or_default();
            sources.missing.clear();
            for link in &links {
                if sources.resolved.contains_key(&link.id) {
                    continue;
                }
                // Of a variant the document it is made from has the file.
                let file = to_document(link);
                if self.index_permanent(&file.id).is_some() {
                    // Open, but its row or version is gone.
                    sources.missing.insert(link.id.clone(), link.name.clone());
                    continue;
                }
                self.look_for_from(location.clone(), &file);
                if let Some(at) = self.not_found_at(&file.id) {
                    sources.missing.insert(link.id.clone(), at.to_owned());
                }
            }
            let s = &mut self.docs[d].session;
            s.cx.drawing = sources;
            // The Source list of a running view command follows.
            if let Some(cmd) = s.active.as_mut() {
                cmd.sync(&mut s.cx);
            }
        }
        self.hand_over_pick();
    }

    /// What the open documents give drawing `doc`, which is not open itself.
    pub(super) fn sources_for(&self, doc: &crate::doc::Document) -> Sources {
        let shapes: Vec<usize> = (0..self.docs.places())
            .filter(|&i| {
                let doc = &self.docs[i].session.cx.doc;
                doc.is_part() || doc.is_product()
            })
            .collect();
        let mut sources = Sources {
            units: doc.units(),
            ..Sources::default()
        };
        self.refresh_sources(&shapes, &mut sources);
        sources
    }

    /// Takes the solids and fingerprints of the documents `shapes` again
    /// where they changed; drops those closed.
    fn refresh_sources(&self, shapes: &[usize], sources: &mut Sources) {
        let mut open = Vec::new();
        for &j in shapes {
            let s = &self.docs[j].session;
            let id = s.cx.doc.meta.id.clone();
            open.push(id.clone());
            let key = (s.serial(), s.generation);
            let kind = if s.cx.doc.is_product() {
                LinkKind::Product
            } else {
                LinkKind::Part
            };
            let mut link = link_of(s, kind);
            if let Some(old) = sources.resolved.get(&id) {
                link.path = old.link.path.clone();
                if old.key == key && old.link.name == link.name {
                    continue;
                }
            }
            let fingerprint = self.fingerprint_of(j, 0);
            let bill = self.bill_of(j, sources.units);
            if let Some(old) = sources.resolved.get_mut(&id) {
                if old.fingerprint == fingerprint {
                    old.key = key;
                    // Numbers and properties of its parts leave it as it is too.
                    (old.bom, old.solid_rows) = (Arc::new(bill.rows), Arc::new(bill.solid_rows));
                    (old.levels, old.recap) = (Arc::new(bill.levels), Arc::new(bill.recap));
                    old.link = link;
                    // A new material or property leaves the shape as it is.
                    old.links = Arc::new(self.links_of(j, &old.design, sources.units));
                    old.welds = Arc::new(s.weld_signs());
                    old.scenes = Arc::new(self.scenes_of(j));
                    old.views = Arc::new(s.cx.doc.state.views.iter().map(|v| v.kept()).collect());
                    continue;
                }
            }
            let solids: Vec<_> =
                s.cx.build
                    .shapes
                    .iter()
                    .map(|sh| sh.solid.clone())
                    .collect();
            let design = self.design_of(j);
            let bounds =
                s.cx.build
                    .shapes
                    .iter()
                    .filter_map(|sh| sh.extents())
                    .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
                    .or_else(|| crate::drawing_source::bounds_of(&solids));
            sources.resolved.insert(
                id,
                Resolved {
                    link,
                    solids: Arc::new(solids),
                    bounds,
                    fingerprint,
                    key,
                    threads: Arc::new(self.threads_of_document(
                        j,
                        &kangal_kernel::transform::Transform::identity(),
                        0,
                    )),
                    bom: Arc::new(bill.rows),
                    solid_rows: Arc::new(bill.solid_rows),
                    levels: Arc::new(bill.levels),
                    links: Arc::new(self.links_of(j, &design, sources.units)),
                    welds: Arc::new(s.weld_signs()),
                    design: Arc::new(design),
                    holes: Arc::new(self.holes_of_document(j)),
                    recap: Arc::new(bill.recap),
                    views: Arc::new(s.cx.doc.state.views.iter().map(|v| v.kept()).collect()),
                    notes: Arc::new(crate::part_notes::for_drawing(
                        &s.cx.doc,
                        &s.cx.build,
                        sources.units,
                    )),
                    flat: crate::sheet_metal::flat_source(&s.cx.doc, &s.cx.build).map(Arc::new),
                    scenes: Arc::new(self.scenes_of(j)),
                    ribs: Arc::new(self.ribs_of_document(
                        j,
                        &kangal_kernel::transform::Transform::identity(),
                        0,
                    )),
                },
            );
        }
        sources.resolved.retain(|id, _| open.contains(id));
        sources.open = open;
    }

    /// What texts and title blocks can say of document `j`: its properties,
    /// parameters and `design` dimensions, the material of its bodies, and
    /// its mass when it is known, written in the `units` of the drawing.
    fn links_of(
        &self,
        j: usize,
        design: &[crate::drawing_generate::DesignDim],
        units: Option<crate::units::UnitSystem>,
    ) -> std::collections::BTreeMap<String, String> {
        let mut out =
            crate::drawing_annot::link_values(&self.docs[j].session.cx.doc, design, units);
        if let Some(kg) = self.weigh(j, 0).whole().filter(|kg| *kg > 0.0) {
            out.insert("Mass".into(), crate::drawing_template::mass_text(kg, units));
        }
        if let Some(material) = self.material_of(j) {
            out.insert("Material".into(), material);
        }
        out
    }

    /// The fingerprint of document `j`: of what decides its geometry, and
    /// for a product of the open documents it points to as well.
    fn fingerprint_of(&self, j: usize, depth: usize) -> String {
        let s = &self.docs[j].session;
        let doc = &s.cx.doc;
        let mut text = crate::drawing::source_text(doc);
        // Decision: sheet metal shown flat (Fold/Unfold) is another shape, though
        // the document is the same: the solids are taken as they are shown.
        if s.built_unfolded {
            text.push_str(" flat");
        }
        if let Some(p) = doc.product().filter(|_| depth < 16) {
            let mut shown: Vec<_> = p.all().iter().filter_map(|c| c.shown_id()).collect();
            shown.sort_unstable();
            shown.dedup();
            for id in shown {
                match self.index_permanent(&id) {
                    Some(k) => text.push_str(&self.fingerprint_of(k, depth + 1)),
                    None => text.push_str("-"),
                }
            }
        }
        crate::drawing::fingerprint(&text)
    }

    /// The cosmetic threads of document `j` placed by `at`: a part's own, a
    /// product's of every part instance below it, each moved by its placement.
    fn threads_of_document(
        &self,
        j: usize,
        at: &kangal_kernel::transform::Transform,
        depth: usize,
    ) -> Vec<kangal_kernel::hlr::ThreadCylinder> {
        let s = &self.docs[j].session;
        match s.cx.doc.product() {
            None => threads_of(&s.cx.doc, &s.cx.build)
                .iter()
                .map(|t| t.transformed(at))
                .collect(),
            Some(p) if depth < 16 => self.threads_of_components(&p.components, &[], at, depth),
            Some(_) => Vec::new(),
        }
    }

    fn threads_of_components(
        &self,
        list: &[product::Component],
        inner: &[crate::asm_constraint::Member],
        at: &kangal_kernel::transform::Transform,
        depth: usize,
    ) -> Vec<kangal_kernel::hlr::ThreadCylinder> {
        let mut out = Vec::new();
        for c in list.iter().filter(|c| !c.off) {
            let t = crate::asm_flexible::local_of(c, inner).then(at);
            match &c.source {
                product::Source::Component { components, .. } => {
                    out.extend(self.threads_of_components(components, inner, &t, depth + 1));
                }
                product::Source::Document(_) => {
                    let Some(k) = self.index_shown(c) else {
                        continue;
                    };
                    // A flexible instance has its components elsewhere.
                    out.extend(match self.docs[k].session.cx.doc.product() {
                        Some(sub) if c.flexible && depth < 16 => {
                            self.threads_of_components(&sub.components, &c.inner, &t, depth + 1)
                        }
                        _ => self.threads_of_document(k, &t, depth + 1),
                    });
                }
            }
        }
        out
    }

    /// A Front View waits for a plane in a 3D window, and the plane or
    /// planar face selected in the active part or product is one: it goes
    /// into the view's Reference box and the drawing becomes active again.
    fn hand_over_pick(&mut self) {
        let Some(a) = self.active else { return };
        if self.docs[a].session.cx.doc.is_drawing() {
            return;
        }
        let Some(d) = (0..self.docs.len()).find(|&i| {
            self.docs[i].session.cx.doc.is_drawing() && self.docs[i].session.wants_reference()
        }) else {
            return;
        };
        let picked = {
            let s = &self.docs[a].session;
            let [item] = s.cx.selection.as_slice() else {
                return;
            };
            let Some(Geometry::Plane(plane)) = item_geometry(&s.cx, item) else {
                return;
            };
            let kind = if s.cx.doc.is_product() {
                LinkKind::Product
            } else {
                LinkKind::Part
            };
            let what = match item {
                crate::command::SelItem::Feature(f) => s.pick_name(&Pick::Feature(*f)),
                crate::command::SelItem::Sub { feature, .. } => {
                    format!("{}\\Face", s.pick_name(&Pick::Feature(*feature)))
                }
                _ => String::new(),
            };
            Picked {
                link: link_of(s, kind),
                plane,
                name: format!("{}\\{}", s.cx.doc.state.name, what),
            }
        };
        self.docs[a].session.cx.selection.clear();
        self.docs[d].session.cx.drawing.picked = Some(picked);
        self.activate_index(d);
        self.holder_mut()
            .click(crate::drawing::reference_item(), false);
    }

    /// Save or Save As of a drawing or an analysis: where the documents it
    /// shows are is written into it first.
    pub(super) fn before_shown_save(&mut self, id: &str) {
        let Some(i) = self.active else { return };
        if !matches!(id, "save" | "save_as") {
            return;
        }
        if let Some(location) = self.docs[i].session.location.clone() {
            self.update_shown_paths(i, &location);
        }
    }

    /// Drawing or analysis `id` was stored at `location`: when the paths of
    /// the documents it shows change with it (a first save, Save As to
    /// another folder), it is stored again with them.
    pub(super) fn saved_shown(&mut self, id: DocumentId, location: &str) {
        let Some(i) = self.index(id) else { return };
        if self.update_shown_paths(i, location) {
            self.docs[i].session.cx.file_request = Some(crate::command::FileRequest::Save {
                location: Some(location.to_owned()),
            });
        }
    }

    /// Writes into drawing or analysis `i` where each document it shows is,
    /// relative to `location` (its own file); nothing for other documents.
    /// True when something changed.
    pub(super) fn update_shown_paths(&mut self, i: usize, location: &str) -> bool {
        let folder = product::folder_of(location).map(str::to_owned);
        let found: Vec<(String, String, Option<String>)> = self.docs[i]
            .session
            .cx
            .doc
            .shown_links()
            .iter()
            .filter_map(|l| {
                let s = &self.docs[self.index_permanent(&l.id)?].session;
                let at = s.location.as_deref()?;
                let path = match &folder {
                    Some(f) => product::relative(f, at).unwrap_or_else(|| at.to_owned()),
                    None => at.to_owned(),
                };
                Some((l.id.clone(), s.cx.doc.state.name.clone(), Some(path)))
            })
            .collect();
        let mut changed = false;
        for (id, name, path) in found {
            let doc = &mut self.docs[i].session.cx.doc;
            let differs = |l: &Link| l.id == id && (l.path != path || l.name != name);
            // Looked at first: a changed document is copied from its undo
            // steps (`Shared`).
            if !doc.shown_links().iter().any(differs) {
                continue;
            }
            for l in doc.shown_links_mut().iter_mut().filter(|l| l.id == id) {
                l.path = path.clone();
                l.name = name.clone();
                changed = true;
            }
        }
        changed
    }
}
