// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an analysis knows of its part or product (docs/design/analysis-document.md,
//! "The part"), and the result fields of its studies. The
//! workspace fills the part in between events (`workspace_analysis.rs`);
//! commands read it through `Cx::analysis`. A session alone (a test) can
//! fill it itself. Nothing here is stored in the document; the fields go
//! into the results file beside it (analysis_results.rs).

use crate::analysis::ItemId;
use crate::analysis_bends::BentWall;
use crate::analysis_brought::Brought;
use crate::analysis_detail::MadeSimpler;
use crate::analysis_fields::Fields;
use crate::analysis_frames::FrameNow;
use crate::analysis_layups::LaidBody;
use crate::analysis_mechanism::MechanismNow;
use crate::analysis_placed::{names_of, of_part, standard_of, PlacedBody};
use crate::analysis_reference::ReferenceGeometry;
use crate::analysis_rules::Change;
use crate::analysis_source_read::{shape_print, Read};
use crate::body::face_label;
use crate::build::Shape;
use crate::doc::{Document, FeatureId};
use crate::i18n::Lang;
use crate::material::{Material, MaterialTable};
use crate::measure::solid_properties;
use crate::naming::FaceName;
use crate::product::Link;
use crate::session::Session;
use crate::workspace::design_trial::DesignChange;
use crate::workspace::given_feature::GivenFeature;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

/// The part or product as it is now.
#[derive(Clone, Debug)]
pub struct Source {
    pub link: Link,
    /// Its solids, and which feature's result is in which of them (the
    /// parts of its `Build` picking needs).
    pub shapes: Vec<Shape>,
    pub members: Vec<(FeatureId, FeatureId)>,
    pub absorbed: Vec<(FeatureId, FeatureId)>,
    /// Its solids by where they come from (analysis_placed.rs).
    pub(crate) placed: Vec<PlacedBody>,
    /// The materials by the ids the solids are shown under.
    pub materials: MaterialTable,
    /// `drawing::fingerprint` of what decides its geometry.
    pub fingerprint: String,
    /// The part waits for an update, or some of its features failed: its
    /// solids are not what its features say.
    pub not_updated: bool,
    /// The first feature that failed, and why.
    pub failed: Option<String>,
    /// The components of a product that are not here, or not as they should
    /// be (absent.rs).
    pub absent: Vec<crate::absent::Absent>,
    /// The analysed document and those below it, to compute other designs of
    /// it (`design_trial`); none in a session without a workspace.
    pub designs: Vec<Arc<Document>>,
    /// The mechanisms of a product (analysis_mechanism.rs).
    pub mechanisms: Arc<Vec<MechanismNow>>,
    /// The welds of a product by their numbers, as a study takes them; `None`:
    /// one it cannot take.
    pub(crate) welds: Vec<(u32, Option<crate::analysis::WeldForm>)>,
    /// The layups of a part.
    pub(crate) layups: Vec<LaidBody>,
    /// The bends of its sheet metal bodies.
    pub(crate) bent: Vec<BentWall>,
    /// The frames of a part (analysis_frames.rs).
    pub frames: Vec<FrameNow>,
    /// The axis systems, reference lines and sketches of a part.
    pub reference: Arc<ReferenceGeometry>,
    /// Which solids are in a simpler shape than they are drawn in
    /// (analysis_detail.rs).
    pub(crate) simpler: Arc<MadeSimpler>,
    /// The part as it was read; empty for a product.
    pub(crate) read: Read,
    /// The serial and generation it was taken at.
    pub key: (u64, u64),
    /// The volumes of the solids, worked out when first asked for.
    pub(crate) volumes: OnceLock<BTreeMap<FeatureId, f64>>,
    /// What the rules of the face groups found last, with what they were
    /// asked (analysis_rules/).
    pub(crate) group_changes: Arc<Mutex<Option<(String, Vec<Change>)>>>,
}

impl Source {
    /// Weld `number` of the product as a study takes it.
    pub fn weld_form(&self, number: u32) -> Option<crate::analysis::WeldForm> {
        self.welds.iter().find(|w| w.0 == number)?.1
    }

    /// The part session `s` holds, pointed to by `link`.
    pub fn of(s: &Session, link: Link) -> Source {
        Source::again(s, link, None)
    }

    /// The same, when `known` was read of it before.
    pub(crate) fn again(s: &Session, link: Link, known: Option<&Source>) -> Source {
        let doc: &Document = &s.cx.doc;
        let build = &s.cx.build;
        let print = shape_print(s);
        let part = &doc.meta.id;
        let placed = of_part(&build.shapes, part, &names_of(s), &print, standard_of(s));
        Source {
            members: build.members.clone(),
            absorbed: build.absorbed.clone(),
            read: Read::of(s),
            layups: Source::layups_of(s, known),
            bent: BentWall::of(s),
            frames: FrameNow::of(s),
            failed: s.first_failure(),
            reference: Arc::new(ReferenceGeometry::of(s)),
            ..Source::new(
                s,
                link,
                build.shapes.clone(),
                placed,
                doc.state.materials.clone(),
                print,
                s.needs_update() || build.any_failed(),
            )
        }
    }

    /// What session `s` gives, without members.
    pub(crate) fn new(
        s: &Session,
        link: Link,
        shapes: Vec<Shape>,
        placed: Vec<PlacedBody>,
        materials: MaterialTable,
        fingerprint: String,
        not_updated: bool,
    ) -> Source {
        Source {
            link,
            shapes,
            members: Vec::new(),
            absorbed: Vec::new(),
            placed,
            materials,
            fingerprint,
            not_updated,
            failed: None,
            absent: Vec::new(),
            designs: Vec::new(),
            mechanisms: Arc::default(),
            welds: Vec::new(),
            layups: Vec::new(),
            bent: Vec::new(),
            frames: Vec::new(),
            reference: Arc::default(),
            simpler: Arc::default(),
            read: Read::default(),
            key: (s.serial(), s.generation),
            volumes: OnceLock::new(),
            group_changes: Arc::default(),
        }
    }

    /// The solids that can be analysed (no sheets, wires or meshes).
    pub fn solids(&self) -> impl Iterator<Item = &Shape> {
        use kangal_kernel::brep::BodyKind;
        self.shapes
            .iter()
            .filter(|s| s.solid.kind() == Some(BodyKind::Solid))
    }

    /// The solid of `body`, or the first one.
    pub fn solid(&self, body: Option<FeatureId>) -> Option<&Shape> {
        match body {
            Some(b) => self.solids().find(|s| s.feature == b),
            None => self.solids().next(),
        }
    }

    /// The volume of the solid of `body`, mm³.
    pub fn volume(&self, body: FeatureId) -> Option<f64> {
        let volumes = self.volumes.get_or_init(|| {
            let of = |s: &Shape| Some((s.feature, solid_properties(&s.solid)?.volume));
            self.solids().filter_map(of).collect()
        });
        volumes.get(&body).copied()
    }

    /// The name of a solid as it is shown, or of a feature of the part.
    pub fn name(&self, feature: FeatureId) -> String {
        if let Some(p) = self.placed_as(feature) {
            return p.name.clone();
        }
        let named = self.placed.iter().find_map(|p| p.names.get(&feature));
        named.cloned().unwrap_or_default()
    }

    /// The face of the solid shown under `shown`: `Pad.1\EndCap.1`, in a
    /// product after the name of its component.
    pub fn label(&self, lang: Lang, shown: FeatureId, face: &FaceName) -> String {
        let of_solid = self.placed_as(shown).or(self.placed.first());
        let Some(solid) = of_solid else {
            return String::new();
        };
        let name = |f: FeatureId| solid.names.get(&f).cloned().unwrap_or_default();
        let of = face.instance.map(|i| (i.number, name(i.of)));
        let label = face_label(
            lang,
            &name(face.feature),
            face.role,
            face.element.0,
            face.piece,
            of.as_ref().map(|(n, name)| (*n, name.as_str())),
        );
        match solid.component.is_empty() {
            true => label,
            false => format!("{}\\{label}", solid.name),
        }
    }

    /// The material of `body` in the part.
    pub fn material(&self, body: FeatureId) -> Option<&Material> {
        self.materials.of_body(body)
    }
}

/// The part and the results.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// The open parts and products, in the order they were opened (the list
    /// of New Analysis).
    pub open: Vec<Link>,
    pub source: Option<Source>,
    /// Where the part was looked for, when it is not open and was not
    /// found.
    pub missing: Option<String>,
    /// Per study the fields last computed or read, with the stamp they
    /// were computed from.
    pub results: BTreeMap<ItemId, (String, Arc<Fields>)>,
    /// Per study why its last computation failed, with its stamp.
    pub failed: BTreeMap<ItemId, (String, String)>,
    /// The studies of the last run that only a limit of time or memory, or a
    /// stop, ended.
    pub unfinished: BTreeSet<ItemId>,
    /// The last mesh, with the stamp of what it was made from.
    pub mesh: Option<(String, Arc<kangal_analysis::Meshed>)>,
    /// With several bodies the meshes of each, by the stamp of what they
    /// were made from.
    pub body_meshes: BTreeMap<String, Arc<kangal_analysis::Meshed>>,
    /// Per study the meshes of the bodies its refinement ended with, with the
    /// stamp of its solution.
    pub refined: BTreeMap<ItemId, (String, Vec<Arc<kangal_analysis::Meshed>>)>,
    /// The study last chosen in the tree or made
    /// (`analysis_state::current`).
    pub current: Option<ItemId>,
    /// The study of the rows selected when they were last looked at.
    pub followed: Option<ItemId>,
    /// What the next command edits (`ana_edit` sets it, the command takes
    /// it).
    pub edit: Option<ItemId>,
    /// All the selected items of that kind, for a command that changes
    /// several at once.
    pub edit_all: Vec<ItemId>,
    /// The study the next Compute is about; none: all of them.
    pub compute: Option<ItemId>,
    /// Per study what a graph brings in from other analyses.
    pub brought: BTreeMap<ItemId, Vec<Brought>>,
    /// The study whose block diagram stands in the canvas (`diagram.rs`).
    pub drawing: Option<ItemId>,
    /// Which page of the analysis is in front.
    pub page: crate::study_map::Page,
    /// The study and the result of it the next new study takes over
    /// (`ana_study_from` sets it, the command takes it).
    pub take: Option<(ItemId, &'static str)>,
    /// What looked wrong when the connections were found last, in words.
    pub doubts: Vec<String>,
    /// Values of parameters to give to the analysed design: the workspace
    /// does it after the event (`workspace_design_trial.rs`).
    pub design_changes: Vec<DesignChange>,
    /// A feature to give to the analysed part: the workspace adds it after
    /// the event (`workspace_given_feature.rs`).
    pub given_feature: Option<GivenFeature>,
    /// Another document was chosen: its solids are listed as soon as they
    /// are known (`analysis_adopt.rs`).
    pub adopt: bool,
    /// The report a run wrote anew by itself: the workspace stores it beside
    /// the analysis (`workspace_report.rs`).
    pub report: Option<String>,
}

impl Sources {
    /// The fields of study `id`, if they are those of `stamp`.
    pub fn fields(&self, id: ItemId, stamp: &str) -> Option<Arc<Fields>> {
        let (of, fields) = self.results.get(&id)?;
        (of == stamp).then(|| fields.clone())
    }
}
