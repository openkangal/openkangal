// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies and lamps of a Lighting study as `kangal_optics::lamp` takes them.

use super::super::given::{condition, finishes, media, milk, placed, tints, Placed};
use crate::analysis::{Settings, LIGHT_SOURCE};
use crate::build::Shape as Solid;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_kernel::surface::Surface;
use kangal_optics::lamp::{self, Exact, Finish, Measured, Pattern, Shape, Source, Spectrum};
use std::sync::Arc;

/// The display triangles are this much farther from their face at most than
/// at the middles that are looked at.
const MARGIN: f64 = 1.5;
/// Middles looked at on each face.
const MIDDLES: usize = 400;
const DEGREE: f64 = std::f64::consts::PI / 180.0;

/// The bodies, and how far their triangles lie from their faces, mm.
pub(super) struct Made {
    pub(super) bodies: Vec<lamp::Body>,
    pub(super) gap: f64,
    /// The bodies light does not go into.
    pub(super) dark: Vec<bool>,
}

struct OnFace(Surface);

impl Exact for OnFace {
    fn nearest(&self, p: DVec3) -> (DVec3, DVec3) {
        let uv = self.0.project(p);
        (self.0.eval(uv), self.0.normal(uv))
    }
}

/// The triangles of a face, turned outwards.
pub(super) fn triangles(solid: &Solid, face: usize) -> Vec<[DVec3; 3]> {
    let own = solid.mesh.tris.iter().filter(|t| t.face as usize == face);
    own.map(|t| {
        let [a, b, c] = t.p;
        match (b - a).cross(c - a).dot(t.normal) < 0.0 {
            true => [a, c, b],
            false => t.p,
        }
    })
    .collect()
}

/// `rest`: what a face of a body that is not clear reflects, matt, when
/// nobody says it, 0 to 1.
pub(super) fn bodies(job: &Job, bodies: &[BodyOf], rest: f64) -> Result<Made, AnalysisError> {
    let media = media(job, bodies);
    let (finishes, tints) = (finishes(job, bodies)?, tints(job, bodies)?);
    let milk = milk(job, bodies);
    let mut gap = 0.0_f64;
    let mut out = Vec::with_capacity(bodies.len());
    for (b, body) in bodies.iter().enumerate() {
        let usual = match media[b] {
            Some(_) => Finish::POLISHED,
            None => Finish::matt(rest),
        };
        let mut faces = Vec::new();
        for (f, face) in body.solid.solid.faces.iter().enumerate() {
            let triangles = triangles(body.solid, f);
            let own = finishes.iter().find(|(on, _)| *on == (b, f));
            let tint = tints.iter().find(|(on, _)| *on == (b, f));
            let tint = tint.and_then(|(_, rows)| rows.clone());
            let exact: Option<Arc<dyn Exact>> = match &face.surface {
                Surface::Plane(_) => None,
                bent => Some(Arc::new(OnFace(bent.clone()))),
            };
            if let Some(exact) = &exact {
                let step = triangles.len().div_ceil(MIDDLES).max(1);
                for [a, b, c] in triangles.iter().step_by(step) {
                    let middle = (*a + *b + *c) / 3.0;
                    gap = gap.max(MARGIN * exact.nearest(middle).0.distance(middle));
                }
            }
            faces.push(lamp::Face {
                triangles,
                exact,
                finish: match (own.map_or(usual, |(_, does)| *does), &tint) {
                    // The table has all of it.
                    (Finish::Opaque { mirror, rough, .. }, Some(_)) => Finish::Opaque {
                        reflects: 1.0,
                        mirror,
                        rough,
                    },
                    (does, _) => does,
                },
                tint,
            });
        }
        out.push(lamp::Body {
            name: body.name.to_owned(),
            medium: media[b].clone(),
            milk: milk[b],
            faces,
        });
    }
    Ok(Made {
        bodies: out,
        gap,
        dark: media.iter().map(Option::is_none).collect(),
    })
}

/// `axis`: where the source points to.
fn pattern(p: &Placed, axis: DVec3) -> Result<Pattern, AnalysisError> {
    let s = &p.settings;
    Ok(match s.chosen("pattern") {
        "even" => Pattern::Even,
        "cone" => Pattern::Cone(s.get("cone")),
        "table" => {
            const AT: [&str; 10] = [
                "at_0", "at_10", "at_20", "at_30", "at_40", "at_50", "at_60", "at_70", "at_80",
                "at_90",
            ];
            let row = |(k, id): (usize, &&str)| [10.0 * k as f64 * DEGREE, s.get(id)];
            Pattern::Table(AT.iter().enumerate().map(row).collect())
        }
        "file" => {
            let rows: Vec<[f64; 3]> = p.rows.iter().map(|r| [r[0], r[1], r[2]]).collect();
            let table = Measured::of(&rows).map_err(|_| {
                let why = "needs the strengths of each half plane at the same angles";
                condition(format!("{} {why}", p.name))
            })?;
            // The first half plane goes through X, or through Y of a lamp
            // that points along it, turned about the axis.
            let first = if axis.x.abs() < 0.9 {
                DVec3::X
            } else {
                DVec3::Y
            };
            let flat = (first - axis * axis.dot(first)).normalize_or(DVec3::Z);
            let (sin, cos) = s.get("zero").sin_cos();
            Pattern::Measured {
                table: Arc::new(table),
                zero: flat * cos + axis.cross(flat) * sin,
            }
        }
        _ => Pattern::Matt,
    })
}

fn spectrum(s: &Settings) -> Spectrum {
    match s.chosen("colour") {
        "glow" => Spectrum::Glow(s.get("kelvin")),
        "line" => Spectrum::Line(s.get("wave")),
        "even" => Spectrum::Even,
        _ => Spectrum::Diode(s.get("kelvin")),
    }
}

/// The middle of triangles and their direction, by their areas.
pub(super) fn middle(of: &[[DVec3; 3]]) -> (DVec3, DVec3) {
    let (mut at, mut out, mut all) = (DVec3::ZERO, DVec3::ZERO, 0.0);
    for [a, b, c] in of {
        let own = (*b - *a).cross(*c - *a);
        let area = own.length();
        at += area * (*a + *b + *c) / 3.0;
        out += own;
        all += area;
    }
    (at / all, out.normalize_or(DVec3::Z))
}

fn source(p: &Placed, bodies: &[BodyOf]) -> Result<Source, AnalysisError> {
    let s = &p.settings;
    let own = p.faces.iter().map(|(b, f)| triangles(bodies[*b].solid, *f));
    let own: Vec<[DVec3; 3]> = own.flatten().collect();
    let (at, axis) = middle(&own);
    let shape = match s.chosen("place") {
        "point" => {
            let at = at + s.get("before") * axis;
            Shape::Point { at, axis }
        }
        _ => Shape::Faces(own),
    };
    Ok(Source {
        name: p.name.clone(),
        shape,
        pattern: pattern(p, axis)?,
        lumens: s.get("lumens"),
        spectrum: spectrum(s),
    })
}

pub(super) fn sources(job: &Job, bodies: &[BodyOf]) -> Result<Vec<Source>, AnalysisError> {
    let all = placed(job, bodies, &LIGHT_SOURCE);
    let on = all.iter().filter(|p| !p.faces.is_empty());
    on.map(|p| source(p, bodies)).collect()
}

/// Where most of the light of a source goes.
pub(super) fn points_to(source: &Source) -> DVec3 {
    match &source.shape {
        Shape::Point { axis, .. } => *axis,
        Shape::Faces(tris) => middle(tris).1,
        Shape::Into(tris) => -middle(tris).1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn of(settings: Settings, rows: Vec<Vec<f64>>) -> Result<Pattern, AnalysisError> {
        let placed = Placed {
            name: "Light Source.1".into(),
            settings,
            faces: Vec::new(),
            bodies: Vec::new(),
            rows,
        };
        pattern(&placed, DVec3::NEG_Z)
    }

    #[test]
    fn a_table_of_angles_comes_in_radians() {
        let usual = Filled::usual(&LIGHT_SOURCE);
        assert_eq!(of(usual.settings, Vec::new()).unwrap(), Pattern::Matt);
        let table = usual.with("pattern", 3.0).unwrap();
        let table = table.with("at_90", 5.0).unwrap();
        let Ok(Pattern::Table(rows)) = of(table.settings, Vec::new()) else {
            panic!("the angles are measured");
        };
        assert_eq!(rows.len(), 10);
        assert_eq!(rows[0], [0.0, 100.0]);
        assert!((rows[9][0] - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(rows[9][1], 5.0);
    }

    #[test]
    fn a_measured_lamp_starts_its_planes_at_x() {
        let file = Filled::usual(&LIGHT_SOURCE).with("pattern", 4.0).unwrap();
        assert!(of(file.settings, Vec::new()).is_err());
        let rows = vec![vec![0.0, 0.0, 100.0], vec![0.0, 90.0, 0.0]];
        let Ok(Pattern::Measured { table, zero }) = of(file.settings, rows) else {
            panic!("it has its table");
        };
        assert!((zero - DVec3::X).length() < 1e-12);
        assert!((table.at(1.0, 0.0) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn the_middle_goes_by_the_area() {
        let square = |x: f64, wide: f64| {
            let p = [[0.0, 0.0], [wide, 0.0], [wide, wide], [0.0, wide]];
            let p = p.map(|[a, b]| DVec3::new(x + a, b, 1.0));
            [[p[0], p[1], p[2]], [p[0], p[2], p[3]]]
        };
        let both = [square(0.0, 1.0), square(10.0, 2.0)].concat();
        let (at, out) = middle(&both);
        assert!((at - DVec3::new(8.9, 0.9, 1.0)).length() < 1e-12, "{at}");
        assert_eq!(out, DVec3::Z);
    }
}
