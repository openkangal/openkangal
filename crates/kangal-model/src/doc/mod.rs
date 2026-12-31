// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part document: an ordered list of features with snapshot undo/redo.
//!
//! This file holds the document, its state and the ids of features; one file
//! per family of feature data (`extrude`, `fillet`, `dress_up`, ...), the
//! feature kinds (`feature_kind`, `kind_rules`), one file per area of
//! [`Document`] (`containers`, `update_order`, `delete`, `history`, ...),
//! reading and writing (`envelope`, `file_io`, `check`).

mod between;
mod body_operation;
mod check;
mod containers;
pub(crate) mod content_file;
mod delete;
mod document_units;
mod draft_kind;
mod dress_up;
pub(crate) mod envelope;
mod extrude;
mod feature_kind;
mod file_io;
mod fillet;
mod fillet_corners;
mod fillet_options;
mod history;
pub use history::set_undo_steps;
mod hole;
mod hole_more;
mod hole_tolerance;
mod insert;
mod kind_rules;
mod move_face;
mod pattern;
mod pattern_axial;
mod pattern_places;
mod pattern_rules;
pub mod pattern_steps;
mod pieces;
mod profile_source;
mod remarks;
mod sheet_metal;
mod solid_edit;
mod swept;
mod transform;
mod tree_rows;
mod tube;
mod turn_stop;
mod union_trim;
mod update_order;

pub use crate::format::FORMAT_NAME;
pub use crate::sheet_metal::{
    SmBendFromFlat, SmClose, SmCloseForm, SmCornerShape, SmCorners, SmCutout, SmFlange,
    SmFlangeShape, SmFlatHome, SmFromSolid, SmMark, SmMarkText, SmOutline, SmRollSize, SmRolled,
    SmStamp, SmTransition,
};
pub use between::Between;
pub use body_operation::{BodyOperation, BooleanOp};
pub use check::Problem;
pub use draft_kind::{AngleAt, DraftKind, DRAFT_POINT_ROWS};
pub use dress_up::{DraftAngle, OtherThickness, Shell, Thickness};
pub use extrude::{Domain, ExtrudeEnds, Extrusion, Limit, LimitType, Pad, Revolution, ThinProfile};
pub use feature_kind::FeatureKind;
pub use file_io::LoadError;
pub use fillet::{
    Chamfer, ChamferHold, ChamferMode, ChamferObject, EdgeFillet, Propagation, RadiusAt,
    TritangentFillet, VariableRadii, Variation,
};
pub use fillet_corners::{
    CornerKind, EdgeSetback, FilletCorners, OwnSize, OWN_SIZE_ROWS, SETBACK_ROWS,
};
pub use fillet_options::{
    section_shape, FaceFillet, FaceFilletSize, FilletLimit, FilletOptions, FilletSection,
    FilletSize,
};
pub use hole::{Hole, HoleBottom, HoleType, Thread, ThreadBottom, ThreadStandard, ThreadTap};
pub use hole_more::{FarHead, HoleMore, HoleRules, OwnThread};
pub use hole_tolerance::HoleTolerance;
pub use kangal_sketch::refs::FeatureId;
pub use move_face::{MoveFace, MoveWay};
pub use pattern::{
    row_offset, AngularMode, CircPattern, Crown, CrownMode, Mirror, PatternDirection, RectPattern,
    SpacingMode, UserPattern, MAX_INSTANCES,
};
pub use pattern_axial::AxialRows;
pub use pattern_places::{FillKind, FillPlaces, Places, TablePlaces};
pub use pattern_rules::{CopyRules, GrowWay, Growth, OnMiss, Stretch};
pub use pattern_steps::Stagger;
pub use profile_source::ProfileSource;
pub use remarks::Remark;
pub use sheet_metal::{
    SheetMetalParameters, SmBendTable, SmCornerRelief, SmExtremity, SmGoodSide, SmHeightType,
    SmKFactor, SmOutside, SmSketchPosition, SmWall, SmWallLine, SmWallOnEdge,
};
pub use solid_edit::*;
pub use swept::{
    HeldAt, MultiSection, MultiSections, ProfileControl, RemovedMultiSections, Rib, RibMould,
    SectionCoupling, Slot, Stiffener, StiffenerMode,
};
pub use transform::{
    Affinity, AxisToAxis, Reference, Rotation, RotationMode, Scaling, Symmetry, Translation,
    TranslationMode,
};
pub use tube::{BarSection, Hollow, PathCorner, RibMore};
pub use turn_stop::TurnStop;
pub use union_trim::UnionTrim;

use crate::graphics::GraphicsTable;
use crate::identity::{FileMeta, Properties};
use crate::sketch::Sketch;
use kangal_kernel::geom::Plane;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Whether a value is its type's default (fields written only when set).
pub fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    pub id: FeatureId,
    pub name: String,
    pub kind: FeatureKind,
    pub hidden: bool,
    /// Deactivated: the update skips it as if it were
    /// absent. Written only when set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deactivated: bool,
    /// Fields of the file this version does not know, kept for writing back
    /// (docs/format/kpart.md, "Unknown fields").
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocState {
    pub name: String,
    /// Creation order, which is also the update order.
    pub features: Vec<Feature>,
    pub next_id: u64,
    counters: BTreeMap<String, u32>,
    /// The In Work Object: the body new features go into (docs/design/
    /// features.md §12). `None` is the main body (the first body).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_work: Option<FeatureId>,
    /// Standard properties (part number, description, material, custom).
    #[serde(default, skip_serializing_if = "Properties::is_empty")]
    pub properties: Properties,
    /// The units the document is shown and typed in; none: those of whoever
    /// opens it (docs/design/document-units.md).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<crate::units::UnitSystem>,
    /// Graphic properties: colours, opacity, line properties
    /// (docs/design/graphic-properties.md). Kept outside `features`: a change
    /// here is not a reason to rebuild geometry.
    #[serde(default, skip_serializing_if = "GraphicsTable::is_empty")]
    pub graphics: GraphicsTable,
    /// Remarks of the features (docs/design/small-helps.md).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remarks: Vec<Remark>,
    /// Sizes, tolerances and texts on the faces of the part
    /// (docs/design/part-notes.md). Outside `features`: they shape nothing.
    #[serde(default, skip_serializing_if = "kangal_notes::NoteTable::is_empty")]
    pub notes: kangal_notes::NoteTable,
    /// The materials applied to the part and its bodies (
    /// docs/design/materials.md). Like the graphic properties, outside
    /// `features`: applying a material rebuilds nothing.
    #[serde(
        default,
        skip_serializing_if = "crate::material::MaterialTable::is_empty"
    )]
    pub materials: crate::material::MaterialTable,
    /// User parameters and relations (docs/design/ parameters.md). Absent when
    /// none was ever made.
    #[serde(default, skip_serializing_if = "crate::params::Parameters::is_empty")]
    pub parameters: crate::params::Parameters,
    /// The arrows of the part origin (its X, Y, Z axes) are hidden: Hide/Show
    /// on an arrow, or View > Origin Axes. The three go together, as an
    /// axis system is hidden as a whole; they are then in the no-show space.
    /// Absent when shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub origin_axes_hidden: bool,
    /// The views kept with the part under a name (View > Camera > Named Views,
    /// docs/design/view-display.md). Absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<crate::named_views::NamedView>,
    /// The macros kept with the part (Tools > Macros, docs/design/macros.md).
    /// Never run by opening it. Absent when none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<crate::document_macros::DocumentMacro>,
    /// What plugins made in the part, and from which values
    /// (docs/design/plugin-results.md). Absent when none did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugin_results: Vec<crate::plugin_result::PluginResult>,
    /// Computations of plugins that made no feature, with what they gave
    /// (docs/design/plugin-computations.md). Absent when none is kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub computations: Vec<crate::computation::Computation>,
    /// The last id one of them was given. Absent when none ever was.
    #[serde(default, skip_serializing_if = "crate::computation::is_zero")]
    pub last_computation: u64,
    /// What all holes of the part share: the play of printed holes, the
    /// part's own threads (docs/design/hole-extras.md). Absent when unset.
    #[serde(default, skip_serializing_if = "HoleRules::is_empty")]
    pub hole_rules: HoleRules,
    /// The elements the part offers to others by a name
    /// (docs/design/in-context.md). Absent when none.
    #[serde(default, skip_serializing_if = "crate::in_context::Offers::is_empty")]
    pub offers: crate::in_context::Offers,
    /// What the shop is told: the order of bends, the sheets as they were last
    /// ordered (docs/design/sheet-order.md). Absent when nothing is.
    #[serde(
        default,
        skip_serializing_if = "crate::shop_notes::ShopNotes::is_empty"
    )]
    pub shop: crate::shop_notes::ShopNotes,
    /// The components of a product document (docs/design/assembly.md);
    /// `None` for a part. Written to its own file format
    /// (`.kproduct`), never into a part file.
    #[serde(skip)]
    pub product: Option<crate::shared::Shared<crate::product::Product>>,
    /// The sheets and views of a drawing document (docs/design/
    /// drafting.md); `None` for a part or a product. Written to its own
    /// file format (`.kdraw`).
    #[serde(skip)]
    pub drawing: Option<crate::shared::Shared<crate::drawing::Drawing>>,
    /// The analysis of an analysis document (docs/design/
    /// analysis-document.md); `None` for the others. Written to its own
    /// file format (`.kanalysis`).
    #[serde(skip)]
    pub analysis: Option<crate::shared::Shared<crate::analysis::Analysis>>,
    /// The design graph of a graph document (docs/design/design-loop.md);
    /// `None` for the others. Written to its own file format
    /// (`.kgraph`).
    #[serde(skip)]
    pub design_loop: Option<crate::shared::Shared<crate::design_loop::DesignLoop>>,
    /// Selection sets, groups of the tree and saved searches
    /// (docs/design/selection.md). Outside `features`: a change here rebuilds
    /// nothing. Absent when there are none.
    #[serde(
        default,
        skip_serializing_if = "crate::organisation::Organisation::is_empty"
    )]
    pub organisation: crate::organisation::Organisation,
    /// Unknown fields, kept for writing back.
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// The counter that numbers the constraints of every sketch of the part, one
/// sequence for all kinds, as they are named: the next constraint made is
/// `Kind.N+1`.
const CONSTRAINT_COUNTER: &str = "Constraint";

impl DocState {
    /// Gives every constraint of the part that has no number yet the next
    /// number of the part-wide counter, in tree order. Constraints keep their
    /// numbers for good. Run after every change (the update) and on reading a
    /// file.
    pub fn number_constraints(&mut self) {
        let mut n = self.counters.get(CONSTRAINT_COUNTER).copied().unwrap_or(0);
        let before = n;
        for f in &mut self.features {
            if let FeatureKind::Sketch(s) = &mut f.kind {
                for c in s.constraints.iter_mut().filter(|c| c.number == 0) {
                    n += 1;
                    c.number = n;
                }
            }
        }
        if n != before {
            self.counters.insert(CONSTRAINT_COUNTER.into(), n);
        }
    }
}

/// How many undo steps a document keeps unless the options say otherwise;
/// the oldest beyond go. A step is a
/// whole `DocState`, its heavy parts shared with the others
/// ([`crate::shared::Shared`]), so this bounds the memory of a long session.
pub const UNDO_LIMIT: usize = 200;

#[derive(Clone, Debug)]
pub struct Document {
    pub state: DocState,
    /// Identity and other facts about the file (not part of the undo history).
    pub meta: FileMeta,
    undo: Vec<DocState>,
    redo: Vec<DocState>,
    /// How many of the oldest undo steps were dropped ([`UNDO_LIMIT`]):
    /// [`Document::undo_depth`] counts them, so a depth taken before still
    /// names the same step.
    dropped: usize,
    /// How many undo steps were ever taken (workspace_linked_undo.rs).
    steps_taken: u64,
    /// The state as last saved, loaded or created.
    clean: DocState,
    /// The update order as last computed (features.md §14).
    order: crate::update::OrderCache,
    /// External references whose source is gone, with why (set by the
    /// workspace, in-context.md): the update fails them. Not part of the
    /// file or the undo history.
    pub lost_links: Vec<(FeatureId, &'static str)>,
    /// How the external references stood to their sources when the workspace
    /// looked last (in-context.md). Runtime only, as `lost_links`.
    pub link_states: Vec<(FeatureId, crate::in_context::LinkState)>,
    /// What the kept measures read at the last update. Not part of the file
    /// or the undo history.
    pub readings: crate::measure::readings::Readings,
}

/// Version of the `.kpart` file format written by this build.
pub const FORMAT_VERSION: u32 = 1;

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// A new part, laid out with three origin planes and a PartBody.
    pub fn new() -> Self {
        let state = DocState {
            name: "Part1".into(),
            features: Vec::new(),
            next_id: 1,
            counters: BTreeMap::new(),
            in_work: None,
            properties: Properties::default(),
            graphics: GraphicsTable::default(),
            remarks: Vec::new(),
            notes: Default::default(),
            organisation: Default::default(),
            materials: Default::default(),
            parameters: crate::params::Parameters::default(),
            origin_axes_hidden: false,
            units: None,
            views: Vec::new(),
            macros: Vec::new(),
            plugin_results: Vec::new(),
            computations: Vec::new(),
            last_computation: 0,
            hole_rules: HoleRules::default(),
            offers: Default::default(),
            shop: Default::default(),
            product: None,
            drawing: None,
            analysis: None,
            design_loop: None,
            extra: Map::new(),
        };
        let mut doc = Document {
            clean: state.clone(),
            state,
            meta: FileMeta::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            dropped: 0,
            steps_taken: 0,
            order: Default::default(),
            lost_links: Vec::new(),
            link_states: Vec::new(),
            readings: Default::default(),
        };
        for (name, plane) in [
            ("xy plane", Plane::XY),
            ("yz plane", Plane::YZ),
            ("zx plane", Plane::ZX),
        ] {
            doc.push(name.into(), FeatureKind::Plane(plane));
        }
        doc.push("PartBody".into(), FeatureKind::Body);
        doc.mark_saved();
        doc
    }

    fn push(&mut self, name: String, kind: FeatureKind) -> FeatureId {
        let at = self.state.features.len();
        self.insert(at, name, kind)
    }

    fn insert(&mut self, at: usize, name: String, kind: FeatureKind) -> FeatureId {
        let id = FeatureId(self.state.next_id);
        self.state.next_id += 1;
        self.state.features.insert(
            at,
            Feature {
                id,
                name,
                kind,
                hidden: false,
                deactivated: false,
                extra: Map::new(),
            },
        );
        id
    }

    /// A new feature id, never used before.
    pub(crate) fn take_id(&mut self) -> FeatureId {
        let id = FeatureId(self.state.next_id);
        self.state.next_id += 1;
        id
    }

    /// The name [`Self::next_name`] will give, without taking it: a
    /// dialog's message names the faces of the feature it is about to add.
    #[doc(hidden)]
    pub fn name_to_come(&self, base: &str) -> String {
        let mut n = self.state.counters.get(base).copied().unwrap_or(0);
        loop {
            n += 1;
            let name = format!("{base}.{n}");
            if !self.state.features.iter().any(|f| f.name == name) {
                return name;
            }
        }
    }

    /// The next name `Base.N`, numbered per kind.
    pub(crate) fn next_name(&mut self, base: &str) -> String {
        self.next_name_counted(base, base)
    }

    /// The next name `Base.N` of the counter `key`
    /// ([`FeatureKind::counter_key`]). Two kinds of one base counted apart
    /// (a Part Design and a Surface Design Split) may carry the same name;
    /// any other feature that has the name (one the user renamed) makes
    /// the counter go on.
    pub(crate) fn next_name_counted(&mut self, base: &str, key: &str) -> String {
        loop {
            let n = self.state.counters.entry(key.into()).or_insert(0);
            *n += 1;
            let name = format!("{base}.{n}");
            let taken = self.state.features.iter().any(|f| {
                f.name == name && (f.kind.base_name() != base || f.kind.counter_key() == key)
            });
            if !taken {
                return name;
            }
        }
    }

    /// Adds a feature named `Base.N`, numbered per kind, where
    /// [`Document::home_of`] places it (docs/design/features.md §12,
    /// open-bodies.md).
    pub fn add(&mut self, base: &str, kind: FeatureKind) -> FeatureId {
        let home = self.home_of(&kind);
        self.add_to(home, base, kind)
    }

    pub fn feature(&self, id: FeatureId) -> Option<&Feature> {
        self.state.features.iter().find(|f| f.id == id)
    }

    pub fn feature_mut(&mut self, id: FeatureId) -> Option<&mut Feature> {
        self.state.features.iter_mut().find(|f| f.id == id)
    }

    pub fn sketch(&self, id: FeatureId) -> Option<&Sketch> {
        match &self.feature(id)?.kind {
            FeatureKind::Sketch(s) => Some(s),
            _ => None,
        }
    }

    pub fn sketch_mut(&mut self, id: FeatureId) -> Option<&mut Sketch> {
        match &mut self.feature_mut(id)?.kind {
            FeatureKind::Sketch(s) => Some(s),
            _ => None,
        }
    }

    pub fn plane(&self, id: FeatureId) -> Option<Plane> {
        match &self.feature(id)?.kind {
            FeatureKind::Plane(p) => Some(*p),
            _ => None,
        }
    }

    /// Position of the feature in the update order.
    pub fn index(&self, id: FeatureId) -> Option<usize> {
        self.state.features.iter().position(|f| f.id == id)
    }

    /// Why external reference `id` has no source any more, if it has none
    /// (in-context.md).
    pub fn lost_link(&self, id: FeatureId) -> Option<&'static str> {
        self.lost_links.iter().find(|l| l.0 == id).map(|l| l.1)
    }

    /// How external reference `id` stood to its source when it was looked at
    /// last; not looked at: its product is not open.
    pub fn link_state(&self, id: FeatureId) -> crate::in_context::LinkState {
        let state = self.link_states.iter().find(|l| l.0 == id);
        state.map_or(crate::in_context::LinkState::Closed, |l| l.1.clone())
    }

    /// A new product document named `name` (docs/design/assembly.md): no
    /// features, no components.
    pub fn new_product(name: String) -> Self {
        let mut doc = Document::new();
        doc.state.features.clear();
        doc.state.counters.clear();
        doc.state.next_id = 1;
        doc.state.name = name;
        doc.state.product = Some(crate::product::Product::new().into());
        doc.clean = doc.state.clone();
        doc
    }

    /// A new drawing document named `name` (docs/design/drafting.md):
    /// no features, one sheet.
    pub fn new_drawing(name: String) -> Self {
        let mut doc = Document::new();
        doc.state.features.clear();
        doc.state.counters.clear();
        doc.state.next_id = 1;
        doc.state.name = name;
        doc.state.drawing = Some(crate::drawing::Drawing::new().into());
        doc.clean = doc.state.clone();
        doc
    }

    /// Is this a drawing document?
    pub fn is_drawing(&self) -> bool {
        self.state.drawing.is_some()
    }

    /// The drawing, if this is a drawing document.
    pub fn drawing(&self) -> Option<&crate::drawing::Drawing> {
        self.state.drawing.as_deref()
    }

    pub fn drawing_mut(&mut self) -> Option<&mut crate::drawing::Drawing> {
        self.state.drawing.as_deref_mut()
    }

    /// A new analysis document named `name` (docs/design/
    /// analysis-document.md): no features, no study.
    pub fn new_analysis(name: String) -> Self {
        Self::without_features(name, |s| {
            s.analysis = Some(crate::analysis::Analysis::new().into());
        })
    }

    /// A new design graph named `name`, without blocks.
    pub fn new_design_loop(name: String) -> Self {
        Self::without_features(name, |s| s.design_loop = Some(Default::default()))
    }

    /// A document without features that holds what `fill` gives it.
    fn without_features(name: String, fill: impl FnOnce(&mut DocState)) -> Self {
        let mut doc = Document::new();
        doc.state.features.clear();
        doc.state.counters.clear();
        doc.state.next_id = 1;
        doc.state.name = name;
        fill(&mut doc.state);
        doc.clean = doc.state.clone();
        doc
    }

    /// Is this a design graph?
    pub fn is_design_loop(&self) -> bool {
        self.state.design_loop.is_some()
    }

    /// The design graph, if this is one.
    pub fn design_loop(&self) -> Option<&crate::design_loop::DesignLoop> {
        self.state.design_loop.as_deref()
    }

    pub fn design_loop_mut(&mut self) -> Option<&mut crate::design_loop::DesignLoop> {
        self.state.design_loop.as_deref_mut()
    }

    /// Is this an analysis document?
    pub fn is_analysis(&self) -> bool {
        self.state.analysis.is_some()
    }

    /// The analysis, if this is an analysis document.
    pub fn analysis(&self) -> Option<&crate::analysis::Analysis> {
        self.state.analysis.as_deref()
    }

    pub fn analysis_mut(&mut self) -> Option<&mut crate::analysis::Analysis> {
        self.state.analysis.as_deref_mut()
    }

    /// Is this a part: none of the documents without features?
    pub fn is_part(&self) -> bool {
        !self.is_product() && !self.is_drawing() && !self.is_analysis() && !self.is_design_loop()
    }

    /// The links of a drawing, an analysis or a design graph to the
    /// documents it shows or works with.
    pub fn shown_links(&self) -> &[crate::product::Link] {
        match (self.drawing(), self.analysis(), self.design_loop()) {
            (Some(d), ..) => &d.documents,
            (_, Some(a), _) => a.document.as_slice(),
            (.., Some(g)) => &g.documents,
            _ => &[],
        }
    }

    pub fn shown_links_mut(&mut self) -> &mut [crate::product::Link] {
        let s = &mut self.state;
        if let Some(d) = s.drawing.as_deref_mut() {
            &mut d.documents
        } else if let Some(a) = s.analysis.as_deref_mut() {
            a.document.as_mut_slice()
        } else if let Some(g) = s.design_loop.as_deref_mut() {
            &mut g.documents
        } else {
            &mut []
        }
    }

    /// Is this a product document (not a part)?
    pub fn is_product(&self) -> bool {
        self.state.product.is_some()
    }

    /// The product, if this is a product document.
    pub fn product(&self) -> Option<&crate::product::Product> {
        self.state.product.as_deref()
    }

    pub fn product_mut(&mut self) -> Option<&mut crate::product::Product> {
        self.state.product.as_deref_mut()
    }
}

#[cfg(test)]
mod tests;
