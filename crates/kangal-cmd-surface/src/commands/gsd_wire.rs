// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialogs of the second wireframe set of Surface Design
//! (docs/design/gsd-wireframe-2.md): 3D Curve Offset, Combine, Reflect Line,
//! Spine, Isoparametric Curve, Spiral, Extremum and Extremum Polar, one command
//! type with the tool as its kind.
//!
//! Every dialog opens at once with its selection boxes; an empty box
//! waits (the prompt says what to pick, OK says what is missing). A click
//! on an edge of a curve result takes the whole curve into a Curve box
//! (the curve is what is selected), a click on a face of a surface result the
//! whole surface into a Surface box. The note row says why the values make
//! nothing; the preview shows the result.

use super::feature::{self, Outcome};
use crate::body::Body;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::gsd_wire::{
    Combine, CurveOffset3D, Extremum, ExtremumDirection, ExtremumPolar, IsoCurve, PolarKind,
    ReflectLine, Spine, Spiral, SpiralMode,
};
use crate::i18n::Lang;
use crate::reference::final_body;
use crate::wireframe as wf;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

/// The note row of every dialog here.
const NOTE: &str = "f_gsd_state";

const CURVE: &str = "f_gsd_curve";
const DIRECTION: &str = "f_gsd_direction";
const CURVE1: &str = "f_combine_curve1";
const CURVE2: &str = "f_combine_curve2";
const DIRECTION1: &str = "f_combine_direction1";
const DIRECTION2: &str = "f_combine_direction2";
const REFLECT_SUPPORT: &str = "f_reflect_support";
const REFLECT_SOURCE: &str = "f_reflect_source";
const SECTIONS: &str = "f_spine_sections";
const ISO_SUPPORT: &str = "f_iso_support";
const POINT: &str = "f_gsd_point";
const SUPPORT: &str = "f_gsd_support";
const CENTER: &str = "f_gsd_center";
const REFERENCE: &str = "f_spiral_reference";
const ELEMENT: &str = "f_extremum_element";
const EXT_DIR1: &str = "f_extremum_direction1";
const EXT_DIR2: &str = "f_extremum_direction2";
const EXT_DIR3: &str = "f_extremum_direction3";
const CONTOUR: &str = "f_polar_contour";
const ORIGIN: &str = "f_polar_origin";
const POLAR_REFERENCE: &str = "f_polar_reference";

/// The boxes that may stay empty.
const OPTIONAL: &[&str] = &[
    REFERENCE,
    EXT_DIR2,
    EXT_DIR3,
    ORIGIN,
    POLAR_REFERENCE,
    REFLECT_SOURCE,
];

const MAX_MIN: &[&str] = &["opt_extremum_max", "opt_extremum_min"];

/// What a box takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    /// A whole curve (a click on an edge of a wire result takes it all),
    /// an edge, a sketch.
    Curve,
    /// A line, an edge, a plane's normal, an axis.
    Direction,
    /// A whole surface or a face.
    Surface,
    /// A planar curve or a plane.
    Section,
    Point,
    /// A plane or a planar face.
    Plane,
    /// A curve, a surface or a point.
    Element,
}

fn want(key: &str) -> Want {
    match key {
        CURVE | CURVE1 | CURVE2 | CONTOUR => Want::Curve,
        DIRECTION | DIRECTION1 | DIRECTION2 | REFERENCE | EXT_DIR1 | EXT_DIR2 | EXT_DIR3
        | POLAR_REFERENCE => Want::Direction,
        REFLECT_SUPPORT | ISO_SUPPORT => Want::Surface,
        SECTIONS => Want::Section,
        SUPPORT => Want::Plane,
        ELEMENT => Want::Element,
        _ => Want::Point,
    }
}

/// Which dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireTool {
    CurveOffset,
    Combine,
    ReflectLine,
    Spine,
    IsoCurve,
    Spiral,
    Extremum,
    ExtremumPolar,
}

impl WireTool {
    fn id(self) -> &'static str {
        match self {
            WireTool::CurveOffset => "gsd_curve_offset_3d",
            WireTool::Combine => "gsd_combine",
            WireTool::ReflectLine => "gsd_reflect_line",
            WireTool::Spine => "gsd_spine",
            WireTool::IsoCurve => "gsd_isoparametric",
            WireTool::Spiral => "gsd_spiral",
            WireTool::Extremum => "gsd_extremum",
            WireTool::ExtremumPolar => "gsd_extremum_polar",
        }
    }

    /// The base of the tree name.
    pub fn base(self) -> &'static str {
        match self {
            WireTool::CurveOffset => "3D Curve Offset",
            WireTool::Combine => "Combine",
            WireTool::ReflectLine => "Reflect Line",
            WireTool::Spine => "Spine",
            WireTool::IsoCurve => "Isoparametric Curve",
            WireTool::Spiral => "Spiral",
            WireTool::Extremum => "Extremum",
            WireTool::ExtremumPolar => "Extremum Polar",
        }
    }
}

/// A dialog of the second wireframe set.
pub struct GsdWireCommand {
    tool: WireTool,
    editing: Option<FeatureId>,
    offset: CurveOffset3D,
    combine: Combine,
    /// Combine along directions (else Normal).
    along: bool,
    reflect: ReflectLine,
    spine: Spine,
    iso: IsoCurve,
    spiral: Spiral,
    extremum: Extremum,
    /// Min/Max of the second and third directions, kept while their boxes
    /// are empty.
    max2: bool,
    max3: bool,
    polar: ExtremumPolar,
    /// The box the next pick fills.
    active: usize,
    /// What each box shows, as of the last update.
    picks: Vec<Vec<Pick>>,
    result: Outcome<Mesh>,
}

impl GsdWireCommand {
    pub fn new(tool: WireTool) -> GsdWireCommand {
        GsdWireCommand {
            tool,
            editing: None,
            offset: CurveOffset3D::default(),
            combine: Combine::default(),
            along: false,
            reflect: ReflectLine::default(),
            spine: Spine::default(),
            iso: IsoCurve::default(),
            spiral: Spiral::default(),
            extremum: Extremum::default(),
            max2: true,
            max3: true,
            polar: ExtremumPolar::default(),
            active: 0,
            picks: Vec::new(),
            result: Outcome::Missing("err_gsd_missing"),
        }
    }

    /// The dialog redefining feature `id`; `None` for another kind.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> Option<GsdWireCommand> {
        let mut c = match kind {
            FeatureKind::CurveOffset3D(x) => GsdWireCommand {
                offset: x.clone(),
                ..GsdWireCommand::new(WireTool::CurveOffset)
            },
            FeatureKind::Combine(x) => GsdWireCommand {
                combine: x.clone(),
                along: x.first_direction.is_some() || x.second_direction.is_some(),
                ..GsdWireCommand::new(WireTool::Combine)
            },
            FeatureKind::ReflectLine(x) => GsdWireCommand {
                reflect: x.clone(),
                ..GsdWireCommand::new(WireTool::ReflectLine)
            },
            FeatureKind::Spine(x) => GsdWireCommand {
                spine: x.clone(),
                ..GsdWireCommand::new(WireTool::Spine)
            },
            FeatureKind::IsoCurve(x) => GsdWireCommand {
                iso: x.clone(),
                ..GsdWireCommand::new(WireTool::IsoCurve)
            },
            FeatureKind::Spiral(x) => GsdWireCommand {
                spiral: x.clone(),
                ..GsdWireCommand::new(WireTool::Spiral)
            },
            FeatureKind::Extremum(x) => GsdWireCommand {
                extremum: x.clone(),
                max2: x.second.as_ref().is_none_or(|d| d.max),
                max3: x.third.as_ref().is_none_or(|d| d.max),
                ..GsdWireCommand::new(WireTool::Extremum)
            },
            FeatureKind::ExtremumPolar(x) => GsdWireCommand {
                polar: x.clone(),
                ..GsdWireCommand::new(WireTool::ExtremumPolar)
            },
            _ => return None,
        };
        c.editing = Some(id);
        Some(c)
    }

    /// The boxes: row key and whether it takes several elements.
    fn defs(&self) -> &'static [(&'static str, bool)] {
        match self.tool {
            WireTool::CurveOffset => &[(CURVE, false), (DIRECTION, false)],
            WireTool::Combine if self.along => &[
                (CURVE1, false),
                (DIRECTION1, false),
                (CURVE2, false),
                (DIRECTION2, false),
            ],
            WireTool::Combine => &[(CURVE1, false), (CURVE2, false)],
            // A point takes the place of the direction.
            WireTool::ReflectLine if self.reflect.source.is_some() => {
                &[(REFLECT_SUPPORT, false), (REFLECT_SOURCE, false)]
            }
            WireTool::ReflectLine => &[
                (REFLECT_SUPPORT, false),
                (DIRECTION, false),
                (REFLECT_SOURCE, false),
            ],
            WireTool::Spine => &[(SECTIONS, true)],
            WireTool::IsoCurve => &[(ISO_SUPPORT, false), (POINT, true)],
            WireTool::Spiral => &[(SUPPORT, false), (CENTER, false), (REFERENCE, false)],
            WireTool::Extremum => &[
                (ELEMENT, false),
                (EXT_DIR1, false),
                (EXT_DIR2, false),
                (EXT_DIR3, false),
            ],
            WireTool::ExtremumPolar => &[
                (CONTOUR, false),
                (SUPPORT, false),
                (ORIGIN, false),
                (POLAR_REFERENCE, false),
            ],
        }
    }

    /// The single box `key` of the current tool.
    fn slot(&mut self, key: &str) -> Option<&mut Option<Reference>> {
        Some(match (self.tool, key) {
            (WireTool::CurveOffset, CURVE) => &mut self.offset.curve,
            (WireTool::CurveOffset, DIRECTION) => &mut self.offset.direction,
            (WireTool::Combine, CURVE1) => &mut self.combine.first,
            (WireTool::Combine, CURVE2) => &mut self.combine.second,
            (WireTool::Combine, DIRECTION1) => &mut self.combine.first_direction,
            (WireTool::Combine, DIRECTION2) => &mut self.combine.second_direction,
            (WireTool::ReflectLine, REFLECT_SUPPORT) => &mut self.reflect.support,
            (WireTool::ReflectLine, DIRECTION) => &mut self.reflect.direction,
            (WireTool::ReflectLine, REFLECT_SOURCE) => &mut self.reflect.source,
            (WireTool::IsoCurve, ISO_SUPPORT) => &mut self.iso.support,
            (WireTool::IsoCurve, POINT) => &mut self.iso.point,
            (WireTool::Spiral, SUPPORT) => &mut self.spiral.support,
            (WireTool::Spiral, CENTER) => &mut self.spiral.center,
            (WireTool::Spiral, REFERENCE) => &mut self.spiral.reference,
            (WireTool::Extremum, ELEMENT) => &mut self.extremum.element,
            (WireTool::Extremum, EXT_DIR1) => &mut self.extremum.first.direction,
            (WireTool::ExtremumPolar, CONTOUR) => &mut self.polar.contour,
            (WireTool::ExtremumPolar, SUPPORT) => &mut self.polar.support,
            (WireTool::ExtremumPolar, ORIGIN) => &mut self.polar.origin,
            (WireTool::ExtremumPolar, POLAR_REFERENCE) => &mut self.polar.reference,
            _ => return None,
        })
    }

    /// The optional direction `key` of an Extremum (the second or third).
    fn extra(&mut self, key: &str) -> Option<(&mut Option<ExtremumDirection>, bool)> {
        match (self.tool, key) {
            (WireTool::Extremum, EXT_DIR2) => Some((&mut self.extremum.second, self.max2)),
            (WireTool::Extremum, EXT_DIR3) => Some((&mut self.extremum.third, self.max3)),
            _ => None,
        }
    }

    /// What box `key` holds.
    fn holds(&self, key: &str) -> Vec<Reference> {
        if self.tool == WireTool::Spine && key == SECTIONS {
            return self.spine.sections.clone();
        }
        if self.tool == WireTool::IsoCurve && key == POINT {
            return self
                .iso
                .point
                .iter()
                .chain(&self.iso.more)
                .cloned()
                .collect();
        }
        // The boxes are found by key on a copy of the data.
        let mut me = self.shallow();
        if let Some((d, _)) = me.extra(key) {
            return d.iter().flat_map(|d| d.direction.clone()).collect();
        }
        me.slot(key).and_then(|s| s.clone()).into_iter().collect()
    }

    /// A copy of the data (not the picks nor the result).
    fn shallow(&self) -> GsdWireCommand {
        GsdWireCommand {
            tool: self.tool,
            editing: self.editing,
            offset: self.offset.clone(),
            combine: self.combine.clone(),
            along: self.along,
            reflect: self.reflect.clone(),
            spine: self.spine.clone(),
            iso: self.iso.clone(),
            spiral: self.spiral.clone(),
            extremum: self.extremum.clone(),
            max2: self.max2,
            max3: self.max3,
            polar: self.polar.clone(),
            active: self.active,
            picks: Vec::new(),
            result: Outcome::Missing(""),
        }
    }

    /// Box `key` emptied.
    fn clear(&mut self, key: &str) {
        if self.tool == WireTool::Spine && key == SECTIONS {
            self.spine.sections.clear();
        } else if self.tool == WireTool::IsoCurve && key == POINT {
            self.iso.point = None;
            self.iso.more.clear();
        } else if let Some((d, _)) = self.extra(key) {
            *d = None;
        } else if let Some(s) = self.slot(key) {
            *s = None;
        }
    }

    /// `r` into box `key`: a single box takes it (or empties when it held
    /// it), a list box takes it or, when it is there already, takes it out.
    fn put(&mut self, key: &str, r: Reference) {
        if self.tool == WireTool::IsoCurve && key == POINT {
            let mut held = self.holds(key);
            match held.iter().position(|x| *x == r) {
                Some(i) => {
                    held.remove(i);
                }
                None => held.push(r),
            }
            let mut held = held.into_iter();
            self.iso.point = held.next();
            self.iso.more = held.collect();
            return;
        }
        if self.tool == WireTool::Spine && key == SECTIONS {
            let list = &mut self.spine.sections;
            match list.iter().position(|x| *x == r) {
                Some(i) => {
                    list.remove(i);
                }
                None => list.push(r),
            }
            return;
        }
        if let Some((d, max)) = self.extra(key) {
            *d = if d.as_ref().and_then(|d| d.direction.as_ref()) == Some(&r) {
                None
            } else {
                Some(ExtremumDirection {
                    direction: Some(r),
                    max,
                })
            };
            return;
        }
        if let Some(slot) = self.slot(key) {
            *slot = if slot.as_ref() == Some(&r) {
                None
            } else {
                Some(r)
            };
        }
    }

    fn data(&self) -> FeatureKind {
        match self.tool {
            WireTool::CurveOffset => FeatureKind::CurveOffset3D(self.offset.clone()),
            WireTool::Combine => {
                let mut x = self.combine.clone();
                if !self.along {
                    x.first_direction = None;
                    x.second_direction = None;
                }
                FeatureKind::Combine(x)
            }
            WireTool::ReflectLine => FeatureKind::ReflectLine(self.reflect.clone()),
            WireTool::Spine => FeatureKind::Spine(self.spine.clone()),
            WireTool::IsoCurve => FeatureKind::IsoCurve(self.iso.clone()),
            WireTool::Spiral => FeatureKind::Spiral(self.spiral.clone()),
            WireTool::Extremum => FeatureKind::Extremum(self.extremum.clone()),
            WireTool::ExtremumPolar => FeatureKind::ExtremumPolar(self.polar.clone()),
        }
    }

    /// What the dialog makes, as the model is now.
    fn outcome(&self, cx: &Cx) -> Outcome<Body> {
        let kind = self.data();
        let editing = self.editing;
        if kind
            .depends_on()
            .iter()
            .any(|&f| editing.is_some_and(|me| f == me || cx.doc.is_downstream(f, me)))
        {
            return Outcome::Failed("err_ref_later".into());
        }
        if self
            .defs()
            .iter()
            .any(|(key, _)| !OPTIONAL.contains(key) && self.holds(key).is_empty())
        {
            return Outcome::Missing("err_gsd_missing");
        }
        let feature = editing.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        Outcome::of(crate::gsd_wire::build(
            &cx.doc, &cx.build, &kind, feature, &body,
        ))
    }

    /// Does `r` give what box `key` takes, as the model is now?
    fn fits(cx: &Cx, key: &str, r: &Reference, item: &SelItem) -> bool {
        let body = final_body(&cx.build);
        let mut geo = wf::Geo::default();
        let gathered = wf::gather(&cx.doc, &cx.build, &body, r, &mut geo).is_ok();
        let curves =
            gathered && !geo.curves.is_empty() && geo.points.is_empty() && !geo.has_surfaces();
        match want(key) {
            Want::Curve => curves,
            Want::Direction => cx.accepts(SelFilter::Direction, item),
            Want::Surface => {
                gathered && !geo.faces.is_empty() && geo.curves.is_empty() && geo.points.is_empty()
            }
            Want::Section => curves || wf::plane(&cx.doc, &cx.build, &body, r).is_ok(),
            Want::Plane => wf::plane(&cx.doc, &cx.build, &body, r).is_ok(),
            Want::Point => wf::point(&cx.doc, &cx.build, &body, r).is_ok(),
            Want::Element => gathered && geo.planes.is_empty(),
        }
    }

    /// What a pick stands for in box `key`: a whole curve or surface for
    /// the Curve, Surface and Element boxes when the pick is an edge or a
    /// face of a curve or surface result (the element is what is selected), the
    /// face, edge or point itself otherwise.
    fn taken(cx: &Cx, key: &str, item: &SelItem) -> Option<Reference> {
        if matches!(
            want(key),
            Want::Curve | Want::Surface | Want::Section | Want::Element
        ) {
            if let SelItem::Sub { feature, .. } = item {
                let geometry = cx
                    .doc
                    .feature(*feature)
                    .is_some_and(|f| f.kind.is_geometry_feature());
                let kind = final_body(&cx.build)(*feature).and_then(|b| b.solid.kind());
                let whole = match want(key) {
                    Want::Curve | Want::Section => kind == Some(BodyKind::Wire),
                    Want::Surface => kind == Some(BodyKind::Sheet),
                    _ => matches!(kind, Some(BodyKind::Wire | BodyKind::Sheet)),
                };
                if geometry && whole {
                    return Some(Reference::Plane(*feature));
                }
            }
        }
        crate::transformation::reference_of(item)
    }

    fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
        Field {
            key,
            value: FieldValue::Choice { options, selected },
        }
    }
}

impl Command for GsdWireCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        self.tool.id()
    }

    fn prompt(&self) -> &'static str {
        match self.defs().get(self.active).map(|d| want(d.0)) {
            Some(Want::Curve) => "prompt_gsd_wire_curve",
            Some(Want::Direction) => "prompt_gsd_along",
            Some(Want::Surface) => "prompt_gsd_wire_surface",
            Some(Want::Section) => "prompt_spine_sections",
            Some(Want::Point) => "prompt_gsd_point",
            Some(Want::Plane) => "prompt_gsd_support",
            Some(Want::Element) | None => "prompt_gsd_element",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        let filter = match self.defs().get(self.active).map(|d| want(d.0)) {
            Some(Want::Direction) => SelFilter::Direction,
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
        let row = |key, value| Field { key, value };
        if self.tool == WireTool::ExtremumPolar {
            rows.push(Self::choice(
                "f_polar_kind",
                PolarKind::LABELS,
                PolarKind::ALL
                    .iter()
                    .position(|k| *k == self.polar.kind)
                    .unwrap_or(0),
            ));
        }
        if self.tool == WireTool::Combine {
            rows.push(Self::choice(
                "f_combine_mode",
                &["opt_combine_normal", "opt_combine_along"],
                usize::from(self.along),
            ));
        }
        for (k, (key, _)) in self.defs().iter().enumerate() {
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
            // Max or Min after each direction of an Extremum.
            let max = match *key {
                EXT_DIR1 => Some(("f_extremum_max1", self.extremum.first.max)),
                EXT_DIR2 => Some(("f_extremum_max2", self.max2)),
                EXT_DIR3 => Some(("f_extremum_max3", self.max3)),
                _ => None,
            };
            if let Some((mk, m)) = max {
                rows.push(Self::choice(mk, MAX_MIN, usize::from(!m)));
            }
        }
        match self.tool {
            WireTool::CurveOffset => {
                rows.push(row(
                    "f_curve_offset_distance",
                    FieldValue::Length(self.offset.distance),
                ));
                rows.push(row(
                    "f_curve_offset_reverse",
                    FieldValue::Bool(self.offset.reversed),
                ));
            }
            WireTool::ReflectLine => {
                rows.push(row(
                    "f_reflect_angle",
                    FieldValue::Angle(self.reflect.angle),
                ));
                rows.push(Self::choice(
                    "f_reflect_reference",
                    &["opt_reflect_normal", "opt_reflect_tangent"],
                    usize::from(self.reflect.tangent),
                ));
            }
            WireTool::IsoCurve => {
                rows.push(row("f_iso_swap", FieldValue::Bool(self.iso.swapped)));
            }
            WireTool::Spiral => {
                let x = &self.spiral;
                rows.push(Self::choice(
                    "f_spiral_mode",
                    SpiralMode::LABELS,
                    SpiralMode::ALL
                        .iter()
                        .position(|m| *m == x.mode)
                        .unwrap_or(0),
                ));
                rows.push(row(
                    "f_spiral_start_radius",
                    FieldValue::Length(x.start_radius),
                ));
                rows.push(row("f_spiral_clockwise", FieldValue::Bool(x.clockwise)));
                if x.mode != SpiralMode::RadiusPitch {
                    rows.push(row("f_spiral_end_angle", FieldValue::Angle(x.end_angle)));
                    rows.push(row(
                        "f_spiral_revolutions",
                        FieldValue::Number(x.revolutions),
                    ));
                }
                if x.mode != SpiralMode::AnglePitch {
                    rows.push(row("f_spiral_end_radius", FieldValue::Length(x.end_radius)));
                }
                if x.mode != SpiralMode::AngleRadius {
                    rows.push(row("f_spiral_pitch", FieldValue::Length(x.pitch)));
                }
            }
            _ => {}
        }
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.picks = self
            .defs()
            .iter()
            .map(|(key, _)| {
                self.holds(key)
                    .iter()
                    .map(|r| crate::transformation::pick_of(cx, r))
                    .collect()
            })
            .collect();
        self.result = self.outcome(cx).map(|b| preview_mesh(&b.solid));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let defs = self.defs();
        let choice = match &value {
            FieldValue::Choice { selected, .. } => Some(*selected),
            _ => None,
        };
        match (key, value) {
            (_, FieldValue::Slot { filled, active }) => {
                if let Some(k) = defs.iter().position(|d| d.0 == key) {
                    if filled.is_none() {
                        self.clear(key);
                    }
                    if active {
                        self.active = k;
                    }
                }
            }
            ("f_curve_offset_distance", FieldValue::Length(v)) => self.offset.distance = v,
            ("f_curve_offset_reverse", FieldValue::Bool(b)) => self.offset.reversed = b,
            ("f_combine_mode", _) => {
                if let Some(i) = choice {
                    self.along = i == 1;
                    self.active = self.active.min(self.defs().len() - 1);
                }
            }
            ("f_reflect_angle", FieldValue::Angle(v)) => self.reflect.angle = v,
            ("f_reflect_reference", _) => {
                if let Some(i) = choice {
                    self.reflect.tangent = i == 1;
                }
            }
            ("f_iso_swap", FieldValue::Bool(b)) => self.iso.swapped = b,
            ("f_spiral_mode", _) => {
                if let Some(i) = choice {
                    self.spiral.mode = SpiralMode::ALL[i.min(2)];
                }
            }
            ("f_spiral_start_radius", FieldValue::Length(v)) => self.spiral.start_radius = v,
            ("f_spiral_end_radius", FieldValue::Length(v)) => self.spiral.end_radius = v,
            ("f_spiral_end_angle", FieldValue::Angle(v)) => self.spiral.end_angle = v,
            ("f_spiral_revolutions", FieldValue::Number(v)) => self.spiral.revolutions = v,
            ("f_spiral_pitch", FieldValue::Length(v)) => self.spiral.pitch = v,
            ("f_spiral_clockwise", FieldValue::Bool(b)) => self.spiral.clockwise = b,
            ("f_extremum_max1", _) => {
                if let Some(i) = choice {
                    self.extremum.first.max = i == 0;
                }
            }
            ("f_extremum_max2", _) => {
                if let Some(i) = choice {
                    self.max2 = i == 0;
                    if let Some(d) = &mut self.extremum.second {
                        d.max = self.max2;
                    }
                }
            }
            ("f_extremum_max3", _) => {
                if let Some(i) = choice {
                    self.max3 = i == 0;
                    if let Some(d) = &mut self.extremum.third {
                        d.max = self.max3;
                    }
                }
            }
            ("f_polar_kind", _) => {
                if let Some(i) = choice {
                    self.polar.kind = PolarKind::ALL[i.min(3)];
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let defs = self.defs();
        let Some(&(key, many)) = defs.get(self.active) else {
            return Flow::Continue;
        };
        let Some(r) = Self::taken(cx, key, item) else {
            return Flow::Continue;
        };
        // The feature being redefined and what comes after it cannot be
        // inputs.
        if let Some(me) = self.editing {
            if r.features()
                .iter()
                .any(|&f| f == me || cx.doc.is_downstream(f, me))
            {
                return Flow::Continue;
            }
        }
        if !Self::fits(cx, key, &r, item) {
            return Flow::Continue;
        }
        self.put(key, r);
        let defs = self.defs();
        self.active = self.active.min(defs.len() - 1);
        if !many {
            if let Some(next) = (0..defs.len())
                .find(|&j| !OPTIONAL.contains(&defs[j].0) && self.holds(defs[j].0).is_empty())
            {
                // On to the next empty box.
                self.active = next;
            }
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome(cx).ready()?;
        feature::commit(cx, self.editing, self.tool.base(), self.data());
        Ok(Flow::Finish)
    }
}
