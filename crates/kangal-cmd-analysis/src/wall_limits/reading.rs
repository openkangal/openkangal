// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress of every study that goes into the sums, split along a line and
//! turned into the axes of the wall: x through it, y and z in it.

use crate::analysis::{Analysis, ItemId, Shown, SystemAxes, WallLine, WallLoad};
use crate::analysis_bodies::material_of_body;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_source::Sources;
use crate::analysis_state::material;
use crate::picture::inside::BodyReader;
use crate::picture::{warmed, Frame, Solved};
use crate::reading::body_at;
use glam::{DMat3, DVec3};
use kangal_post::Widening;
use kangal_walls::{LoadCase, Stress};

/// Places along a line whose temperatures are averaged.
const WARM: usize = 21;
/// Below this thickness over radius a cut around the axis widens too little to
/// count: it would move the mean by less than 1 %.
const WIDENS: f64 = 0.1;
/// A line further off the plane through the axis than this sine has no
/// direction around the wall.
const LEANS: f64 = 0.1;
/// Shear at a free side above this part of the mean stress: the line is not
/// square, or the elements are too large.
const SHEARED: f64 = 0.05;
/// Outside over inside radius from which a wall is thick.
const THICK: f64 = 1.5;
/// This part of the diagonal a point may be off the mesh.
const REACH: f64 = 0.01;

/// The stresses of all studies at one line, in the axes of the wall.
#[derive(Clone, Debug)]
pub(crate) struct Read {
    pub(crate) thickness: f64,
    pub(crate) material: String,
    pub(crate) loads: Vec<LoadCase>,
    /// The stress itself at both ends, for each of the loads.
    pub(crate) total: Vec<[Stress; 2]>,
    /// What makes the split doubtful: text keys.
    pub(crate) doubts: Vec<&'static str>,
}

struct One {
    id: ItemId,
    name: String,
    solved: Solved,
    readers: Vec<BodyReader>,
    /// The materials of its bodies.
    materials: Vec<String>,
    /// Where it has no temperatures of its own, °C.
    celsius: f64,
}

/// As it was read, in the axes of the part.
#[derive(Clone)]
struct Raw {
    line: [[f64; 3]; 2],
    system: Option<SystemAxes>,
    study: ItemId,
    split: Result<Split, &'static str>,
}

#[derive(Clone)]
struct Split {
    mean: Stress,
    bending: [Stress; 2],
    total: [Stress; 2],
    /// Mean and bending of a cut that widens; its last direction counts.
    widened: Option<(Stress, [Stress; 2])>,
    celsius: f64,
    material: String,
}

/// The studies that go into the sums, with what was read of them.
#[derive(Default)]
pub(crate) struct Studies {
    all: Vec<One>,
    loads: Vec<WallLoad>,
    /// Splits are slow: each is made once.
    known: Vec<Raw>,
}

impl Studies {
    /// Reads the solutions of `loads` as they are now; a text key when one has
    /// none that is up to date.
    pub(crate) fn of(
        a: &Analysis,
        sources: &Sources,
        loads: &[WallLoad],
    ) -> Result<Studies, &'static str> {
        let one = |l: &WallLoad| {
            let study = a.study(l.study).ok_or("err_ana_no_result")?;
            if !study.kind.adds_up() {
                return Err("err_wall_adds_up");
            }
            let solved = Solved::of(a, study, sources).ok_or("err_wall_solve")?;
            let readers = solved.readers(Shown::VonMises).ok_or("ana_split_mesh")?;
            let source = sources.source.as_ref().ok_or("err_wall_solve")?;
            let name = |body: Option<ItemId>| {
                let own = match body {
                    Some(id) => material_of_body(a, study, source, a.body(id)?),
                    None => material(a, study, source),
                };
                own.map(|m| m.name.clone())
            };
            let materials = solved
                .parts
                .iter()
                .map(|p| name(p.body).unwrap_or_default());
            let materials = materials.collect();
            Ok(One {
                id: study.id,
                name: study.name.clone(),
                materials,
                celsius: a.temperature.unwrap_or(20.0) + warmed(a, study),
                solved,
                readers,
            })
        };
        Ok(Studies {
            all: loads.iter().map(one).collect::<Result<_, _>>()?,
            loads: loads.to_vec(),
            known: Vec::new(),
        })
    }

    /// The names and kinds of the loads are others now; the studies are the same.
    pub(crate) fn rename(&mut self, loads: &[WallLoad]) {
        self.loads = loads.to_vec();
    }

    /// Are these the studies that were read?
    pub(crate) fn is_of(&self, loads: &[WallLoad]) -> bool {
        let same = |(own, l): (&One, &WallLoad)| own.id == l.study;
        self.all.len() == loads.len() && self.all.iter().zip(loads).all(same)
    }

    /// The first of them, whose axis systems and solids all share.
    pub(crate) fn solved(&self) -> Option<&Solved> {
        self.all.first().map(|o| &o.solved)
    }

    pub(super) fn read(
        &mut self,
        line: &WallLine,
        system: Option<SystemAxes>,
    ) -> Result<Read, &'static str> {
        let [from, to] = line.ends.map(DVec3::from);
        let first = self.all.first().ok_or("err_wall_no_study")?;
        let around = Around::of(&first.solved, system, [from, to]);
        let mut splits = Vec::new();
        for one in &self.all {
            let same = |r: &&Raw| r.study == one.id && r.line == line.ends && r.system == system;
            let known = self.known.iter().find(same).map(|r| r.split.clone());
            let split = known.unwrap_or_else(|| {
                let split = one.split([from, to], around.as_ref());
                self.known.push(Raw {
                    line: line.ends,
                    system,
                    study: one.id,
                    split: split.clone(),
                });
                split
            });
            splits.push(split?);
        }
        let axes = wall_axes((to - from).normalize(), around.as_ref(), &splits);
        let mut doubts = Vec::new();
        if around.is_none() && system.is_some_and(|s| s.about.is_some()) {
            doubts.push("wall_doubt_axis");
        }
        if around.as_ref().is_some_and(|a| a.is_thick) {
            doubts.push("wall_doubt_thick");
        }
        if splits.iter().any(|s| s.widened.is_some()) {
            doubts.push("wall_note_widens");
        }
        let mut read = Read {
            thickness: from.distance(to),
            material: splits[0].material.clone(),
            loads: Vec::new(),
            total: Vec::new(),
            doubts,
        };
        if splits.iter().any(|s| s.material != read.material) {
            read.doubts.push("wall_doubt_material");
        }
        for ((split, one), l) in splits.iter().zip(&self.all).zip(&self.loads) {
            let turn = |s: &Stress| turned(s, &axes);
            let (mut mean, mut bending) = (turn(&split.mean), split.bending.each_ref().map(turn));
            if let Some((wide, bent)) = &split.widened {
                // Only what is square to that cut.
                mean[2] = turn(wide)[2];
                for (own, bent) in bending.iter_mut().zip(bent) {
                    own[2] = turn(bent)[2];
                }
            }
            let total = split.total.each_ref().map(turn);
            let size = total.iter().chain([&mean]).map(kangal_post::von_mises);
            let size = size.fold(0.0, kangal_field::larger);
            let sheared = total.iter().any(|s| s[4].hypot(s[5]) > SHEARED * size);
            if sheared && !read.doubts.contains(&"wall_doubt_square") {
                read.doubts.push("wall_doubt_square");
            }
            read.total.push(total);
            read.loads.push(LoadCase {
                group: match l.group.trim() {
                    "" => one.name.clone(),
                    group => group.to_owned(),
                },
                secondary: l.secondary,
                mean,
                bending,
                celsius: split.celsius,
            });
        }
        Ok(read)
    }
}

impl One {
    fn split(
        &self,
        [from, to]: [DVec3; 2],
        around: Option<&Around>,
    ) -> Result<Split, &'static str> {
        let step = self.solved.fields.steps.first().ok_or("err_wall_solve")?;
        let (lo, hi) = self.solved.fields.skin.bounds();
        let reach = REACH * lo.distance(hi);
        let middle = 0.5 * (from + to);
        let (body, _) = body_at(&self.readers, middle, reach).ok_or("ana_split_leaves")?;
        let nodes = body.nodes[0]..body.nodes[1];
        let stress = step.stress.get(nodes.clone()).ok_or("err_wall_solve")?;
        let parts = body.reader.split(stress, from, to, reach);
        let parts = parts.map_err(|_| "ana_split_leaves")?;
        let six = |v: &Vec<f64>| -> Stress { std::array::from_fn(|i| v[i]) };
        let start = six(&parts.bending);
        let widened = around.and_then(|a| a.widening).map(|by| {
            let wide = body.reader.split_widening(stress, [from, to], reach, by);
            wide.map(|w| (w.membrane, w.bending))
        });
        let widened = widened.transpose().map_err(|_| "ana_split_leaves")?;
        let warm = step.temperature.get(nodes).filter(|t| !t.is_empty());
        let celsius = warm.map(|kelvin| {
            let at = |i: usize| {
                let p = from.lerp(to, (i as f64 + 0.5) / WARM as f64);
                let mix = body.reader.at(p, reach)?;
                Some(
                    mix.iter()
                        .map(|(n, w)| kelvin[*n as usize] * w)
                        .sum::<f64>(),
                )
            };
            let all: Vec<f64> = (0..WARM).filter_map(at).collect();
            all.iter().sum::<f64>() / all.len().max(1) as f64 - ZERO_CELSIUS
        });
        let of = |p: &crate::picture::Part| p.nodes == body.nodes;
        let own = self.solved.parts.iter().position(of);
        let name = own.and_then(|i| self.materials.get(i));
        Ok(Split {
            mean: six(&parts.membrane),
            bending: [start, start.map(|v| -v)],
            total: parts.total.each_ref().map(six),
            widened,
            celsius: celsius.unwrap_or(self.celsius),
            material: name.cloned().unwrap_or_default(),
        })
    }
}

/// How a line lies in a wall of revolution.
struct Around {
    /// The direction around the axis.
    tangent: DVec3,
    /// When the wall is thick enough for that to count.
    widening: Option<Widening>,
    is_thick: bool,
}

impl Around {
    /// `None` for other walls, and for a line that does not lie in a plane
    /// through the axis.
    fn of(solved: &Solved, system: Option<SystemAxes>, line: [DVec3; 2]) -> Option<Around> {
        system.filter(|s| s.about.is_some())?;
        let [from, to] = line;
        let middle = 0.5 * (from + to);
        let frame = solved.frame(None, system);
        let (radial, tangent) = (frame.at(middle).x_axis, frame.at(middle).y_axis);
        let way = (to - from).try_normalize()?;
        let Frame::Around { point, .. } = frame else {
            return None;
        };
        let radius = (middle - point).dot(radial);
        if radius <= 0.0 || way.dot(tangent).abs() > LEANS {
            return None;
        }
        let (thick, cosine) = (from.distance(to), way.dot(radial));
        let half = 0.5 * thick * cosine.abs();
        let widens = thick / radius >= WIDENS && half < radius;
        Some(Around {
            tangent,
            widening: widens.then_some(Widening { radius, cosine }),
            is_thick: half < radius && radius + half > THICK * (radius - half),
        })
    }
}

/// x along the line; y around the axis, or where the wall is pulled or pressed
/// the most.
fn wall_axes(x: DVec3, around: Option<&Around>, splits: &[Split]) -> DMat3 {
    let of = |y: DVec3| {
        let y = y
            .reject_from_normalized(x)
            .normalize_or(x.any_orthonormal_vector());
        DMat3::from_cols(x, y, x.cross(y))
    };
    if let Some(a) = around {
        return of(a.tangent);
    }
    let first = of(x.any_orthonormal_vector());
    // Of all loads together, at the side where the wall bears more.
    let at = |end: usize| {
        let mut sum = [0.0; 6];
        for s in splits {
            let both = s.mean.iter().zip(&s.bending[end]);
            let both = both.map(|(a, b)| a + b);
            sum.iter_mut().zip(both).for_each(|(sum, v)| *sum += v);
        }
        let [_, yy, zz, yz, ..] = turned(&sum, &first);
        [yy, zz, yz]
    };
    let size = |[yy, zz, yz]: &[f64; 3]| yy.hypot(*zz).hypot(std::f64::consts::SQRT_2 * yz);
    let (start, end) = (at(0), at(1));
    let [yy, zz, yz] = if size(&end) > size(&start) {
        end
    } else {
        start
    };
    // The angle of the larger of the two principal directions in the wall.
    let mut angle = 0.5 * (2.0 * yz).atan2(yy - zz);
    if yy + zz < 0.0 {
        angle += std::f64::consts::FRAC_PI_2;
    }
    of(angle.cos() * first.y_axis + angle.sin() * first.z_axis)
}

/// The components of `s` along the columns of `axes`.
fn turned(s: &Stress, axes: &DMat3) -> Stress {
    let [xx, yy, zz, yz, xz, xy] = *s;
    let tensor = DMat3::from_cols(
        DVec3::new(xx, xy, xz),
        DVec3::new(xy, yy, yz),
        DVec3::new(xz, yz, zz),
    );
    let m = axes.transpose() * tensor * *axes;
    let (x, y, z) = (m.x_axis, m.y_axis, m.z_axis);
    [x.x, y.y, z.z, y.z, x.z, x.y]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(mean: Stress) -> Split {
        Split {
            mean,
            bending: [[0.0; 6]; 2],
            total: [mean; 2],
            widened: None,
            celsius: 20.0,
            material: String::new(),
        }
    }

    /// A wall in the x z plane, pulled by 90 along x and z turned by 30
    /// degrees and by 10 square to that.
    #[test]
    fn the_wall_is_looked_at_along_its_largest_stress() {
        let (sin, cos) = (0.5, 0.75f64.sqrt());
        let own = DMat3::from_cols(
            DVec3::new(cos, 0.0, sin),
            DVec3::new(-sin, 0.0, cos),
            DVec3::NEG_Y,
        );
        // Back into the axes of the part.
        let mean = turned(&[90.0, 10.0, -5.0, 0.0, 0.0, 0.0], &own.transpose());
        let axes = wall_axes(DVec3::Y, None, &[split(mean)]);
        let s = turned(&mean, &axes);
        for (a, b) in s.iter().zip([-5.0, 90.0, 10.0, 0.0, 0.0, 0.0]) {
            assert!((a - b).abs() < 1e-9, "{s:?}");
        }
        // Pressed: the larger one is the most negative.
        let pressed = mean.map(|v| -v);
        let axes = wall_axes(DVec3::Y, None, &[split(pressed)]);
        assert!((turned(&pressed, &axes)[1] + 90.0).abs() < 1e-9);
        // Bent alone: the mean says nothing.
        let mut bent = split([0.0; 6]);
        bent.bending = [mean, pressed];
        let axes = wall_axes(DVec3::Y, None, &[bent]);
        assert!((turned(&mean, &axes)[1] - 90.0).abs() < 1e-9);
    }
}
