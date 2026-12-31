// SPDX-License-Identifier: AGPL-3.0-or-later
//! Daylight, work planes and eyes of a Lighting study as
//! `kangal_optics::lamp` takes them.

use super::super::given::{condition, placed, Placed};
use super::scene::{middle, triangles};
use crate::analysis::{Settings, LIGHT_EYE, LIGHT_PLANE, LIGHT_SKY};
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_optics::lamp::{sun, Eye, Moment, Pattern, Shape, Sheet, Sky, Source, Spectrum, View};

/// What daylight looks like, K: a sky and a sun of noon.
const SKY_COLOUR: f64 = 6500.0;
const SUN_COLOUR: f64 = 5500.0;
/// Cells of a plane along one side at most.
const MOST_CELLS: f64 = 400.0;
/// Directions of edges tried for the box about a plane.
const EDGES: usize = 200;

/// One of the six directions of the axes.
pub(super) fn axis_of(chosen: &str) -> DVec3 {
    let sign = if chosen.starts_with("minus") {
        -1.0
    } else {
        1.0
    };
    sign * match chosen.trim_start_matches("minus_") {
        "x" => DVec3::X,
        "y" => DVec3::Y,
        _ => DVec3::Z,
    }
}

/// The first axis that is square to `up`: the turn to the north counts from
/// it.
fn first_flat(up: DVec3) -> DVec3 {
    if up.y.abs() < 0.5 {
        DVec3::Y
    } else {
        DVec3::Z
    }
}

/// Towards the sun, in the coordinates of the part.
fn to_sun(s: &Settings, up: DVec3) -> DVec3 {
    let at = sun(&Moment {
        day: s.get("day"),
        hour: s.get("hour"),
        zone: s.get("zone"),
        north: s.get("north"),
        east: s.get("east"),
    });
    let first = first_flat(up);
    let (sin, cos) = s.get("turn").sin_cos();
    // Against the clock, seen from above.
    let north = first * cos + up.cross(first) * sin;
    let east = north.cross(up);
    east * at.x + north * at.y + up * at.z
}

fn daylight(p: &Placed, bodies: &[BodyOf]) -> Result<Vec<Source>, AnalysisError> {
    let s = &p.settings;
    let up = axis_of(s.chosen("up"));
    let own = p.faces.iter().map(|(b, f)| triangles(bodies[*b].solid, *f));
    let faces: Vec<[DVec3; 3]> = own.flatten().collect();
    let kind = match s.chosen("sky") {
        "even" => 5,
        "partly" => 7,
        "clear" => 12,
        _ => 1,
    };
    let to = to_sun(s, up);
    let needs_sun = s.get("sun") > 0.0 || matches!(kind, 7 | 12);
    if needs_sun && to.dot(up) <= 0.0 {
        let below = -to.dot(up).asin().to_degrees();
        return Err(condition(format!(
            "{}: the sun stands {below:.1}\u{b0} below the ground at this hour; look at the \
             hour, the hours ahead of Greenwich and the place",
            p.name
        )));
    }
    let mut out = Vec::new();
    let mut add = |name: String, pattern: Pattern, lux: f64, kelvin: f64| {
        let lumens = Source::from_outside(&pattern, &faces, lux);
        if lumens > 0.0 {
            out.push(Source {
                name,
                shape: Shape::Into(faces.clone()),
                pattern,
                lumens,
                spectrum: Spectrum::Glow(kelvin),
            });
        }
    };
    if s.get("ground") > 0.0 {
        let sky = Sky::new(kind, up, to, s.get("ground"));
        let sky = sky.ok_or_else(|| condition(format!("{}: there is no such sky", p.name)))?;
        add(p.name.clone(), Pattern::Sky(sky), 0.0, SKY_COLOUR);
    }
    if s.get("sun") > 0.0 {
        let name = format!("{}, sun", p.name);
        add(name, Pattern::Sun(to), s.get("sun"), SUN_COLOUR);
    }
    Ok(out)
}

pub(super) fn skies(job: &Job, bodies: &[BodyOf]) -> Result<Vec<Source>, AnalysisError> {
    let all = placed(job, bodies, &LIGHT_SKY);
    let on = all.iter().filter(|p| !p.faces.is_empty());
    let all: Result<Vec<_>, _> = on.map(|p| daylight(p, bodies)).collect();
    Ok(all?.concat())
}

/// Where the sun of the first Daylight stands, degrees over the ground.
pub(super) fn sun_height(job: &Job, bodies: &[BodyOf]) -> Option<f64> {
    let all = placed(job, bodies, &LIGHT_SKY);
    let with = all.iter().find(|p| p.settings.get("sun") > 0.0)?;
    let up = axis_of(with.settings.chosen("up"));
    Some(to_sun(&with.settings, up).dot(up).asin().to_degrees())
}

/// mm: usual cells for a plane whose longer side is `long`: a fifth of a
/// metre times five to the power of the decimal logarithm of its metres.
fn usual_cell(long: f64) -> f64 {
    200.0 * 5f64.powf((1e-3 * long).log10())
}

/// Is `p` in the triangle, seen along `normal`?
fn holds([a, b, c]: &[DVec3; 3], normal: DVec3, p: DVec3) -> bool {
    let side = |a: DVec3, b: DVec3| (b - a).cross(p - a).dot(normal) >= -1e-9;
    side(*a, *b) && side(*b, *c) && side(*c, *a)
}

/// The plane over the flat face `tris`.
fn sheet(name: &str, tris: &[[DVec3; 3]], s: &Settings) -> Result<Sheet, AnalysisError> {
    let (_, normal) = middle(tris);
    let from = tris[0][0];
    let flat = tris.iter().flatten();
    let bent = flat.fold(0.0f64, |m, p| m.max((*p - from).dot(normal).abs()));
    let size = tris
        .iter()
        .flatten()
        .fold(0.0f64, |m, p| m.max(p.distance(from)));
    if bent > 1e-3 * size {
        return Err(condition(format!("{name}: its face is not flat")));
    }
    // The smallest box about it lies along one of its edges.
    let edges = tris
        .iter()
        .flat_map(|[a, b, c]| [*b - *a, *c - *b, *a - *c]);
    let count = 3 * tris.len();
    let mut best: Option<(f64, DVec3, [f64; 4])> = None;
    for edge in edges.step_by(count.div_ceil(EDGES)) {
        let Some(u) = edge.try_normalize() else {
            continue;
        };
        let v = normal.cross(u);
        let mut span = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in tris.iter().flatten() {
            let at = [(*p - from).dot(u), (*p - from).dot(v)];
            for k in 0..2 {
                span[k] = span[k].min(at[k]);
                span[k + 2] = span[k + 2].max(at[k]);
            }
        }
        let area = (span[2] - span[0]) * (span[3] - span[1]);
        if best.is_none_or(|b| area < b.0) {
            best = Some((area, u, span));
        }
    }
    let (_, u, span) = best.ok_or_else(|| condition(format!("{name}: its face has no area")))?;
    let v = normal.cross(u);
    let border = s.get("border");
    let sides = [0, 1].map(|k| span[k + 2] - span[k] - 2.0 * border);
    if sides.iter().any(|w| *w <= 0.0) {
        return Err(condition(format!(
            "{name}: its border leaves nothing of the face"
        )));
    }
    let long = sides[0].max(sides[1]);
    let wanted = match s.get("cell") {
        own if own > 0.0 => own,
        _ => usual_cell(long),
    };
    let wanted = wanted.max(long / MOST_CELLS);
    let count = sides.map(|w| ((w / wanted).ceil() as usize).max(1));
    let corner = from + u * (span[0] + border) + v * (span[1] + border) + normal * s.get("over");
    let mut out = Sheet {
        name: name.to_owned(),
        corner,
        side: u,
        up: v,
        cell: [sides[0] / count[0] as f64, sides[1] / count[1] as f64],
        count,
        counts: Vec::new(),
    };
    let on_face = |i: usize| {
        let p = out.middle_of(i) - normal * s.get("over");
        tris.iter().any(|t| holds(t, normal, p))
    };
    let counts = (0..out.cells()).map(on_face).collect();
    out.counts = counts;
    if !out.is_sound() {
        return Err(condition(format!(
            "{name}: its border leaves nothing of the face"
        )));
    }
    Ok(out)
}

pub(super) fn sheets(job: &Job, bodies: &[BodyOf]) -> Result<Vec<Sheet>, AnalysisError> {
    let mut out = Vec::new();
    for p in placed(job, bodies, &LIGHT_PLANE) {
        for (i, (b, f)) in p.faces.iter().enumerate() {
            let name = match p.faces.len() {
                1 => p.name.clone(),
                _ => format!("{} ({})", p.name, i + 1),
            };
            let tris = triangles(bodies[*b].solid, *f);
            if !tris.is_empty() {
                out.push(sheet(&name, &tris, &p.settings)?);
            }
        }
    }
    Ok(out)
}

/// An eye with its name and its picture.
pub(super) struct Looks {
    pub(super) name: String,
    pub(super) eye: Eye,
    pub(super) view: View,
}

pub(super) fn eyes(job: &Job, bodies: &[BodyOf]) -> Result<Vec<Looks>, AnalysisError> {
    let of = |p: &Placed| {
        let s = &p.settings;
        let own = p.faces.iter().map(|(b, f)| triangles(bodies[*b].solid, *f));
        let own: Vec<[DVec3; 3]> = own.flatten().collect();
        let at = DVec3::new(s.get("x"), s.get("y"), s.get("z"));
        let along = middle(&own).0 - at;
        if !(along.length() > 1e-6) {
            let why = "stands in the middle of the face it looks at";
            return Err(condition(format!("{} {why}", p.name)));
        }
        let wide = s.count("pixels");
        Ok(Looks {
            name: p.name.clone(),
            eye: Eye {
                at,
                along,
                up: axis_of(s.chosen("up")),
            },
            view: View {
                wide: s.get("wide"),
                pixels: [wide, (2 * wide / 3).max(1)],
                each: 2,
            },
        })
    };
    let all = placed(job, bodies, &LIGHT_EYE);
    all.iter().filter(|p| !p.faces.is_empty()).map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn floor(wide: f64, deep: f64) -> Vec<[DVec3; 3]> {
        let p = [[0.0, 0.0], [wide, 0.0], [wide, deep], [0.0, deep]];
        let p = p.map(|[a, b]| DVec3::new(a, b, 10.0));
        vec![[p[0], p[1], p[2]], [p[0], p[2], p[3]]]
    }

    #[test]
    fn a_plane_over_a_floor_keeps_its_border() {
        let usual = Filled::usual(&LIGHT_PLANE).settings;
        let own = sheet("Table", &floor(5000.0, 3000.0), &usual).unwrap();
        let sides = [0, 1].map(|k| own.cell[k] * own.count[k] as f64);
        let mut sorted = sides;
        sorted.sort_by(f64::total_cmp);
        assert!((sorted[0] - 2000.0).abs() < 1e-6 && (sorted[1] - 4000.0).abs() < 1e-6);
        assert!((own.corner.z - 760.0).abs() < 1e-9);
        assert!(own.counts.iter().all(|c| *c));
        assert!((own.side.cross(own.up) - DVec3::Z).length() < 1e-12);
        // 0.2 * 5^lg 4 = 0.527 m.
        assert!((usual_cell(4000.0) - 527.0).abs() < 1.0);
        assert!(sheet("Table", &floor(900.0, 3000.0), &usual).is_err());
        // Half of the box about a triangle is no part of it.
        let half = [floor(5000.0, 3000.0)[0]];
        let own = sheet("Table", &half, &usual).unwrap();
        assert!(own.counts.contains(&false));
    }

    /// At noon by the sun on the middle line, north of the tropics, the sun
    /// stands in the south.
    #[test]
    fn the_sun_goes_round_with_the_part() {
        let sky = Filled::usual(&LIGHT_SKY).with("sun", 1e4).unwrap();
        let at = to_sun(&sky.settings, DVec3::Z);
        assert!(at.y < -0.6 && at.x.abs() < 0.1 && at.z > 0.6, "{at}");
        let turned = sky.with("turn", std::f64::consts::FRAC_PI_2).unwrap();
        // North is now -X, so the sun stands towards +X.
        let at = to_sun(&turned.settings, DVec3::Z);
        assert!(at.x > 0.6 && at.y.abs() < 0.1, "{at}");
    }
}
