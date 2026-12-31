// SPDX-License-Identifier: AGPL-3.0-or-later
//! What heat and forces did to a lens, from the results of other studies
//! (docs/design/optics.md, "Warm and bent"): faces that moved and bent, glass
//! of another index, and an index that is not the same everywhere.

use super::super::given::{condition, refused, Picked};
use super::found::Found;
use crate::analysis::SOLUTION;
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Fed, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_optics::glass::Heat;
use kangal_optics::lens::{even_places, Surface};
use kangal_optics::Bend;
use std::collections::BTreeSet;

/// 0 °C in K.
const ZERO: f64 = 273.15;
/// Degree of the polynomials that stand for a bent face, and for the
/// temperature over one.
const BENT: usize = 6;
const WARM: usize = 4;
/// Rings of places the thickness times the index is looked at.
const RINGS: usize = 8;

const NOWHERE: &str =
    "the other study does not say which faces its values stand on: compute it again";

/// The nodes of `face` in the fields `fed`.
fn nodes_on(fed: &Fed, bodies: &[BodyOf], (b, face): Picked) -> Result<Vec<usize>, AnalysisError> {
    let skin = &fed.fields.skin;
    if skin.faces.len() != skin.triangles.len() {
        return Err(condition(NOWHERE));
    }
    let range = match bodies[b].id {
        None => 0..skin.triangles.len(),
        Some(id) => {
            let own = fed.solution.bodies.iter().find(|s| s.body == id);
            match own {
                Some(s) => s.skin[0]..s.skin[1],
                None if fed.solution.bodies.is_empty() => 0..skin.triangles.len(),
                // It did not take part there: it stays as it is.
                None => 0..0,
            }
        }
    };
    let own = range.filter(|t| skin.faces[*t] as usize == face);
    let nodes: BTreeSet<u32> = own.flat_map(|t| skin.triangles[t]).collect();
    Ok(nodes.into_iter().map(|n| n as usize).collect())
}

/// The faces after `displacement` (mm).
pub(super) fn bend(found: &mut Found, job: &Job, bodies: &[BodyOf]) -> Result<bool, AnalysisError> {
    let Some(fed) = job.fed.iter().find(|f| f.input.what == SOLUTION) else {
        return Ok(false);
    };
    let fields: &Fields = &fed.fields;
    let moved = fields.steps.last().map(|s| &s.displacement);
    let moved = moved
        .filter(|d| d.len() == fields.skin.nodes.len())
        .ok_or_else(|| condition("the other study has no displacements: compute it again"))?;
    let axis = found.axis;
    for (s, met) in found.system.surfaces.iter_mut().zip(&found.met) {
        let mut places = Vec::new();
        for face in &met.faces {
            for n in nodes_on(fed, bodies, *face)? {
                places.push((axis.local(fields.skin.nodes[n]), axis.turned_in(moved[n])));
            }
            if !places.is_empty() {
                break;
            }
        }
        bend_one(s, &places);
    }
    Ok(true)
}

/// `places`: points of the face and how far each moved. The height of the
/// moved face over the old places is what light sees: a way along the face
/// counts by its slope.
fn bend_one(s: &mut Surface, places: &[(DVec3, DVec3)]) {
    let shift = s.moved.shift;
    let clear = s.clear;
    let height = |shape: &kangal_optics::surface::Profile, r: f64| shape.height_and_slope(r);
    let mut values = Vec::with_capacity(places.len());
    for (p, d) in places {
        let (x, y) = (p.x - shift.x, p.y - shift.y);
        let r = x.hypot(y);
        let Some((_, slope)) = height(&s.shape, r) else {
            continue;
        };
        let along = if r > 0.0 {
            (x * d.x + y * d.y) / r
        } else {
            0.0
        };
        values.push([x, y, d.z - slope * along]);
    }
    let Some(whole) = Bend::through(clear, BENT, &values) else {
        return;
    };
    // The way of the vertex and the change of the curvature go into the
    // surface itself, so that the focal length has them; the rest stays.
    let up = whole.at(0.0, 0.0);
    let e = 0.1 * clear;
    let around: f64 = [(e, 0.0), (-e, 0.0), (0.0, e), (0.0, -e)]
        .iter()
        .map(|(x, y)| whole.at(*x, *y) - up)
        .sum();
    let mut now = s.shape.clone();
    now.curvature += 0.5 * around / (e * e);
    for v in &mut values {
        let r = v[0].hypot(v[1]);
        let both = height(&s.shape, r).zip(height(&now, r));
        let Some((old, new)) = both else {
            // The new shape ends before the rim: all stays in the bend.
            s.moved.bend = Some(whole);
            return;
        };
        v[2] -= up + new.0 - old.0;
    }
    s.place += up;
    s.shape = now;
    s.moved.bend = Bend::through(clear, BENT, &values);
}

/// The glass at its temperatures. `nm`: where its change is taken.
pub(super) fn warm(
    found: &mut Found,
    job: &Job,
    bodies: &[BodyOf],
    nm: f64,
) -> Result<bool, AnalysisError> {
    let even = job.kelvin() - ZERO;
    for m in &mut found.system.media {
        m.celsius = if m.is_air() { m.celsius } else { even };
    }
    let given = job.warmth()?;
    if let Some((fed, kelvin)) = &given {
        if kelvin.len() != fed.fields.skin.nodes.len() {
            return Err(condition(
                "the other study has no temperatures: compute it again",
            ));
        }
        for i in 1..found.system.surfaces.len() {
            let Some(body) = found.met[i - 1].behind else {
                continue;
            };
            let sides = [i - 1, i].map(|k| warmth_on(found, fed, kelvin, bodies, (k, body)));
            let [front, back] = sides;
            warm_one(found, i, [front?, back?], nm)?;
        }
    }
    let mut unknown: BTreeSet<&str> = BTreeSet::new();
    for m in &found.system.media {
        let changed = given.is_some() || (m.celsius - kangal_optics::glass::ROOM).abs() > 1e-9;
        if changed && !m.is_air() && m.heat == Heat::Unknown {
            unknown.insert(&m.name);
        }
    }
    let notes: Vec<String> = unknown
        .iter()
        .map(|name| format!("how the index of {name} changes with heat is not known: it stays"))
        .collect();
    found.notes.extend(notes);
    Ok(given.is_some())
}

/// °C at places of surface `k` that lie on `body`.
fn warmth_on(
    found: &Found,
    fed: &Fed,
    kelvin: &[f64],
    bodies: &[BodyOf],
    (k, body): (usize, usize),
) -> Result<Vec<[f64; 3]>, AnalysisError> {
    let mut out = Vec::new();
    for face in found.met[k].faces.iter().filter(|f| f.0 == body) {
        for n in nodes_on(fed, bodies, *face)? {
            let p = found.axis.local(fed.fields.skin.nodes[n]);
            out.push([p.x, p.y, kelvin[n] - ZERO]);
        }
    }
    Ok(out)
}

/// The glass between surfaces `i` - 1 and `i`: its mean temperature, and
/// what its path is longer where it is warmer. Between the two faces the
/// temperature is taken as even along the axis.
fn warm_one(
    found: &mut Found,
    i: usize,
    sides: [Vec<[f64; 3]>; 2],
    nm: f64,
) -> Result<(), AnalysisError> {
    let surfaces = &found.system.surfaces;
    let clear = surfaces[i - 1].clear.min(surfaces[i].clear);
    let laid = sides.map(|v| Bend::through(clear, WARM, &v));
    let [Some(front), Some(back)] = laid else {
        return Ok(());
    };
    let places: Vec<[f64; 3]> = even_places(RINGS)
        .into_iter()
        .map(|[x, y]| {
            let (x, y) = (clear * x, clear * y);
            [x, y, 0.5 * (front.at(x, y) + back.at(x, y))]
        })
        .collect();
    let mean = places.iter().map(|p| p[2]).sum::<f64>() / places.len() as f64;
    let thick = (surfaces[i].place - surfaces[i - 1].place).abs();
    let medium = found.system.media[i].clone().at(mean);
    let by_heat = medium.index_by_heat(nm).map_err(refused)?;
    found.system.media[i] = medium;
    let longer = |[x, y, t]: [f64; 3]| [x, y, thick * by_heat * (t - mean)];
    let values: Vec<[f64; 3]> = places.into_iter().map(longer).collect();
    found.system.surfaces[i].moved.path =
        Bend::through(clear, WARM, &values).filter(|_| by_heat != 0.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_optics::surface::Profile;

    fn dome(radius: f64, clear: f64) -> Vec<DVec3> {
        let shape = Profile::sphere(radius);
        let of = |[x, y]: [f64; 2]| {
            let (x, y) = (clear * x, clear * y);
            DVec3::new(x, y, shape.height(x.hypot(y)).unwrap())
        };
        even_places(8).into_iter().map(of).collect()
    }

    #[test]
    fn a_lens_that_grows_evenly_gets_a_larger_radius() {
        let mut s = Surface::new(5.0, Profile::sphere(50.0), 10.0);
        let grown = 1e-3;
        // About the origin of the axis, the vertex at 5.
        let places: Vec<_> = dome(50.0, 10.0)
            .into_iter()
            .map(|p| {
                let p = p + 5.0 * DVec3::Z;
                (p, grown * p)
            })
            .collect();
        bend_one(&mut s, &places);
        assert!((s.place - 5.0 * (1.0 + grown)).abs() < 1e-7, "{}", s.place);
        assert!((s.shape.radius() / 50.0 - 1.0 - grown).abs() < 2e-5);
        let left = s.moved.bend.unwrap();
        let most = |x: f64| left.at(x, 0.0).abs();
        assert!(
            [0.0, 3.0, 6.0, 10.0]
                .into_iter()
                .map(most)
                .fold(0.0, kangal_field::larger)
                < 2e-6
        );
    }

    #[test]
    fn a_face_that_slides_along_itself_leans_by_its_slope() {
        let mut s = Surface::new(0.0, Profile::sphere(50.0), 10.0);
        let across = 1e-3 * DVec3::X;
        let places: Vec<_> = dome(50.0, 10.0).into_iter().map(|p| (p, across)).collect();
        bend_one(&mut s, &places);
        let bend = s.moved.bend.unwrap();
        // z(x - a) - z(x) = -a·z'(x).
        let slope = 6.0 / (50.0_f64 * 50.0 - 36.0).sqrt();
        assert!((bend.at(6.0, 0.0) + 1e-3 * slope).abs() < 1e-8);
        assert!(bend.at(0.0, 6.0).abs() < 1e-8);
    }
}
