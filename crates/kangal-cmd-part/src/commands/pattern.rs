// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rectangular Pattern, Circular Pattern (with its Crown Definition), User
//! Pattern and Mirror: one dialog type for the four, also used to redefine
//! one (docs/design/features.md §13).
//!
//! The dialog opens at once. Its boxes: the reference of each direction
//! (Rectangular), the axis (Circular) or the mirroring element (Mirror), and
//! the object (the current solid of the body, or features picked in the tree
//! or the view; features selected before the command start fill it). A pick
//! fills the active box; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error while the dialog is
//! open, OK says what is missing. Values that cannot make the pattern are
//! said in the note row and refuse OK. The preview is the whole patterned
//! body, drawn instead of the body; the kernel runs only when the values or
//! the body before the pattern changed (as for a dress-up).

use super::feature::{self, Outcome};
use super::pattern_axial;
use super::pattern_copies::{self, Sizes};
use super::pattern_options::{self, Gaps};
use super::pattern_places;
use crate::body::{Body, Failure};
use crate::command::Overlay;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{
    AngularMode, CircPattern, CopyRules, CrownMode, FeatureId, FeatureKind, Mirror,
    PatternDirection, Places, RectPattern, Reference, SpacingMode, UserPattern, MAX_INSTANCES,
};
use crate::i18n::{tr, Lang};
use crate::pattern;
use crate::transformation;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

/// The note row: why the values cannot make the pattern.
const NOTE: &str = "f_pattern_state";

/// The options of a rectangular direction's Parameters row, in
/// `SpacingMode` order.
pub const SPACING_MODES: &[&str] = &[
    "pat_mode_instances_length",
    "pat_mode_instances_spacing",
    "pat_mode_spacing_length",
    "pat_mode_unequal",
    "pat_mode_whole_curve",
];

/// The options of a circular pattern's Parameters row, in `AngularMode`
/// order.
pub const ANGULAR_MODES: &[&str] = &[
    "cp_mode_instances_total",
    "cp_mode_instances_angle",
    "cp_mode_angle_total",
    "cp_mode_complete_crown",
    "cp_mode_unequal",
];

/// The options of the Crown Definition's Parameters row, in `CrownMode`
/// order.
pub const CROWN_MODES: &[&str] = &[
    "cp_crown_circle_spacing",
    "cp_crown_thickness",
    "cp_crown_spacing_thickness",
];

/// Which pattern the dialog defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rect,
    Circ,
    User,
    Mirror,
}

/// Which box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    First,
    Second,
    Axis,
    Element,
    /// User Pattern's positions (what gives points) and anchor (a point).
    Positions,
    Anchor,
    /// What a user pattern's own places lie on.
    On,
    Objects,
}

/// The data a result was computed from and the result.
struct Computed {
    kind: Option<FeatureKind>,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    /// Made, with a copy of a dress-up left out: why (shown in the note
    /// row; OK still makes the pattern).
    note: Option<Failure>,
}

/// The Rectangular Pattern, Circular Pattern and Mirror Definition dialog.
pub struct PatternCommand {
    kind: Kind,
    editing: Option<FeatureId>,
    rect: RectPattern,
    circ: CircPattern,
    user: UserPattern,
    /// A user pattern's count, the original included, as of the last update.
    user_count: Option<u32>,
    /// The positions are a sketch (Edit positions sketch opens it), as of
    /// the last update.
    positions_sketch: bool,
    /// Where the instances lie (the object's position moved by each copy),
    /// and whether each is removed, as of the last update.
    points: Vec<(u32, glam::DVec3, bool)>,
    /// Whether the instances overlap each other (warned about in the
    /// dialog; the pattern is still made), as of the last update.
    overlap: bool,
    element: Option<Reference>,
    /// The instance the Remove / Restore button acts on.
    instance: u32,
    /// Area of the hole a circular pattern repeats, as of the last update.
    hole: Option<f64>,
    /// Which spacing the unequal rows show.
    gaps: Gaps,
    /// Mirror: the image is made of the sheet's walls and bends, and whether
    /// the body is a sheet at all, as of the last update.
    sheet: bool,
    of_sheet: bool,
    active: Slot,
    computed: Option<Computed>,
    /// What the reference boxes show (first / axis / element, second), as of
    /// the last update.
    shown: [Option<Pick>; 2],
    /// Whether each direction goes along a curve, as of the last update.
    curved: [bool; 2],
    /// The sizes that may change from copy to copy.
    sizes: Sizes,
    /// The place of the file whose text comes next.
    file: Option<String>,
}

impl PatternCommand {
    /// The base of the new feature's name (`CircPattern` → `CircPattern.1`).
    fn base(&self) -> &'static str {
        match self.kind {
            Kind::Rect => "RectPattern",
            Kind::Circ => "CircPattern",
            Kind::User => "UserPattern",
            Kind::Mirror => "Mirror",
        }
    }

    pub fn new(kind: Kind) -> Self {
        PatternCommand {
            kind,
            editing: None,
            rect: RectPattern::new(),
            circ: CircPattern::new(),
            user: UserPattern::new(),
            user_count: None,
            positions_sketch: false,
            points: Vec::new(),
            overlap: false,
            element: None,
            instance: 2,
            hole: None,
            gaps: Gaps::default(),
            sheet: true,
            of_sheet: false,
            active: match kind {
                Kind::Rect => Slot::First,
                Kind::Circ => Slot::Axis,
                Kind::User => Slot::Positions,
                Kind::Mirror => Slot::Element,
            },
            computed: None,
            shown: [None, None],
            curved: [false, false],
            sizes: Sizes::default(),
            file: None,
        }
    }

    /// A new pattern as the user wants it to start (Options > Part).
    pub fn fresh(kind: Kind, o: &kangal_core::options::Options) -> Self {
        let mut new = Self::new(kind);
        if let Some(keep) = new.keep_specs_mut() {
            *keep = o.flag(&crate::settings::KEEP_SPECS);
        }
        new
    }

    /// Redefines the pattern feature `id`.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> Option<Self> {
        let mut cmd = match kind {
            FeatureKind::RectPattern(p) => PatternCommand {
                rect: p.clone(),
                ..Self::new(Kind::Rect)
            },
            FeatureKind::CircPattern(p) => PatternCommand {
                circ: p.clone(),
                ..Self::new(Kind::Circ)
            },
            FeatureKind::UserPattern(p) => PatternCommand {
                user: p.clone(),
                ..Self::new(Kind::User)
            },
            FeatureKind::Mirror(m) => {
                let mut cmd = Self::new(Kind::Mirror);
                cmd.element = Some(m.element.clone());
                cmd.rect.objects = m.objects.clone();
                cmd.sheet = m.sheet;
                cmd
            }
            _ => return None,
        };
        cmd.editing = Some(id);
        Some(cmd)
    }

    fn objects(&self) -> &[FeatureId] {
        match self.kind {
            Kind::Circ => &self.circ.objects,
            Kind::User => &self.user.objects,
            // Mirror keeps its objects in the rectangular data.
            Kind::Rect | Kind::Mirror => &self.rect.objects,
        }
    }

    fn objects_mut(&mut self) -> &mut Vec<FeatureId> {
        match self.kind {
            Kind::Circ => &mut self.circ.objects,
            Kind::User => &mut self.user.objects,
            Kind::Rect | Kind::Mirror => &mut self.rect.objects,
        }
    }

    fn skipped_mut(&mut self) -> Option<&mut Vec<u32>> {
        match self.kind {
            Kind::Rect => Some(&mut self.rect.skipped),
            Kind::Circ => Some(&mut self.circ.skipped),
            Kind::User => Some(&mut self.user.skipped),
            Kind::Mirror => None,
        }
    }

    /// Keep specifications, of the three patterns that have it.
    fn keep_specs_mut(&mut self) -> Option<&mut bool> {
        match self.kind {
            Kind::Rect => Some(&mut self.rect.keep_specs),
            Kind::Circ => Some(&mut self.circ.keep_specs),
            Kind::User => Some(&mut self.user.keep_specs),
            Kind::Mirror => None,
        }
    }

    /// The rules of the copies, of the three patterns that have them.
    fn rules(&self) -> Option<&CopyRules> {
        match self.kind {
            Kind::Rect => Some(&self.rect.rules),
            Kind::Circ => Some(&self.circ.rules),
            Kind::User => Some(&self.user.rules),
            Kind::Mirror => None,
        }
    }

    /// The rules with the sizes the dialog lists.
    fn rules_mut(&mut self) -> Option<(&mut Sizes, &mut CopyRules)> {
        let rules = match self.kind {
            Kind::Rect => &mut self.rect.rules,
            Kind::Circ => &mut self.circ.rules,
            Kind::User => &mut self.user.rules,
            Kind::Mirror => return None,
        };
        Some((&mut self.sizes, rules))
    }

    /// The feature data as OK would write it (`None` for a mirror without
    /// its element).
    fn feature(&self) -> Option<FeatureKind> {
        Some(match self.kind {
            Kind::Rect => FeatureKind::RectPattern(self.rect.clone()),
            Kind::Circ => FeatureKind::CircPattern(self.circ.clone()),
            Kind::User => FeatureKind::UserPattern(self.user.clone()),
            Kind::Mirror => FeatureKind::Mirror(Mirror {
                element: self.element.clone()?,
                objects: self.rect.objects.clone(),
                sheet: self.sheet && self.of_sheet && self.rect.objects.is_empty(),
            }),
        })
    }

    /// The input still missing, as the i18n key OK says.
    fn missing(&self) -> Option<&'static str> {
        let needs = |d: &PatternDirection| d.is_used() && d.reference.is_none();
        match self.kind {
            Kind::Rect if needs(&self.rect.first) => Some("err_pattern_no_direction"),
            Kind::Rect if needs(&self.rect.second) => Some("err_pattern_no_second_direction"),
            Kind::Circ if self.circ.axis.is_none() => Some("err_pattern_no_axis"),
            Kind::User => match &self.user.places {
                Some(places) => pattern_places::missing(places),
                None if self.user.positions.is_none() => Some("err_pattern_no_positions"),
                None => None,
            },
            Kind::Mirror if self.element.is_none() => Some("err_mirror_no_element"),
            _ => None,
        }
    }

    /// The instance count the values give (the original included).
    fn count(&self) -> Option<u32> {
        match self.kind {
            Kind::Mirror => None,
            Kind::User => self.user_count,
            _ => self.feature()?.pattern_count(),
        }
    }

    /// What the note row says: why the values make no pattern, or what the
    /// pattern they make leaves out.
    fn note(&self) -> Option<&Failure> {
        self.outcome()
            .failure()
            .or_else(|| self.computed.as_ref()?.note.as_ref())
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    /// Brings the result up to date with the inputs; the kernel runs only
    /// when they changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let kind = self.feature();
        let same = self.computed.as_ref().is_some_and(|c| {
            c.kind == kind
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let mut note = None;
        // On a Generative Texture result: the copies of the tools.
        let texture = crate::texture_ops::acting(&cx.doc, self.editing);
        let empty = Body::new(kangal_kernel::brep::Solid::default(), Vec::new());
        let at = if texture {
            Some(&empty)
        } else {
            input.as_deref()
        };
        let outcome = match (self.missing(), &kind) {
            (Some(key), _) => Outcome::Missing(key),
            (None, None) => Outcome::Missing("err_mirror_no_element"),
            (None, Some(k)) if texture => Outcome::of(
                crate::texture_ops::tools(
                    &cx.doc,
                    &cx.build,
                    k,
                    self.editing.unwrap_or(FeatureId(0)),
                    self.editing,
                )
                .map_err(|f| feature::named_as_to_come(cx, self.editing, self.base(), f)),
            )
            .map(|tools| crate::texture_ops::preview(&tools)),
            (None, Some(k)) => Outcome::of(
                pattern::noted(
                    &cx.doc,
                    &cx.build,
                    k,
                    self.editing.unwrap_or(FeatureId(0)),
                    self.editing,
                    input.as_deref(),
                )
                .map_err(|f| feature::named_as_to_come(cx, self.editing, self.base(), f)),
            )
            .map(|(body, left_out)| {
                note = left_out;
                preview_mesh(&body.solid)
            }),
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.points = match (&kind, self.kind) {
            (Some(k), Kind::Rect | Kind::Circ | Kind::User) if self.missing().is_none() => {
                pattern::instance_points(&cx.doc, &cx.build, k, self.editing, at)
            }
            _ => Vec::new(),
        };
        self.overlap = match &kind {
            Some(k) if self.missing().is_none() && !texture => {
                pattern::instances_overlap(&cx.doc, &cx.build, k, self.editing, input.as_deref())
            }
            _ => false,
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            kind,
            input,
            outcome,
            note,
        });
    }

    fn filter(&self) -> SelFilter {
        match self.active {
            Slot::First | Slot::Second => SelFilter::Course,
            Slot::Axis => SelFilter::Axis,
            Slot::Element => SelFilter::Plane,
            Slot::Positions => SelFilter::Positions,
            Slot::Anchor => SelFilter::RefPoint,
            Slot::On => match self.user.places {
                Some(Places::Table(_)) => SelFilter::Plane,
                _ => SelFilter::Face,
            },
            Slot::Objects => SelFilter::PatternObject,
        }
    }

    fn objects_key(&self) -> &'static str {
        match self.kind {
            Kind::Mirror => "f_mirror_objects",
            _ => "f_pat_objects",
        }
    }

    fn slot_of(&self, key: &str) -> Option<Slot> {
        Some(match key {
            "f_pat_reference1" if self.kind == Kind::Rect => Slot::First,
            "f_pat_reference2" if self.kind == Kind::Rect => Slot::Second,
            "f_cp_axis" if self.kind == Kind::Circ => Slot::Axis,
            "f_mirror_element" if self.kind == Kind::Mirror => Slot::Element,
            "f_up_positions" if self.kind == Kind::User => Slot::Positions,
            "f_up_anchor" if self.kind == Kind::User => Slot::Anchor,
            pattern_places::ON if self.kind == Kind::User => Slot::On,
            k if k == self.objects_key() => Slot::Objects,
            _ => return None,
        })
    }

    fn reference_mut(&mut self, slot: Slot) -> Option<&mut Option<Reference>> {
        match slot {
            Slot::First => Some(&mut self.rect.first.reference),
            Slot::Second => Some(&mut self.rect.second.reference),
            Slot::Axis => Some(&mut self.circ.axis),
            Slot::Element => Some(&mut self.element),
            Slot::Anchor => Some(&mut self.user.anchor),
            Slot::On => self.user.places.as_mut().map(Places::reference_mut),
            Slot::Positions | Slot::Objects => None,
        }
    }

    fn reference(&self, slot: Slot) -> Option<&Reference> {
        match slot {
            Slot::First => self.rect.first.reference.as_ref(),
            Slot::Second => self.rect.second.reference.as_ref(),
            Slot::Axis => self.circ.axis.as_ref(),
            Slot::Element => self.element.as_ref(),
            Slot::Anchor => self.user.anchor.as_ref(),
            Slot::On => self.user.places.as_ref()?.reference(),
            Slot::Positions | Slot::Objects => None,
        }
    }

    /// The rows of one direction of a rectangular pattern.
    fn direction_rows(&self, rows: &mut Vec<Field>, n: usize) {
        let (d, heading, keys, slot) = match n {
            1 => (
                &self.rect.first,
                "f_pat_first",
                [
                    "f_pat_mode1",
                    "f_pat_instances1",
                    "f_pat_spacing1",
                    "f_pat_length1",
                    "f_pat_reference1",
                    "f_pat_reversed1",
                ],
                Slot::First,
            ),
            _ => (
                &self.rect.second,
                "f_pat_second",
                [
                    "f_pat_mode2",
                    "f_pat_instances2",
                    "f_pat_spacing2",
                    "f_pat_length2",
                    "f_pat_reference2",
                    "f_pat_reversed2",
                ],
                Slot::Second,
            ),
        };
        rows.push(Field {
            key: heading,
            value: FieldValue::Heading,
        });
        rows.push(Field {
            key: keys[0],
            value: FieldValue::Choice {
                options: SPACING_MODES,
                selected: SpacingMode::ALL
                    .iter()
                    .position(|m| *m == d.mode)
                    .unwrap_or(0),
            },
        });
        if d.mode != SpacingMode::SpacingLength {
            rows.push(Field {
                key: keys[1],
                value: FieldValue::Integer {
                    value: i64::from(d.instances),
                    min: 1,
                    max: i64::from(MAX_INSTANCES),
                },
            });
        }
        if !matches!(
            d.mode,
            SpacingMode::InstancesLength | SpacingMode::WholeCurve
        ) {
            rows.push(Field {
                key: keys[2],
                value: FieldValue::Length(d.spacing),
            });
        }
        if matches!(
            d.mode,
            SpacingMode::InstancesLength | SpacingMode::SpacingLength
        ) {
            rows.push(Field {
                key: keys[3],
                value: FieldValue::Length(d.length),
            });
        }
        rows.extend(self.gaps.direction_rows(n - 1, d));
        rows.push(Field {
            key: keys[4],
            value: FieldValue::Slot {
                filled: d.reference.as_ref().and(self.shown[n - 1]),
                active: self.active == slot,
            },
        });
        rows.push(Field {
            key: keys[5],
            value: FieldValue::Bool(d.reversed),
        });
        if self.curved[n - 1] {
            rows.push(pattern_options::follow_row(n - 1, d));
        }
    }

    fn direction_mut(&mut self, n: u8) -> &mut PatternDirection {
        if n == 1 {
            &mut self.rect.first
        } else {
            &mut self.rect.second
        }
    }

    /// The text of the Removed row: the removed instance numbers.
    fn skipped_text(&self, lang: Lang) -> String {
        let skipped = match self.kind {
            Kind::Rect => &self.rect.skipped,
            Kind::Circ => &self.circ.skipped,
            Kind::User => &self.user.skipped,
            Kind::Mirror => return String::new(),
        };
        if skipped.is_empty() {
            return tr(lang, "pat_none").to_owned();
        }
        skipped
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The instances that can be removed or restored by a click in the
    /// view (all but the original), with their positions: the overlay's
    /// handles, in order.
    fn handle_numbers(&self) -> impl Iterator<Item = (u32, glam::DVec3)> + '_ {
        self.points.iter().filter(|p| p.0 >= 2).map(|p| (p.0, p.1))
    }

    /// Removes the instance of the Instance row, or restores it.
    fn toggle_instance(&mut self) {
        let n = self.instance;
        let count = self.count().unwrap_or(0);
        let Some(skipped) = self.skipped_mut() else {
            return;
        };
        if n < 2 || n > count {
            return;
        }
        match skipped.iter().position(|&s| s == n) {
            Some(i) => {
                skipped.remove(i);
            }
            None => {
                skipped.push(n);
                skipped.sort_unstable();
            }
        }
    }

    /// Removed numbers beyond the count (it became smaller) are dropped.
    fn clamp_skipped(&mut self) {
        let count = self.count();
        if let (Some(count), Some(skipped)) = (count, self.skipped_mut()) {
            skipped.retain(|&n| n >= 2 && n <= count);
        }
    }

    /// Keeps each Position of Object in Pattern row within its count, as
    /// a count is lowered under it (a count the values do not give leaves
    /// the row alone; the pattern then says why it has no instances).
    fn clamp_rows(&mut self) {
        let clamp = |row: &mut u32, count: Result<(u32, f64), &'static str>| {
            if let Ok((n, _)) = count {
                *row = (*row).clamp(1, n.max(1));
            }
        };
        let first = self.rect.first.layout();
        clamp(&mut self.rect.first.row, first);
        let second = self.rect.second.layout();
        clamp(&mut self.rect.second.row, second);
        let angular = self.circ.layout();
        clamp(&mut self.circ.row, angular);
        let radial = self.circ.crown.layout();
        clamp(&mut self.circ.crown.row, radial);
    }

    /// The Position of Object in Pattern rows (a tab of that name):
    /// one integer per direction, 1 to its count.
    fn position_rows(rows: &mut Vec<Field>, of: [PositionRow; 2]) {
        rows.push(Field {
            key: "f_pat_position",
            value: FieldValue::Heading,
        });
        for (key, row, count) in of {
            let max = count.map_or(i64::from(MAX_INSTANCES), |(n, _)| i64::from(n.max(1)));
            rows.push(Field {
                key,
                value: FieldValue::Integer {
                    value: i64::from(row),
                    min: 1,
                    max,
                },
            });
        }
    }
}

/// The last active feature of the body in work that a pattern can copy with its own tool
/// (a pad, pocket, shaft, groove, hole, stiffener, rib, slot, Multi-sections or Thick
/// Surface, `pattern::tool_sign`): what a pattern takes as its object when nothing is
/// selected. After a chamfer, a transformation or another pattern the box stays empty
/// (the current solid). A Multi-sections counts although it has no single profile
/// sketch. Can feature `id` give a user pattern its positions: what the Positions box
/// takes (`pattern::gives_positions`).
fn gives_positions(cx: &Cx, id: FeatureId) -> bool {
    cx.accepts(SelFilter::Positions, &SelItem::Feature(id))
}

fn last_solid_feature(cx: &Cx) -> Option<FeatureId> {
    // On a Generative Texture result: the last feature made on it in the
    // set in work.
    if crate::texture_ops::acting(&cx.doc, None) {
        let set = cx.doc.in_work_container()?;
        return cx
            .doc
            .members(set)
            .into_iter()
            .rev()
            .filter(|&id| cx.doc.on_texture(id))
            .find(|&id| {
                cx.doc
                    .feature(id)
                    .is_some_and(|f| !f.deactivated && pattern::tool_sign(&f.kind).is_some())
            });
    }
    let body = cx.doc.in_work_body()?;
    cx.doc
        .state
        .features
        .iter()
        .rev()
        .find(|f| {
            f.kind.is_solid_feature()
                && !f.deactivated
                && cx.doc.body_of(f.id) == Some(body)
                // A thread changes no solid: the feature it threads before it.
                && !matches!(f.kind, FeatureKind::ThreadTap(_))
        })
        .filter(|f| {
            // A cutout or a stamp of a sheet has no tool; its records are copied.
            pattern::tool_sign(&f.kind).is_some() || crate::sheet_metal::is_copied(&f.kind)
        })
        .map(|f| f.id)
}

/// A Position of Object in Pattern row: its key, the row, and the count
/// of its direction as the direction's layout gives it.
type PositionRow = (&'static str, u32, Result<(u32, f64), &'static str>);

/// Clamps a dialog integer into an instance count.
fn count_of(v: i64) -> u32 {
    v.clamp(1, i64::from(MAX_INSTANCES)) as u32
}

fn spacing_mode(selected: usize) -> SpacingMode {
    SpacingMode::ALL
        .get(selected)
        .copied()
        .unwrap_or(SpacingMode::InstancesSpacing)
}

impl Command for PatternCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // Not computed yet: OK computes it.
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Rect => "rect_pattern",
            Kind::Circ => "circ_pattern",
            Kind::User => "user_pattern",
            Kind::Mirror => "part_mirror",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Slot::First | Slot::Second if self.reference(self.active).is_none() => {
                "prompt_pat_direction"
            }
            Slot::Axis if self.circ.axis.is_none() => "prompt_pat_axis",
            Slot::Element if self.element.is_none() => "prompt_mirror_element",
            Slot::Positions if self.user.positions.is_none() => "prompt_up_positions",
            Slot::Anchor if self.user.anchor.is_none() => "prompt_up_anchor",
            Slot::On if self.reference(Slot::On).is_none() => match self.user.places {
                Some(Places::Table(_)) => "prompt_up_plane",
                _ => "prompt_up_face",
            },
            Slot::Objects => "prompt_pat_objects",
            _ => "prompt_pat_define",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(self.filter()),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.objects()
            .iter()
            .copied()
            .chain(self.user.positions.filter(|_| self.kind == Kind::User))
            .map(SelItem::Feature)
            .collect()
    }

    /// Features selected before the command start are the objects.
    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // User Pattern: a selected sketch gives the positions.
        if self.kind == Kind::User && self.user.positions.is_none() {
            let sketch = cx.selection.iter().find_map(|item| match item {
                SelItem::Feature(id) if gives_positions(cx, *id) => Some(*id),
                _ => None,
            });
            if let Some(sketch) = sketch {
                self.user.positions = Some(sketch);
                self.active = Slot::Objects;
            }
        }
        let picked: Vec<FeatureId> = cx
            .selection
            .iter()
            .filter_map(|item| match item {
                SelItem::Feature(id) => Some(*id),
                _ => None,
            })
            .filter(|&id| {
                cx.doc
                    .feature(id)
                    .is_some_and(|f| f.kind.is_solid_feature())
            })
            .collect();
        for id in picked {
            if !self.objects().contains(&id) {
                self.objects_mut().push(id);
            }
        }
        // Nothing selected: the feature made last in the body being worked on
        // is the object of a pattern (the current feature counts as preselected);
        // Mirror takes the current solid, the whole body.
        if self.objects().is_empty() && self.editing.is_none() && self.kind != Kind::Mirror {
            if let Some(last) = last_solid_feature(cx) {
                self.objects_mut().push(last);
            }
        }
        // User Pattern took both the positions and the objects from the
        // selection: it is not offered again box by box.
        if self.kind == Kind::User && self.user.positions.is_some() {
            cx.selection.clear();
        }
        Ok(Flow::Continue)
    }

    fn refined(&self) -> bool {
        self.kind == Kind::Rect && pattern_options::refined(&self.rect)
            || self.rules().is_some_and(pattern_copies::refined)
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        match self.kind {
            Kind::Rect => {
                self.direction_rows(&mut rows, 1);
                self.direction_rows(&mut rows, 2);
                let (a, b) = (&self.rect.first, &self.rect.second);
                Self::position_rows(
                    &mut rows,
                    [
                        ("f_pat_row1", a.row, a.layout()),
                        ("f_pat_row2", b.row, b.layout()),
                    ],
                );
            }
            Kind::Circ => {
                let p = &self.circ;
                rows.push(Field {
                    key: "f_cp_mode",
                    value: FieldValue::Choice {
                        options: ANGULAR_MODES,
                        selected: AngularMode::ALL
                            .iter()
                            .position(|m| *m == p.mode)
                            .unwrap_or(0),
                    },
                });
                if p.mode != AngularMode::AngleTotal {
                    rows.push(Field {
                        key: "f_cp_instances",
                        value: FieldValue::Integer {
                            value: i64::from(p.instances),
                            min: 1,
                            max: i64::from(MAX_INSTANCES),
                        },
                    });
                }
                if matches!(
                    p.mode,
                    AngularMode::InstancesAngle | AngularMode::AngleTotal | AngularMode::Unequal
                ) {
                    rows.push(Field {
                        key: "f_cp_angle",
                        value: FieldValue::Angle(p.angle),
                    });
                }
                if matches!(
                    p.mode,
                    AngularMode::InstancesTotal | AngularMode::AngleTotal
                ) {
                    rows.push(Field {
                        key: "f_cp_total",
                        value: FieldValue::Angle(p.total),
                    });
                }
                rows.extend(self.gaps.circ_rows(p));
                rows.push(Field {
                    key: "f_cp_axis",
                    value: FieldValue::Slot {
                        filled: p.axis.as_ref().and(self.shown[0]),
                        active: self.active == Slot::Axis,
                    },
                });
                rows.push(Field {
                    key: "f_cp_reversed",
                    value: FieldValue::Bool(p.reversed),
                });
                // The Crown Definition tab.
                let c = &p.crown;
                rows.push(Field {
                    key: "f_cp_crown",
                    value: FieldValue::Heading,
                });
                rows.push(Field {
                    key: "f_cp_crown_mode",
                    value: FieldValue::Choice {
                        options: CROWN_MODES,
                        selected: CrownMode::ALL
                            .iter()
                            .position(|m| *m == c.mode)
                            .unwrap_or(0),
                    },
                });
                // Circle spacing & crown thickness: the count of circles
                // follows (as many as fit), so it has no row.
                if c.mode != CrownMode::SpacingThickness {
                    rows.push(Field {
                        key: "f_cp_circles",
                        value: FieldValue::Integer {
                            value: i64::from(c.circles),
                            min: 1,
                            max: i64::from(MAX_INSTANCES),
                        },
                    });
                }
                if c.mode != CrownMode::CrownThickness {
                    rows.push(Field {
                        key: "f_cp_circle_spacing",
                        value: FieldValue::Length(c.spacing),
                    });
                }
                if c.mode != CrownMode::CircleSpacing {
                    rows.push(Field {
                        key: "f_cp_crown_thickness",
                        value: FieldValue::Length(c.thickness),
                    });
                }
                rows.push(Field {
                    key: "f_cp_radial_alignment",
                    value: FieldValue::Bool(c.radial_alignment),
                });
                rows.extend(pattern_axial::rows(p, self.hole));
                Self::position_rows(
                    &mut rows,
                    [
                        ("f_cp_row_angular", p.row, p.layout()),
                        ("f_cp_row_radial", c.row, c.layout()),
                    ],
                );
            }
            Kind::User => {
                rows.push(pattern_places::source_row(&self.user));
                if let Some(places) = &self.user.places {
                    let on = places.reference().and(self.shown[1]);
                    let active = self.active == Slot::On;
                    rows.extend(pattern_places::rows(places, on, active));
                } else {
                    rows.push(Field {
                        key: "f_up_positions",
                        value: FieldValue::Slot {
                            filled: self.user.positions.map(Pick::Feature),
                            active: self.active == Slot::Positions,
                        },
                    });
                    rows.push(Field {
                        key: "f_up_positions_sketch",
                        value: FieldValue::Button {
                            enabled: self.positions_sketch,
                        },
                    });
                }
                rows.push(Field {
                    key: "f_up_anchor",
                    value: FieldValue::Slot {
                        filled: self.user.anchor.as_ref().and(self.shown[0]),
                        active: self.active == Slot::Anchor,
                    },
                });
                // Without an anchor: the object's centre of gravity.
                if self.user.anchor.is_none() {
                    rows.push(Field {
                        key: "f_up_anchor_default",
                        value: FieldValue::Info("up_anchor_object"),
                    });
                }
            }
            Kind::Mirror => rows.push(Field {
                key: "f_mirror_element",
                value: FieldValue::Slot {
                    filled: self.element.as_ref().and(self.shown[0]),
                    active: self.active == Slot::Element,
                },
            }),
        }
        // The object: the listed features, or the body's current solid.
        let objects = self.objects();
        let filled = match objects {
            [] => None,
            [one] => Some(Pick::Feature(*one)),
            many => Some(Pick::Several(many.len())),
        };
        rows.push(Field {
            key: self.objects_key(),
            value: FieldValue::Slot {
                filled,
                active: self.active == Slot::Objects,
            },
        });
        if objects.is_empty() {
            rows.push(Field {
                key: "f_pat_current_solid",
                value: FieldValue::Info("pat_current_solid"),
            });
        }
        if self.kind == Kind::Mirror && self.of_sheet && objects.is_empty() {
            rows.push(Field {
                key: "f_mirror_sheet",
                value: FieldValue::Bool(self.sheet),
            });
        }
        let keep_specs = match self.kind {
            Kind::Rect => Some(self.rect.keep_specs),
            Kind::Circ => Some(self.circ.keep_specs),
            Kind::User => Some(self.user.keep_specs),
            Kind::Mirror => None,
        };
        if let Some(keep) = keep_specs {
            rows.push(Field {
                key: "f_pat_keep_specs",
                value: FieldValue::Bool(keep),
            });
        }
        // Removing instances (their points are clicked in the preview).
        if let Some(count) = self.count().filter(|&c| c >= 2) {
            rows.push(Field {
                key: "f_pat_instance",
                value: FieldValue::Integer {
                    value: i64::from(self.instance.clamp(2, count)),
                    min: 2,
                    max: i64::from(count),
                },
            });
            rows.push(Field {
                key: "f_pat_skip",
                value: FieldValue::Button { enabled: true },
            });
            rows.push(Field {
                key: "f_pat_skipped",
                value: FieldValue::Text,
            });
        }
        if self.overlap {
            rows.push(Field {
                key: "f_pat_overlap",
                value: FieldValue::Info("pat_overlap"),
            });
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        if let Some(rules) = self.rules() {
            rows.push(more_heading());
            if self.kind == Kind::Rect {
                rows.extend(pattern_options::more_rows(&self.rect));
            }
            let grid = match self.kind {
                Kind::Rect => self.rect.second.is_used(),
                Kind::Circ => self.circ.crown.circles > 1 || self.circ.axial.rows > 1,
                _ => false,
            };
            rows.extend(self.sizes.rows(rules, grid));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == "f_pat_skipped" {
            return self.skipped_text(lang);
        }
        let own = pattern_places::text(&self.user, key);
        if let Some(own) = own.filter(|_| self.kind == Kind::User) {
            return own;
        }
        if let Some(text) = self.rules().and_then(|r| self.sizes.text(key, r)) {
            return text;
        }
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn multiline(&self, key: &str) -> bool {
        pattern_places::is_table(key)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if pattern_places::is_table(key) {
            let file = self.file.take();
            pattern_places::set_table(&mut self.user, text, file);
            return Ok(());
        }
        let taken = self.rules_mut().and_then(|(s, r)| s.set_text(r, key, text));
        taken.unwrap_or(Ok(()))
    }

    fn file_chosen(&mut self, key: &str, location: &str) {
        if pattern_places::is_table(key) {
            self.file = (!location.is_empty()).then(|| location.to_owned());
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.rules()
            .map_or_else(Vec::new, |r| self.sizes.list(key, r))
    }

    fn sync(&mut self, cx: &mut Cx) {
        let first = match self.kind {
            Kind::Rect => self.rect.first.reference.as_ref(),
            Kind::Circ => self.circ.axis.as_ref(),
            Kind::User => self.user.anchor.as_ref(),
            Kind::Mirror => self.element.as_ref(),
        };
        // A positions sketch or graph that is gone (undo, delete) leaves
        // its box.
        if self.user.positions.is_some_and(|s| !gives_positions(cx, s)) {
            self.user.positions = None;
        }
        self.user_count = self
            .user
            .positions
            .and_then(|s| cx.doc.user_positions_numbers(s));
        self.positions_sketch = self
            .user
            .positions
            .is_some_and(|s| cx.doc.sketch(s).is_some());
        self.shown = [
            first.map(|r| transformation::pick_of(cx, r)),
            match self.kind {
                Kind::User => self.reference(Slot::On),
                _ => self.rect.second.reference.as_ref(),
            }
            .map(|r| transformation::pick_of(cx, r)),
        ];
        let input = cx.build.input(&cx.doc, self.editing);
        self.curved = [&self.rect.first, &self.rect.second].map(|d| {
            let curve =
                |r| pattern::is_curve(&cx.doc, &cx.build, input.as_deref(), self.editing, r);
            self.kind == Kind::Rect && d.reference.as_ref().is_some_and(curve)
        });
        // Objects that are gone (undo, delete) leave the box.
        let doc = &cx.doc;
        self.objects_mut().retain(|&id| doc.feature(id).is_some());
        let objects = self.objects().to_vec();
        if let Some((sizes, rules)) = self.rules_mut() {
            sizes.sync(cx, &objects);
            sizes.prune(rules);
        }
        self.hole = pattern_axial::hole_area(cx, &self.circ);
        self.of_sheet = self.kind == Kind::Mirror
            && crate::sheet_metal::is_sheet_body(&cx.doc, &cx.build, self.editing);
        self.update(cx);
        if self.user.places.is_some() {
            // Only the places themselves tell how many there are.
            self.user_count = self.points.iter().map(|p| p.0).max();
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let Some(slot) = self.slot_of(key) {
            if let FieldValue::Slot { filled, active } = value {
                if filled.is_none() {
                    match (slot, self.reference_mut(slot)) {
                        (_, Some(r)) => *r = None,
                        (Slot::Positions, None) => self.user.positions = None,
                        (_, None) => self.objects_mut().clear(),
                    }
                }
                if active {
                    self.active = slot;
                }
            }
            return;
        }
        if self.kind == Kind::User && pattern_places::set(&mut self.user, key, &value) {
            let own = self.user.places.is_some();
            if own && self.active == Slot::Positions || !own && self.active == Slot::On {
                self.active = if own { Slot::On } else { Slot::Positions };
            }
            return;
        }
        let stretch = pattern_copies::set_stretch;
        if stretch(0, &mut self.rect.first, key, &value)
            || stretch(1, &mut self.rect.second, key, &value)
            || self
                .rules_mut()
                .is_some_and(|(sizes, rules)| sizes.set(rules, key, &value))
        {
            return;
        }
        if pattern_axial::set(&mut self.circ, self.hole, key, &value)
            || pattern_options::set_more(&mut self.rect, key, &value)
            || self.gaps.set(&mut self.rect, &mut self.circ, key, &value)
        {
            return;
        }
        let n: u8 = if key.ends_with('2') { 2 } else { 1 };
        match (key, value) {
            ("f_mirror_sheet", FieldValue::Bool(b)) => self.sheet = b,
            ("f_pat_mode1" | "f_pat_mode2", FieldValue::Choice { selected, .. }) => {
                self.direction_mut(n).mode = spacing_mode(selected)
            }
            ("f_pat_instances1" | "f_pat_instances2", FieldValue::Integer { value, .. }) => {
                self.direction_mut(n).instances = count_of(value)
            }
            ("f_pat_spacing1" | "f_pat_spacing2", FieldValue::Length(v)) => {
                self.direction_mut(n).spacing = v
            }
            ("f_pat_length1" | "f_pat_length2", FieldValue::Length(v)) => {
                self.direction_mut(n).length = v
            }
            ("f_pat_reversed1" | "f_pat_reversed2", FieldValue::Bool(b)) => {
                self.direction_mut(n).reversed = b
            }
            ("f_cp_mode", FieldValue::Choice { selected, .. }) => {
                self.circ.mode = AngularMode::ALL
                    .get(selected)
                    .copied()
                    .unwrap_or(AngularMode::InstancesAngle)
            }
            ("f_cp_instances", FieldValue::Integer { value, .. }) => {
                self.circ.instances = count_of(value)
            }
            ("f_cp_angle", FieldValue::Angle(v)) => self.circ.angle = v,
            ("f_cp_total", FieldValue::Angle(v)) => self.circ.total = v,
            ("f_cp_reversed", FieldValue::Bool(b)) => self.circ.reversed = b,
            ("f_cp_crown_mode", FieldValue::Choice { selected, .. }) => {
                self.circ.crown.mode = CrownMode::ALL.get(selected).copied().unwrap_or_default()
            }
            ("f_cp_circles", FieldValue::Integer { value, .. }) => {
                self.circ.crown.circles = count_of(value)
            }
            ("f_cp_circle_spacing", FieldValue::Length(v)) => self.circ.crown.spacing = v,
            ("f_cp_crown_thickness", FieldValue::Length(v)) => self.circ.crown.thickness = v,
            ("f_cp_radial_alignment", FieldValue::Bool(b)) => self.circ.crown.radial_alignment = b,
            ("f_pat_row1" | "f_pat_row2", FieldValue::Integer { value, .. }) => {
                self.direction_mut(n).row = count_of(value)
            }
            ("f_cp_row_angular", FieldValue::Integer { value, .. }) => {
                self.circ.row = count_of(value)
            }
            ("f_cp_row_radial", FieldValue::Integer { value, .. }) => {
                self.circ.crown.row = count_of(value)
            }
            ("f_pat_keep_specs", FieldValue::Bool(b)) => {
                if let Some(keep) = self.keep_specs_mut() {
                    *keep = b;
                }
            }
            ("f_pat_instance", FieldValue::Integer { value, .. }) => {
                self.instance = value.clamp(2, i64::from(MAX_INSTANCES)) as u32
            }
            _ => return,
        }
        self.clamp_skipped();
        self.clamp_rows();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_pat_skip" {
            self.toggle_instance();
        }
        if let Some(request) = pattern_places::request(&self.user, key) {
            cx.file_request = Some(request);
        }
        // Positions sketch: the dialog steps aside while the sketch is
        // edited; Finish Sketch brings it back with the new positions. An
        // Artisan feature's points are edited in its graph.
        if key == "f_up_positions_sketch" && self.kind == Kind::User {
            if let Some(sketch) = self
                .user
                .positions
                .filter(|&id| cx.doc.sketch(id).is_some())
            {
                return Ok(Flow::EditSketch(sketch));
            }
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        match self.active {
            Slot::Objects => {
                let SelItem::Feature(id) = item else {
                    return Flow::Continue;
                };
                if cx.doc.is_body(*id) {
                    // The body stands for its current solid.
                    self.objects_mut().clear();
                    return Flow::Continue;
                }
                let objects = self.objects_mut();
                match objects.iter().position(|o| o == id) {
                    Some(i) => {
                        objects.remove(i);
                    }
                    None => objects.push(*id),
                }
            }
            Slot::Positions => {
                if let SelItem::Feature(id) = item {
                    if gives_positions(cx, *id) {
                        self.user.positions = Some(*id);
                        self.active = Slot::Objects;
                    }
                }
            }
            slot => {
                let suits = match slot {
                    Slot::Element => cx.accepts(SelFilter::Plane, item),
                    _ => cx.accepts(self.filter(), item),
                };
                if suits {
                    if let Some(r) = self.reference_mut(slot) {
                        *r = transformation::reference_of(item);
                    }
                    // The next box: Rectangular's second direction is off
                    // by default, so the objects come next.
                    self.active = Slot::Objects;
                }
            }
        }
        Flow::Continue
    }

    /// The Positions box says why it refuses a click: a graph that publishes no
    /// points, or what it takes.
    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        if self.kind != Kind::User || self.active != Slot::Positions {
            return None;
        }
        let owner = match item {
            SelItem::Feature(id) | SelItem::Sub { feature: id, .. } => Some(*id),
            _ => None,
        };
        let graph = owner
            .and_then(|id| cx.doc.feature(id))
            .is_some_and(|f| matches!(f.kind, FeatureKind::Artisan(_)));
        Some(if graph {
            "err_up_positions_no_points"
        } else {
            "err_up_positions_refused"
        })
    }

    fn reframes_preview(&self) -> bool {
        true
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    /// The instances' positions: a point at each one that is made.
    fn overlay(&self) -> Overlay {
        Overlay {
            points: self.points.iter().filter(|p| !p.2).map(|p| p.1).collect(),
            handles: self.handle_numbers().map(|(_, at)| at).collect(),
            ..Default::default()
        }
    }

    /// An instance's point was clicked in the view: it is removed, or
    /// restored when it was removed (the Instance row and the
    /// Remove / Restore button do the same).
    fn click_handle(&mut self, _cx: &mut Cx, index: usize) -> bool {
        let Some((n, _)) = self.handle_numbers().nth(index) else {
            return false;
        };
        self.instance = n;
        self.toggle_instance();
        true
    }

    /// The preview is the whole patterned body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        super::dress_up_command::body(cx, self.editing)
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// Also on a Generative Texture result, in the set that holds it.
    fn acts_on_texture(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The values must make the pattern on the body as it is now; the
        // dialog's note says why not (features.md §11).
        self.update(cx);
        self.outcome().ready()?;
        let kind = self.feature().ok_or("err_mirror_no_element")?;
        feature::commit(cx, self.editing, self.base(), kind);
        Ok(Flow::Finish)
    }
}
