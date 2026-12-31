// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces light meets one after the other, whatever comes next
//! (docs/design/bent-light.md, "From bodies to a path").

use super::super::given::{condition, finishes, media, name_of, placed, refused, Picked, Placed};
use super::face::{shaped, Shaped};
use crate::analysis::{LIGHT_STOP, RULED_LINES};
use crate::engines::{BodyOf, Job};
use glam::{DMat3, DVec2, DVec3};
use kangal_analysis::AnalysisError;
use kangal_optics::glass::Medium;
use kangal_optics::lamp::Finish;
use kangal_optics::path::{BentPath, Does, Face, Light, Lines, Rim};
use kangal_optics::surface::{Coating, Ray};
use std::cell::RefCell;
use std::collections::HashMap;

/// Faces nearer to each other than this are in touch, mm: a cemented joint.
const TOUCH: f64 = 1e-3;
/// The triangles of two curved faces in touch lie no farther apart than this.
const LOOSE: f64 = 0.05;
/// Light meets no more faces than this.
const MOST: usize = 100;

/// Where a line goes through a face.
#[derive(Clone, Copy, Debug)]
struct Hit {
    far: f64,
    face: Picked,
    /// Does it go into the body there?
    enters: bool,
}

/// A face on the way.
#[derive(Clone, Debug)]
pub(super) struct Met {
    pub(super) face: Picked,
    pub(super) name: String,
    pub(super) does: &'static str,
    pub(super) fit: f64,
    /// The body light is in after it.
    pub(super) behind: Option<usize>,
}

/// Why a way ends.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum End {
    /// Nothing more is in the way.
    Open,
    At(String),
}

pub(super) struct Way {
    pub(super) path: BentPath,
    pub(super) met: Vec<Met>,
    pub(super) end: End,
}

impl Way {
    /// The faces it met, and what light did there.
    pub(super) fn faces(&self) -> Vec<(Picked, bool)> {
        let back = self.path.faces.iter();
        let back = back.map(|f| !matches!(f.does, Does::Through(_)));
        self.met.iter().map(|m| m.face).zip(back).collect()
    }
}

/// Finds ways through the bodies.
pub(super) struct Finder<'a> {
    job: &'a Job<'a>,
    bodies: &'a [BodyOf<'a>],
    /// Air, then what each body is made of; air again for those light does
    /// not go into.
    pub(super) indices: Vec<f64>,
    pub(super) losses: Vec<f64>,
    pub(super) media: Vec<Option<Medium>>,
    finishes: Vec<(Picked, Finish)>,
    lines: Vec<(Picked, Lines, f64)>,
    stops: Vec<Placed>,
    shapes: RefCell<HashMap<Picked, Result<Shaped, &'static str>>>,
    nm: f64,
}

/// 0 °C in K.
const ZERO: f64 = 273.15;

impl<'a> Finder<'a> {
    pub(super) fn of(
        job: &'a Job<'a>,
        bodies: &'a [BodyOf<'a>],
        nm: f64,
    ) -> Result<Finder<'a>, AnalysisError> {
        let celsius = job.kelvin() - ZERO;
        let warm = |m: Option<Medium>| m.map(|m| m.at(celsius));
        let media: Vec<Option<Medium>> = media(job, bodies).into_iter().map(warm).collect();
        let (mut indices, mut losses) = (vec![1.0], vec![0.0]);
        for m in &media {
            let index = m.as_ref().map_or(Ok(1.0), |m| m.index(nm));
            indices.push(index.map_err(refused)?);
            losses.push(m.as_ref().map_or(0.0, |m| m.loss));
        }
        let mut lines = Vec::new();
        for p in placed(job, bodies, &RULED_LINES).iter().rev() {
            let order = p.settings.get("order");
            if order != order.round() {
                return Err(condition(format!("{}: an order is a whole number", p.name)));
            }
            let own = Lines {
                per_mm: p.settings.get("lines"),
                order: order as i32,
            };
            let turned = p.settings.get("turned");
            lines.extend(p.faces.iter().map(|f| (*f, own, turned)));
        }
        Ok(Finder {
            job,
            bodies,
            indices,
            losses,
            media,
            finishes: finishes(job, bodies)?,
            lines,
            stops: placed(job, bodies, &LIGHT_STOP),
            shapes: RefCell::default(),
            nm,
        })
    }

    pub(super) fn light(&self) -> Light<'_> {
        Light {
            nm: self.nm,
            indices: &self.indices,
            losses: &self.losses,
        }
    }

    pub(super) fn name(&self, face: Picked) -> String {
        name_of(self.job, self.bodies, face)
    }

    fn shape(&self, face: Picked) -> Result<Shaped, &'static str> {
        let mut known = self.shapes.borrow_mut();
        let own = known.entry(face);
        own.or_insert_with(|| shaped(self.bodies[face.0].solid, face.1))
            .clone()
    }

    fn hits(&self, ray: &Ray) -> Vec<Hit> {
        let mut out = Vec::new();
        for (b, body) in self.bodies.iter().enumerate() {
            for t in &body.solid.mesh.tris {
                if let Some((far, enters)) = through(ray, &t.p) {
                    out.push(Hit {
                        far,
                        face: (b, t.face as usize),
                        enters,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.far.total_cmp(&b.far));
        out
    }

    /// Where `ray` meets the exact face; the triangles say only which one it
    /// is.
    fn exact(&self, ray: &Ray, h: &Hit) -> Option<f64> {
        let own = self.shape(h.face).ok()?;
        own.face.met(ray).map(|m| m.0)
    }

    /// The place on the face `face` that the line of `ray` goes in through,
    /// nearest to the start of the ray to both sides.
    pub(super) fn entry(&self, ray: &Ray, face: Picked) -> Option<DVec3> {
        let all = self.hits(ray).into_iter();
        let own = all.filter(|h| h.face == face && h.enters);
        let hit = own.min_by(|a, b| a.far.abs().total_cmp(&b.far.abs()))?;
        // An error of the shape is told when the way is followed.
        Some(ray.to(self.exact(ray, &hit).unwrap_or(hit.far)))
    }

    /// Follows `ray` from air on over every face it meets. An error is told
    /// where a face cannot be reckoned with.
    pub(super) fn way(&self, ray: &Ray) -> Result<Way, AnalysisError> {
        let mut out = Way {
            path: BentPath::default(),
            met: Vec::new(),
            end: End::Open,
        };
        let (mut now, mut inside) = (*ray, None::<usize>);
        loop {
            let hits = self.hits(&now);
            // Out of the body it is in, or into any: a triangle of the face it
            // just left lies a hair beside the exact place and is passed over.
            let ahead = |h: &&Hit| {
                let own = match inside {
                    Some(b) => h.face.0 == b && !h.enters,
                    None => h.enters,
                };
                own && h.far > TOUCH
            };
            let Some(first) = hits.iter().find(ahead).copied() else {
                if inside.is_some() {
                    out.end = End::At("the inside of a body that is not closed".to_owned());
                }
                return Ok(out);
            };
            if out.met.len() >= MOST {
                out.end = End::At("a round it runs in without an end".to_owned());
                return Ok(out);
            }
            let name = self.name(first.face);
            let wrong = |why: &str| condition(format!("{name} {why}"));
            let own = self.shape(first.face).map_err(wrong)?;
            let (far, _) = own.face.met(&now).ok_or_else(|| wrong("is missed"))?;
            // Another body right behind it.
            let next = |h: &&Hit| {
                let near = h.enters && Some(h.face.0) != inside && h.face.0 != first.face.0;
                let near = near && (h.far - first.far).abs() < LOOSE;
                near && self.exact(&now, h).is_some_and(|t| (t - far).abs() < TOUCH)
            };
            let joined = inside.and_then(|_| hits.iter().find(next)).copied();
            let beyond = match inside {
                Some(_) => joined.map(|h| h.face.0),
                None => Some(first.face.0),
            };
            let faces: Vec<Picked> = [Some(first), joined]
                .into_iter()
                .flatten()
                .map(|h| h.face)
                .collect();
            let place = |b: Option<usize>| b.map_or(0, |b| b + 1);
            let made = self.made(&own, &faces, [place(inside), place(beyond)], &now);
            let Some((face, does)) = made else {
                out.end = End::At(name);
                return Ok(out);
            };
            let one = BentPath { faces: vec![face] };
            let walk = match one.trace(&now, &self.light(), false) {
                Ok(w) => w,
                Err(kangal_optics::path::Ends::NoOrder(_)) => {
                    out.end = End::At(format!("{name}, whose lines have no such order"));
                    return Ok(out);
                }
                Err(_) => {
                    out.end = End::At(name);
                    return Ok(out);
                }
            };
            now = walk.ends;
            let back = !matches!(one.faces[0].does, Does::Through(_));
            if !back {
                inside = beyond;
            }
            out.path.faces.extend(one.faces);
            out.met.push(Met {
                face: first.face,
                name,
                does,
                fit: own.fit,
                behind: inside,
            });
        }
    }

    /// The face with what light does there, and that in words. `None`: the
    /// light ends.
    fn made(
        &self,
        own: &Shaped,
        faces: &[Picked],
        media: [usize; 2],
        now: &Ray,
    ) -> Option<(Face, &'static str)> {
        let does = |f: &Picked| self.finishes.iter().find(|(g, _)| g == f).map(|(_, d)| *d);
        let finish: Vec<Finish> = faces.iter().filter_map(does).collect();
        let mirror = finish.iter().find_map(|d| match d {
            Finish::Opaque {
                reflects, mirror, ..
            } if reflects * mirror > 0.0 => Some(reflects * mirror),
            _ => None,
        });
        let closed = finish.iter().any(|d| matches!(d, Finish::Opaque { .. }));
        let dark = media[1] > 0 && self.media[media[1] - 1].is_none();
        if mirror.is_none() && (closed || dark) {
            return None;
        }
        let coating = finish.iter().find_map(|d| match d {
            Finish::Clear { coating, .. } if *coating != Coating::Bare => Some(*coating),
            _ => None,
        });
        let coating = coating.unwrap_or_default();
        let mut face = Face {
            media,
            ..own.face.clone()
        };
        let lines = self.lines.iter().find(|l| faces.contains(&l.0));
        if let Some((_, lines, turned)) = lines {
            face.lines = Some(*lines);
            // About its own normal; what lies in its plane is told anew.
            let turn = DMat3::from_rotation_z(*turned);
            face.axes *= turn;
            let back = DMat3::from_rotation_z(-*turned);
            if let Rim::Patches { tris, .. } = &mut face.rim {
                for p in tris.iter_mut().flatten() {
                    *p = (back * p.extend(0.0)).truncate();
                }
            }
        }
        let [n1, n2] = media.map(|m| self.indices[m]);
        if let Some(keeps) = mirror {
            face.does = Does::Mirror(keeps);
            return Some((
                face,
                if lines.is_some() {
                    "lines, back"
                } else {
                    "mirror"
                },
            ));
        }
        if lines.is_none() && self.is_kept(&face, now, [n1, n2]) {
            face.does = Does::Inside(coating);
            return Some((face, "thrown back inside"));
        }
        face.does = Does::Through(coating);
        Some((
            face,
            if lines.is_some() {
                "lines, through"
            } else {
                "through"
            },
        ))
    }

    /// Is `now` beyond the critical angle at the face?
    fn is_kept(&self, face: &Face, now: &Ray, [n1, n2]: [f64; 2]) -> bool {
        if n1 <= n2 {
            return false;
        }
        let through = Face {
            does: Does::Through(Coating::Bare),
            lines: None,
            ..face.clone()
        };
        let one = BentPath {
            faces: vec![through],
        };
        one.trace(now, &self.light(), false).is_err()
    }

    /// Limits the faces an Aperture Stop names to its circle about the base
    /// ray, whose places on the faces are `at`.
    pub(super) fn put_stops(&self, way: &mut Way, at: &[DVec3]) -> Result<(), AnalysisError> {
        for stop in &self.stops {
            let radius = 0.5 * stop.settings.get("diameter");
            let on = way.met.iter().position(|m| stop.faces.contains(&m.face));
            let Some(i) = on else {
                return Err(condition(format!(
                    "{} stands on no face the light meets: on a bent path the stop is one of them",
                    stop.name
                )));
            };
            let face = &mut way.path.faces[i];
            let own = face.axes.transpose() * (at[i] - face.at);
            let round: (DVec2, f64) = (own.truncate(), radius);
            if let Rim::Patches { within, .. } = &mut face.rim {
                *within = (radius > 0.0).then_some(round);
            }
        }
        Ok(())
    }
}

/// How far along `ray` the triangle `p` is, before or behind its start, and
/// whether the ray goes against its normal (T. Moeller, B. Trumbore 1997).
fn through(ray: &Ray, p: &[DVec3; 3]) -> Option<(f64, bool)> {
    let (a, b) = (p[1] - p[0], p[2] - p[0]);
    let q = ray.along.cross(b);
    let det = a.dot(q);
    if det == 0.0 {
        return None;
    }
    let from = ray.at - p[0];
    let u = from.dot(q) / det;
    let r = from.cross(a);
    let v = ray.along.dot(r) / det;
    // A hair more, so that a ray does not slip through between two.
    const HAIR: f64 = 1e-9;
    let inside = u >= -HAIR && v >= -HAIR && u + v <= 1.0 + HAIR;
    inside.then(|| (b.dot(r) / det, det > 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_goes_into_a_face_against_its_normal() {
        let tri = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let down = Ray::new(DVec3::new(0.2, 0.2, 5.0), -DVec3::Z);
        let (far, enters) = through(&down, &tri).unwrap();
        assert!((far - 5.0).abs() < 1e-12 && enters);
        let up = Ray::new(DVec3::new(0.2, 0.2, 5.0), DVec3::Z);
        let (far, enters) = through(&up, &tri).unwrap();
        assert!((far + 5.0).abs() < 1e-12 && !enters);
        let beside = Ray::new(DVec3::new(0.8, 0.8, 5.0), -DVec3::Z);
        assert!(through(&beside, &tri).is_none());
    }
}
