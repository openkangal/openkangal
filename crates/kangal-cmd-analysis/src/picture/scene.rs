// SPDX-License-Identifier: AGPL-3.0-or-later
//! A picture ready to be shown: coloured triangles that know where they
//! move to, so that a frame of a movement only moves points and works out
//! no value again.

use super::colours::Scale;
use super::surface::Surface;
use crate::analysis_fields::{Skin, Step};
use crate::command::{Legend, Overlay, Shaded};
use glam::DVec3;
use kangal_kernel::geom::Mesh;
use std::sync::Arc;

/// A place that moves with the part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Moving {
    pub(crate) at: DVec3,
    pub(crate) by: DVec3,
}

impl Moving {
    /// Where it is with the displacement `times` amplified.
    pub(crate) fn to(&self, times: f64) -> DVec3 {
        self.at + self.by * times
    }
}

/// A place with a text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    pub(crate) place: Moving,
    pub(crate) text: String,
}

/// A triangle in colours.
#[derive(Clone, Copy, Debug)]
struct Tile {
    corners: [Moving; 3],
    colours: [[u8; 3]; 3],
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Scene {
    tiles: Vec<Tile>,
    /// What is drawn in the plain colour of a body: there are no colours.
    bare: Vec<[Moving; 3]>,
    /// Lines on the part.
    lines: Vec<[Moving; 2]>,
    /// Lines that stay where the part was designed.
    pub(crate) outline: Vec<[DVec3; 2]>,
    pub(crate) marks: Vec<Mark>,
    pub(crate) legend: Option<Legend>,
    pub(crate) scale: Scale,
    /// Text keys of why something asked for is not shown.
    pub(crate) notes: Vec<&'static str>,
}

fn corner(s: &Surface, n: u32) -> Moving {
    Moving {
        at: s.at[n as usize],
        by: s.moves[n as usize],
    }
}

impl Scene {
    /// Adds `surface` in the colours of `scale`.
    pub(super) fn paint(&mut self, surface: &Surface, scale: &Scale) {
        let parts = surface.divided(&scale.borders());
        self.tiles.reserve(parts.triangles.len());
        for t in &parts.triangles {
            let values = t.map(|n| parts.values[n as usize]);
            let middle = values.iter().sum::<f64>() / 3.0;
            self.tiles.push(Tile {
                corners: t.map(|n| corner(&parts, n)),
                colours: values.map(|v| scale.colour(v, middle)),
            });
        }
    }

    /// Adds `surface` in one colour.
    pub(super) fn fill(&mut self, surface: &Surface, colour: [u8; 3]) {
        let tile = |t: &[u32; 3]| Tile {
            corners: t.map(|n| corner(surface, n)),
            colours: [colour; 3],
        };
        self.tiles.extend(surface.triangles.iter().map(tile));
    }

    /// Adds `surface` as a body without colours.
    pub(super) fn cover(&mut self, surface: &Surface) {
        let all = surface.triangles.iter();
        self.bare.extend(all.map(|t| t.map(|n| corner(surface, n))));
    }

    /// Adds triangles that stay the same size when the part moves: `by` is
    /// the displacement of the place they are at.
    pub(super) fn add_solid(&mut self, triangles: &[[DVec3; 3]], by: DVec3, colour: [u8; 3]) {
        let tile = |t: &[DVec3; 3]| Tile {
            corners: t.map(|at| Moving { at, by }),
            colours: [colour; 3],
        };
        self.tiles.extend(triangles.iter().map(tile));
    }

    pub(super) fn add_lines(&mut self, lines: &[[(DVec3, DVec3); 2]]) {
        let moving = |(at, by): (DVec3, DVec3)| Moving { at, by };
        self.lines.extend(lines.iter().map(|l| l.map(moving)));
    }

    /// Adds the edges of the elements on the skin.
    pub(super) fn add_edges(&mut self, skin: &Skin, step: &Step) {
        let place = |n: u32| Moving {
            at: skin.nodes[n as usize],
            by: (step.displacement.get(n as usize).copied()).unwrap_or(DVec3::ZERO),
        };
        self.lines.extend(skin.edges().iter().map(|e| e.map(place)));
    }

    /// Adds `other`, moved by `shift`.
    pub(super) fn join(&mut self, other: Scene, shift: DVec3) {
        let move_all = |m: &mut [Moving]| m.iter_mut().for_each(|m| m.at += shift);
        for mut t in other.tiles {
            move_all(&mut t.corners);
            self.tiles.push(t);
        }
        for mut t in other.bare {
            move_all(&mut t);
            self.bare.push(t);
        }
        for mut l in other.lines {
            move_all(&mut l);
            self.lines.push(l);
        }
        for mut m in other.marks {
            m.place.at += shift;
            self.marks.push(m);
        }
        let outline = other.outline.iter().map(|l| l.map(|p| p + shift));
        self.outline.extend(outline);
        self.notes.extend(other.notes);
        self.notes.dedup();
    }

    /// Does it have colours?
    pub(crate) fn is_coloured(&self) -> bool {
        !self.tiles.is_empty()
    }

    /// Its triangles with a colour at each corner, `times` amplified.
    pub(crate) fn shaded(&self, times: f64) -> Vec<Shaded> {
        let of = |t: &Tile| (t.corners.map(|c| c.to(times)), t.colours);
        self.tiles.iter().map(of).collect()
    }

    /// All its triangles in colours, those without one like a body.
    pub(crate) fn faces(&self, times: f64) -> Vec<Shaded> {
        let bare = |t: &[Moving; 3]| (t.map(|c| c.to(times)), [super::PLAIN; 3]);
        let mut out = self.shaded(times);
        out.extend(self.bare.iter().map(bare));
        out
    }

    /// Its lines, those on the part `times` amplified.
    pub(crate) fn all_lines(&self, times: f64) -> impl Iterator<Item = [DVec3; 2]> + '_ {
        let moved = (self.lines.iter()).map(move |l| l.map(|p| p.to(times)));
        moved.chain(self.outline.iter().copied())
    }

    /// The part as the view shows it in place of its body.
    pub(crate) fn mesh(&self, times: f64) -> Mesh {
        let mut mesh = Mesh::default();
        let tiles = self.tiles.iter().map(|t| &t.corners);
        for t in tiles.chain(&self.bare) {
            let [a, b, c] = t.map(|p| p.to(times));
            mesh.push_tri(a, b, c, 0);
        }
        for line in self.all_lines(times) {
            mesh.edges.push(line);
            mesh.edge_of.push(0);
        }
        mesh
    }

    /// Colours, labels and scale over the part.
    pub(crate) fn overlay(&self, times: f64) -> Overlay {
        let place = |m: &Mark| m.place.to(times);
        Overlay {
            points: self.marks.iter().map(place).collect(),
            labels: (self.marks.iter())
                .map(|m| (place(m), m.text.clone()))
                .collect(),
            shaded: Arc::new(self.shaded(times)),
            legend: self.legend.clone(),
            ..Overlay::default()
        }
    }
}
