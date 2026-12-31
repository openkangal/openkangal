// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draft Analysis, Curvature Analysis and Connect Checker of Surface
//! Design (docs/design/gsd-offset-extrapolate-blend.md §5): CAD
//! checks of surfaces and curves shown over the model while the dialog is
//! open, with their extreme values as readings. Nothing is written into
//! the document unless it is kept in the tree ([`SurfaceCheck`]): then OK
//! stores what is looked at and how, and a double-click opens it again.
//!
//! A click on a face, an edge or a result takes the whole element it
//! belongs to (a surface, a curve, a body's solid); a second click takes it
//! out. An empty Elements box is never an error: nothing is shown.

use super::surface_analysis_connect::{Joints, CONNECT_READINGS};
use super::surface_analysis_peaks::Peaks;
use super::surface_analysis_values::{read_at, Colouring, CURVATURE_TYPES};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::surface_check::{CheckKind, SurfaceCheck};
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::gsd_ops::analysis::{curvatures, draft_angle, porcupine};
use std::sync::Arc;

const ELEMENTS: &str = "f_an_elements";
const DIRECTION: &str = "f_an_direction";

/// Which analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Analysis {
    Draft,
    Curvature,
    Connect,
}

/// The colours of the maps, in bands.
pub(super) const GREEN: [u8; 3] = [40, 170, 60];
pub(super) const RED: [u8; 3] = [220, 50, 40];
pub(super) const BLUE: [u8; 3] = [40, 90, 220];

/// A colour from blue (0) through green (0.5) to red (1).
pub(super) fn ramp(t: f64) -> [u8; 3] {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let mix = |a: [u8; 3], b: [u8; 3], s: f64| {
        [0, 1, 2].map(|k| (a[k] as f64 + (b[k] as f64 - a[k] as f64) * s).round() as u8)
    };
    if t < 0.5 {
        mix(BLUE, GREEN, 2.0 * t)
    } else {
        mix(GREEN, RED, 2.0 * t - 1.0)
    }
}

/// What the analysis found, as of the last update.
#[derive(Default)]
pub(super) struct Found {
    pub(super) overlay: Overlay,
    /// Readings: smallest and largest value (draft angle in radians,
    /// curvature in 1/mm).
    min: Option<f64>,
    max: Option<f64>,
    /// Connect Checker.
    pub(super) met: super::surface_analysis_connect::Met,
}

pub struct AnalysisCommand {
    tool: Analysis,
    /// The elements analysed (whole results).
    elements: Vec<FeatureId>,
    /// The pulling direction of a draft analysis (the z axis when empty).
    direction: Option<Reference>,
    reversed: bool,
    /// Draft: the angle a face needs (radians).
    limit: f64,
    /// Curvature: what colours the map; the comb's scale and density.
    colouring: Colouring,
    /// The ends of the scale when they are given, not met.
    own_range: bool,
    ends: [f64; 2],
    scale: f64,
    density: i64,
    /// Connect Checker: what counts as a joint, and what is shown of it.
    joints: Joints,
    /// The box the next pick fills (0 elements, 1 direction).
    active: usize,
    picks: Vec<Vec<Pick>>,
    found: Found,
    /// Curvature: the most bent places of what is shown.
    peaks: Peaks,
    /// OK keeps it in the tree.
    keep: bool,
    /// Kept, it is drawn while no dialog shows it, too.
    shown: bool,
    /// The kept analysis being redefined.
    editing: Option<FeatureId>,
}

impl AnalysisCommand {
    pub fn new(tool: Analysis) -> AnalysisCommand {
        AnalysisCommand {
            tool,
            elements: Vec::new(),
            direction: None,
            reversed: false,
            limit: 3f64.to_radians(),
            colouring: Colouring {
                kind: 0,
                radius: 1.0,
                range: None,
            },
            own_range: false,
            ends: [-0.1, 0.1],
            scale: 100.0,
            density: 40,
            joints: Joints::default(),
            active: 0,
            picks: Vec::new(),
            found: Found::default(),
            peaks: Peaks::default(),
            keep: false,
            shown: true,
            editing: None,
        }
    }

    /// The dialog on the kept analysis `id`.
    pub fn edit(id: FeatureId, x: &SurfaceCheck) -> AnalysisCommand {
        let tool = match x.kind {
            CheckKind::Draft => Analysis::Draft,
            CheckKind::Curvature => Analysis::Curvature,
            // The others have a dialog of their own (skin_check.rs).
            _ => Analysis::Connect,
        };
        AnalysisCommand {
            elements: x.elements.clone(),
            direction: x.direction.clone(),
            reversed: x.reversed,
            limit: x.limit,
            colouring: Colouring {
                kind: x.colours.min(CURVATURE_TYPES.len() - 1),
                radius: x.radius,
                range: None,
            },
            own_range: x.own_range,
            ends: [x.low, x.high],
            scale: x.comb_scale,
            density: i64::from(x.comb_density),
            joints: Joints {
                max_gap: x.max_gap,
                internal: x.internal,
                reading: x.reading.min(CONNECT_READINGS.len() - 1),
                from: [x.from_distance, x.from_angle, x.from_jump / 100.0],
                limited: x.limited,
                limits: [x.limit_distance, x.limit_angle, x.limit_jump / 100.0],
            },
            keep: true,
            shown: x.shown,
            editing: Some(id),
            ..AnalysisCommand::new(tool)
        }
    }

    /// What is kept in the tree.
    fn kept(&self) -> SurfaceCheck {
        SurfaceCheck {
            kind: match self.tool {
                Analysis::Draft => CheckKind::Draft,
                Analysis::Curvature => CheckKind::Curvature,
                Analysis::Connect => CheckKind::Connect,
            },
            elements: self.elements.clone(),
            direction: self.direction.clone(),
            reversed: self.reversed,
            limit: self.limit,
            colours: self.colouring.kind,
            radius: self.colouring.radius,
            own_range: self.own_range,
            low: self.ends[0],
            high: self.ends[1],
            comb_scale: self.scale,
            comb_density: self.density.clamp(2, 1000) as u32,
            max_gap: self.joints.max_gap,
            internal: self.joints.internal,
            reading: self.joints.reading,
            from_distance: self.joints.from[0],
            from_angle: self.joints.from[1],
            from_jump: 100.0 * self.joints.from[2],
            limited: self.joints.limited,
            limit_distance: self.joints.limits[0],
            limit_angle: self.joints.limits[1],
            limit_jump: 100.0 * self.joints.limits[2],
            shown: self.shown,
            ..SurfaceCheck::default()
        }
    }

    /// What it draws of the model as it is, without a dialog.
    pub(super) fn drawn_once(mut self, cx: &Cx) -> Overlay {
        self.look(cx);
        self.found.overlay
    }

    /// Reads the shapes as they are.
    fn look(&mut self, cx: &Cx) {
        if self.tool == Analysis::Curvature {
            let shapes = self.elements.iter().filter_map(|&f| cx.build.shape(f));
            let shapes: Vec<_> = shapes.cloned().collect();
            self.peaks.refresh(&shapes);
        }
        self.found = self.analyse(cx);
    }

    fn id_of(tool: Analysis) -> &'static str {
        match tool {
            Analysis::Draft => "gsd_draft_analysis",
            Analysis::Curvature => "gsd_curvature_analysis",
            Analysis::Connect => "gsd_connect_checker",
        }
    }

    fn boxes(&self) -> &'static [&'static str] {
        match self.tool {
            Analysis::Draft => &[ELEMENTS, DIRECTION],
            _ => &[ELEMENTS],
        }
    }

    /// The solids of the elements, in order.
    fn solids<'a>(&self, cx: &'a Cx) -> Vec<(FeatureId, &'a crate::build::ShapeData)> {
        self.elements
            .iter()
            .filter_map(|&f| cx.build.shape(f).map(|s| (f, &**s)))
            .collect()
    }

    /// The pulling direction, unit.
    fn pull(&self, cx: &Cx) -> DVec3 {
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let d = self
            .direction
            .as_ref()
            .and_then(|r| {
                crate::gsd_surface::direction(&cx.doc, &cx.build, &body, FeatureId(0), r).ok()
            })
            .unwrap_or(DVec3::Z);
        if self.reversed {
            -d
        } else {
            d
        }
    }

    fn analyse(&self, cx: &Cx) -> Found {
        let mut found = Found::default();
        let mut shaded = Vec::new();
        let solids = self.solids(cx);
        let widen = |found: &mut Found, v: f64| {
            if v.is_finite() {
                found.min = Some(found.min.map_or(v, |m| m.min(v)));
                found.max = Some(found.max.map_or(v, |m| m.max(v)));
            }
        };
        match self.tool {
            Analysis::Draft => {
                let pull = self.pull(cx);
                for (_, shape) in &solids {
                    for tri in &shape.mesh.tris {
                        let face = &shape.solid.faces[tri.face as usize];
                        let colours = tri.p.map(|p| {
                            let a = draft_angle(face.normal(face.surface.project(p)), pull);
                            widen(&mut found, a);
                            if a >= self.limit - 1e-9 {
                                GREEN
                            } else if a <= -self.limit + 1e-9 {
                                BLUE
                            } else {
                                RED
                            }
                        });
                        shaded.push((tri.p, colours));
                    }
                }
            }
            Analysis::Curvature => {
                let mut values = Vec::new();
                let mut colouring = self.colouring;
                colouring.range = self.own_range.then_some(self.ends);
                for (_, shape) in &solids {
                    for tri in &shape.mesh.tris {
                        let face = &shape.solid.faces[tri.face as usize];
                        let v = tri.p.map(|p| {
                            let uv = face.surface.project(p);
                            let c = curvatures(&face.surface, uv, face.normal(uv));
                            c.map_or(f64::NAN, |c| colouring.value(&c))
                        });
                        for x in v {
                            widen(&mut found, x);
                        }
                        values.push((tri.p, v));
                    }
                    // Curves: their porcupine.
                    if shape.solid.kind() == Some(BodyKind::Wire) {
                        self.combs(&shape.solid, &mut found);
                    }
                }
                self.peaks.draw(&mut found.overlay);
                let met = [found.min, found.max].map(|x| x.unwrap_or(0.0));
                for (p, v) in values {
                    shaded.push((p, v.map(|x| colouring.colour(x, met))));
                }
            }
            Analysis::Connect => {
                let shapes: Vec<&Solid> = solids.iter().map(|s| &s.1.solid).collect();
                self.joints.read(&shapes, &mut found);
            }
        }
        found.overlay.shaded = Arc::new(shaded);
        found
    }

    /// The curvature comb of every edge of a wire.
    fn combs(&self, wire: &Solid, found: &mut Found) {
        for edge in &wire.edges {
            let count = self.density.clamp(2, 1000) as usize;
            for line in porcupine(&edge.curve, [edge.t0, edge.t1], count, self.scale) {
                let colour = if line.envelope { RED } else { BLUE };
                found.overlay.coloured.push(([line.from, line.to], colour));
            }
        }
    }

    pub(super) fn reading(value: Option<f64>, unit: Unit) -> FieldValue {
        match value {
            Some(value) => FieldValue::Reading {
                value,
                unit,
                approx: true,
            },
            None => FieldValue::Info("an_none"),
        }
    }
}

impl Command for AnalysisCommand {
    fn id(&self) -> &'static str {
        Self::id_of(self.tool)
    }

    fn prompt(&self) -> &'static str {
        match (self.tool, self.active) {
            (Analysis::Draft, 1) => "prompt_an_direction",
            (Analysis::Connect, _) => "prompt_an_connect",
            _ => "prompt_an_elements",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        for (k, key) in self.boxes().iter().enumerate() {
            let filled = match self.picks.get(k).map(Vec::as_slice).unwrap_or(&[]) {
                [] => None,
                [one] => Some(*one),
                many => Some(Pick::Several(many.len())),
            };
            rows.push(Field {
                key,
                value: FieldValue::Slot {
                    filled,
                    active: self.active == k,
                },
            });
        }
        let row = |key, value| Field { key, value };
        let f = &self.found;
        match self.tool {
            Analysis::Draft => {
                rows.push(row("f_an_reverse", FieldValue::Bool(self.reversed)));
                rows.push(row("f_an_draft_limit", FieldValue::Angle(self.limit)));
                rows.push(row("f_an_draft_min", Self::reading(f.min, Unit::Angle)));
                rows.push(row("f_an_draft_max", Self::reading(f.max, Unit::Angle)));
            }
            Analysis::Curvature => {
                rows.push(row(
                    "f_an_curvature_type",
                    FieldValue::Choice {
                        options: CURVATURE_TYPES,
                        selected: self.colouring.kind,
                    },
                ));
                if self.colouring.by_radius() {
                    let radius = FieldValue::Length(self.colouring.radius);
                    rows.push(row("f_an_radius_limit", radius));
                } else if !self.colouring.two_coloured() {
                    rows.push(row("f_an_own_range", FieldValue::Bool(self.own_range)));
                    if self.own_range {
                        rows.push(row("f_an_range_low", FieldValue::Number(self.ends[0])));
                        rows.push(row("f_an_range_high", FieldValue::Number(self.ends[1])));
                    }
                }
                rows.push(row("f_an_comb_scale", FieldValue::Number(self.scale)));
                rows.push(row(
                    "f_an_comb_density",
                    FieldValue::Integer {
                        value: self.density,
                        min: 2,
                        max: 1000,
                    },
                ));
                rows.extend(self.peaks.rows());
            }
            Analysis::Connect => {
                rows.extend(self.joints.rows(&f.met));
            }
        }
        if self.editing.is_none() {
            rows.push(row("f_an_keep", FieldValue::Bool(self.keep)));
        }
        if self.keep {
            rows.push(row("f_an_shown", FieldValue::Bool(self.shown)));
        }
        rows
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        self.found.met.text(key)
    }

    fn sync(&mut self, cx: &mut Cx) {
        // Elements deleted meanwhile drop out.
        self.elements.retain(|&f| cx.build.shape(f).is_some());
        let mut picks = vec![self.elements.iter().map(|&f| Pick::Feature(f)).collect()];
        if self.tool == Analysis::Draft {
            picks.push(
                self.direction
                    .iter()
                    .map(|r| crate::transformation::pick_of(cx, r))
                    .collect(),
            );
        }
        self.picks = picks;
        self.look(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (_, FieldValue::Slot { filled, active }) => {
                if let Some(k) = self.boxes().iter().position(|b| *b == key) {
                    if filled.is_none() {
                        match k {
                            0 => self.elements.clear(),
                            _ => self.direction = None,
                        }
                    }
                    if active {
                        self.active = k;
                    }
                }
            }
            ("f_an_reverse", FieldValue::Bool(b)) => self.reversed = b,
            ("f_an_keep", FieldValue::Bool(b)) => self.keep = b,
            ("f_an_shown", FieldValue::Bool(b)) => self.shown = b,
            ("f_an_draft_limit", FieldValue::Angle(a)) if a.is_finite() => {
                self.limit = a.abs().min(std::f64::consts::FRAC_PI_2)
            }
            ("f_an_curvature_type", FieldValue::Choice { selected, .. }) => {
                self.colouring.kind = selected.min(CURVATURE_TYPES.len() - 1)
            }
            ("f_an_radius_limit", FieldValue::Length(v)) if v.is_finite() && v > 0.0 => {
                self.colouring.radius = v
            }
            ("f_an_own_range", FieldValue::Bool(b)) => {
                // It begins with what the surface has.
                if let (true, Some(lo), Some(hi)) = (b, self.found.min, self.found.max) {
                    self.ends = [lo, hi];
                }
                self.own_range = b;
            }
            ("f_an_range_low", FieldValue::Number(v)) if v.is_finite() => self.ends[0] = v,
            ("f_an_range_high", FieldValue::Number(v)) if v.is_finite() => self.ends[1] = v,
            ("f_an_comb_scale", FieldValue::Number(v)) if v.is_finite() && v > 0.0 => {
                self.scale = v
            }
            ("f_an_comb_density", FieldValue::Integer { value, .. }) => {
                self.density = value.clamp(2, 1000)
            }
            (key, value) => self.joints.set(key, &value),
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.active == 1 {
            if let Some(r) = crate::transformation::reference_of(item) {
                self.direction = if self.direction.as_ref() == Some(&r) {
                    None
                } else {
                    Some(r)
                };
                self.active = 0;
            }
            return Flow::Continue;
        }
        let feature = match item {
            SelItem::Feature(f) | SelItem::Sub { feature: f, .. } => *f,
            _ => return Flow::Continue,
        };
        let Some(shape) = cx.build.shape(feature) else {
            return Flow::Continue;
        };
        // The element the shape shows: a body's solid, a surface, a curve.
        let owner = shape.feature;
        match self.elements.iter().position(|&f| f == owner) {
            Some(i) => {
                self.elements.remove(i);
            }
            None => self.elements.push(owner),
        }
        Flow::Continue
    }

    fn read_at(&self, cx: &Cx, ray: &kangal_kernel::geom::Ray) -> Option<String> {
        let solids = self.solids(cx);
        let shapes: Vec<_> = solids.iter().map(|s| s.1).collect();
        read_at(self.tool, &self.colouring, self.pull(cx), &shapes, ray)
    }

    fn overlay(&self) -> Overlay {
        self.found.overlay.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.keep {
            if self.elements.is_empty() {
                return Err("err_an_keep_empty");
            }
            let base = match self.tool {
                Analysis::Draft => "Draft Analysis",
                Analysis::Curvature => "Curvature Analysis",
                Analysis::Connect => "Connect Checker",
            };
            let kind = FeatureKind::SurfaceCheck(self.kept());
            super::feature::commit(cx, self.editing, base, kind);
        }
        Ok(Flow::Finish)
    }
}
