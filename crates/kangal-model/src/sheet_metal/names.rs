// SPDX-License-Identifier: AGPL-3.0-or-later
//! Who made the walls, bends, openings and corners of a sheet, and so what
//! the faces of its folded and of its flat solid are called (see
//! [`crate::sheet_metal`]).

use super::cutout::CutNames;
use crate::body::{number_pieces, Body};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use kangal_kernel::brep::Solid;
use kangal_kernel::sheet::{self as ks, SheetPart};
use std::collections::HashMap;

/// The number a mirrored face has as a copy.
const IMAGE: u32 = 2;

/// Who made a wall, and how the faces along its edges are named.
#[derive(Clone, Debug)]
pub(super) enum Origin {
    /// A Wall: its caps by the smallest element of its outer loop, each
    /// side by the sketch element of its edge: `elements[src]`.
    Sketch {
        feature: FeatureId,
        cap: ElementId,
        elements: Vec<ElementId>,
    },
    /// The wall a Wall On Edge made on its edge number `base / 10`.
    OnEdge { feature: FeatureId, base: u32 },
    /// The image of a wall that the mirror `by` made. The first `edges` of
    /// [`Names::edges`] are those of the wall it is the image of.
    Image {
        of: Box<Origin>,
        by: FeatureId,
        edges: usize,
    },
}

impl Origin {
    pub(super) fn feature(&self) -> FeatureId {
        match self {
            Origin::Sketch { feature, .. } | Origin::OnEdge { feature, .. } => *feature,
            Origin::Image { by, .. } => *by,
        }
    }

    pub(super) fn cap(&self, role: Role) -> FaceName {
        match self {
            Origin::Sketch { feature, cap, .. } => FaceName::new(*feature, role, *cap, 0),
            Origin::OnEdge { feature, base } => {
                FaceName::new(*feature, role, ElementId(base + 1), 0)
            }
            Origin::Image { of, by, .. } => of.cap(role).copied(*by, IMAGE),
        }
    }

    /// The side face of the edge whose loop `src` is `src` (not a corner
    /// relief's nor a later step's: [`Names::side`]).
    fn side(&self, src: usize) -> FaceName {
        match self {
            Origin::Sketch {
                feature, elements, ..
            } => {
                let element = elements.get(src).or(elements.first()).copied();
                FaceName::new(*feature, Role::Side, element.unwrap_or(ElementId(0)), 0)
            }
            // The wall's rectangle runs from the bend's start (src 0)
            // round to the bend's edge (3).
            Origin::OnEdge { feature, base } => {
                FaceName::new(*feature, Role::Side, ElementId(base + src as u32 + 1), 0)
            }
            Origin::Image { of, by, .. } => of.side(src).copied(*by, IMAGE),
        }
    }
}

/// Who made a bend: the feature, the base of its element numbers (`10n` for
/// its feature's `n`-th edge), and the mirror whose image it is.
#[derive(Clone, Copy, Debug)]
pub(super) struct BendBy {
    pub feature: FeatureId,
    pub base: u32,
    pub image: Option<FeatureId>,
}

impl BendBy {
    pub(super) fn new(feature: FeatureId, base: u32) -> BendBy {
        BendBy {
            feature,
            base,
            image: None,
        }
    }
}

/// The makers of everything in a sheet's records.
#[derive(Clone, Debug, Default)]
pub(super) struct Names {
    pub walls: Vec<Origin>,
    pub bends: Vec<BendBy>,
    /// The face each edge of a cut's profile makes, by the cut's `tag`.
    pub cuts: Vec<CutNames>,
    /// The faces of the edges that later steps put into the outlines of
    /// walls (`ks::corner_of`).
    pub edges: Vec<FaceName>,
    /// The base of the names of each stamp's faces, by its `tag`.
    pub stamps: Vec<FaceName>,
    /// The same of each mark.
    pub marks: Vec<FaceName>,
    /// Faces that were there before the sheet was read from a solid: the name
    /// the records give them, and the one they had.
    pub kept: HashMap<FaceName, FaceName>,
    /// The other names a kept face answered to ([`Body::merged`]).
    pub also: Vec<(FaceName, FaceName)>,
}

impl Names {
    /// What a face is called that the records call `name`.
    pub(super) fn called(&self, name: FaceName) -> FaceName {
        self.kept.get(&name.whole()).copied().unwrap_or(name)
    }

    /// `solid` with its faces, named by the records, called what they are.
    pub(super) fn body(&self, solid: Solid, mut faces: Vec<FaceName>) -> Body {
        for f in &mut faces {
            *f = self.called(*f);
        }
        number_pieces(&solid, &mut faces);
        let mut merged = Vec::new();
        for (face, other) in &self.also {
            let own = |f: &(usize, &FaceName)| f.1.whole() == *face;
            merged.extend(
                faces
                    .iter()
                    .enumerate()
                    .filter(own)
                    .map(|(k, _)| (k, *other)),
            );
        }
        Body {
            merged,
            ..Body::new(solid, faces)
        }
    }

    /// Face `number` of bend `k` (1 inner, 2 outer, 3 and 4 the ends, 5 and
    /// on the corner relief notches it cut).
    pub(super) fn bend(&self, k: usize, number: u32) -> Option<FaceName> {
        let by = *self.bends.get(k)?;
        let name = FaceName::new(by.feature, Role::Bend, ElementId(by.base + number), 0);
        Some(match by.image {
            Some(mirror) => name.copied(mirror, IMAGE),
            None => name,
        })
    }

    /// The side face along edge `edge` of loop `ring` of wall `w`: by the
    /// edge's `src`, a corner relief's notch named after the bend that cut it.
    pub(super) fn side(
        &self,
        part: &SheetPart,
        w: usize,
        ring: usize,
        edge: usize,
    ) -> Option<FaceName> {
        let wall = part.walls.get(w)?;
        let l = if ring == 0 {
            &wall.region.outer
        } else {
            wall.region.holes.get(ring - 1)?
        };
        let src = l.src.get(edge).or(l.src.first()).copied().unwrap_or(0);
        self.of_src(w, ring, src)
    }

    /// The side face of the edge of wall `w` with the `src`.
    pub(super) fn of_src(&self, w: usize, ring: usize, src: usize) -> Option<FaceName> {
        let wall = self.walls.get(w)?;
        if let Some(k) = ks::corner_of(src) {
            let name = *self.edges.get(k)?;
            return Some(match wall {
                Origin::Image { by, edges, .. } if k < *edges => name.copied(*by, IMAGE),
                _ => name,
            });
        }
        if ring == 0 {
            if let Some((bend, end, piece)) = ks::relief_of(src) {
                return self.bend(bend, 5 + 2 * end as u32 + piece as u32 % 2);
            }
        }
        Some(wall.side(src))
    }

    /// The sheet's makers with the image in the mirror `by` added.
    pub(super) fn mirrored(&self, by: FeatureId, made: &ks::Mirrored) -> Names {
        let mut out = self.clone();
        let edges = self.edges.len();
        for w in &made.walls {
            if let Some(of) = self.walls.get(*w) {
                let of = Box::new(of.clone());
                out.walls.push(Origin::Image { of, by, edges });
            }
        }
        for b in &made.bends {
            if let Some(of) = self.bends.get(*b) {
                let image = Some(by);
                out.bends.push(BendBy { image, ..*of });
            }
        }
        let image = |names: &CutNames| names.iter().map(|n| n.copied(by, IMAGE)).collect();
        out.cuts.extend(self.cuts.iter().map(image));
        let one = |n: &FaceName| n.copied(by, IMAGE);
        out.stamps.extend(self.stamps.iter().map(one));
        out.marks.extend(self.marks.iter().map(one));
        for (w, src) in &made.edges {
            // Rings of holes have no reliefs, so the ring does not matter.
            let name = self.of_src(*w, 0, *src);
            let name = name.unwrap_or(FaceName::new(by, Role::Side, ElementId(0), 0));
            out.edges.push(name.copied(by, IMAGE));
        }
        out
    }
}
