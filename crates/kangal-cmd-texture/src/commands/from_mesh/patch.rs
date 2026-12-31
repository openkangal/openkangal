// SPDX-License-Identifier: AGPL-3.0-or-later
//! Patch from Mesh (docs/design/mesh-fit.md, *Patch*): a free-form surface
//! through the region of a mesh around the places clicked.

use super::{colour, mesh_at, mesh_to_begin, reading, row, slot, Scan};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::commands::feature;
use crate::doc::FeatureKind;
use crate::mesh_tools::fit::{smooth_region, Reach};
use crate::mesh_tools::free::{self, ScatterOptions, Scattered};
use crate::mesh_tools::triangle_at;
use kangal_kernel::geom::Mesh;
use std::f64::consts::FRAC_PI_3;
use std::sync::Arc;

const MESH: &str = "f_patch_mesh";
const PLACES: &str = "f_patch_places";
const CLEAR: &str = "f_patch_clear";
const EDGE: &str = "f_patch_edge";
const TURN: &str = "f_patch_turn";
const REACH: &str = "f_patch_reach";
const ORDER: &str = "f_patch_order";
const SPANS_U: &str = "f_patch_spans_u";
const SPANS_V: &str = "f_patch_spans_v";
const REFINE: &str = "f_patch_refine";
const SMOOTH: &str = "f_patch_smooth";
const TOLERANCE: &str = "f_patch_tolerance";
/// The button that computes it.
const FIT: &str = "f_patch_fit";
const RMS: &str = "f_patch_rms";
const LARGEST: &str = "f_patch_largest";
const NET: &str = "f_patch_net";
const OPEN: &str = "f_patch_open";

const ORDERS: &[&str] = &["opt_patch_cubic", "opt_patch_quintic"];
const SMOOTHER: &[&str] = &["opt_patch_near", "opt_patch_usual", "opt_patch_smooth"];
/// The weights of the bending they stand for.
const WEIGHTS: [f64; 3] = [1e-6, 1e-5, 1e-4];
const MOST_SPANS: i64 = 40;

/// What the patch depends on.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    region: Vec<u32>,
    options: ScatterOptions,
}

struct Made {
    asked: Asked,
    fit: Scattered,
    mesh: Mesh,
}

pub struct PatchFromMesh {
    scan: Option<Scan>,
    seeds: Vec<u32>,
    region: Vec<u32>,
    /// What `region` was grown for.
    grown: Option<(Vec<u32>, Reach)>,
    reach: Reach,
    order: usize,
    spans: [i64; 2],
    refine: bool,
    smooth: usize,
    /// mm; 0: as near as the noise of the mesh.
    tolerance: f64,
    made: Option<Made>,
    overlay: Overlay,
    refused: Option<&'static str>,
}

impl Default for PatchFromMesh {
    fn default() -> PatchFromMesh {
        PatchFromMesh {
            scan: None,
            seeds: Vec::new(),
            region: Vec::new(),
            grown: None,
            reach: Reach {
                edge: 15f64.to_radians(),
                turn: 55f64.to_radians(),
                distance: 0.0,
            },
            order: 0,
            spans: [4, 4],
            refine: true,
            smooth: 1,
            tolerance: 0.0,
            made: None,
            overlay: Overlay::default(),
            refused: None,
        }
    }
}

impl PatchFromMesh {
    fn take(&mut self, cx: &Cx, item: &SelItem) -> bool {
        let Some(mesh) = mesh_at(cx, item) else {
            return false;
        };
        if !self.scan.as_ref().is_some_and(|s| s.is_of(&mesh)) {
            self.scan = Some(Scan::new(mesh));
            self.seeds.clear();
        }
        true
    }

    fn asked(&self) -> Option<Asked> {
        let skin = self.scan.as_ref()?.skin.as_ref()?;
        Some(Asked {
            region: self.region.clone(),
            options: ScatterOptions {
                degree: [3, 5][self.order],
                spans: self.spans.map(|s| s as usize),
                smooth: WEIGHTS[self.smooth],
                noise: skin.noise,
                tolerance: self.tolerance,
                refine: self.refine,
            },
        })
    }

    /// The region for the clicks, and its picture.
    fn look(&mut self) {
        let Some(skin) = self.scan.as_ref().and_then(|s| s.skin.clone()) else {
            self.region.clear();
            (self.grown, self.made) = (None, None);
            self.overlay = Overlay::default();
            return;
        };
        let now = (self.seeds.clone(), self.reach);
        let is_grown = self.grown.as_ref() == Some(&now);
        if !is_grown {
            self.region = smooth_region(&skin, &self.seeds, self.reach);
            self.grown = Some(now);
        }
        let asked = self.asked();
        let had = self.made.is_some();
        self.made = (self.made.take()).filter(|m| Some(&m.asked) == asked.as_ref());
        if !is_grown || (had && self.made.is_none()) {
            self.draw();
        }
    }

    /// The region: plain, or in the colours of its distance from the patch.
    fn draw(&mut self) {
        let Some(skin) = self.scan.as_ref().and_then(|s| s.skin.clone()) else {
            return;
        };
        let corners: Vec<_> = self.region.iter().map(|t| skin.corners(*t)).collect();
        let shaded = match &self.made {
            None => corners.iter().map(|c| (*c, [colour(0.0); 3])).collect(),
            Some(m) => {
                let far = free::distances(&m.mesh, &corners);
                let scale = self.tolerance.max(4.0 * skin.noise).max(1e-4 * skin.size);
                let tint = |d: [f64; 3]| d.map(|d| colour(d / scale));
                (corners.iter().zip(far))
                    .map(|(c, d)| (*c, tint(d)))
                    .collect()
            }
        };
        self.overlay = Overlay {
            shaded: Arc::new(shaded),
            ..Overlay::default()
        };
    }

    fn fit(&mut self) -> Result<(), &'static str> {
        let scan = self.scan.as_ref().ok_or("err_fit_no_mesh")?;
        if self.region.is_empty() {
            return Err("err_fit_no_place");
        }
        if self.made.is_some() {
            return Ok(());
        }
        let skin = scan.skin.clone().ok_or("err_fit_no_mesh")?;
        let asked = self.asked().ok_or("err_fit_no_mesh")?;
        let (fit, _) = free::patch(&skin, &self.region, &asked.options)?;
        let mesh = free::sheet_mesh(&fit.surface)?;
        self.made = Some(Made { asked, fit, mesh });
        self.draw();
        Ok(())
    }
}

impl Command for PatchFromMesh {
    fn id(&self) -> &'static str {
        "gt_mesh_patch"
    }

    fn prompt(&self) -> &'static str {
        "prompt_gt_mesh_patch"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.scan = mesh_to_begin(cx).map(Scan::new);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(id) = self.scan.as_ref().map(|s| s.id) {
            if !self.take(cx, &SelItem::Feature(id)) {
                self.scan = None;
                self.seeds.clear();
            }
        }
        self.look();
    }

    fn fields(&self) -> Vec<Field> {
        let mesh = self.scan.as_ref().map(|s| Pick::Feature(s.id));
        let enabled = !self.seeds.is_empty();
        let spans = |value| FieldValue::Integer {
            value,
            min: 1,
            max: MOST_SPANS,
        };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let mut out = vec![
            slot(MESH, mesh, true),
            row(PLACES, FieldValue::Count(self.seeds.len())),
            row(CLEAR, FieldValue::Button { enabled }),
            row(EDGE, FieldValue::Angle(self.reach.edge)),
            row(TURN, FieldValue::Angle(self.reach.turn)),
            row(REACH, FieldValue::Length(self.reach.distance)),
            row(ORDER, choice(ORDERS, self.order)),
            row(SPANS_U, spans(self.spans[0])),
            row(SPANS_V, spans(self.spans[1])),
            row(REFINE, FieldValue::Bool(self.refine)),
            row(SMOOTH, choice(SMOOTHER, self.smooth)),
            row(TOLERANCE, FieldValue::Length(self.tolerance)),
            row(FIT, FieldValue::Button { enabled }),
        ];
        if let Some(m) = &self.made {
            out.push(row(RMS, reading(m.fit.rms, Unit::Length)));
            out.push(row(LARGEST, reading(m.fit.largest, Unit::Length)));
            out.push(row(NET, FieldValue::Text));
            if m.fit.open > 0 {
                out.push(row(OPEN, FieldValue::Count(m.fit.open)));
            }
        }
        out
    }

    fn text(&self, _key: &str, _lang: crate::i18n::Lang) -> String {
        let net = self.made.as_ref().map(|m| m.fit.surface.count());
        net.map_or(String::new(), |[u, v]| format!("{u} x {v}"))
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let spans = |v: i64| v.clamp(1, MOST_SPANS);
        match (key, value) {
            (MESH, FieldValue::Slot { filled: None, .. }) => {
                self.scan = None;
                self.seeds.clear();
            }
            (EDGE, FieldValue::Angle(a)) if a > 0.0 && a <= FRAC_PI_3 => self.reach.edge = a,
            (TURN, FieldValue::Angle(a)) if a > 0.0 && a <= FRAC_PI_3 => self.reach.turn = a,
            (REACH, FieldValue::Length(d)) if d.is_finite() && d >= 0.0 => self.reach.distance = d,
            (ORDER, FieldValue::Choice { selected, .. }) => {
                self.order = selected.min(ORDERS.len() - 1)
            }
            (SPANS_U, FieldValue::Integer { value, .. }) => self.spans[0] = spans(value),
            (SPANS_V, FieldValue::Integer { value, .. }) => self.spans[1] = spans(value),
            (REFINE, FieldValue::Bool(b)) => self.refine = b,
            (SMOOTH, FieldValue::Choice { selected, .. }) => {
                self.smooth = selected.min(SMOOTHER.len() - 1)
            }
            (TOLERANCE, FieldValue::Length(d)) if d.is_finite() && d >= 0.0 => self.tolerance = d,
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            CLEAR => self.seeds.clear(),
            FIT => {
                self.look();
                self.fit()?;
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if !self.take(cx, item) {
            self.refused = Some("err_fit_no_mesh");
            return Flow::Continue;
        }
        // A click in the tree names the mesh alone.
        let skin = self.scan.as_ref().and_then(|s| s.skin.clone());
        if let (Some(at), Some(skin)) = (cx.pick_at, skin) {
            let seed = triangle_at(&skin, at).filter(|t| !self.seeds.contains(t));
            self.seeds.extend(seed);
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.made.as_ref().map(|m| m.mesh.clone())
    }

    fn overlay(&self) -> Overlay {
        self.overlay.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.look();
        self.fit()?;
        let (Some(scan), Some(made)) = (&self.scan, &self.made) else {
            return Err("err_fit_no_mesh");
        };
        let shape = free::dead_sheet(&made.fit.surface, &scan.name(cx))?;
        feature::commit(cx, None, shape.base_name(), FeatureKind::DatumShape(shape));
        Ok(Flow::Finish)
    }
}
