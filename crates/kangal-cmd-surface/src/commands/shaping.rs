// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialogs of the shape tools (docs/design/surface-options.md §5 to §9):
//! Network, Corner, Deform, Near and Untrim, one command type with the feature
//! it makes as its data.
//!
//! Every dialog opens at once with its boxes; an empty box waits. A pick a
//! box cannot take says why ([`Command::refusal`]). What lay in a box when
//! the kind of a Deform changes stays there.

mod bulge;
mod cage;
mod cure;
mod pattern;
mod slots;

use super::feature::{self, Outcome};
use super::profile_box::{after, gives_curves, whole_curve};
use crate::body::Body;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::Lang;
use crate::reference::final_body;
use crate::shaping::{Corner, Deform, DeformKind, Near, Network, SurfacePattern, Untrim};
use crate::wireframe as wf;
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use slots::Slot;

const NOTE: &str = "f_gsd_state";

/// What a box takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    /// A whole curve, an edge, a sketch.
    Curve,
    /// A straight line or edge.
    Line,
    Direction,
    /// A line, an edge, the axis of a round face.
    Axis,
    Point,
    /// Points; an element may give several.
    Points,
    /// A whole result: a surface or a curve; or a face, an edge.
    Element,
    /// Anything with a place.
    Place,
    Face,
    /// A face, a surface or a plane.
    Support,
}

impl Want {
    fn prompt(self) -> &'static str {
        match self {
            Want::Curve => "prompt_gsd_wire_curve",
            Want::Line => "prompt_deform_axis",
            Want::Direction => "prompt_gsd_along",
            Want::Axis => "prompt_pattern_axis",
            Want::Point => "prompt_gsd_point",
            Want::Points => "prompt_gsd_points",
            Want::Element => "prompt_gsd_element",
            Want::Place => "prompt_near_place",
            Want::Face => "prompt_untrim_face",
            Want::Support => "prompt_network_supports",
        }
    }

    fn refusal(self) -> &'static str {
        match self {
            Want::Curve => "err_gsd_parallel_curve",
            Want::Line => "err_deform_axis",
            Want::Direction => "err_gsd_sweep_direction",
            Want::Axis => "err_pattern_axis",
            Want::Point | Want::Points => "err_ref_not_point",
            Want::Element => "err_gsd_op_input",
            Want::Place => "err_gsd_input",
            Want::Face => "err_untrim_one",
            Want::Support => "err_gsd_support",
        }
    }
}

const SIZES: [&str; 3] = ["f_deform_x", "f_deform_y", "f_deform_z"];

/// A dialog of a shape tool.
pub struct ShapingCommand {
    data: FeatureKind,
    editing: Option<FeatureId>,
    active: usize,
    picks: Vec<Vec<Pick>>,
    result: Outcome<Mesh>,
    /// Corner of one curve: how many it has, and which one the row of its own
    /// radius is about.
    corners: usize,
    corner: usize,
    /// Corner of two curves in no plane: the least radius it has in space.
    least: Option<f64>,
    /// Deform by a bulge: what is told of it.
    bulge: bulge::Told,
    /// Surface Pattern: the middles of the copies with their numbers.
    middles: Vec<(u32, DVec3)>,
    /// Deform by a cage: where its points stand and the one chosen.
    cage: Vec<DVec3>,
    cage_point: usize,
    refusal: Option<&'static str>,
}

impl ShapingCommand {
    fn new(data: FeatureKind) -> ShapingCommand {
        ShapingCommand {
            data,
            editing: None,
            active: 0,
            picks: Vec::new(),
            result: Outcome::Missing("err_gsd_missing"),
            corners: 0,
            corner: 0,
            least: None,
            bulge: None,
            middles: Vec::new(),
            cage: Vec::new(),
            cage_point: 0,
            refusal: None,
        }
    }

    pub fn network() -> ShapingCommand {
        ShapingCommand::new(FeatureKind::Network(Network::default()))
    }

    pub fn corner() -> ShapingCommand {
        ShapingCommand::new(FeatureKind::Corner(Corner::default()))
    }

    pub fn deform() -> ShapingCommand {
        ShapingCommand::new(FeatureKind::Deform(Deform::default()))
    }

    pub fn near() -> ShapingCommand {
        ShapingCommand::new(FeatureKind::Near(Near::default()))
    }

    pub fn pattern() -> ShapingCommand {
        ShapingCommand::new(FeatureKind::SurfacePattern(SurfacePattern::default()))
    }

    pub fn untrim() -> ShapingCommand {
        ShapingCommand::new(FeatureKind::Untrim(Untrim::default()))
    }

    /// The dialog redefining feature `id`, a shape tool.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> ShapingCommand {
        ShapingCommand {
            editing: Some(id),
            ..ShapingCommand::new(kind.clone())
        }
    }

    fn slots(&self) -> &'static [Slot] {
        slots::of(&self.data)
    }

    /// The list box `key`, or the single one.
    fn list(&mut self, key: &str) -> Option<&mut Vec<Reference>> {
        match (&mut self.data, key) {
            (FeatureKind::Network(x), "f_network_first") => Some(&mut x.first),
            (FeatureKind::Network(x), "f_network_second") => Some(&mut x.second),
            (FeatureKind::Network(x), "f_network_supports") => Some(&mut x.supports),
            (FeatureKind::SurfacePattern(x), "f_srf_pattern_points") => Some(&mut x.points),
            (FeatureKind::Deform(x), "f_deform_held") => Some(&mut x.held),
            (FeatureKind::Deform(x), "f_deform_from") => Some(&mut x.from),
            (FeatureKind::Deform(x), "f_deform_to") => Some(&mut x.to),
            _ => None,
        }
    }

    fn one(&mut self, key: &str) -> Option<&mut Option<Reference>> {
        Some(match (&mut self.data, key) {
            (FeatureKind::Corner(x), "f_corner_first") => &mut x.first,
            (FeatureKind::Corner(x), "f_corner_second") => &mut x.second,
            (FeatureKind::Corner(x), "f_corner_support") => &mut x.support,
            (FeatureKind::Corner(x), "f_corner_seen") => &mut x.seen,
            (FeatureKind::Deform(x), "f_deform_element") => &mut x.element,
            (FeatureKind::Deform(x), "f_deform_axis") => &mut x.axis,
            (FeatureKind::Deform(x), "f_deform_direction") => &mut x.direction,
            (FeatureKind::Deform(x), "f_deform_center") => &mut x.center,
            (FeatureKind::Deform(x), "f_deform_outline") => &mut x.outline,
            (FeatureKind::Deform(x), "f_deform_cage_frame") => &mut x.cage_frame,
            (FeatureKind::Deform(x), "f_deform_onto" | "f_deform_onto_face") => &mut x.onto,
            (
                FeatureKind::Deform(x),
                "f_deform_base" | "f_deform_base_face" | "f_deform_held_face",
            ) => &mut x.base,
            (FeatureKind::Near(x), "f_near_element") => &mut x.element,
            (FeatureKind::Near(x), "f_near_place") => &mut x.near,
            (FeatureKind::SurfacePattern(x), "f_srf_pattern_element") => &mut x.element,
            (FeatureKind::SurfacePattern(x), "f_srf_pattern_direction" | "f_srf_pattern_axis") => {
                &mut x.direction
            }
            (FeatureKind::SurfacePattern(x), "f_srf_pattern_direction2") => &mut x.direction2,
            (FeatureKind::SurfacePattern(x), "f_srf_pattern_anchor") => &mut x.anchor,
            (FeatureKind::SurfacePattern(x), "f_srf_pattern_curve") => &mut x.curve,
            (FeatureKind::Untrim(x), _) => &mut x.element,
            _ => return None,
        })
    }

    /// The further ones of a box whose first one is stored apart.
    fn more(&mut self) -> Option<&mut Vec<Reference>> {
        match &mut self.data {
            FeatureKind::Untrim(x) => Some(&mut x.more),
            _ => None,
        }
    }

    fn holds(&mut self, key: &str) -> Vec<Reference> {
        if let Some(l) = self.list(key) {
            return l.clone();
        }
        let mut held: Vec<Reference> = self.one(key).and_then(|r| r.clone()).into_iter().collect();
        held.extend(self.more().map(|m| m.clone()).unwrap_or_default());
        held
    }

    /// `r` into box `key`, or out of it when it is there.
    fn put(&mut self, key: &str, r: Reference) {
        if let Some(l) = self.list(key) {
            match l.iter().position(|x| *x == r) {
                Some(i) => {
                    l.remove(i);
                }
                None => l.push(r),
            }
        } else if self.more().is_some() {
            let mut held = self.holds(key);
            match held.iter().position(|x| *x == r) {
                Some(i) => {
                    held.remove(i);
                }
                None => held.push(r),
            }
            let mut held = held.into_iter();
            if let Some(one) = self.one(key) {
                *one = held.next();
            }
            if let Some(more) = self.more() {
                *more = held.collect();
            }
        } else if let Some(one) = self.one(key) {
            *one = (one.as_ref() != Some(&r)).then_some(r);
        }
    }

    /// What a click stands for in a box, or why the box cannot take it.
    fn taken(&self, cx: &Cx, want: Want, item: &SelItem) -> Result<Reference, &'static str> {
        let r = crate::transformation::reference_of(item).ok_or(want.refusal())?;
        let r = match want {
            Want::Curve => whole_curve(cx, r),
            Want::Element | Want::Place => whole_result(cx, r),
            _ => r,
        };
        if after(cx, self.editing, &r) {
            return Err("err_ref_later");
        }
        let body = final_body(&cx.build);
        let mut geo = wf::Geo::default();
        let known = wf::gather(&cx.doc, &cx.build, &body, &r, &mut geo).is_ok();
        let fits = match want {
            Want::Curve => gives_curves(cx, &r),
            Want::Line => {
                matches!(geo.curves[..], [(kangal_kernel::curve::Curve::Line(_), _)])
                    && geo.points.is_empty()
                    && !geo.has_surfaces()
            }
            Want::Direction => cx.accepts(SelFilter::Direction, item),
            Want::Axis => cx.accepts(SelFilter::Axis, item),
            Want::Point => wf::point(&cx.doc, &cx.build, &body, &r).is_ok(),
            Want::Points => {
                known && !geo.points.is_empty() && geo.curves.is_empty() && !geo.has_surfaces()
            }
            Want::Element => {
                known && geo.planes.is_empty() && (!geo.faces.is_empty() || !geo.curves.is_empty())
            }
            Want::Place => known,
            Want::Face => known && !geo.faces.is_empty() && geo.curves.is_empty(),
            Want::Support => {
                known && geo.has_surfaces() && geo.curves.is_empty() && geo.points.is_empty()
            }
        };
        fits.then_some(r).ok_or(want.refusal())
    }

    fn outcome(&self, cx: &Cx) -> Outcome<Body> {
        let mut me = ShapingCommand::new(self.data.clone());
        for s in self.slots() {
            if !s.optional && me.holds(s.key).is_empty() {
                return Outcome::Missing("err_gsd_missing");
            }
        }
        if crate::shaping::references(&self.data)
            .into_iter()
            .any(|r| after(cx, self.editing, r))
        {
            return Outcome::Failed("err_ref_later".into());
        }
        let feature = self.editing.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        Outcome::of(crate::shaping::build(
            &cx.doc, &cx.build, &self.data, feature, &body,
        ))
    }

    /// The rows after the boxes.
    fn values(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        match &self.data {
            FeatureKind::Network(x) => {
                vec![row("f_network_tolerance", FieldValue::Length(x.tolerance))]
            }
            FeatureKind::Corner(x) => {
                let mut rows = vec![
                    row("f_corner_radius", FieldValue::Length(x.radius)),
                    row("f_corner_soft", FieldValue::Bool(x.soft)),
                ];
                if x.second.is_some() {
                    rows.push(row(
                        "f_corner_solution",
                        FieldValue::Integer {
                            value: i64::from(x.solution) + 1,
                            min: 1,
                            max: 99,
                        },
                    ));
                    rows.push(row("f_corner_trim1", FieldValue::Bool(x.trim_first)));
                    rows.push(row("f_corner_trim2", FieldValue::Bool(x.trim_second)));
                    if let Some(value) = self.least {
                        let key = match value < 0.5 * x.radius {
                            true => "f_corner_least_tight",
                            false => "f_corner_least",
                        };
                        rows.push(row(
                            key,
                            FieldValue::Reading {
                                value,
                                unit: crate::command::Unit::Length,
                                approx: false,
                            },
                        ));
                    }
                } else if self.corners > 1 {
                    let k = self.corner.min(self.corners - 1);
                    rows.push(row(
                        "f_gsd_corner",
                        FieldValue::Integer {
                            value: k as i64 + 1,
                            min: 1,
                            max: self.corners as i64,
                        },
                    ));
                    rows.push(row("f_gsd_corner_own", FieldValue::Length(x.radius_at(k))));
                }
                rows
            }
            FeatureKind::Deform(x) => {
                let mut rows = Vec::new();
                let caged = x.kind == DeformKind::Cage;
                let size = x.kind == DeformKind::Size;
                let laid = x.kind == DeformKind::FlowSurface;
                if caged {
                    rows.extend(cage::values(x, self.cage_point));
                } else if x.kind == DeformKind::Bulge {
                    rows.extend(bulge::values(x, self.bulge));
                } else if x.kind == DeformKind::Raise {
                    rows.push(row("f_deform_distance", FieldValue::Length(x.distance)));
                    rows.push(row("f_deform_soft", FieldValue::Length(x.soft)));
                } else if x.kind == DeformKind::Carry {
                    rows.push(row("f_deform_fades", FieldValue::Bool(x.fades)));
                    if x.fades {
                        rows.push(row("f_deform_radius", FieldValue::Length(x.radius)));
                    }
                } else if size {
                    let of = SIZES.into_iter().zip(x.sizes);
                    rows.extend(of.map(|(key, v)| row(key, FieldValue::Number(v))));
                } else if x.kind == DeformKind::Cure {
                    rows.extend(cure::values(&x.cure));
                } else if x.kind == DeformKind::Flow {
                    rows.push(row("f_deform_stretch", FieldValue::Bool(x.stretch)));
                } else if x.kind.turns() {
                    rows.push(row("f_deform_angle", FieldValue::Angle(x.angle)));
                } else if x.kind.scales() {
                    rows.push(row("f_deform_factor", FieldValue::Number(x.factor)));
                } else if !laid {
                    rows.push(row("f_deform_distance", FieldValue::Length(x.distance)));
                }
                if x.kind == DeformKind::Pull {
                    rows.push(row("f_deform_radius", FieldValue::Length(x.radius)));
                }
                if !size && !caged && x.kind != DeformKind::Carry {
                    rows.push(row("f_deform_reverse", FieldValue::Bool(x.reversed)));
                }
                if x.kind.turns() {
                    rows.push(row("f_deform_middle", FieldValue::Bool(x.from_middle)));
                }
                let runs = matches!(
                    x.kind,
                    DeformKind::Bend
                        | DeformKind::Twist
                        | DeformKind::Taper
                        | DeformKind::Stretch
                        | DeformKind::Shear
                        | DeformKind::Flow
                );
                if x.axis.is_some() && runs {
                    rows.push(row("f_deform_to_ends", FieldValue::Bool(x.to_ends)));
                }
                if matches!(x.element, Some(Reference::Sub(_))) {
                    rows.push(row("f_deform_skin", FieldValue::Bool(x.skin)));
                }
                rows
            }
            FeatureKind::SurfacePattern(x) => pattern::values(x),
            FeatureKind::Near(x) => vec![row("f_near_furthest", FieldValue::Bool(x.furthest))],
            FeatureKind::Untrim(x) => {
                vec![row("f_untrim_holes", FieldValue::Bool(x.holes_only))]
            }
            _ => Vec::new(),
        }
    }
}

/// A click on an edge or a face of a curve or surface result stands for all
/// of it, as in the other surface dialogs; a face of a solid for itself.
fn whole_result(cx: &Cx, r: Reference) -> Reference {
    if let Reference::Sub(_) = r {
        if let Some(&owner) = r.features().last() {
            let geometry = (cx.doc.feature(owner)).is_some_and(|f| f.kind.is_geometry_feature());
            let kind = cx.build.body(owner).and_then(|b| b.solid.kind());
            if geometry && matches!(kind, Some(BodyKind::Wire | BodyKind::Sheet)) {
                return Reference::Plane(owner);
            }
        }
    }
    r
}

impl Command for ShapingCommand {
    fn id(&self) -> &'static str {
        match &self.data {
            FeatureKind::Network(_) => "gsd_network",
            FeatureKind::Corner(_) => "gsd_corner",
            FeatureKind::Deform(_) => "gsd_deform",
            FeatureKind::Near(_) => "gsd_near",
            FeatureKind::SurfacePattern(_) => "gsd_pattern",
            _ => "gsd_untrim",
        }
    }

    fn prompt(&self) -> &'static str {
        self.slots()
            .get(self.active)
            .map_or("prompt_gsd_element", |s| s.want.prompt())
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn request(&self) -> Request {
        let filter = match self.slots().get(self.active).map(|s| s.want) {
            Some(Want::Direction) => SelFilter::Direction,
            Some(Want::Axis) => SelFilter::Axis,
            _ => SelFilter::Wireframe,
        };
        Request {
            pick: Some(filter),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        if let FeatureKind::Deform(x) = &self.data {
            rows.push(Field {
                key: "f_deform_kind",
                value: FieldValue::Choice {
                    options: DeformKind::LABELS,
                    selected: x.kind.index(),
                },
            });
        }
        if let FeatureKind::SurfacePattern(x) = &self.data {
            rows.push(pattern::kind_row(x));
        }
        for (k, s) in self.slots().iter().enumerate() {
            let filled = match self.picks.get(k).map(Vec::as_slice).unwrap_or(&[]) {
                [] => None,
                [one] => Some(*one),
                many => Some(Pick::Several(many.len())),
            };
            rows.push(Field {
                key: s.key,
                value: FieldValue::Slot {
                    filled,
                    active: self.active == k,
                },
            });
        }
        rows.extend(self.values());
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if let (FeatureKind::SurfacePattern(x), pattern::LEFT_OUT) = (&self.data, key) {
            return pattern::left_out_text(x, lang);
        }
        if let (FeatureKind::Deform(x), cure::TOLD) = (&self.data, key) {
            return cure::told(&x.cure, lang);
        }
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let FieldValue::Slot { filled, active } = value {
            let Some(k) = self.slots().iter().position(|s| s.key == key) else {
                return;
            };
            if filled.is_none() {
                if let Some(l) = self.list(key) {
                    l.clear();
                } else if let Some(one) = self.one(key) {
                    *one = None;
                    if let Some(more) = self.more() {
                        more.clear();
                    }
                }
            }
            if active {
                self.active = k;
            }
            return;
        }
        if let FeatureKind::Deform(x) = &mut self.data {
            if cage::set(x, &mut self.cage_point, key, &value)
                || cure::set(&mut x.cure, key, &value)
            {
                return;
            }
        }
        match (&mut self.data, key, value) {
            (FeatureKind::Network(x), "f_network_tolerance", FieldValue::Length(v)) => {
                x.tolerance = v;
            }
            (FeatureKind::Corner(x), "f_corner_radius", FieldValue::Length(v)) => x.radius = v,
            (FeatureKind::Corner(x), "f_corner_soft", FieldValue::Bool(v)) => x.soft = v,
            (FeatureKind::Corner(_), "f_gsd_corner", FieldValue::Integer { value, .. }) => {
                self.corner = (value - 1).max(0) as usize;
            }
            (FeatureKind::Corner(x), "f_gsd_corner_own", FieldValue::Length(v)) => {
                x.set_radius_at(self.corner.min(self.corners.saturating_sub(1)), v);
            }
            (FeatureKind::Corner(x), "f_corner_solution", FieldValue::Integer { value, .. }) => {
                x.solution = (value - 1).clamp(0, 98) as u32;
            }
            (FeatureKind::Corner(x), "f_corner_trim1", FieldValue::Bool(v)) => x.trim_first = v,
            (FeatureKind::Corner(x), "f_corner_trim2", FieldValue::Bool(v)) => x.trim_second = v,
            (FeatureKind::Deform(x), "f_deform_kind", FieldValue::Choice { selected, .. }) => {
                let was = x.kind;
                x.kind = DeformKind::ALL[selected.min(DeformKind::ALL.len() - 1)];
                // A curve to flow onto is no face, a face to flow from is not
                // the one that is held.
                let own = |k: &DeformKind| {
                    matches!(
                        k,
                        DeformKind::Flow | DeformKind::FlowSurface | DeformKind::Cure
                    )
                };
                if was != x.kind && [was, x.kind].iter().all(own) {
                    x.onto = None;
                    x.base = None;
                }
            }
            (FeatureKind::Deform(x), "f_deform_angle", FieldValue::Angle(v)) => x.angle = v,
            (FeatureKind::Deform(x), "f_deform_factor", FieldValue::Number(v)) => x.factor = v,
            (FeatureKind::Deform(x), "f_deform_distance", FieldValue::Length(v)) => x.distance = v,
            (FeatureKind::Deform(x), "f_deform_radius", FieldValue::Length(v)) => x.radius = v,
            (FeatureKind::Deform(x), key, FieldValue::Number(v)) if SIZES.contains(&key) => {
                let k = SIZES.iter().position(|s| *s == key).unwrap_or(0);
                x.sizes[k] = v;
            }
            (FeatureKind::Deform(x), "f_deform_soft", FieldValue::Length(v)) => x.soft = v,
            (FeatureKind::Deform(x), "f_deform_fades", FieldValue::Bool(v)) => x.fades = v,
            (FeatureKind::Deform(x), "f_deform_reverse", FieldValue::Bool(v)) => x.reversed = v,
            (FeatureKind::Deform(x), "f_deform_middle", FieldValue::Bool(v)) => x.from_middle = v,
            (FeatureKind::Deform(x), "f_deform_to_ends", FieldValue::Bool(v)) => x.to_ends = v,
            (FeatureKind::Deform(x), "f_deform_skin", FieldValue::Bool(v)) => x.skin = v,
            (FeatureKind::Deform(x), "f_deform_stretch", FieldValue::Bool(v)) => x.stretch = v,
            (FeatureKind::SurfacePattern(x), key, value) => pattern::set(x, key, value),
            (FeatureKind::Near(x), "f_near_furthest", FieldValue::Bool(v)) => x.furthest = v,
            (FeatureKind::Untrim(x), "f_untrim_holes", FieldValue::Bool(v)) => x.holes_only = v,
            _ => {}
        }
        self.active = self.active.min(self.slots().len() - 1);
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.picks = self
            .slots()
            .iter()
            .map(|s| {
                (self.holds(s.key).iter())
                    .map(|r| crate::transformation::pick_of(cx, r))
                    .collect()
            })
            .collect();
        self.result = self.outcome(cx).map(|b| preview_mesh(&b.solid));
        self.corners = match &self.data {
            FeatureKind::Corner(x) if x.second.is_none() => x.first.as_ref().map_or(0, |r| {
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                crate::shaping::corner_count(&cx.doc, &cx.build, r, &body)
            }),
            _ => 0,
        };
        self.least = match &self.data {
            FeatureKind::Corner(x) if x.seen.is_some() && x.second.is_some() => {
                let feature = self.editing.unwrap_or(FeatureId(0));
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                crate::shaping::corner_told(&cx.doc, &cx.build, x, feature, &body)
                    .ok()
                    .and_then(|made| made.1)
            }
            _ => None,
        };
        self.bulge = match &self.data {
            FeatureKind::Deform(x) => bulge::told(cx, x, self.editing.unwrap_or(FeatureId(0))),
            _ => None,
        };
        self.cage_point = match &self.data {
            FeatureKind::Deform(x) => self.cage_point.min(x.cage_points().max(1) - 1),
            _ => 0,
        };
        self.cage = match &self.data {
            FeatureKind::Deform(x) if x.kind == DeformKind::Cage && x.element.is_some() => {
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                crate::shaping::cage_places(&cx.doc, &cx.build, x, &body).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        self.middles = match &self.data {
            FeatureKind::SurfacePattern(x) => {
                let feature = self.editing.unwrap_or(FeatureId(0));
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                crate::shaping::pattern_middles(&cx.doc, &cx.build, x, feature, &body)
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        };
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let slots = self.slots();
        let Some(s) = slots.get(self.active) else {
            return Flow::Continue;
        };
        self.refusal = None;
        let r = match self.taken(cx, s.want, item) {
            Ok(r) => r,
            Err(why) => {
                self.refusal = Some(why);
                return Flow::Continue;
            }
        };
        self.put(s.key, r);
        if self.list(s.key).is_none() {
            // On to the next box that must be filled; from the first curve
            // of a corner to the second.
            let next = (0..slots.len())
                .find(|&j| !slots[j].optional && self.holds(slots[j].key).is_empty());
            let corner = matches!(&self.data, FeatureKind::Corner(x)
                if x.first.is_some() && x.second.is_none());
            if let Some(j) = next.or(corner.then_some(1)) {
                self.active = j;
            }
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refusal.take()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    /// A ring at each copy, to leave it out or take it in again.
    fn overlay(&self) -> Overlay {
        Overlay {
            handles: if self.cage.is_empty() {
                self.middles.iter().skip(1).map(|m| m.1).collect()
            } else {
                self.cage.clone()
            },
            ..Overlay::default()
        }
    }

    fn drags_handles(&self) -> bool {
        !self.cage.is_empty()
    }

    fn drag_handle(&mut self, cx: &mut Cx, index: usize, by: DVec3) -> bool {
        match &mut self.data {
            FeatureKind::Deform(x) if index < self.cage.len() => {
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                let by = crate::shaping::cage_way(&cx.doc, &cx.build, x, &body, by).unwrap_or(by);
                cage::drag(x, index, by);
                self.cage_point = index;
                true
            }
            _ => false,
        }
    }

    fn click_handle(&mut self, _cx: &mut Cx, index: usize) -> bool {
        if index < self.cage.len() {
            self.cage_point = index;
            return true;
        }
        match (&mut self.data, self.middles.get(index + 1)) {
            (FeatureKind::SurfacePattern(x), Some((n, _))) => {
                x.toggle(*n);
                true
            }
            _ => false,
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome(cx).ready()?;
        let base = match &self.data {
            FeatureKind::Network(_) => "Network",
            FeatureKind::Corner(_) => "Corner",
            FeatureKind::Deform(_) => "Deform",
            FeatureKind::Near(_) => "Near",
            FeatureKind::SurfacePattern(_) => "Surface Pattern",
            _ => "Untrim",
        };
        feature::commit(cx, self.editing, base, self.data.clone());
        Ok(Flow::Finish)
    }
}
