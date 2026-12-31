// SPDX-License-Identifier: AGPL-3.0-or-later
//! The holes drilled in a product, taken out of the parts as its view is made
//! (docs/design/product-cuts.md). A cut belongs to the product it was made in:
//! every instance of that product shows it, the documents of the parts do not.

use crate::build::Shape;
use crate::doc::Document;
use crate::graphics::FaceLook;
use crate::naming::FaceName;
use crate::product::{ComponentId, Product};
use crate::product_cuts::{drilled, CutId, Drilled, PartHere, Todo};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::transform::Transform;
use std::collections::HashMap;

/// A part that has moved farther than this since it was drilled is told, mm.
const MOVED: f64 = 1e-3;

/// A product a walk goes through.
struct Level<'a> {
    product: &'a Product,
    at: Transform,
    /// How many documents are above its components.
    depth: usize,
}

/// What the cuts of the products a walk goes through do.
#[derive(Default)]
pub(super) struct Cutters<'a> {
    levels: Vec<Level<'a>>,
    /// The instances of documents from the root down.
    docs: Vec<ComponentId>,
    /// Made for the view before, then for this one.
    known: Vec<Drilled>,
    before: usize,
    /// The parts without the cuts of the product at the root.
    pub(super) here: Vec<PartHere>,
    pub(super) notes: Vec<(CutId, String, &'static str)>,
    /// Where the solids of the parts the root cuts are among those shown.
    pub(super) cut: HashMap<Vec<ComponentId>, Vec<usize>>,
    /// The mass the root's cuts take away, kg, as far as it is known.
    pub(super) lighter: f64,
}

/// A part the walk has come to.
pub(super) struct Part<'a> {
    pub(super) part: u64,
    pub(super) name: String,
    pub(super) doc: &'a Document,
    pub(super) at: Transform,
    pub(super) hidden: bool,
    pub(super) weighs: bool,
}

impl<'a> Cutters<'a> {
    pub(super) fn after(known: &[Drilled]) -> Cutters<'a> {
        Cutters {
            known: known.to_vec(),
            before: known.len(),
            ..Cutters::default()
        }
    }

    /// The shapes made for this view, for the next one.
    pub(super) fn made(&mut self) -> Vec<Drilled> {
        self.known.split_off(self.before)
    }

    pub(super) fn into_document(&mut self, c: ComponentId) {
        self.docs.push(c);
    }

    pub(super) fn out_of_document(&mut self) {
        self.docs.pop();
    }

    pub(super) fn into_product(&mut self, product: &'a Product, at: Transform) {
        self.levels.push(Level {
            product,
            at,
            depth: self.docs.len(),
        });
    }

    pub(super) fn out_of_product(&mut self) {
        self.levels.pop();
    }

    /// What products `levels` do to the part here.
    fn todo(&self, levels: std::ops::Range<usize>, at: &Transform) -> Vec<Todo<'a>> {
        let mut out = Vec::new();
        for level in self.levels.get(levels).unwrap_or_default() {
            let path = &self.docs[level.depth..];
            for cut in &level.product.cuts {
                for target in cut.targets.iter().filter(|t| t.path == path) {
                    out.push(Todo {
                        cut,
                        target,
                        at: at.then(&level.at.inverse()),
                    });
                }
            }
        }
        out
    }

    fn drill(&mut self, shape: &Shape, todo: &[Todo]) -> Drilled {
        let made = drilled(shape, todo, &self.known);
        self.known.push(made.clone());
        made
    }

    /// The solids `shapes` of a part as the product shows them; `first`: how
    /// many are shown before them.
    pub(super) fn part(&mut self, part: &Part, shapes: Vec<Shape>, first: usize) -> Vec<Shape> {
        let solid = |s: &Shape| s.solid.kind() == Some(BodyKind::Solid);
        let count = self.levels.len();
        let inner = self.todo(1..count.max(1), &part.at);
        let mut own: Vec<Shape> = Vec::with_capacity(shapes.len());
        for shape in shapes {
            own.push(match inner.is_empty() || !solid(&shape) {
                true => shape,
                false => self.drill(&shape, &inner).shape,
            });
        }
        self.here.push(PartHere {
            part: part.part,
            path: self.docs.clone(),
            name: part.name.clone(),
            document: part.doc.meta.id.clone(),
            at: part.at,
            hidden: part.hidden,
            shapes: own.clone(),
        });
        let todo = self.todo(0..1.min(count), &part.at);
        if todo.is_empty() {
            return own;
        }
        // A cut misses the part when it misses all its solids.
        let mut met: Vec<CutId> = Vec::new();
        for shape in own.iter_mut().filter(|s| solid(s)) {
            let made = self.drill(shape, &todo);
            for t in &todo {
                let id = t.cut.id;
                if let Some((_, why)) = made.failed.iter().find(|f| f.0 == id) {
                    self.notes.push((id, part.name.clone(), why));
                    met.push(id);
                } else if !made.missed.contains(&id) {
                    met.push(id);
                }
            }
            if part.weighs && !Shape::ptr_eq(&made.shape, shape) {
                let volume = |s: &Shape| {
                    crate::measure::solid_mass_properties(&s.solid).map_or(0.0, |m| m.volume)
                };
                let (density, known) = crate::material::density_of(part.doc, shape.feature);
                if known {
                    self.lighter += density * (volume(shape) - volume(&made.shape));
                }
            }
            *shape = made.shape;
        }
        for t in &todo {
            if !met.contains(&t.cut.id) {
                self.notes
                    .push((t.cut.id, part.name.clone(), "asm_cut_missed"));
            } else if has_moved(t) {
                self.notes
                    .push((t.cut.id, part.name.clone(), "asm_cut_moved"));
            }
        }
        let shown = (first..first + own.len()).collect();
        self.cut.insert(self.docs.clone(), shown);
        own
    }
}

/// Is the part elsewhere than when it was drilled?
fn has_moved(t: &Todo) -> bool {
    let Some(was) = t.target.at.transform() else {
        return true;
    };
    let turned = (was.rot - t.at.rot).to_cols_array();
    was.translation.distance(t.at.translation) > MOVED || turned.iter().any(|v| v.abs() > 1e-6)
}

/// The looks of the faces of `shape`, which was `base` before it was drilled;
/// the walls of the holes have the material only.
pub(super) fn looks_after(base: &Shape, shape: &Shape, looks: Vec<FaceLook>) -> Vec<FaceLook> {
    if Shape::ptr_eq(base, shape) || looks.is_empty() {
        return looks;
    }
    let bare = FaceLook {
        color: None,
        opacity: 100,
        material: looks[0].material,
    };
    let of = |name: &FaceName| {
        let whole = name.whole();
        let exact = base.faces.iter().position(|f| f == name);
        let alike = || base.faces.iter().position(|f| f.whole() == whole);
        let look = exact.or_else(alike).and_then(|f| looks.get(f));
        look.copied().unwrap_or(bare)
    };
    shape.faces.iter().map(of).collect()
}
