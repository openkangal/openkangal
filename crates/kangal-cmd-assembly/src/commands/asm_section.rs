// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sectioning (`asm_sectioning`, Space Analysis; docs/design/assembly.md):
//! a section plane through the product, normal to one of its axes (or to
//! an element picked) at a position, tilted, alone or repeated at a step, and
//! what it cuts out of each component: the outlines drawn in the 3D view on
//! the plane, and the area of each cut listed (Sectioning with its
//! result window, as a list). The view can be cut open at the plane, which
//! follows its handle, and stays so after OK. Sections can be kept with the
//! product by name (`kept.rs`).

use super::absent_rows::{AbsentRows, ABSENT};
use super::asm_pick::{choose, slot, Chosen};
use super::asm_section_plane::{
    area, dragged, frame_across, live, section_frame, tilted, MOST_TILT, SECTION_PLANES,
};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Overlay, Pick,
    Request, SelFilter, SelItem, Shaded, Unit, ViewRequest,
};
use crate::doc::FeatureId;
use crate::i18n::Lang;
use crate::kept_cuts::held::{HeldBody, HeldPlane};
use crate::view_settings::Section;
use glam::{DVec2, DVec3};
use kangal_kernel::draw2d::{Pen, Prim, Sheet, Stroke};
use kangal_kernel::geom::Plane;
use kangal_kernel::hlr::{cut_faces, ViewFrame};
use std::cell::Cell;
use std::sync::Arc;

mod hold;
mod kept;

/// The most planes cut at once.
const MOST_PLANES: i64 = 100;

#[derive(Default)]
pub struct Sectioning {
    plane: usize,
    at: f64,
    /// The element the plane is normal to (a face: parallel to) instead,
    /// `at` from it.
    element: Option<Chosen>,
    picking: bool,
    refused: Option<&'static str>,
    /// How far the plane is tilted about its two directions, radians.
    tilt: [f64; 2],
    /// The view is cut open at the first plane; `flip`: its other side is
    /// taken away.
    open: bool,
    flip: bool,
    /// The section of the view as the command found it.
    view_before: Section,
    /// Another command starts: the cut stays as after OK.
    kept: Cell<bool>,
    /// More planes behind the first, `step` apart.
    planes: i64,
    step: f64,
    /// The outlines of each plane in its own coordinates, to write them.
    loops: Vec<(f64, Vec<Vec<DVec2>>)>,
    /// The plane was moved since the last cut.
    dirty: bool,
    /// Each component cut (its shape in the view) and the area of the cut.
    cuts: Vec<(FeatureId, f64)>,
    /// The outlines of the cuts, in the view.
    outlines: Vec<[DVec3; 2]>,
    problem: Option<&'static str>,
    /// The sections kept with the product.
    sections: kept::Kept,
    /// The picture that stands while the plane and the parts move.
    hold: hold::Hold,
    /// Only a slice this thick is left of the view; 0: all behind the plane.
    slice: f64,
    /// Where two parts overlap in the cuts, and what is painted red there.
    over: Vec<kept::Over>,
    red: Vec<Shaded>,
    /// What could not be cut.
    absent: AbsentRows,
    /// The product's box, to centre the plane and draw its frame.
    bounds: Option<(DVec3, DVec3)>,
}

impl Sectioning {
    pub fn new() -> Self {
        Sectioning {
            planes: 1,
            step: 10.0,
            ..Self::default()
        }
    }

    /// The first plane before it is tilted.
    fn straight(&self) -> ViewFrame {
        let picked = self.element.as_ref().and_then(|c| {
            use crate::asm_constraint::Element::{Cylinder, Line, Plane};
            let (o, n) = match c.element? {
                Plane { origin, normal } => (origin, normal),
                Line { origin, dir } | Cylinder { origin, dir, .. } => (origin, dir),
                _ => return None,
            };
            frame_across(o + n.try_normalize()? * self.at, n)
        });
        picked.unwrap_or_else(|| section_frame(self.plane, self.at))
    }

    fn middle(&self) -> DVec3 {
        self.bounds.map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) / 2.0)
    }

    /// The plane `shift` behind the first one.
    fn frame(&self, shift: f64) -> ViewFrame {
        let f = tilted(&self.straight(), self.tilt, self.middle());
        ViewFrame {
            origin: f.origin - f.look() * shift,
            ..f
        }
    }

    /// The point of the first plane nearest the middle of the product.
    fn handle(&self) -> DVec3 {
        let (f, m) = (self.frame(0.0), self.middle());
        m - f.look() * (m - f.origin).dot(f.look())
    }

    /// Cuts the view as asked, or leaves it as it was.
    fn show(&self, cx: &mut Cx) {
        cx.view.section = if self.open && self.sections.lost.is_none() {
            live(&self.frame(0.0), self.flip, self.slice, &self.view_before)
        } else {
            self.view_before
        };
    }

    /// A rectangle in `frame`, a little larger than the product.
    fn border(&self, frame: &ViewFrame) -> Vec<[DVec3; 2]> {
        let Some((lo, hi)) = self.bounds else {
            return Vec::new();
        };
        let corners = (0..8).map(|k| {
            let at = |axis: usize| if k >> axis & 1 == 0 { lo } else { hi }[axis];
            frame.to_plane(DVec3::new(at(0), at(1), at(2)))
        });
        let (a, b) = corners.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), c| {
            (a.min(c), b.max(c))
        });
        let m = (b - a).max_element() * 0.1 + 5.0;
        let (a, b) = (a - DVec2::splat(m), b + DVec2::splat(m));
        let ring = [a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)]
            .map(|p| frame.origin + frame.x * p.x + frame.y * p.y);
        (0..4).map(|i| [ring[i], ring[(i + 1) % 4]]).collect()
    }

    /// The outlines as a drawing file, true size, each plane beside the
    /// one before.
    fn drawing(&self) -> String {
        let mut strokes = Vec::new();
        let mut x = 0.0;
        for (_, loops) in &self.loops {
            let points = || loops.iter().flatten().copied();
            let Some(lo) = points().reduce(DVec2::min) else {
                continue;
            };
            let hi = points().fold(lo, DVec2::max);
            for lp in loops {
                strokes.push(Stroke {
                    prim: Prim::Polyline {
                        points: lp.iter().map(|p| *p - lo + DVec2::new(x, 0.0)).collect(),
                        closed: true,
                    },
                    pen: Pen::default(),
                });
            }
            x += (hi - lo).x * 1.1 + 10.0;
        }
        let height = self
            .loops
            .iter()
            .flat_map(|(_, l)| l.iter().flatten().map(|p| p.y))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| {
                (a.min(y), b.max(y))
            });
        crate::export::dxf::write(&Sheet {
            size: DVec2::new(x, (height.1 - height.0).max(1.0)),
            strokes,
        })
    }

    /// The plane through the middle of the product along its normal.
    fn centre(&mut self) {
        if let Some((lo, hi)) = self.bounds {
            self.at = ((lo + hi) / 2.0)[self.plane.min(2)];
        }
    }

    fn compute(&mut self, cx: &Cx) {
        self.dirty = false;
        self.cuts.clear();
        self.outlines.clear();
        self.loops.clear();
        self.over.clear();
        self.red.clear();
        self.absent = AbsentRows::of(cx, &[]);
        self.problem = self.sections.lost;
        let mut now = Vec::new();
        if self.problem.is_none() && self.hold.asks() {
            for k in 0..self.planes.clamp(1, MOST_PLANES) {
                now.push(self.cut(cx, self.step * k as f64));
            }
        }
        for plane in self.hold.shown(cx, now, self.problem.is_some()) {
            self.lay(cx, &plane);
        }
    }

    /// What the plane `shift` behind the first one cuts out of the product.
    fn cut(&mut self, cx: &Cx, shift: f64) -> HeldPlane {
        let shapes = &cx.build.shapes;
        let frame = self.frame(shift);
        let solids: Vec<&kangal_kernel::brep::Solid> = shapes.iter().map(|s| &s.solid).collect();
        let mut bodies = Vec::new();
        match cut_faces(&solids, &frame) {
            Ok(per_solid) => {
                let cut = shapes.iter().zip(per_solid);
                let cut = cut.filter(|(_, faces)| !faces.is_empty());
                bodies.extend(cut.map(|(shape, faces)| HeldBody {
                    body: shape.feature.0,
                    faces,
                }));
            }
            Err(_) => self.problem = Some("err_asm_section_failed"),
        }
        HeldPlane {
            at: self.at + shift,
            origin: frame.origin,
            x: frame.x,
            y: frame.y,
            bodies,
        }
    }

    /// Lists and draws what one plane cut.
    fn lay(&mut self, cx: &Cx, plane: &HeldPlane) {
        let frame = plane.frame();
        let to_3d = |p: DVec2| frame.origin + frame.x * p.x + frame.y * p.y;
        let mut flat = Vec::new();
        let mut parts = Vec::new();
        for HeldBody { body, faces } in &plane.bodies {
            let feature = FeatureId(*body);
            let cut = area(faces);
            match self.cuts.iter_mut().find(|c| c.0 == feature) {
                Some(known) => known.1 += cut,
                None => self.cuts.push((feature, cut)),
            }
            let loops: Vec<Vec<DVec2>> = faces.iter().flatten().cloned().collect();
            flat.extend(loops.iter().cloned());
            for lp in &loops {
                let n = lp.len();
                for i in 0..n {
                    self.outlines.push([to_3d(lp[i]), to_3d(lp[(i + 1) % n])]);
                }
            }
            parts.push((feature, loops));
        }
        self.find_overlaps(cx, &frame, &kept::by_part(parts));
        self.loops.push((plane.at, flat));
    }
}

impl Command for Sectioning {
    fn id(&self) -> &'static str {
        "asm_sectioning"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_sectioning"
    }

    fn request(&self) -> Request {
        Request {
            pick: self.picking.then_some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        self.bounds = cx
            .build
            .shapes
            .iter()
            .filter_map(|s| s.mesh.bounds())
            .reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)));
        self.view_before = cx.view.section;
        self.centre();
        self.begin_kept(cx);
        self.compute(cx);
        self.show(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if self.dirty {
            self.compute(cx);
            self.show(cx);
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = self.kept_fields();
        out.extend([
            Field {
                key: "f_sec_plane",
                value: FieldValue::Choice {
                    options: SECTION_PLANES,
                    selected: self.plane,
                },
            },
            Field {
                key: "f_sec_position",
                value: FieldValue::Length(self.at),
            },
            Field {
                key: "f_sec_open",
                value: FieldValue::Bool(self.open),
            },
            Field {
                key: "f_sec_area",
                value: FieldValue::Reading {
                    value: self.cuts.iter().map(|c| c.1).sum(),
                    unit: Unit::Area,
                    approx: false,
                },
            },
        ]);
        out.push(match self.problem {
            Some(key) => Field {
                key: "f_sec_result",
                value: FieldValue::Info(key),
            },
            None if self.cuts.is_empty() => Field {
                key: "f_sec_result",
                value: FieldValue::Info("asm_sec_nothing"),
            },
            None => Field {
                key: "f_sec_list",
                value: FieldValue::List {
                    rows: self.cuts.len(),
                    selected: None,
                },
            },
        });
        if !self.over.is_empty() {
            out.push(Field {
                key: "f_sec_over",
                value: FieldValue::List {
                    rows: self.over.len(),
                    selected: None,
                },
            });
        }
        out.extend(self.absent.field());
        out.extend(self.hold.button());
        out.extend(self.kept_buttons());
        out.push(more_heading());
        out.push(self.hold.field());
        let rows = [
            ("f_sec_flip", FieldValue::Bool(self.flip)),
            ("f_sec_slice", FieldValue::Length(self.slice)),
            ("f_sec_look", FieldValue::Button { enabled: true }),
            ("f_sec_element", slot(self.element.as_ref(), self.picking)),
            ("f_sec_tilt_1", FieldValue::Angle(self.tilt[0])),
            ("f_sec_tilt_2", FieldValue::Angle(self.tilt[1])),
            (
                "f_sec_planes",
                FieldValue::Integer {
                    value: self.planes,
                    min: 1,
                    max: MOST_PLANES,
                },
            ),
            ("f_sec_step", FieldValue::Length(self.step)),
            (
                "f_sec_export",
                FieldValue::Button {
                    enabled: !self.cuts.is_empty(),
                },
            ),
        ];
        out.extend(rows.map(|(key, value)| Field { key, value }));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_sec_plane", FieldValue::Choice { selected, .. })
                if selected < SECTION_PLANES.len() =>
            {
                if selected != self.plane {
                    self.plane = selected;
                    self.centre();
                    self.dirty = true;
                }
            }
            ("f_sec_element", FieldValue::Slot { filled, active }) => {
                self.picking = active;
                if filled.is_none() && self.element.take().is_some() {
                    self.sections.lost = None;
                    self.centre();
                    self.dirty = true;
                }
            }
            ("f_sec_planes", FieldValue::Integer { value, .. }) => {
                self.planes = value.clamp(1, MOST_PLANES);
                self.dirty = true;
            }
            ("f_sec_step", FieldValue::Length(v)) if v.is_finite() && v != 0.0 => {
                self.step = v;
                self.dirty = true;
            }
            ("f_sec_slice", FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => {
                self.slice = v;
                self.dirty = true;
            }
            ("f_sec_open", FieldValue::Bool(on)) => {
                self.open = on;
                self.dirty = true;
            }
            ("f_sec_flip", FieldValue::Bool(on)) => {
                self.flip = on;
                self.dirty = true;
            }
            ("f_sec_tilt_1" | "f_sec_tilt_2", FieldValue::Angle(v)) if v.is_finite() => {
                self.tilt[usize::from(key == "f_sec_tilt_2")] = v.clamp(-MOST_TILT, MOST_TILT);
                self.dirty = true;
            }
            (hold::RENEWAL, FieldValue::Choice { selected, .. }) => {
                self.hold.choose(selected);
                self.dirty = true;
            }
            ("f_sec_position", FieldValue::Length(v)) if v.is_finite() => {
                self.at = v;
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn field_enabled(&self, key: &str) -> bool {
        match key {
            "f_sec_plane" => self.element.is_none(),
            "f_sec_flip" | "f_sec_slice" => self.open,
            "f_sec_step" => self.planes > 1,
            _ => true,
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match choose(cx, item) {
            Ok((c, _)) if c.element.and_then(|e| e.direction()).is_some() => {
                self.element = Some(c);
                self.sections.lost = None;
                self.picking = false;
                self.at = 0.0;
                self.dirty = true;
            }
            Ok(_) => self.refused = Some("err_asm_mi_direction"),
            Err(key) => self.refused = Some(key),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_sec_look" {
            // From the side that is taken away, so that the cut is seen.
            let f = self.frame(0.0);
            let x = if self.flip { -f.x } else { f.x };
            cx.request_view(ViewRequest::NormalTo(Plane {
                origin: self.handle(),
                x,
                y: f.y,
            }));
        }
        if key == "f_sec_export" && !self.cuts.is_empty() {
            cx.file_request = Some(FileRequest::Export {
                name: format!("{} section", cx.doc.state.name),
                extension: "dxf",
                bytes: self.drawing().into_bytes(),
            });
            cx.note = self.absent.note();
        }
        match key {
            hold::ANEW => {
                self.hold.ask_anew();
                self.dirty = true;
            }
            "f_sec_keep" => self.keep_new(),
            "f_sec_delete" => self.drop_kept(),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if let ("f_sec_kept", Some(at)) = (key, row) {
            self.put();
            self.take_up(cx, at);
        }
    }

    fn text(&self, _key: &str, _lang: Lang) -> String {
        self.kept_name()
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_sec_name" {
            self.set_kept_name(text);
        }
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            ABSENT => return self.absent.rows(),
            "f_sec_kept" => return self.kept_rows(),
            "f_sec_over" => return self.overlap_rows(),
            _ => {}
        }
        if key != "f_sec_list" {
            return Vec::new();
        }
        self.cuts
            .iter()
            .map(|(f, a)| ListRow {
                key: "asm_sec_cut",
                items: vec![Pick::Feature(*f)],
                text: Some(format!("{} mm²", crate::command::number_text(*a, 2))),
            })
            .collect()
    }

    fn overlay(&self) -> Overlay {
        let mut curves = Vec::new();
        // While the plane is dragged the cuts are those of its old place: only
        // held ones are meant to be.
        let shown = !self.dirty || self.hold.stands();
        if shown {
            curves.extend(&self.outlines);
            curves.extend(self.hold.hatch());
        }
        let found = self.sections.lost.is_none();
        let planes = if found { self.planes } else { 0 };
        for k in 0..planes.min(MOST_PLANES) {
            curves.extend(self.border(&self.frame(self.step * k as f64)));
        }
        Overlay {
            curves,
            handles: if found {
                vec![self.handle()]
            } else {
                Vec::new()
            },
            shaded: if shown {
                self.red_faces()
            } else {
                Arc::default()
            },
            labels: self.hold.label(),
            ..Overlay::default()
        }
    }

    fn drags_handles(&self) -> bool {
        true
    }

    fn drags_live(&self) -> bool {
        true
    }

    fn drag_handle(&mut self, cx: &mut Cx, _index: usize, by: DVec3) -> bool {
        let now = self.frame(0.0);
        let seen = cx
            .camera
            .map_or(1.0, |c| 1.0 - (c.rot * now.look()).z.powi(2));
        self.at += dragged(&self.straight(), &now, by, seen);
        self.dirty = true;
        self.show(cx);
        true
    }

    fn abandoned(&self) -> Option<&'static str> {
        self.kept.set(true);
        self.has_new().then_some("asm_sec_not_kept")
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        if !self.kept.get() {
            cx.view.section = self.view_before;
        }
        false
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.write_kept(cx);
        Ok(Flow::Finish)
    }
}
