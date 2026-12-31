// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve on Mesh (docs/design/mesh-fit.md, *Curve*): a curve that follows a mesh
//! through the places clicked.

use super::{mesh_at, mesh_to_begin, reading, row, slot, Scan};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::commands::feature;
use crate::doc::FeatureKind;
use crate::mesh_tools::free::{self, CurveWish, Ground, OnMesh};
use glam::DVec3;

const MESH: &str = "f_way_mesh";
const PLACES: &str = "f_way_places";
const BACK: &str = "f_way_back";
const CLEAR: &str = "f_way_clear";
const KIND: &str = "f_way_kind";
const CLOSED: &str = "f_way_closed";
const TOLERANCE: &str = "f_way_tolerance";
const LONG: &str = "f_way_length";
const LARGEST: &str = "f_way_largest";

const KINDS: &[&str] = &["opt_way_smooth", "opt_way_shortest"];

pub struct CurveOnMesh {
    scan: Option<Scan>,
    ground: Option<Ground>,
    places: Vec<DVec3>,
    wish: CurveWish,
    /// The curve, and what it was made for.
    made: Option<Result<OnMesh, &'static str>>,
    asked: Option<(Vec<DVec3>, CurveWish)>,
    refused: Option<&'static str>,
}

impl Default for CurveOnMesh {
    fn default() -> CurveOnMesh {
        CurveOnMesh {
            scan: None,
            ground: None,
            places: Vec::new(),
            wish: CurveWish {
                shortest: false,
                closed: false,
                tolerance: 0.1,
            },
            made: None,
            asked: None,
            refused: None,
        }
    }
}

impl CurveOnMesh {
    fn set(&mut self, scan: Option<Scan>) {
        let skin = scan.as_ref().and_then(|s| s.skin.clone());
        self.ground = skin.map(Ground::new);
        self.scan = scan;
        self.places.clear();
        (self.made, self.asked) = (None, None);
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> bool {
        let Some(mesh) = mesh_at(cx, item) else {
            return false;
        };
        if !self.scan.as_ref().is_some_and(|s| s.is_of(&mesh)) {
            self.set(Some(Scan::new(mesh)));
        }
        true
    }

    fn look(&mut self) {
        let asked = (self.places.clone(), self.wish);
        if self.asked.as_ref() == Some(&asked) {
            return;
        }
        let ground = self.ground.as_ref();
        self.made = ground.map(|g| free::curve_on(g, &self.places, self.wish));
        self.asked = Some(asked);
    }
}

impl Command for CurveOnMesh {
    fn id(&self) -> &'static str {
        "gt_mesh_curve"
    }

    fn prompt(&self) -> &'static str {
        "prompt_gt_mesh_curve"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.set(mesh_to_begin(cx).map(Scan::new));
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(id) = self.scan.as_ref().map(|s| s.id) {
            if !self.take(cx, &SelItem::Feature(id)) {
                self.set(None);
            }
        }
        self.look();
    }

    fn fields(&self) -> Vec<Field> {
        let mesh = self.scan.as_ref().map(|s| Pick::Feature(s.id));
        let enabled = !self.places.is_empty();
        let kind = FieldValue::Choice {
            options: KINDS,
            selected: usize::from(self.wish.shortest),
        };
        let mut out = vec![
            slot(MESH, mesh, true),
            row(PLACES, FieldValue::Count(self.places.len())),
            row(BACK, FieldValue::Button { enabled }),
            row(CLEAR, FieldValue::Button { enabled }),
            row(KIND, kind),
            row(CLOSED, FieldValue::Bool(self.wish.closed)),
            row(TOLERANCE, FieldValue::Length(self.wish.tolerance)),
        ];
        if let Some(Ok(c)) = &self.made {
            out.push(row(LONG, reading(c.length, Unit::Length)));
            out.push(row(LARGEST, reading(c.largest, Unit::Length)));
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (MESH, FieldValue::Slot { filled: None, .. }) => self.set(None),
            (KIND, FieldValue::Choice { selected, .. }) => self.wish.shortest = selected == 1,
            (CLOSED, FieldValue::Bool(b)) => self.wish.closed = b,
            (TOLERANCE, FieldValue::Length(d)) if d.is_finite() && d > 0.0 => {
                self.wish.tolerance = d
            }
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            BACK => {
                self.places.pop();
            }
            CLEAR => self.places.clear(),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if !self.take(cx, item) {
            self.refused = Some("err_fit_no_mesh");
            return Flow::Continue;
        }
        let foot = |p| self.ground.as_ref().and_then(|g| g.foot(p));
        if let Some(at) = cx.pick_at.and_then(foot) {
            let is_new = self.places.iter().all(|p| p.distance(at) > 1e-6);
            if is_new {
                self.places.push(at);
            }
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay {
            points: self.places.clone(),
            ..Overlay::default()
        };
        if let Some(Ok(c)) = &self.made {
            for piece in &c.pieces {
                const STEPS: usize = 200;
                let [from, to] = piece.domain();
                let at = |k: usize| piece.eval(from + (to - from) * k as f64 / STEPS as f64);
                out.curves.extend((0..STEPS).map(|k| [at(k), at(k + 1)]));
            }
        }
        out
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.look();
        let scan = self.scan.as_ref().ok_or("err_fit_no_mesh")?;
        let made = self.made.as_ref().ok_or("err_fit_no_mesh")?;
        let made = made.as_ref().map_err(|e| *e)?;
        let shape = free::dead_wire(&made.pieces, &scan.name(cx))?;
        feature::commit(cx, None, shape.base_name(), FeatureKind::DatumShape(shape));
        Ok(Flow::Finish)
    }
}
