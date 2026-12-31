// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a drawing session knows about the 3D documents its views show
//! (docs/design/drafting.md, "Associativity"). The workspace fills it in
//! between events (`workspace_drawing.rs`): the solids and fingerprint of
//! every open part and product, the documents not found, and the plane a
//! Front View picked in a 3D window. Commands and Update read it through
//! `Cx::drawing`; a session alone (a test, an agent) can fill it itself.

use crate::drawing::{BendNote, ItemId, Link};
use crate::view_cast::{KeptScene, RibPlate};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The flat pattern of a part's sheets, as an unfolded view shows it.
#[derive(Clone, Debug)]
pub struct FlatSource {
    /// Each sheet laid flat in the plane of its first wall.
    pub solids: Arc<Vec<Solid>>,
    /// The plane of the first sheet, its normal towards the eye.
    pub plane: Plane,
    /// The middle line of every bend, in space, and what is bent there.
    pub bends: Vec<([DVec3; 2], BendNote)>,
}

/// A view kept with a document under a name, as a drawing needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptView {
    pub name: String,
    /// What points to the right and up in it, in the model; `None`: the
    /// file has no usable camera for it.
    pub axes: Option<[DVec3; 2]>,
}

/// A source document as it is now.
#[derive(Clone, Debug)]
pub struct Resolved {
    /// What a view's link to it says (name, kind, path as last known).
    pub link: Link,
    /// Its solids, in its own space (a product's components placed).
    pub solids: Arc<Vec<Solid>>,
    /// The box around them.
    pub bounds: Option<(DVec3, DVec3)>,
    /// `drawing::fingerprint` of `drawing::source_text` of the document.
    pub fingerprint: String,
    /// The serial and generation it was taken at (taken again when they
    /// change).
    pub key: (u64, u64),
    /// The cosmetic threads of the source (Thread/Tap), in its space.
    pub threads: Arc<Vec<kangal_kernel::hlr::ThreadCylinder>>,
    /// A product's bill of material: its first-level components, one row
    /// per part or product they are instances of. Empty for a part.
    pub bom: Arc<Vec<crate::drawing_annot::BomRow>>,
    /// The row of `bom` each of `solids` belongs to.
    pub solid_rows: Arc<Vec<Option<usize>>>,
    /// The rows of all levels, those of a sub-product after its own.
    pub levels: Arc<Vec<crate::drawing_annot::BomRow>>,
    /// The 3D dimensions Generate Dimensions takes: a part's own (sketch
    /// constraints, feature values), or a product's and those of its parts.
    pub design: Arc<Vec<crate::drawing_generate::DesignDim>>,
    /// Its holes, those of every part instance in a product
    /// (`drawing_hole`).
    pub holes: Arc<Vec<crate::drawing_hole::HoleSource>>,
    /// What texts can link to (`drawing_annot::link_values`): design
    /// dimensions, parameters and properties, written as shown.
    pub links: Arc<std::collections::BTreeMap<String, String>>,
    /// The welds of a product, for the symbols that stand for them.
    pub welds: Arc<Vec<crate::drawing_weld::WeldSign>>,
    /// A product's recapitulation: every part at every level, one row per
    /// part document with its total quantity. Empty for a part.
    pub recap: Arc<Vec<crate::drawing_annot::BomRow>>,
    /// The views kept with it under a name: a Front View can look as one.
    pub views: Arc<Vec<KeptView>>,
    /// The notes of a part in space (`drawing_part_notes`).
    pub notes: Arc<Vec<crate::drawing_part_notes::PartNote>>,
    /// The flat pattern of its sheet metal bodies; `None`: it has none.
    pub flat: Option<Arc<FlatSource>>,
    /// The named views of a product that keep the places of its components.
    pub scenes: Arc<Vec<KeptScene>>,
    /// The ribs of its parts, for sections that leave them whole.
    pub ribs: Arc<Vec<RibPlate>>,
}

impl Resolved {
    /// The rows of a bill of material that shows all levels, or the first.
    pub fn rows(&self, levels: bool) -> &Arc<Vec<crate::drawing_annot::BomRow>> {
        match levels {
            true => &self.levels,
            false => &self.bom,
        }
    }

    /// What a balloon on solid `solid` says, and the key of its part.
    pub fn balloon(&self, solid: usize) -> Option<(String, String)> {
        let row = self.solid_rows.get(solid).copied().flatten()?;
        let label = crate::drawing_bom::labels(&self.bom).swap_remove(row);
        Some((label, self.bom[row].key.clone()))
    }

    /// A source made of `solids` with fingerprint `fingerprint` (a session
    /// with no workspace, tests).
    pub fn new(link: Link, solids: Vec<Solid>, fingerprint: String) -> Resolved {
        let bounds = bounds_of(&solids);
        Resolved {
            link,
            solids: Arc::new(solids),
            bounds,
            fingerprint,
            key: (0, 0),
            threads: Arc::new(Vec::new()),
            bom: Arc::new(Vec::new()),
            solid_rows: Arc::new(Vec::new()),
            levels: Arc::default(),
            design: Arc::new(Vec::new()),
            holes: Arc::default(),
            links: Arc::new(Default::default()),
            welds: Arc::default(),
            recap: Arc::new(Vec::new()),
            views: Arc::new(Vec::new()),
            notes: Arc::default(),
            flat: None,
            scenes: Arc::default(),
            ribs: Arc::default(),
        }
    }

    /// The source as a view shows it: laid flat when it is `unfolded`. The
    /// flat pattern has no threads, no parts and no dimensions of its own.
    pub fn shown(&self, unfolded: bool) -> Cow<'_, Resolved> {
        if !unfolded {
            return Cow::Borrowed(self);
        }
        let solids = self.flat.as_ref().map(|f| f.solids.clone());
        let solids = solids.unwrap_or_default();
        Cow::Owned(Resolved {
            bounds: bounds_of(&solids),
            solids,
            threads: Arc::default(),
            bom: Arc::default(),
            solid_rows: Arc::default(),
            levels: Arc::default(),
            design: Arc::default(),
            holes: Arc::default(),
            recap: Arc::default(),
            notes: Arc::default(),
            scenes: Arc::default(),
            ribs: Arc::default(),
            ..self.clone()
        })
    }
}

/// The box around `solids`, by their faces and edges.
pub fn bounds_of(solids: &[Solid]) -> Option<(DVec3, DVec3)> {
    let boxes = solids.iter().filter_map(kangal_kernel::extents::extents);
    boxes
        .map(|e| e.corners())
        .reduce(|(a, b), (lo, hi)| (a.min(lo), b.max(hi)))
}

/// A thing of a sheet being dragged.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetDrag {
    pub item: ItemId,
    /// How far, sheet mm, leg by leg: a new one begins where a dimension
    /// turned to measure another way, which decides what a move does to it.
    pub legs: Vec<DVec2>,
    /// The way the dimension measured when the last leg began.
    pub heading: Option<DVec2>,
}

/// A plane or planar face picked in a 3D window for a Front View.
#[derive(Clone, Debug)]
pub struct Picked {
    /// The document it was picked in.
    pub link: Link,
    /// Its plane, the normal towards the eye.
    pub plane: Plane,
    /// What the Reference box shows: `Part1\xy plane`.
    pub name: String,
}

/// The 3D documents a drawing session can show.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// Every open part and product, by permanent id.
    pub resolved: BTreeMap<String, Resolved>,
    /// The open part and product documents in the order they were opened
    /// (the Source list of the view dialogs).
    pub open: Vec<String>,
    /// The part or product made active last: what a new view shows.
    pub last: Option<String>,
    /// Sources of views that are not open and were not found: where they
    /// were looked for.
    pub missing: BTreeMap<String, String>,
    /// The units of the drawing the texts of `resolved` are written in.
    pub units: Option<kangal_base::unit_system::UnitSystem>,
    /// A plane handed over from a 3D window, taken by the Front View box.
    pub picked: Option<Picked>,
    /// The drag under way on the sheet: its first step made the undo step
    /// (`Session::drawing_move_view`).
    pub drag: Option<SheetDrag>,
    /// A DXF file just read for Insert DXF (its name and strokes), until
    /// the command takes it.
    pub dxf: Option<(String, kangal_exchange::export::dxf_import::DxfDrawing)>,
    /// A table file just read, its place and its rows, until the command
    /// takes them.
    pub table: Option<(String, Vec<Vec<String>>)>,
    /// The files tables follow, as last read; `None`: not readable.
    pub table_files: BTreeMap<String, Option<Vec<Vec<String>>>>,
}

impl Sources {
    /// The solids of document `id`, if it is open.
    pub fn solids(&self, id: &str) -> Option<Vec<&Solid>> {
        self.resolved
            .get(id)
            .map(|r| r.solids.iter().collect::<Vec<_>>())
    }

    pub fn get(&self, id: &str) -> Option<&Resolved> {
        self.resolved.get(id)
    }

    /// Adds (or replaces) an open source.
    pub fn insert(&mut self, r: Resolved) {
        let id = r.link.id.clone();
        if !self.open.contains(&id) {
            self.open.push(id.clone());
        }
        self.missing.remove(&id);
        self.resolved.insert(id, r);
    }
}
