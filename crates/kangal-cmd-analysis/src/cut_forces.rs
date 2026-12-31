// SPDX-License-Identifier: AGPL-3.0-or-later
//! Force and moment through cuts of a solved part (docs/design/
//! analysis-cut-forces.md), as charts and as a table, held against what the
//! restraints carry where that is known.

mod held;

pub(crate) use held::Held;

use crate::analysis::{Cuts, ItemId, PathValues, Shown};
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::picture::inside::BodyReader;
use crate::picture::{Solved, Words};
use crate::reading::{corners, spread, Place};
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;
use glam::{DMat3, DVec3};
use kangal_analysis::CutStress;

/// N·mm in one N·m.
const MM: f64 = 1000.0;

/// The stress misses the force by more than this part of the largest one: the
/// mesh is too coarse for it.
const COARSE: f64 = 0.05;

/// The names of the parts of force and moment: along the path and square to
/// it, or along the axes of the part.
const OWN: [&str; 6] = [
    "ana_cut_pull",
    "ana_cut_shear_1",
    "ana_cut_shear_2",
    "ana_cut_torque",
    "ana_cut_bending_1",
    "ana_cut_bending_2",
];
const PART: [&str; 6] = [
    "ana_cut_force_x",
    "ana_cut_force_y",
    "ana_cut_force_z",
    "ana_cut_moment_x",
    "ana_cut_moment_y",
    "ana_cut_moment_z",
];

/// What passes through one cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Through {
    /// mm².
    pub(crate) area: f64,
    /// Its middle, mm.
    pub(crate) middle: DVec3,
    /// N and N·m along the axes told: what the part in front of the cut does
    /// to what is behind it.
    pub(crate) force: DVec3,
    pub(crate) moment: DVec3,
    /// How far that is from what the restraints on one side carry, N and
    /// N·m; `None` where it is not known.
    off: Option<[f64; 2]>,
    /// How far the stress summed over the cut is from it, N and N·m; `None`
    /// where the sum of the stress is all that is known.
    stress_off: Option<[f64; 2]>,
}

/// A cut of a path.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CutAlong {
    /// Along the path from its start, mm.
    pub(crate) along: f64,
    pub(crate) at: DVec3,
    /// The directions told, as columns.
    axes: DMat3,
    /// `None` where the plane meets nothing that counts.
    pub(crate) through: Option<Through>,
}

/// The cuts along a path.
#[derive(Clone, Debug)]
pub(crate) struct CutForces {
    part_axes: bool,
    pub(crate) cuts: Vec<CutAlong>,
}

/// What the bodies that count carry through one plane.
struct Carried {
    area: f64,
    middle: DVec3,
    /// N, and N·mm about the middle.
    sum: [DVec3; 2],
    /// The same by the stress, when `sum` is that of the nodes.
    by_stress: Option<[DVec3; 2]>,
}

/// The stresses of the bodies that count, ready to be cut.
struct Bodies<'a> {
    all: Vec<CutStress<'a>>,
}

impl<'a> Bodies<'a> {
    fn of(
        solved: &Solved,
        readers: &'a [BodyReader],
        step: usize,
        counted: &[ItemId],
    ) -> Result<Bodies<'a>, &'static str> {
        let step = solved.fields.steps.get(step).ok_or("ana_cut_no_stress")?;
        let mut all = Vec::new();
        let parts = solved.parts.iter().zip(readers);
        for (part, own) in parts.filter(|(p, _)| p.is_among(counted)) {
            let stress = step.stress.get(own.nodes[0]..own.nodes[1]);
            let stress = stress.ok_or("ana_cut_no_stress")?;
            let cuts = own.reader.cuts(stress).map_err(|_| "ana_cut_no_stress")?;
            all.push(match &part.inside {
                Some(inside) => inside
                    .balanced(part, step, cuts)
                    .map_err(|_| "ana_cut_no_stress")?,
                None => cuts,
            });
        }
        if all.is_empty() {
            return Err("ana_cut_no_body");
        }
        Ok(Bodies { all })
    }

    fn cut(&self, at: DVec3, normal: DVec3, one_piece: bool) -> Option<Carried> {
        let cut = |b: &CutStress| b.at(at, normal).unwrap_or_default();
        let mut pieces: Vec<_> = self.all.iter().flat_map(cut).collect();
        // Where one body ends and the next begins the plane touches both: what
        // passes is told by the one behind alone.
        if pieces.iter().any(|p| !p.in_front) {
            pieces.retain(|p| !p.in_front);
        }
        if one_piece {
            let nearest = pieces.into_iter().min_by(|a, b| a.away.total_cmp(&b.away));
            pieces = nearest.into_iter().collect();
        }
        let area: f64 = pieces.iter().map(|p| p.area).sum();
        if area <= 0.0 {
            return None;
        }
        let middle = pieces.iter().map(|p| p.area * p.middle).sum::<DVec3>() / area;
        let mut sum = [DVec3::ZERO; 2];
        let mut by_stress = Some(sum);
        let add = |to: &mut [DVec3; 2], at: DVec3, [force, moment]: [DVec3; 2]| {
            to[0] += force;
            to[1] += moment + (at - middle).cross(force);
        };
        for p in &pieces {
            add(&mut sum, p.middle, [p.force, p.moment]);
            by_stress = by_stress.zip(p.by_stress).map(|(mut to, own)| {
                add(&mut to, p.middle, own);
                to
            });
        }
        Some(Carried {
            area,
            middle,
            sum,
            by_stress,
        })
    }
}

/// The first direction square to `normal`: for a path along X that is Y, for
/// Y it is Z and for Z it is X.
fn first_square(normal: DVec3) -> DVec3 {
    let along = normal.abs();
    let most = (0..3).max_by(|a, b| along[*a].total_cmp(&along[*b]));
    let next = DVec3::AXES[(most.unwrap_or(0) + 1) % 3];
    (next - normal * next.dot(normal)).normalize_or(normal.any_orthonormal_vector())
}

/// The normal and the two directions square to it, taken over from the cut
/// before so that they do not jump on a bent path.
fn axes(normal: DVec3, before: Option<DVec3>) -> DMat3 {
    let kept = before.map(|b| b - normal * b.dot(normal));
    let kept = kept.filter(|k| k.length() > 0.1).map(DVec3::normalize);
    let first = kept.unwrap_or_else(|| first_square(normal));
    DMat3::from_cols(normal, first, normal.cross(first))
}

/// Has step `step` a stress that adds up over a cut?
pub(crate) fn has_stress(solved: &Solved, step: usize) -> bool {
    let step = solved.fields.steps.get(step);
    step.is_some_and(|s| !s.stress.is_empty())
}

/// Cuts at `places`, each with its normal.
fn through(
    solved: &Solved,
    step: usize,
    places: &[(f64, DVec3, DVec3)],
    how: &Cuts,
    held: Option<&Held>,
) -> Result<CutForces, &'static str> {
    if !has_stress(solved, step) {
        return Err("ana_cut_no_stress");
    }
    let readers = solved.readers(Shown::VonMises).ok_or("ana_cut_mesh")?;
    let bodies = Bodies::of(solved, &readers, step, &how.bodies)?;
    // The restraints carry the whole part.
    let held = held.filter(|_| how.bodies.is_empty() && !how.piece);
    let mut before = None;
    let cut = |&(along, at, normal): &(f64, DVec3, DVec3)| {
        let own = axes(normal, before);
        before = Some(own.y_axis);
        let axes = if how.part_axes { DMat3::IDENTITY } else { own };
        let found = bodies.cut(at, normal, how.piece);
        let through = found.map(|carried| {
            let Carried { area, middle, .. } = carried;
            let [force, moment] = carried.sum;
            // About the middle: a point far off would add nothing but arms.
            let stress_off = carried
                .by_stress
                .map(|[f, m]| [(force - f).length(), (moment - m).length() / MM]);
            let about = how.about.map_or(middle, DVec3::from);
            let moment = moment + (middle - about).cross(force);
            let known = held.and_then(|h| h.at(at, normal));
            let off = known.map(|[f, m]| {
                let m = m - about.cross(f);
                [(force - f).length(), (moment - m).length() / MM]
            });
            Through {
                area,
                middle,
                force: axes.transpose() * force,
                moment: axes.transpose() * moment / MM,
                off,
                stress_off,
            }
        });
        CutAlong {
            along,
            at,
            axes,
            through,
        }
    };
    let cuts: Vec<CutAlong> = places.iter().map(cut).collect();
    if cuts.iter().all(|c| c.through.is_none()) {
        return Err("ana_cut_nothing");
    }
    Ok(CutForces {
        part_axes: how.part_axes,
        cuts,
    })
}

/// The cuts along the path `kept`; else the text key of what stands in the
/// way.
pub(crate) fn along(
    solved: &Solved,
    kept: &PathValues,
    held: Option<&Held>,
) -> Result<CutForces, &'static str> {
    let how = kept.cuts.as_ref().ok_or("ana_cut_nothing")?;
    let corners = corners(solved, &kept.course).ok_or("ana_path_lost")?;
    let all = spread(&corners, kept.count as usize);
    let way = |k: usize| (corners[k] - corners[k - 1]).try_normalize();
    // A piece without a length has the direction of one beside it.
    let normal = |p: &Place| {
        let mut pieces = (p.piece..corners.len()).chain((1..p.piece).rev());
        pieces.find_map(way)
    };
    let places: Option<Vec<_>> = all
        .iter()
        .map(|p| Some((p.along, p.at, normal(p)?)))
        .collect();
    through(
        solved,
        kept.step,
        &places.ok_or("ana_path_short")?,
        how,
        held,
    )
}

/// The one cut of a picture through `point`, of the bodies shown in it.
pub(crate) fn of_picture(
    solved: &Solved,
    step: usize,
    [point, normal]: [DVec3; 2],
    bodies: &[ItemId],
    held: Option<&Held>,
) -> Option<CutForces> {
    let how = Cuts {
        bodies: bodies.to_vec(),
        ..Cuts::default()
    };
    through(solved, step, &[(0.0, point, normal)], &how, held).ok()
}

/// Parts of `v` so small beside its size that they are noise are 0.
fn clean(v: DVec3) -> [f64; 3] {
    crate::result_tables::clean(v.to_array())
}

impl CutForces {
    fn names(&self) -> &'static [&'static str; 6] {
        if self.part_axes {
            &PART
        } else {
            &OWN
        }
    }

    /// The forces, or the moments, along the path.
    pub(crate) fn chart(&self, words: &Words, moments: bool) -> Chart {
        let f = words.format;
        let (first, what, name) = match moments {
            false => (0, Q::Force, "ana_cut_force"),
            true => (3, Q::Moment, "ana_cut_moment"),
        };
        let line = |i: usize| Series {
            name: tr(words.lang, self.names()[first + i]).to_owned(),
            points: (self.cuts.iter())
                .map(|c| {
                    let v = c.through.map(|t| if moments { t.moment } else { t.force });
                    // Nothing cut: a gap.
                    let v = v.map_or(f64::NAN, |v| f.to_display(what, v[i]));
                    [f.to_display(Q::Length, c.along), v]
                })
                .collect(),
        };
        let axis = |title| Axis {
            title,
            logarithmic: false,
        };
        Chart {
            x: axis(head(tr(words.lang, "ana_col_distance"), f, Q::Length)),
            y: axis(head(tr(words.lang, name), f, what)),
            series: (0..3).map(line).collect(),
        }
    }

    pub(crate) fn table(&self, words: &Words) -> Table {
        let (lang, f) = (words.lang, words.format);
        let compared = self.off().is_some();
        let mut heads = vec![head(tr(lang, "ana_col_distance"), f, Q::Length)];
        for (i, name) in self.names().iter().enumerate() {
            let what = if i < 3 { Q::Force } else { Q::Moment };
            heads.push(head(tr(lang, name), f, what));
        }
        if compared {
            heads.push(head(tr(lang, "ana_cut_off_force"), f, Q::Force));
            heads.push(head(tr(lang, "ana_cut_off_moment"), f, Q::Moment));
        }
        heads.push(head(tr(lang, "ana_cut_area"), f, Q::Area));
        heads.extend(["X", "Y", "Z"].map(|axis| head(axis, f, Q::Length)));
        let number = |what, v: Option<f64>| v.map_or(Cell::text("-"), |v| Cell::of(f, what, v));
        let row = |c: &CutAlong| {
            let t = c.through.as_ref();
            let mut row = vec![Cell::of(f, Q::Length, c.along)];
            let force = t.map(|t| clean(t.force));
            let moment = t.map(|t| clean(t.moment));
            row.extend((0..3).map(|i| number(Q::Force, force.map(|v| v[i]))));
            row.extend((0..3).map(|i| number(Q::Moment, moment.map(|v| v[i]))));
            if compared {
                let off = t.and_then(|t| t.off);
                row.push(number(Q::Force, off.map(|o| o[0])));
                row.push(number(Q::Moment, off.map(|o| o[1])));
            }
            row.push(number(Q::Area, t.map(|t| t.area)));
            let middle = t.map(|t| t.middle);
            row.extend((0..3).map(|i| number(Q::Length, middle.map(|m| m[i]))));
            row
        };
        Table {
            heads,
            rows: self.cuts.iter().map(row).collect(),
        }
    }

    /// The largest distance of force (N) and moment (N·m) from what the
    /// restraints carry, each with its part of the largest one cut.
    pub(crate) fn off(&self) -> Option<[(f64, f64); 2]> {
        let known = self.cuts.iter().filter_map(|c| c.through);
        let known: Vec<_> = known.filter_map(|t| Some((t, t.off?))).collect();
        if known.is_empty() {
            return None;
        }
        let most = |of: &dyn Fn(&(Through, [f64; 2])) -> f64| {
            known.iter().map(of).fold(0.0, kangal_field::larger)
        };
        let part = |off: f64, whole: f64| (off, if whole > 0.0 { off / whole } else { 0.0 });
        Some([
            part(most(&|k| k.1[0]), most(&|k| k.0.force.length())),
            part(most(&|k| k.1[1]), most(&|k| k.0.moment.length())),
        ])
    }

    /// The same in words.
    pub(crate) fn off_said(&self, words: &Words) -> Option<String> {
        let f = words.format;
        let [force, moment] = self.off()?;
        let said = |what, (off, part): (f64, f64)| {
            format!("{} ({:.1} %)", f.result(what, off), 100.0 * part)
        };
        let text = tr(words.lang, "ana_cut_off_said");
        let text = text.replacen("{}", &said(Q::Force, force), 1);
        Some(text.replacen("{}", &said(Q::Moment, moment), 1))
    }

    /// What the numbers are when they do not balance, or how far the stress
    /// is from them where that is much.
    pub(crate) fn stress_said(&self, words: &Words) -> Option<String> {
        let known: Vec<Through> = self.cuts.iter().filter_map(|c| c.through).collect();
        let off: Option<Vec<[f64; 2]>> = known.iter().map(|t| t.stress_off).collect();
        let Some(off) = off else {
            return Some(tr(words.lang, "ana_cut_by_stress").to_owned());
        };
        // A section that is only bent pulls on one half and pushes on the other.
        let size = |t: &Through| {
            let half = t.moment.length() * MM / t.area.sqrt();
            t.force.length().max(half)
        };
        let largest = known.iter().map(size).fold(0.0, kangal_field::larger);
        let most = off.iter().map(|o| o[0]).fold(0.0, kangal_field::larger);
        if !(most > COARSE * largest) || largest <= 0.0 {
            return None;
        }
        let said = words.format.result(Q::Force, most);
        Some(tr(words.lang, "ana_cut_stress_off").replacen("{}", &said, 1))
    }

    /// The directions 1 and 2 of the first cut, in words; `None` along the
    /// axes of the part.
    pub(crate) fn directions_said(&self, words: &Words) -> Option<String> {
        if self.part_axes {
            return None;
        }
        let axes = self.cuts.first()?.axes;
        let said = |v: DVec3| {
            let v = v
                .to_array()
                .map(|x| words.format.result_number(Q::Real, x + 0.0));
            v.join(", ")
        };
        let text = tr(words.lang, "ana_cut_directions_said");
        let text = text.replacen("{}", &said(axes.y_axis), 1);
        Some(text.replacen("{}", &said(axes.z_axis), 1))
    }
}

#[cfg(test)]
#[path = "cut_forces_tests.rs"]
mod tests;
