// SPDX-License-Identifier: AGPL-3.0-or-later
//! The section of a bar: its outline, and how far it reaches to a side.

use super::{OnLine, Profile, Section};
use crate::body::Failure;
use crate::build::SKETCH_TOL;
use crate::doc::Document;
use crate::sketch::ElementId;
use crate::standard_part::{failure, library};
use glam::DVec2;
use kangal_kernel::geom::Plane;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::prism::prism;
use kangal_kernel::profile::{self, Curve2, Loop, LoopKind, Region, Seg};
use std::f64::consts::TAU;

/// The section of a bar in its own plane, x along the width and y along the height.
#[derive(Clone, Debug)]
pub struct Cut {
    pub region: Region,
    /// Behind each curve of the region: what the side it sweeps is named after.
    pub(super) names: Vec<ElementId>,
    /// How the profile is ordered.
    pub name: String,
    /// The material the library makes it of.
    pub material: Option<&'static str>,
    /// It was changed over and is not the same then: another profile to the saw.
    pub(super) handed: bool,
    /// Its area, mm².
    pub area: f64,
    /// The point that lies on the line.
    pub(super) origin: DVec2,
    pub(super) low: DVec2,
    pub(super) high: DVec2,
}

impl Cut {
    pub(super) fn of(doc: &Document, s: &Section) -> Result<Cut, Failure> {
        let (mut region, names, name, material) = match &s.profile {
            Profile::Library(choice) => {
                let region = library::catalogue::section(choice).map_err(failure)?;
                let data = library::data(&choice.clone().long(1000.0)).map_err(failure)?;
                let count = 1 + most_source(&region);
                let family = library::catalogue::family(&choice.family);
                let kind = family.map_or("", |f| f.about().name);
                let names = (0..count as u32).map(ElementId).collect();
                let name = format!("{kind} {}", choice.size);
                (region, names, name, Some(data.material.name))
            }
            Profile::Drawn(sketch) => {
                let (region, names) = drawn(doc, *sketch)?;
                let name = doc.feature(*sketch).map(|f| f.name.clone());
                (region, names, name.unwrap_or_default(), None)
            }
        };
        if s.mirrored {
            region = mirrored(&region)?;
        }
        let (solid, _) = prism(&Plane::XY, std::slice::from_ref(&region), 0.0, 1.0);
        let whole = solid_properties(&solid).ok_or("err_frame_section")?;
        let reach = |d: DVec2| support(&region.outer, d);
        let high = DVec2::new(reach(DVec2::X), reach(DVec2::Y));
        let low = -DVec2::new(reach(-DVec2::X), reach(-DVec2::Y));
        let middle = 0.5 * (low + high);
        let point = match s.at {
            OnLine::Mass => whole.centroid.truncate(),
            OnLine::Middle => middle,
            OnLine::Top => DVec2::new(middle.x, high.y),
            OnLine::Bottom => DVec2::new(middle.x, low.y),
            OnLine::Left => DVec2::new(low.x, middle.y),
            OnLine::Right => DVec2::new(high.x, middle.y),
            OnLine::TopLeft => DVec2::new(low.x, high.y),
            OnLine::TopRight => high,
            OnLine::BottomLeft => low,
            OnLine::BottomRight => DVec2::new(high.x, low.y),
        };
        let mut out = Cut {
            region,
            names,
            name,
            material,
            handed: false,
            area: whole.volume,
            origin: point - DVec2::from(s.offset),
            low,
            high,
        };
        out.handed = s.mirrored && !out.same_after(|d| DVec2::new(-d.x, d.y));
        Ok(out)
    }

    /// How far it reaches along the unit `d`, from the line.
    pub(super) fn reach(&self, d: DVec2) -> f64 {
        support(&self.region.outer, d) - self.origin.dot(d)
    }

    /// Between which places across `d` its outline is flat where it reaches
    /// furthest along `d`; none where it is round or a corner there.
    pub(super) fn flat(&self, d: DVec2) -> Option<[f64; 2]> {
        let most = support(&self.region.outer, d);
        let side = d.perp();
        let LoopKind::Chain = self.region.outer.kind else {
            return None;
        };
        let own = &self.region.outer;
        let n = own.points.len();
        let near = |p: DVec2| most - p.dot(d) < 1e-6;
        let mut out: Option<[f64; 2]> = None;
        for i in (0..n).filter(|i| matches!(own.segs[*i], Seg::Line)) {
            let [a, b] = [own.points[i], own.points[(i + 1) % n]];
            if !(near(a) && near(b)) {
                continue;
            }
            let [a, b] = [a, b].map(|p| (p - self.origin).dot(side));
            let before = out.unwrap_or([f64::INFINITY, f64::NEG_INFINITY]);
            out = Some([before[0].min(a).min(b), before[1].max(a).max(b)]);
        }
        out.filter(|[a, b]| b - a > 1e-6)
    }

    /// The largest distance of a point of it from the line.
    pub(super) fn radius(&self) -> f64 {
        let corners = [self.low, self.high];
        let all = corners
            .iter()
            .flat_map(|a| corners.iter().map(move |b| DVec2::new(a.x, b.y)));
        all.map(|p| p.distance(self.origin)).fold(0.0, f64::max)
    }

    /// Is it a circle about the line?
    pub fn is_round(&self) -> bool {
        matches!(self.region.outer.kind, LoopKind::Circle { center, .. } if center.distance(self.origin) < 1e-9)
    }

    /// Does it look the same after `change` about the middle of its box? Told by
    /// how far it reaches to 24 sides.
    pub(super) fn same_after(&self, change: impl Fn(DVec2) -> DVec2) -> bool {
        let middle = 0.5 * (self.low + self.high);
        let loops = || std::iter::once(&self.region.outer).chain(&self.region.holes);
        let size = (self.high - self.low).max_element();
        (0..24).all(|k| {
            let d = DVec2::from_angle(TAU * (f64::from(k) + 0.13) / 24.0);
            loops().all(|l| {
                let of = |d: DVec2| support(l, d) - middle.dot(d);
                (of(d) - of(change(d))).abs() < 1e-6 * size
            })
        })
    }
}

fn most_source(region: &Region) -> usize {
    let loops = std::iter::once(&region.outer).chain(&region.holes);
    loops.flat_map(|l| &l.src).copied().max().unwrap_or(0)
}

/// How far `l` reaches along `d` (unit).
pub(super) fn support(l: &Loop, d: DVec2) -> f64 {
    if let LoopKind::Circle { center, radius } = l.kind {
        return center.dot(d) + radius;
    }
    let n = l.points.len();
    let mut most = l.points.iter().map(|p| p.dot(d)).fold(f64::MIN, f64::max);
    for i in 0..n {
        let [a, b] = [l.points[i], l.points[(i + 1) % n]];
        match &l.segs[i] {
            Seg::Line => {}
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                let [from, to] = if *ccw { [a, b] } else { [b, a] };
                let turn = |v: DVec2| (from - *center).angle_to(v).rem_euclid(TAU);
                if turn(d) <= turn(to - *center) {
                    most = most.max(center.dot(d) + radius);
                }
            }
            seg => {
                let all = seg.samples(a, b).into_iter().map(|p| p.dot(d));
                most = all.fold(most, f64::max);
            }
        }
    }
    most
}

/// Left and right changed over.
fn mirrored(region: &Region) -> Result<Region, Failure> {
    let over = |p: DVec2| DVec2::new(-p.x, p.y);
    let one = |l: &Loop| -> Result<Loop, Failure> {
        let segs = l.segs.iter().map(|s| match s {
            Seg::Line => Ok(Seg::Line),
            Seg::Arc {
                center,
                radius,
                ccw,
            } => Ok(Seg::Arc {
                center: over(*center),
                radius: *radius,
                ccw: !ccw,
            }),
            Seg::Spline { .. } => Err(Failure::from("err_frame_mirror_spline")),
        });
        let kind = match l.kind {
            LoopKind::Circle { center, radius } => LoopKind::Circle {
                center: over(center),
                radius,
            },
            kind => kind,
        };
        let turned = Loop {
            points: l.points.iter().copied().map(over).collect(),
            kind,
            src: l.src.clone(),
            segs: segs.collect::<Result<_, _>>()?,
        };
        // The mirror turned its way round.
        Ok(turned.reversed())
    };
    Ok(Region {
        outer: one(&region.outer)?,
        holes: region.holes.iter().map(one).collect::<Result<_, _>>()?,
    })
}

/// The one closed area of a sketch.
fn drawn(
    doc: &Document,
    sketch: crate::doc::FeatureId,
) -> Result<(Region, Vec<ElementId>), Failure> {
    let sketch = doc.sketch(sketch).ok_or("err_ref_missing")?;
    if let Some(crossing) = crate::sketch_analysis::crossing(sketch) {
        return Err(crossing);
    }
    let own = sketch.profile_elements().into_iter();
    let own = own.filter(|e| !matches!(e.curve, Curve2::Point { .. }));
    let (curves, names): (Vec<Curve2>, Vec<ElementId>) =
        own.map(|e| (e.curve.clone(), e.id)).unzip();
    let mut regions = profile::regions(&profile::find_loops(&curves, SKETCH_TOL));
    let one = regions.pop().ok_or("err_frame_section")?;
    let used = one.outer.src.len() + one.holes.iter().map(|h| h.src.len()).sum::<usize>();
    match regions.is_empty() && used == curves.len() {
        true => Ok((one, names)),
        false => Err("err_frame_section".into()),
    }
}
