// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialogs of the Freeform Shape core (docs/design/freeform-core.md
//! §3): Rebuild, Control Points, Match Curve and Match Surface. Each opens
//! with its selection boxes empty and waits: an empty box is never an error,
//! OK says what is missing. A click on a box makes it the one the next pick
//! fills; a click on a filled box with nothing empties it.
//!
//! The Control Points dialog draws the control net of its input (the poles
//! as handles, the mesh lines between them) and edits its last edit: a click
//! on a pole picks the point (a new edit when the last one already moves),
//! the rows give its mode, law, radius and move. Apply writes the edits into
//! the document as one undo step and keeps the dialog open; OK writes them
//! and closes it.
//!
//! A pick a box cannot take is refused in words: the note row says why, until
//! the next pick or box change. The result is made again only when the
//! definition or an input's result changed, not on every refresh.

mod joints;
mod points;
mod revision;
mod sides;
mod stages;

use self::revision::Revision;
use super::feature::{self, Outcome};
use crate::body::Failure;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::freeform::{
    self as ff, ControlPoints, CpEdit, CpHalf, CpLaw, CpMode, FfEnd, FfOrder, FfPin, Input,
    MatchCurve, MatchSurface, Reading, Rebuild,
};
use crate::i18n::Lang;
use crate::naming::SubRef;
use glam::DVec3;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const ELEMENT: &str = "f_ff_element";
const CURVE: &str = "f_ff_curve";
const EDGE: &str = "f_ff_edge";
const TARGET: &str = "f_ff_target";
const EDGE2: &str = "f_ff_edge2";
const TARGET2: &str = "f_ff_target2";
const AT: &str = "f_ff_at";
const OTHER_WAY: &str = "f_ff_other_way";
/// Boxes that may stay empty.
const OPTIONAL: &[&str] = &[
    SYMMETRY,
    HALF,
    EDGE2,
    TARGET2,
    AT,
    sides::EDGE3,
    sides::TARGET3,
    sides::EDGE4,
    sides::TARGET4,
];
const COUNT_U: &str = "f_ff_count_u";
const COUNT_V: &str = "f_ff_count_v";
const DEGREE_U: &str = "f_ff_degree_u";
const DEGREE_V: &str = "f_ff_degree_v";
const PIN_START: &str = "f_ff_pin_start";
const PIN_END: &str = "f_ff_pin_end";
const PIN_BOUNDARY: &str = "f_ff_pin_boundary";
const USED_PART: &str = "f_ff_used_part";
const UNTIL: &str = "f_ff_until";
const WITHIN: &str = "f_ff_within";
const REACHED: &str = "f_ff_reached";
const SYMMETRY: &str = "f_ff_symmetry";
const HALF: &str = "f_ff_half";
const DEVIATION: &str = "f_ff_deviation";
const MODE: &str = "f_ff_cp_mode";
const LAW: &str = "f_ff_cp_law";
const RADIUS: &str = "f_ff_cp_radius";
const INDEX_I: &str = "f_ff_cp_i";
const INDEX_J: &str = "f_ff_cp_j";
const DISTANCE: &str = "f_ff_cp_distance";
const X: &str = "f_ff_cp_x";
const Y: &str = "f_ff_cp_y";
const Z: &str = "f_ff_cp_z";
const EDITS: &str = "f_ff_cp_edits";
const NEW_EDIT: &str = "f_ff_cp_new";
const REMOVE_EDIT: &str = "f_ff_cp_remove";
const APPLY: &str = "f_ff_cp_apply";
const END: &str = "f_ff_end";
const ORDER: &str = "f_ff_order";
const KEEP_OTHER: &str = "f_ff_keep_other";
const KEEP_OPPOSITE: &str = "f_ff_keep_opposite";
const PROJECT_ENDS: &str = "f_ff_project_ends";
const GAP: &str = "f_ff_gap";
const ANGLE: &str = "f_ff_angle";
const CURVATURE: &str = "f_ff_curvature";
const RATE: &str = "f_ff_rate";
const CHECK: &str = "f_ff_check";
const NOTE: &str = "f_ff_state";

/// Which of the four tools the dialog is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FfTool {
    Rebuild,
    ControlPoints,
    MatchCurve,
    MatchSurface,
}

impl FfTool {
    fn id(self) -> &'static str {
        match self {
            FfTool::Rebuild => "ff_rebuild",
            FfTool::ControlPoints => "ff_control_points",
            FfTool::MatchCurve => "ff_match_curve",
            FfTool::MatchSurface => "ff_match_surface",
        }
    }

    /// The tree name's base.
    fn base(self) -> &'static str {
        match self {
            FfTool::Rebuild => "Rebuild",
            FfTool::ControlPoints => "Control Points",
            FfTool::MatchCurve => "Match Curve",
            FfTool::MatchSurface => "Match Surface",
        }
    }

    /// The selection boxes, in order.
    fn boxes(self) -> &'static [&'static str] {
        match self {
            FfTool::Rebuild => &[ELEMENT],
            FfTool::ControlPoints => &[ELEMENT, SYMMETRY, HALF],
            FfTool::MatchCurve => &[CURVE, TARGET, AT],
            FfTool::MatchSurface => &[EDGE, TARGET, EDGE2, TARGET2],
        }
    }
}

/// What the dialog shows of a result.
struct Preview {
    mesh: Mesh,
    reading: Reading,
    note: Option<Failure>,
}

/// The four freeform dialogs; also used to redefine their features.
pub struct FreeformCommand {
    tool: FfTool,
    editing: Option<FeatureId>,
    rebuild: Rebuild,
    points: ControlPoints,
    curve: MatchCurve,
    surface: MatchSurface,
    /// The box the next pick fills.
    active: usize,
    /// What the boxes hold, as picks (kept up to date by `sync`).
    picks: Vec<Option<Pick>>,
    result: Outcome<Preview>,
    /// The input as it is now, and the net with the edits applied (for the
    /// pole overlay of Control Points).
    input: Option<Input>,
    net: Option<Input>,
    /// Why the last pick was refused (shown in the note row).
    refused: Option<Failure>,
    /// What the result was made from: it is made again only when this
    /// changes.
    made_from: Option<Revision>,
    /// The input the Control Points edits are keyed to: another element
    /// re-keys them.
    net_for: Option<Reference>,
    /// The last edit was made by a row or a button and waits for its point:
    /// the next point clicked is its own, not one of a further edit.
    aimless: bool,
    /// What the Control Points dialog has beside its feature.
    form: points::PointsForm,
}

impl FreeformCommand {
    /// The selection boxes as the definition is now.
    fn boxes(&self) -> &'static [&'static str] {
        match self.tool {
            FfTool::MatchSurface => sides::boxes(&self.surface),
            tool => tool.boxes(),
        }
    }

    pub fn new(tool: FfTool) -> Self {
        FreeformCommand {
            tool,
            editing: None,
            rebuild: Rebuild::default(),
            points: ControlPoints::default(),
            curve: MatchCurve::default(),
            surface: MatchSurface::default(),
            active: 0,
            picks: Vec::new(),
            result: Outcome::Missing(""),
            input: None,
            net: None,
            refused: None,
            made_from: None,
            net_for: None,
            aimless: false,
            form: points::PointsForm::default(),
        }
    }

    /// The dialog redefining feature `id` of kind `kind`; `None` for a kind
    /// that is no freeform feature.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> Option<Self> {
        let mut c = match kind {
            FeatureKind::Rebuild(x) => {
                let mut c = Self::new(FfTool::Rebuild);
                c.rebuild = x.clone();
                c
            }
            FeatureKind::ControlPoints(x) => {
                let mut c = Self::new(FfTool::ControlPoints);
                c.points = x.clone();
                if let Some(half) = c.points.half.take() {
                    c.form.half = Some(half.plane);
                    c.form.half_smooth = half.smooth;
                }
                c
            }
            FeatureKind::MatchCurve(x) => {
                let mut c = Self::new(FfTool::MatchCurve);
                c.curve = x.clone();
                c
            }
            FeatureKind::MatchSurface(x) => {
                let mut c = Self::new(FfTool::MatchSurface);
                c.surface = x.clone();
                c
            }
            _ => return None,
        };
        c.editing = Some(id);
        c.net_for = c.points.element.clone();
        Some(c)
    }

    /// The feature the dialog makes.
    fn data(&self) -> FeatureKind {
        match self.tool {
            FfTool::Rebuild => FeatureKind::Rebuild(self.rebuild.clone()),
            FfTool::ControlPoints => FeatureKind::ControlPoints(ControlPoints {
                half: self.form.half.clone().map(|plane| CpHalf {
                    plane,
                    smooth: self.form.half_smooth,
                }),
                ..self.points.clone()
            }),
            FfTool::MatchCurve => FeatureKind::MatchCurve(self.curve.clone()),
            FfTool::MatchSurface => FeatureKind::MatchSurface(sides::trimmed(&self.surface)),
        }
    }

    fn slot(&mut self, key: &str) -> Option<&mut Option<Reference>> {
        Some(match (self.tool, key) {
            (FfTool::Rebuild, ELEMENT) => &mut self.rebuild.element,
            (FfTool::ControlPoints, ELEMENT) => &mut self.points.element,
            (FfTool::ControlPoints, SYMMETRY) => &mut self.points.symmetry,
            (FfTool::ControlPoints, HALF) => &mut self.form.half,
            (FfTool::MatchCurve, CURVE) => &mut self.curve.curve,
            (FfTool::MatchCurve, TARGET) => &mut self.curve.target,
            (FfTool::MatchCurve, AT) => &mut self.curve.at,
            (FfTool::MatchSurface, EDGE) => &mut self.surface.edge,
            (FfTool::MatchSurface, TARGET) => &mut self.surface.target,
            (FfTool::MatchSurface, EDGE2) => &mut self.surface.edge2,
            (FfTool::MatchSurface, TARGET2) => &mut self.surface.target2,
            (FfTool::MatchSurface, key) => return sides::slot(&mut self.surface, key),
            _ => return None,
        })
    }

    fn holds(&self, key: &str) -> Option<&Reference> {
        match (self.tool, key) {
            (FfTool::Rebuild, ELEMENT) => self.rebuild.element.as_ref(),
            (FfTool::ControlPoints, ELEMENT) => self.points.element.as_ref(),
            (FfTool::ControlPoints, SYMMETRY) => self.points.symmetry.as_ref(),
            (FfTool::ControlPoints, HALF) => self.form.half.as_ref(),
            (FfTool::MatchCurve, CURVE) => self.curve.curve.as_ref(),
            (FfTool::MatchCurve, TARGET) => self.curve.target.as_ref(),
            (FfTool::MatchCurve, AT) => self.curve.at.as_ref(),
            (FfTool::MatchSurface, EDGE) => self.surface.edge.as_ref(),
            (FfTool::MatchSurface, TARGET) => self.surface.target.as_ref(),
            (FfTool::MatchSurface, EDGE2) => self.surface.edge2.as_ref(),
            (FfTool::MatchSurface, TARGET2) => self.surface.target2.as_ref(),
            (FfTool::MatchSurface, key) => sides::holds(&self.surface, key),
            _ => None,
        }
    }

    /// The body a reference is looked up in, as the model is now.
    fn input_of(cx: &Cx, r: &Reference) -> Result<Input, Failure> {
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        ff::input(&cx.doc, &cx.build, &body, r)
    }

    /// What the dialog makes, as the model is now.
    fn outcome(&self, cx: &Cx) -> Outcome<Preview> {
        let kind = self.data();
        let editing = self.editing;
        if kind
            .depends_on()
            .iter()
            .any(|&f| editing.is_some_and(|me| f == me || cx.doc.is_downstream(f, me)))
        {
            return Outcome::Failed("err_ref_later".into());
        }
        if (self.boxes().iter()).any(|k| !OPTIONAL.contains(k) && self.holds(k).is_none()) {
            return Outcome::Missing("err_ff_missing");
        }
        let feature = editing.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let Some(made) = ff::make(&cx.doc, &cx.build, &kind, feature, &body) else {
            return Outcome::Missing("err_ff_missing");
        };
        let image = self.half_plane(cx);
        Outcome::of(made.map(|m| Preview {
            mesh: match &image {
                // The other half is shown, not made.
                Some(plane) => {
                    let turned = kangal_kernel::transform::Transform::mirror(plane);
                    let mut both = preview_mesh(&m.body.solid);
                    let other = preview_mesh(&m.body.solid.transformed(&turned));
                    both.tris.extend(other.tris);
                    both.edges.extend(other.edges);
                    both.edge_of.extend(other.edge_of);
                    both.exact.extend(other.exact);
                    both
                }
                None => preview_mesh(&m.body.solid),
            },
            reading: m.reading,
            note: m.note,
        }))
    }

    /// The plane the half ends on, when there is one.
    fn half_plane(&self, cx: &Cx) -> Option<kangal_kernel::geom::Plane> {
        let r = self.holds(HALF)?;
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        crate::wireframe::plane(&cx.doc, &cx.build, &body, r).ok()
    }

    /// What the result is made from, as the model is now.
    fn revision(&self, cx: &Cx) -> Revision {
        let kind = self.data();
        let mut deps = kind.depends_on();
        deps.sort_unstable_by_key(|f| f.0);
        deps.dedup();
        Revision {
            definition: format!("{kind:?}"),
            editing: self.editing,
            inputs: deps
                .into_iter()
                .map(|f| {
                    (
                        f,
                        cx.build.shape(f).cloned(),
                        cx.build.body(cx.build.home(f)),
                    )
                })
                .collect(),
        }
    }

    /// The failure or warning the note row shows: a refused pick first.
    fn note(&self) -> Option<&Failure> {
        if let Some(r) = &self.refused {
            return Some(r);
        }
        match &self.result {
            Outcome::Made(p) => p.note.as_ref(),
            other => other.failure(),
        }
    }

    fn reading(&self) -> Option<&Reading> {
        self.result.made().map(|p| &p.reading)
    }

    /// An edge or face that stands for the whole of a geometry feature with
    /// one edge or one face is taken as the feature (a pick there selects the
    /// curve or surface).
    fn whole(cx: &Cx, r: Reference) -> Reference {
        if let Reference::Sub(_) = r {
            if let Some(&owner) = r.features().last() {
                let one = cx
                    .doc
                    .feature(owner)
                    .is_some_and(|f| f.kind.is_geometry_feature())
                    && cx.build.body(owner).is_some_and(|b| match b.solid.kind() {
                        Some(kangal_kernel::brep::BodyKind::Wire) => b.solid.edges.len() == 1,
                        Some(kangal_kernel::brep::BodyKind::Sheet) => b.solid.faces.len() == 1,
                        _ => false,
                    });
                if one {
                    return Reference::Plane(owner);
                }
            }
        }
        r
    }

    /// Is `r` a face of a body?
    fn is_face(&self, cx: &Cx, r: &Reference) -> bool {
        let (Reference::Sub(name), Some(&owner)) = (r, r.features().last()) else {
            return false;
        };
        let body = cx.build.body(cx.build.home(owner));
        body.is_some_and(|b| matches!(b.resolve(name), Ok(SubRef::Face(_))))
    }

    /// Does `r` give what box `key` takes, as the model is now? If not,
    /// why (the note row shows it).
    fn fits(&self, cx: &Cx, key: &str, r: &Reference) -> Result<(), Failure> {
        let curve = || match Self::input_of(cx, r)? {
            Input::Curve(_) => Ok(()),
            Input::Surface(..) => Err(Failure::from("err_ff_need_curve")),
        };
        match key {
            ELEMENT => Self::input_of(cx, r).map(|_| ()),
            CURVE => curve(),
            SYMMETRY | HALF => {
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                crate::wireframe::plane(&cx.doc, &cx.build, &body, r)
                    .map(|_| ())
                    .map_err(|_| "err_ff_symmetry_plane".into())
            }
            TARGET if self.tool == FfTool::MatchCurve => curve(),
            AT => {
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                crate::wireframe::point(&cx.doc, &cx.build, &body, r)
                    .map(|_| ())
                    .map_err(|_| "err_gsd_box_point".into())
            }
            // Any edge: the note says when it is no whole boundary.
            _ => match r {
                Reference::Sub(name) => {
                    let edge = r.features().last().is_some_and(|&owner| {
                        cx.build
                            .body(cx.build.home(owner))
                            .is_some_and(|b| matches!(b.resolve(name), Ok(SubRef::Edge(_))))
                    });
                    let target = matches!(key, TARGET | TARGET2 | sides::TARGET3 | sides::TARGET4);
                    if edge || target && self.is_face(cx, r) {
                        Ok(())
                    } else {
                        Err("err_ff_pick_edge".into())
                    }
                }
                _ => Err("err_ff_pick_edge".into()),
            },
        }
    }
}

impl Command for FreeformCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        self.tool.id()
    }

    fn prompt(&self) -> &'static str {
        match self.boxes().get(self.active).copied() {
            Some(ELEMENT) if self.tool == FfTool::ControlPoints => {
                if self.points.element.is_some() {
                    "prompt_ff_cp_point"
                } else {
                    "prompt_ff_cp_element"
                }
            }
            Some(ELEMENT) => "prompt_ff_element",
            Some(SYMMETRY) => "prompt_ff_symmetry",
            Some(HALF) => "prompt_ff_half",
            Some(CURVE) => "prompt_ff_curve",
            Some(AT) => "prompt_ff_at",
            Some(EDGE) => "prompt_ff_edge",
            Some(EDGE2 | sides::EDGE3 | sides::EDGE4) => "prompt_ff_edge2",
            Some(TARGET2 | sides::TARGET3 | sides::TARGET4) => "prompt_ff_target_edge",
            Some(TARGET) if self.tool == FfTool::MatchCurve => "prompt_ff_target_curve",
            Some(TARGET) => "prompt_ff_target_edge",
            _ => "prompt_ff_element",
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
            rows.push(Field {
                key,
                value: FieldValue::Slot {
                    filled: self.picks.get(k).copied().flatten(),
                    active: self.active == k,
                },
            });
        }
        let int = |key, value: u32, min: i64, max: i64| Field {
            key,
            value: FieldValue::Integer {
                value: i64::from(value),
                min,
                max,
            },
        };
        let choice = |key, options, selected| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        let length = |key, v| Field {
            key,
            value: FieldValue::Length(v),
        };
        let max_degree = kangal_kernel::bspline::MAX_DEGREE as i64;
        match self.tool {
            FfTool::Rebuild => {
                let r = &self.rebuild;
                rows.push(int(COUNT_U, r.count[0], 2, 200));
                rows.push(int(DEGREE_U, r.degree[0], 1, max_degree));
                rows.push(int(COUNT_V, r.count[1], 2, 200));
                rows.push(int(DEGREE_V, r.degree[1], 1, max_degree));
                rows.push(choice(PIN_START, FfPin::LABELS, r.pins[0].index()));
                rows.push(choice(PIN_END, FfPin::LABELS, r.pins[1].index()));
                rows.push(Field {
                    key: PIN_BOUNDARY,
                    value: FieldValue::Bool(r.pin_boundary),
                });
                if r.used_part || matches!(self.input, Some(Input::Surface(_, false))) {
                    rows.push(Field {
                        key: USED_PART,
                        value: FieldValue::Bool(r.used_part),
                    });
                }
                rows.push(Field {
                    key: UNTIL,
                    value: FieldValue::Bool(r.within.is_some()),
                });
                if let Some(within) = r.within {
                    rows.push(length(WITHIN, within));
                    if self.reading().is_some_and(|r| r.count.is_some()) {
                        rows.push(Field {
                            key: REACHED,
                            value: FieldValue::Text,
                        });
                    }
                }
                if let Some(d) = self.reading().and_then(|r| r.deviation) {
                    rows.push(Field {
                        key: DEVIATION,
                        value: FieldValue::Reading {
                            value: d,
                            unit: Unit::Length,
                            approx: true,
                        },
                    });
                }
            }
            FfTool::ControlPoints => rows.extend(self.point_rows()),
            FfTool::MatchCurve | FfTool::MatchSurface => {
                if self.tool == FfTool::MatchCurve {
                    rows.push(choice(
                        END,
                        FfEnd::LABELS,
                        usize::from(self.curve.end == FfEnd::End),
                    ));
                    rows.push(choice(ORDER, FfOrder::LABELS, self.curve.order.order()));
                    rows.push(Field {
                        key: KEEP_OTHER,
                        value: FieldValue::Bool(self.curve.keep_other),
                    });
                    if self.curve.at.is_some() {
                        rows.push(Field {
                            key: OTHER_WAY,
                            value: FieldValue::Bool(self.curve.other_way),
                        });
                    }
                } else {
                    rows.push(choice(ORDER, FfOrder::LABELS, self.surface.order.order()));
                    rows.push(Field {
                        key: KEEP_OPPOSITE,
                        value: FieldValue::Bool(self.surface.keep_opposite),
                    });
                    rows.push(Field {
                        key: PROJECT_ENDS,
                        value: FieldValue::Bool(self.surface.project_ends),
                    });
                    rows.extend(sides::rows(&self.surface));
                }
                if let Some(c) = self.reading().and_then(|r| r.continuity) {
                    rows.push(Field {
                        key: GAP,
                        value: FieldValue::Reading {
                            value: c.gap.value,
                            unit: Unit::Length,
                            approx: true,
                        },
                    });
                    rows.push(Field {
                        key: ANGLE,
                        value: FieldValue::Reading {
                            value: c.angle.value,
                            unit: Unit::Angle,
                            approx: true,
                        },
                    });
                    rows.push(Field {
                        key: CURVATURE,
                        value: FieldValue::Text,
                    });
                    if c.rate.is_some() {
                        rows.push(Field {
                            key: RATE,
                            value: FieldValue::Text,
                        });
                    }
                    rows.push(Field {
                        key: CHECK,
                        value: FieldValue::Info(
                            if self.reading().and_then(Reading::within) == Some(true) {
                                "ff_check_within"
                            } else {
                                "ff_check_outside"
                            },
                        ),
                    });
                }
            }
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn field_enabled(&self, key: &str) -> bool {
        let surface = self.input.as_ref().map(Input::is_surface);
        match key {
            // A curve has one direction and pinned ends; a surface two
            // directions and a pinned boundary.
            COUNT_V | DEGREE_V | PIN_BOUNDARY => surface != Some(false),
            PIN_START | PIN_END => surface != Some(true),
            INDEX_J => surface == Some(true),
            RADIUS | LAW => (self.points.edits.last()).is_none_or(|e| e.mode.reaches()),
            REMOVE_EDIT => !self.points.edits.is_empty(),
            NEW_EDIT => self.points.edits.last().is_some_and(CpEdit::moves),
            APPLY => self.result.made().is_some(),
            _ => true,
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if let Some(text) = self.point_text(key, lang) {
            return text;
        }
        if key == REACHED {
            let count = self.reading().and_then(|r| r.count);
            let curve = matches!(&self.input, Some(Input::Curve(_)));
            return match count {
                Some([n, _]) if curve => n.to_string(),
                Some([n, m]) => format!("{n} × {m}"),
                None => String::new(),
            };
        }
        if key == CURVATURE || key == RATE {
            return self
                .reading()
                .and_then(|r| r.continuity)
                .and_then(|c| match key {
                    RATE => c.rate,
                    _ => Some(c.curvature),
                })
                .map(|jump| {
                    format!(
                        "{} %",
                        crate::command::number_text(
                            jump.value * 100.0,
                            crate::command::READING_DECIMALS
                        )
                    )
                })
                .unwrap_or_default();
        }
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let boxes = self.boxes();
        self.picks = boxes
            .iter()
            .map(|k| self.holds(k).map(|r| crate::transformation::pick_of(cx, r)))
            .collect();
        self.input = match self.tool {
            FfTool::Rebuild | FfTool::ControlPoints => {
                self.holds(ELEMENT).and_then(|r| Self::input_of(cx, r).ok())
            }
            _ => None,
        };
        // Another element in the box: the edits were made on the old net,
        // so they are keyed to the new one and those past it dropped.
        if self.tool == FfTool::ControlPoints && self.points.element != self.net_for {
            if let Some(input) = &self.input {
                let [n, m] = input.net();
                if self.net_for.is_some() {
                    self.points.stages.clear();
                }
                self.points.net = [n, m];
                self.points.edits.retain(|e| e.within([n, m]));
                self.net_for = self.points.element.clone();
            } else if self.points.element.is_none() {
                self.net_for = None;
            }
        }
        if self.tool == FfTool::ControlPoints {
            self.sync_points(cx);
            // The edits are made on the net of the last stage.
            if let Some(input) = self.input.take() {
                let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                let finer = ff::staged(&cx.doc, &cx.build, &body, &self.points, &input);
                self.input = Some(finer.ok().flatten().unwrap_or_else(|| input.clone()));
                self.form.element = Some(input);
            }
        }
        self.net = match (&self.input, self.tool) {
            (Some(input), FfTool::ControlPoints) => {
                let edits: Vec<CpEdit> = self
                    .points
                    .edits
                    .iter()
                    .filter(|e| e.moves())
                    .cloned()
                    .collect();
                let edited = if self.points.net == input.net() || edits.is_empty() {
                    let mirror = self.points.symmetry.as_ref().and_then(|r| {
                        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
                        ff::mirror(&cx.doc, &cx.build, &body, r, input).ok()
                    });
                    match ff::apply_edits(input, &edits, mirror.as_ref()) {
                        Some(Ok(net)) => Some(net),
                        _ => Some(input.clone()),
                    }
                } else {
                    Some(input.clone())
                };
                match self.half_plane(cx) {
                    Some(plane) => edited.map(|net| {
                        ff::halve(net.clone(), &plane, self.form.half_smooth).unwrap_or(net)
                    }),
                    None => edited,
                }
            }
            _ => None,
        };
        let now = self.revision(cx);
        if self.made_from.as_ref() != Some(&now) && !kangal_kernel::interrupt::stopped() {
            let result = self.outcome(cx);
            // Stopped: no result, the last one stays until it is made again.
            if !kangal_kernel::interrupt::stopped() {
                self.result = result;
                self.made_from = Some(now);
                self.sync_moved();
            }
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let FieldValue::Slot { filled, active } = value {
            self.refused = None;
            if let Some(k) = self.boxes().iter().position(|b| *b == key) {
                if filled.is_none() {
                    if let Some(slot) = self.slot(key) {
                        *slot = None;
                    }
                }
                if active {
                    self.active = k;
                }
            }
            return;
        }
        if self.tool == FfTool::ControlPoints && self.set_point_field(key, &value) {
            return;
        }
        if self.tool == FfTool::MatchSurface && sides::set(&mut self.surface, key, &value) {
            return;
        }
        let count = |v: i64, lo: i64| v.max(lo) as u32;
        match (key, value) {
            (COUNT_U, FieldValue::Integer { value, .. }) => self.rebuild.count[0] = count(value, 2),
            (COUNT_V, FieldValue::Integer { value, .. }) => self.rebuild.count[1] = count(value, 2),
            (DEGREE_U, FieldValue::Integer { value, .. }) => {
                self.rebuild.degree[0] = count(value, 1)
            }
            (DEGREE_V, FieldValue::Integer { value, .. }) => {
                self.rebuild.degree[1] = count(value, 1)
            }
            (PIN_START, FieldValue::Choice { selected, .. }) => {
                if let Some(p) = FfPin::ALL.get(selected) {
                    self.rebuild.pins[0] = *p;
                }
            }
            (PIN_END, FieldValue::Choice { selected, .. }) => {
                if let Some(p) = FfPin::ALL.get(selected) {
                    self.rebuild.pins[1] = *p;
                }
            }
            (PIN_BOUNDARY, FieldValue::Bool(b)) => self.rebuild.pin_boundary = b,
            (USED_PART, FieldValue::Bool(b)) => self.rebuild.used_part = b,
            (UNTIL, FieldValue::Bool(b)) => self.rebuild.within = b.then_some(0.01),
            (WITHIN, FieldValue::Length(v)) => self.rebuild.within = Some(v),
            (MODE, FieldValue::Choice { selected, .. }) => {
                if let Some(m) = CpMode::ALL.get(selected) {
                    self.current().mode = *m;
                }
            }
            (LAW, FieldValue::Choice { selected, .. }) => {
                if let Some(l) = CpLaw::ALL.get(selected) {
                    self.current().law = *l;
                }
            }
            (RADIUS, FieldValue::Integer { value, .. }) => self.current().radius = count(value, 0),
            (INDEX_I, FieldValue::Integer { value, .. }) => {
                let j = self.points.edits.last().map_or(0, |e| e.index[1]);
                self.pick_point([count(value, 1) - 1, j]);
            }
            (INDEX_J, FieldValue::Integer { value, .. }) => {
                let i = self.points.edits.last().map_or(0, |e| e.index[0]);
                self.pick_point([i, count(value, 1) - 1]);
            }
            (DISTANCE, FieldValue::Length(v)) => self.current().distance = v,
            (X, FieldValue::Length(v)) => self.current().vector[0] = v,
            (Y, FieldValue::Length(v)) => self.current().vector[1] = v,
            (Z, FieldValue::Length(v)) => self.current().vector[2] = v,
            (END, FieldValue::Choice { selected, .. }) => {
                self.curve.end = if selected == 0 {
                    FfEnd::Start
                } else {
                    FfEnd::End
                }
            }
            (ORDER, FieldValue::Choice { selected, .. }) => {
                if let Some(o) = FfOrder::ALL.get(selected) {
                    match self.tool {
                        FfTool::MatchCurve => self.curve.order = *o,
                        _ => self.surface.order = *o,
                    }
                }
            }
            (KEEP_OTHER, FieldValue::Bool(b)) => self.curve.keep_other = b,
            (OTHER_WAY, FieldValue::Bool(b)) => self.curve.other_way = b,
            (KEEP_OPPOSITE, FieldValue::Bool(b)) => self.surface.keep_opposite = b,
            (PROJECT_ENDS, FieldValue::Bool(b)) => self.surface.project_ends = b,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            NEW_EDIT => {
                if let Some(last) = self.points.edits.last().cloned() {
                    if last.moves() {
                        self.points.edits.push(last.anew(last.index));
                        self.aimless = true;
                    }
                }
            }
            REMOVE_EDIT => {
                self.points.edits.pop();
            }
            APPLY => {
                self.sync(cx);
                self.result.ready()?;
                let id = feature::commit(cx, self.editing, self.tool.base(), self.data());
                self.editing = Some(id);
            }
            _ if self.tool == FfTool::ControlPoints && self.press_stage(key) => {}
            _ if self.tool == FfTool::ControlPoints => self.press_point(key),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let boxes = self.boxes();
        let Some(&key) = boxes.get(self.active) else {
            return Flow::Continue;
        };
        let Some(r) = crate::transformation::reference_of(item) else {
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
        let r = if self.tool == FfTool::MatchSurface {
            r
        } else {
            Self::whole(cx, r)
        };
        if let Err(why) = self.fits(cx, key, &r) {
            self.refused = Some(why);
            return Flow::Continue;
        }
        self.refused = None;
        let same = self.holds(key) == Some(&r);
        // A click meant for a control point that missed it lands on the
        // element the net belongs to: it stays. A click on the box empties
        // it.
        if same && key == ELEMENT && self.drags_handles() {
            return Flow::Continue;
        }
        if let Some(slot) = self.slot(key) {
            // A second click on what the box holds takes it out.
            *slot = if same { None } else { Some(r) };
        }
        // The plane of symmetry is taken when its box is clicked, and the
        // next click means the net again.
        let empty = |j: &usize| !OPTIONAL.contains(&boxes[*j]) && self.holds(boxes[*j]).is_none();
        if key == SYMMETRY || key == HALF {
            self.active = 0;
        } else if let Some(next) = (0..boxes.len()).find(empty) {
            self.active = next;
        } else if key == TARGET && self.tool == FfTool::MatchSurface {
            // Two more clicks match another side.
            self.active = 2;
        } else if key == EDGE2 && self.holds(key).is_some() {
            self.active = 3;
        } else if self.tool == FfTool::MatchSurface && self.holds(key).is_some() {
            // Further sides the same way, as long as there are boxes.
            self.active = (self.active + 1).min(self.boxes().len() - 1);
        }
        Flow::Continue
    }

    fn overlay(&self) -> Overlay {
        let Some(net) = self
            .net
            .as_ref()
            .filter(|_| self.tool == FfTool::ControlPoints)
        else {
            return Overlay::default();
        };
        let (points, lines) = net.net_lines();
        let mut more = self.point_overlay(&points);
        if let Some(e) = self.points.edits.last() {
            // An index past the net (stale edits) labels nothing: a row
            // index past its row would land on a pole of the next row.
            let [n, m] = net.net();
            if e.index[0] < n && e.index[1] < m {
                let k = e.index[0] as usize * m as usize + e.index[1] as usize;
                if let Some(p) = points.get(k) {
                    more.labels
                        .push((*p, format!("{}, {}", e.index[0] + 1, e.index[1] + 1)));
                }
            }
        }
        Overlay {
            lines,
            handles: points,
            ..more
        }
    }

    fn click_handle(&mut self, _cx: &mut Cx, index: usize) -> bool {
        if self.tool != FfTool::ControlPoints {
            return false;
        }
        let Some(net) = &self.net else {
            return false;
        };
        let [n, m] = net.net();
        let (n, m) = (n as usize, m as usize);
        if index >= n * m {
            return false;
        }
        self.take_point([(index / m) as u32, (index % m) as u32]);
        true
    }

    fn drags_handles(&self) -> bool {
        self.tool == FfTool::ControlPoints && self.net.is_some()
    }

    /// A drag moves the control point in space (Plane mode, X Y Z), with all
    /// that is picked with it: the last edit when it is in that mode, else a
    /// new edit with the last one's laws and reach.
    fn drag_handle(&mut self, _cx: &mut Cx, index: usize, by: DVec3) -> bool {
        let net = (self.net.as_ref()).filter(|_| self.tool == FfTool::ControlPoints);
        let Some([n, m]) = net.map(Input::net) else {
            return false;
        };
        if index >= (n * m) as usize {
            return false;
        }
        let m = m as usize;
        self.drag_point([(index / m) as u32, (index % m) as u32], by);
        true
    }

    fn step_handle(&self, way: DVec3) -> Option<(usize, DVec3)> {
        if self.tool == FfTool::ControlPoints {
            self.step_by(way)
        } else {
            None
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().map(|p| p.mesh.clone())
    }

    fn holds_pick(&self) -> bool {
        self.boxes().iter().any(|k| self.holds(k).is_some())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // Edits that move nothing are left out.
        self.points.edits.retain(CpEdit::moves);
        self.sync(cx);
        self.result.ready()?;
        super::hiding::commit(cx, self.editing, self.tool.base(), self.data());
        Ok(Flow::Finish)
    }
}
