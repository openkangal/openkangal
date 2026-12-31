// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surfaces light meets on the axis of a lens, one after the other, as
//! exact shapes (docs/design/optics.md, "From bodies to surfaces").

use super::super::given::{condition, media, name_of, refused, Picked, Placed};
use super::axis::{hits, Axis, Hit};
use crate::build::Shape;
use crate::engines::{BodyOf, Job};
use glam::{DVec2, DVec3};
use kangal_analysis::AnalysisError;
use kangal_kernel::surface::Surface as Exact;
use kangal_optics::glass::Medium;
use kangal_optics::lamp::Finish;
use kangal_optics::lens::{Beam, Moved, Surface, System};
use kangal_optics::surface::{Coating, Profile};

/// Faces nearer to each other than this are in touch, mm: a cemented joint.
const TOUCH: f64 = 1e-3;
/// Light meets no more surfaces than this.
const MOST: usize = 200;
/// A flat face leans no more than this against the axis, radians.
const LEANS: f64 = 0.2;
/// Points of a face a shape is laid through.
const POINTS: usize = 600;

/// A surface on the way of the light.
#[derive(Clone, Debug)]
pub(super) struct Met {
    /// The faces it stands for: two where bodies touch, none for a stop that
    /// stands alone.
    pub(super) faces: Vec<Picked>,
    pub(super) name: String,
    /// How far the face lies from the shape at most, mm.
    pub(super) fit: f64,
    /// The body behind it, along the light.
    pub(super) behind: Option<usize>,
}

pub(super) struct Found {
    pub(super) axis: Axis,
    pub(super) system: System,
    pub(super) met: Vec<Met>,
    pub(super) notes: Vec<String>,
    /// Where the axis goes through faces of the bodies, by rising z.
    pub(super) crossed: Vec<Hit>,
    /// Where the light goes in, along the axis.
    pub(super) starts: f64,
}

/// The shape of a face about the axis.
struct Shaped {
    place: f64,
    shape: Profile,
    moved: Moved,
    fit: f64,
    clear: f64,
}

fn shaped(solid: &Shape, face: usize, axis: &Axis, near: f64) -> Result<Shaped, &'static str> {
    let own = solid.mesh.tris.iter().filter(|t| t.face as usize == face);
    let corners: Vec<DVec3> = own.flat_map(|t| t.p).collect();
    let far = |p: &DVec3| {
        let p = axis.local(*p);
        p.x.hypot(p.y)
    };
    let mut out = Shaped {
        place: near,
        shape: Profile::plane(),
        moved: Moved::default(),
        fit: 0.0,
        clear: corners.iter().map(far).fold(0.0, kangal_field::larger),
    };
    match &solid.solid.faces[face].surface {
        Exact::Plane(p) => {
            let mut n = axis.turned_in(p.normal());
            if n.z < 0.0 {
                n = -n;
            }
            let lean = n.x.hypot(n.y);
            if lean > LEANS {
                return Err("leans against the axis: a prism is no lens; look at it with a Bent Light Path study");
            }
            if lean > 1e-12 {
                out.moved.tilt = [(-n.y).atan2(n.z), n.x.asin()];
            }
            out.place = axis.local(p.origin).dot(n) / n.z;
        }
        Exact::Sphere(s) => {
            let c = axis.local(s.frame.origin);
            let side = if c.z > near { 1.0 } else { -1.0 };
            out.shape = Profile::sphere(side * s.radius);
            out.place = c.z - side * s.radius;
            if c.x.hypot(c.y) > 1e-9 {
                out.moved.shift = DVec3::new(c.x, c.y, 0.0);
            }
        }
        exact => {
            let on = |p: DVec3| axis.local(exact.eval(exact.project(p)));
            // The point of the axis: the face is square to it there.
            let mut vertex = near;
            for _ in 0..8 {
                vertex = on(axis.world(DVec3::Z * vertex)).z;
            }
            out.place = vertex;
            let step = corners.len().div_ceil(POINTS).max(1);
            let points: Vec<[f64; 2]> = (corners.iter().step_by(step))
                .map(|p| {
                    let p = on(*p);
                    [p.x.hypot(p.y), p.z - vertex]
                })
                .collect();
            let (shape, fit) =
                Profile::through(&points).ok_or("has no shape that is round about the axis")?;
            (out.shape, out.fit) = (shape, fit);
        }
    }
    Ok(out)
}

/// What the light meets next.
struct Next {
    z: f64,
    /// The faces it leaves and goes into.
    out: Option<Hit>,
    into: Option<Hit>,
}

/// The faces after `at` on the way `ahead` (1: along z, -1: back).
fn next(all: &[Hit], at: f64, ahead: f64, inside: Option<usize>) -> Option<Next> {
    let after = |h: &&Hit| (h.z - at) * ahead > TOUCH;
    let first =
        (all.iter().filter(after)).min_by(|a, b| (a.z * ahead).total_cmp(&(b.z * ahead)))?;
    let mut out = Next {
        z: first.z,
        out: None,
        into: None,
    };
    for h in all.iter().filter(|h| (h.z - first.z).abs() <= TOUCH) {
        let leaves = h.leaves == (ahead > 0.0);
        if leaves && Some(h.face.0) == inside {
            out.out = Some(*h);
        } else if !leaves {
            out.into = Some(*h);
        }
    }
    Some(out)
}

/// Follows the axis from the face `entry` on.
pub(super) fn found(
    job: &Job,
    bodies: &[BodyOf],
    entry: Picked,
    finishes: &[(Picked, Finish)],
) -> Result<Found, AnalysisError> {
    let axis = Axis::of(bodies[entry.0].solid, entry.1)?;
    let media = media(job, bodies);
    let reach = reach(bodies[entry.0].solid, entry.1, &axis);
    let all = hits(bodies, &axis, 1e-3 * reach);
    let start = all.iter().find(|h| h.face == entry && !h.leaves);
    let start = start.ok_or_else(|| {
        condition("the axis does not go through the face the light goes into: pick a face without a hole in its middle")
    })?;
    let name = |face: Picked| name_of(job, bodies, face);
    let mut out = Found {
        axis,
        system: System {
            surfaces: Vec::new(),
            media: vec![Medium::air()],
            stop: 0,
            mounts: Default::default(),
        },
        met: Vec::new(),
        notes: Vec::new(),
        starts: start.z,
        crossed: Vec::new(),
    };
    let (mut at, mut ahead, mut inside) = (start.z - 2.0 * TOUCH, 1.0, None::<usize>);
    while let Some(n) = next(&all, at, ahead, inside) {
        at = n.z;
        let faces: Vec<Picked> = [n.out, n.into]
            .into_iter()
            .flatten()
            .map(|h| h.face)
            .collect();
        let Some(first) = faces.first().copied() else {
            // The far side of a body the way began inside of.
            continue;
        };
        if out.met.len() >= MOST {
            return Err(condition("the light goes to and fro without an end"));
        }
        if let (Some(body), None) = (inside, n.out) {
            let (a, b) = (bodies[body].name, name(first));
            return Err(condition(format!("{a} and {b} lie in one another")));
        }
        let does = |f: &Picked| finishes.iter().find(|(g, _)| g == f).map(|(_, d)| *d);
        let own: Vec<Finish> = faces.iter().filter_map(does).collect();
        let mirror = own.iter().find_map(|d| match d {
            Finish::Opaque {
                reflects, mirror, ..
            } if reflects * mirror > 0.0 => Some(reflects * mirror),
            _ => None,
        });
        let closed = own.iter().any(|d| matches!(d, Finish::Opaque { .. }));
        let behind = n.into.map(|h| h.face.0);
        let dark = behind.is_some_and(|b| media[b].is_none());
        if mirror.is_none() && (closed || dark) {
            out.notes.push(format!("the light ends at {}", name(first)));
            if dark && !closed {
                let b = bodies[behind.unwrap_or(first.0)].name;
                out.notes.push(format!(
                    "{b} is taken as not clear: its material is no glass of the list; say it with Clear Body"
                ));
            }
            break;
        }
        let of = shaped(bodies[first.0].solid, first.1, &axis, n.z)
            .map_err(|why| condition(format!("{} {why}", name(first))))?;
        let coating = own.iter().find_map(|d| match d {
            Finish::Clear { coating, .. } if *coating != Coating::Bare => Some(*coating),
            _ => None,
        });
        out.system.surfaces.push(Surface {
            place: of.place,
            shape: of.shape,
            clear: of.clear,
            mirror: mirror.is_some(),
            coating: match mirror {
                Some(reflects) => Coating::Given {
                    reflects,
                    absorbs: 1.0 - reflects,
                },
                None => coating.unwrap_or_default(),
            },
            moved: of.moved,
        });
        if mirror.is_some() {
            ahead = -ahead;
        } else {
            inside = behind;
        }
        let medium = inside.and_then(|b| media[b].clone());
        out.system.media.push(medium.unwrap_or_else(Medium::air));
        out.met.push(Met {
            name: name(first),
            faces,
            fit: of.fit,
            behind: inside,
        });
    }
    out.crossed = all;
    if out.met.is_empty() {
        let why = match out.notes.last() {
            Some(note) => format!("no light goes on: {note}"),
            None => "no surface is met on the axis".to_owned(),
        };
        return Err(condition(why));
    }
    if inside.is_some() {
        return Err(condition("the light does not come out of the last body"));
    }
    Ok(out)
}

/// The farthest corner of a face from the axis.
fn reach(solid: &Shape, face: usize, axis: &Axis) -> f64 {
    let own = solid.mesh.tris.iter().filter(|t| t.face as usize == face);
    let far = |p: DVec3| {
        let p = axis.local(p);
        DVec2::new(p.x, p.y).length()
    };
    own.flat_map(|t| t.p.map(far))
        .fold(0.0, kangal_field::larger)
}

impl Found {
    /// Puts the stop where an Aperture Stop says, else on the surface that
    /// lets the narrowest beam through.
    pub(super) fn put_stop(
        &mut self,
        said: &[Placed],
        bodies: &[BodyOf],
        distance: f64,
        nm: f64,
    ) -> Result<(), AnalysisError> {
        let Some(own) = said.last() else {
            return self.narrowest(distance, nm);
        };
        let wanted = 0.5 * own.settings.get("diameter");
        let on = |m: &Met| m.faces.iter().any(|f| own.faces.contains(f));
        if let Some(i) = self.met.iter().position(on) {
            self.system.stop = i;
            if wanted > 0.0 {
                let clear = &mut self.system.surfaces[i].clear;
                *clear = clear.min(wanted);
            }
            return Ok(());
        }
        // A ring beside the axis: its hole, at the middle of its face.
        let (b, f) = *own
            .faces
            .first()
            .ok_or_else(|| condition(format!("{} has no face", own.name)))?;
        let tris = bodies[b].solid.mesh.tris.iter();
        let corners = tris.filter(|t| t.face as usize == f).flat_map(|t| t.p);
        let corners: Vec<DVec3> = corners.map(|p| self.axis.local(p)).collect();
        let hole = corners.iter().map(|p| p.x.hypot(p.y));
        let hole = hole.fold(f64::INFINITY, f64::min);
        let place = corners.iter().map(|p| p.z).sum::<f64>() / corners.len().max(1) as f64;
        let clear = if wanted > 0.0 { wanted } else { hole };
        if !(clear.is_finite() && clear > 0.0) {
            return Err(condition(format!("{} has no opening", own.name)));
        }
        if self.system.surfaces.iter().any(|s| s.mirror) {
            return Err(condition(format!(
                "{}: beside mirrors the stop has to be one of their faces",
                own.name
            )));
        }
        let surfaces = &self.system.surfaces;
        let i = surfaces.partition_point(|s| s.place < place);
        let medium = self.system.media[i].clone();
        if !medium.is_air() {
            return Err(condition(format!("{} stands inside a body", own.name)));
        }
        let behind = None;
        self.system
            .surfaces
            .insert(i, Surface::new(place, Profile::plane(), clear));
        self.system.media.insert(i, medium);
        self.system.stop = i;
        self.met.insert(
            i,
            Met {
                faces: Vec::new(),
                name: own.name.clone(),
                fit: 0.0,
                behind,
            },
        );
        Ok(())
    }

    fn narrowest(&mut self, distance: f64, nm: f64) -> Result<(), AnalysisError> {
        let colour = self.system.colour(nm).map_err(refused)?;
        let beam = Beam {
            width: 0.0,
            distance,
        };
        let mut best = (f64::INFINITY, 0);
        for i in 0..self.system.surfaces.len() {
            self.system.stop = i;
            // A surface in a focus lets everything through its point.
            let Ok(first) = self.system.first_order(&beam, &colour) else {
                continue;
            };
            if first.pupil.is_finite() && first.pupil < best.0 {
                best = (first.pupil, i);
            }
        }
        self.system.stop = best.1;
        Ok(())
    }

    /// The place on the axis so far behind the last surface, as light goes.
    pub(super) fn behind(&self, far: f64) -> f64 {
        let ahead = if self.comes_out_ahead() { 1.0 } else { -1.0 };
        self.system.surfaces.last().map_or(0.0, |s| s.place) + ahead * far
    }

    /// Does the light come out along z?
    pub(super) fn comes_out_ahead(&self) -> bool {
        self.system.surfaces.iter().filter(|s| s.mirror).count() % 2 == 0
    }
}
