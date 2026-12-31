// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a seam runs now, and what it takes. The line is that of the studies
//! (lines.rs); the metal is the section times the way of its middle.

use super::lines::{welds, Line, SideOf};
use super::{Bead, Seam, Size};
use crate::analysis::WeldForm;
use crate::asm_constraint::ElementRef;
use crate::asm_datum::ElementName;
use crate::asm_flexible::Paths;
use crate::build::Shape;
use crate::component_state::Weights;
use crate::naming::SubRef;
use crate::product::{part_of, Product};
use glam::DVec3;
use kangal_analysis::structure::WeldShape;
use kangal_standard::weld::{fillet, raised, row, throat_over, Prepared, Row};
use std::f64::consts::PI;

/// Two points this near are one, mm.
const MEETS: f64 = 0.01;
/// A part of the throat lost over a gap that is told.
const LOST: f64 = 0.1;
/// More is no bend of one edge but a corner of the way, rad.
const CORNER: f64 = 0.5;

/// One line of a seam.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub path: Vec<DVec3>,
    pub closed: bool,
    /// Of the whole line, mm.
    pub length: f64,
    /// Its pieces, when it is broken.
    pub row: Option<Row>,
    /// Of metal, mm.
    pub welded: f64,
    /// Of its metal, mm3.
    pub volume: f64,
    /// Its face, a piece for each step of the path, to be shown: the two ends
    /// of the start, then those of the end.
    pub face: Vec<[DVec3; 4]>,
}

/// A seam as the product stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub number: u32,
    pub name: String,
    pub runs: Vec<Run>,
    /// Of the corner of a fillet, rad.
    pub angle: f64,
    /// Of the plates of a butt weld, of the thinner one at a fillet, mm; 0:
    /// not to be measured.
    pub thickness: f64,
    /// The section, mm2.
    pub area: f64,
    /// The height that carries, mm: of a gap between the plates too.
    pub throat: f64,
    /// The widest gap along the chosen edges.
    pub gap: f64,
    pub length: f64,
    /// Of the metal, mm3 and kg.
    pub volume: f64,
    pub mass: f64,
    /// It lies between parts that count in the mass, and in no mass typed for
    /// both of them.
    pub weighs: bool,
    /// An i18n key: why there is no seam, or what is wrong with it.
    pub problem: Option<&'static str>,
}

impl Now {
    /// Is there a seam at all?
    pub fn runs_somewhere(&self) -> bool {
        !self.runs.is_empty()
    }

    /// What a study takes for it. `None`: no such seam, or one in pieces, which
    /// a study would take for a whole one.
    pub fn form(&self, seam: &Seam) -> Option<WeldForm> {
        if !self.runs_somewhere() || seam.pieces.is_some() || seam.start + seam.end > 0.0 {
            return None;
        }
        Some(match seam.bead {
            Bead::Fillet { .. } => WeldForm::Fillet {
                throat: self.throat,
            },
            Bead::Butt { depth, .. } => WeldForm::Butt { throat: depth },
        })
    }
}

/// The solid and the place in it that `r` stands for.
fn found<'a>(shapes: &'a [Shape], paths: &Paths, r: &ElementRef) -> Option<(&'a Shape, SubRef)> {
    let part = paths.part(r)?;
    let ElementName::Topology(name) = &r.name else {
        return None;
    };
    let own = shapes.iter().filter(|s| part_of(s.feature) == part);
    own.filter_map(|s| Some((s, s.resolve(name).ok()?))).next()
}

/// The faces of one side, all on one solid.
fn side<'a>(shapes: &'a [Shape], paths: &Paths, of: &[ElementRef]) -> Option<SideOf<'a>> {
    let mut on: Option<&Shape> = None;
    let mut faces = Vec::new();
    for r in of {
        let (shape, sub) = found(shapes, paths, r)?;
        let SubRef::Face(face) = sub else { return None };
        if on.is_some_and(|s| !Shape::ptr_eq(s, shape)) {
            return None;
        }
        on = Some(shape);
        faces.push(face);
    }
    let shape = on?;
    Some(SideOf {
        solid: &shape.solid,
        mesh: &shape.mesh,
        faces,
    })
}

/// Every seam of `p` on the solids `shapes` of its view.
pub fn now(p: &Product, shapes: &[Shape], paths: &Paths) -> Vec<Now> {
    p.welds.iter().map(|w| of(w, shapes, paths)).collect()
}

/// Does the metal of `w` count among parts that weigh as `weights` says? Not on
/// a part that weighs nothing, nor where a mass typed for both parts has it.
pub fn weighs(w: &Seam, paths: &Paths, weights: &Weights) -> bool {
    let parts = w.elements().filter_map(|r| paths.part(r));
    let parts: Vec<u64> = parts.collect();
    let typed = (weights.typed.iter()).any(|(of, _)| parts.iter().all(|p| of.contains(p)));
    !typed && !parts.iter().any(|p| weights.none.contains(p))
}

/// `w`, stored or not yet, on the solids `shapes`.
pub fn of(w: &Seam, shapes: &[Shape], paths: &Paths) -> Now {
    let known = Now {
        number: w.number,
        name: w.name.clone(),
        weighs: true,
        ..Now::default()
    };
    one(w, shapes, paths, known.clone()).unwrap_or_else(|why| Now {
        problem: Some(why),
        ..known
    })
}

fn one(w: &Seam, shapes: &[Shape], paths: &Paths, out: Now) -> Result<Now, &'static str> {
    const LOST_PICK: &str = "weld_pick_lost";
    let of = |i: usize| side(shapes, paths, &w.sides[i]).ok_or(LOST_PICK);
    let sides = [of(0)?, of(1)?];
    let mut given = Vec::new();
    for r in &w.edges {
        let (shape, sub) = found(shapes, paths, r).ok_or(LOST_PICK)?;
        let SubRef::Edge(edge) = sub else {
            return Err(LOST_PICK);
        };
        let at = (sides.iter()).position(|s| std::ptr::eq(s.solid, &shape.solid));
        given.push((at.ok_or(LOST_PICK)?, edge));
    }
    lay(w, &sides, &given, out)
}

/// Lays `w` between `sides`, along the edges `given`, or along those found.
pub(super) fn lay(
    w: &Seam,
    sides: &[SideOf; 2],
    given: &[(usize, usize)],
    mut out: Now,
) -> Result<Now, &'static str> {
    let form = match w.bead {
        // The corner is looked for under the foot of the weld.
        Bead::Fillet { size, .. } => WeldForm::Fillet {
            throat: match size {
                Size::Throat(a) => a,
                Size::Leg(z) => z / std::f64::consts::SQRT_2,
                Size::Legs(a, b) => a.max(b) / std::f64::consts::SQRT_2,
            },
        },
        // As thick as the plate: that is measured by it.
        Bead::Butt { .. } => WeldForm::Butt { throat: None },
    };
    let lines = welds(form, sides, given).map_err(|_| "weld_no_line")?;
    out.gap = gap(sides, given);
    for line in &lines {
        section(w, sides, line, &mut out)?;
    }
    for line in &lines {
        let run = laid(w, sides, line, &mut out)?;
        out.length += run.welded;
        out.runs.push(run);
    }
    out.mass = out.volume * w.density * 1e-9;
    Ok(out)
}

/// The widest gap between the chosen edges and the other side.
fn gap(sides: &[SideOf; 2], given: &[(usize, usize)]) -> f64 {
    let mut most: f64 = 0.0;
    for &(own, edge) in given {
        let other = &sides[1 - own];
        for p in sides[own].points(edge) {
            let Some((off, face)) = other.nearest(&other.faces, p) else {
                continue;
            };
            // The triangles of a round face stand off it.
            let surface = &other.solid.faces[face].surface;
            let true_off = surface.eval(surface.project(p)).distance(p);
            most = most.max(if off < 0.5 { off.min(true_off) } else { off });
        }
    }
    if most < MEETS {
        0.0
    } else {
        most
    }
}

/// The normals of both sides at `p`.
fn normals(sides: &[SideOf; 2], line: &Line, p: DVec3) -> [DVec3; 2] {
    [0, 1].map(|i| sides[i].normal_at(&line.ends[i], p))
}

/// Takes the section of the seam from `line`; of several the smallest throat.
fn section(w: &Seam, sides: &[SideOf; 2], line: &Line, out: &mut Now) -> Result<(), &'static str> {
    let first = out.throat == 0.0;
    match (&w.bead, &line.shape) {
        (Bead::Fillet { size, .. }, WeldShape::Fillet { path, .. }) => {
            let p = path[0].lerp(path[1], 0.5);
            let [a, b] = normals(sides, line, p);
            let angle = PI - a.angle_between(b);
            let z = size.legs(angle);
            let whole = fillet(z, angle).throat;
            if let Some(t) = thinner(sides, line, p, [a, b]) {
                out.thickness = match first {
                    true => t,
                    false => out.thickness.min(t),
                };
            }
            let throat = match out.gap > 0.0 {
                true => throat_over(z, angle, out.gap),
                false => whole,
            };
            if throat <= 0.0 {
                return Err("weld_in_air");
            }
            if throat < (1.0 - LOST) * whole {
                out.problem = Some("weld_gap");
            }
            if first || throat < out.throat {
                (out.throat, out.angle) = (throat, angle);
            }
        }
        (Bead::Butt { depth, gap, .. }, WeldShape::Butt { path, throat, .. }) => {
            let thick = *throat;
            if depth.is_some_and(|d| d > thick + MEETS) {
                return Err("weld_deeper");
            }
            let apart = between(sides, line, path[0]);
            if (apart - gap).abs() > 1.0 {
                out.problem = Some("weld_other_gap");
            }
            (out.thickness, out.throat) = (thick, depth.unwrap_or(thick));
        }
        _ => return Err("weld_no_line"),
    }
    Ok(())
}

/// The thickness of the thinner of two plates in a corner at `p`: each is
/// measured a little beside the edge, over the other one.
fn thinner(sides: &[SideOf; 2], line: &Line, p: DVec3, normals: [DVec3; 2]) -> Option<f64> {
    let of = |i: usize| {
        let on = p + 0.5 * normals[1 - i].reject_from(normals[i]).normalize_or_zero();
        let face = sides[i].nearest(&line.ends[i], on)?.1;
        sides[i].thickness(face, on)
    };
    Some(of(0)?.min(of(1)?))
}

/// The clear way between the two plates at `p`.
fn between(sides: &[SideOf; 2], line: &Line, p: DVec3) -> f64 {
    let other = &sides[1];
    other.nearest(&line.ends[1], p).map_or(0.0, |n| n.0)
}

/// One line with its pieces; its metal goes into `out`.
fn laid(w: &Seam, sides: &[SideOf; 2], line: &Line, out: &mut Now) -> Result<Run, &'static str> {
    let path = line.shape.places().to_vec();
    let closed = path.len() > 2 && path[0].distance(path[path.len() - 1]) < MEETS;
    // The area, and how far the middle of the section is from the line.
    let (area, legs) = match w.bead {
        Bead::Fillet { size, raised: h } => {
            let p = path[0].lerp(path[1], 0.5);
            let [a, b] = normals(sides, line, p);
            let angle = PI - a.angle_between(b);
            let z = size.legs(angle);
            let f = fillet(z, angle);
            (f.area + raised(f.face, h), z)
        }
        Bead::Butt { .. } => {
            let groove = w.bead.groove().ok_or("weld_no_line")?;
            // One that does not go through is a groove as deep as it holds: what
            // is left below is no land of it.
            let area = match w.bead {
                Bead::Butt {
                    depth: Some(depth), ..
                } => Prepared {
                    land: 0.0,
                    ..groove
                }
                .area(depth),
                _ => groove.area(out.thickness),
            };
            let area = area.ok_or("weld_no_groove")?;
            (area, [0.0; 2])
        }
    };
    out.area = out.area.max(area);
    let way = |i: usize, p: DVec3| match &line.shape {
        WeldShape::Butt { out: up, .. } => [up[i]; 2],
        _ => normals(sides, line, p),
    };
    let (mut length, mut middle) = (0.0, 0.0);
    let mut face = Vec::new();
    for (i, s) in path.windows(2).enumerate() {
        let ends = [s[0].lerp(s[1], 1e-6), s[1].lerp(s[0], 1e-6)];
        let at = [way(i, ends[0]), way(i + 1, ends[1])];
        // Along each plate away from the corner.
        let toes = at.map(|[a, b]| {
            let along = |n: DVec3, other: DVec3| other.reject_from(n).normalize_or_zero();
            match w.bead {
                Bead::Fillet { .. } => [legs[0] * along(a, b), legs[1] * along(b, a)],
                Bead::Butt { .. } => [0.5, -0.5].map(|half| half * out.thickness * a),
            }
        });
        // Of a butt weld the middle of its height.
        let off = toes.map(|[a, b]| (a + b) / 3.0);
        face.push([
            s[0] + toes[0][0],
            s[0] + toes[0][1],
            s[1] + toes[1][0],
            s[1] + toes[1][1],
        ]);
        let turn = |k: usize| at[0][k].angle_between(at[1][k]);
        let turn = turn(0).max(turn(1));
        // The points stand on an arc: its chords are short of it.
        let arc = match turn.is_finite() && turn > 1e-9 && turn < CORNER {
            true => 0.5 * turn / (0.5 * turn).sin(),
            false => 1.0,
        };
        length += arc * s[0].distance(s[1]);
        middle += arc * (s[1] + off[1] - s[0] - off[0]).length();
    }
    let room = length - if closed { 0.0 } else { w.start + w.end };
    if room <= MEETS {
        return Err("weld_no_room");
    }
    let (row, welded) = match w.pieces {
        Some(p) => {
            let row = row(room, p.length, p.gap, closed).ok_or("weld_no_piece")?;
            (Some(row), row.count as f64 * p.length)
        }
        None => (None, room),
    };
    let volume = area * middle * welded / length;
    out.volume += volume;
    Ok(Run {
        path,
        closed,
        length,
        row,
        welded,
        volume,
        face,
    })
}
