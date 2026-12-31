// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cut through the plies along a line on the skin (docs/design/composites.md,
//! "Section").

use crate::area::Side;
use crate::error::LayupError;
use crate::sample::{Laid, Sample};
use crate::skin::Spot;
use glam::DVec3;

/// Places looked at along the line; ends between them are found by halving.
const PLACES: f64 = 200.0;
const HALVINGS: usize = 30;

/// A stretch of a ply in the section.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub ply: usize,
    pub along: Vec<Place>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Along the line, mm.
    pub at: f64,
    /// Lower and upper side above the skin, mm.
    pub z: [f64; 2],
    pub spot: Spot,
}

impl Place {
    /// Its lower and upper side in space, the thickness `times` as large.
    pub fn sides(&self, times: f64) -> [DVec3; 2] {
        self.z
            .map(|z| self.spot.point + self.spot.normal * (times * z))
    }
}

fn same(a: &Sample, b: &Sample) -> bool {
    let plies = |s: &Sample| s.layers.iter().map(|l| l.ply).collect::<Vec<_>>();
    plies(a) == plies(b)
}

/// The bands of all plies along `line`, in the order of the plies.
pub fn section(laid: &Laid, line: &Side) -> Result<Vec<Band>, LayupError> {
    let step = line.length() / PLACES;
    if !(step > 0.0) {
        return Err(LayupError::NoArea);
    }
    let mut bands: Vec<Band> = Vec::new();
    let mut open: Vec<Band> = Vec::new();
    let add = |open: &mut Vec<Band>, bands: &mut Vec<Band>, at: f64, s: &Sample| {
        // What is not there any more has ended.
        let gone = |b: &Band| s.layers.iter().all(|l| l.ply != b.ply);
        let (ended, on): (Vec<Band>, Vec<Band>) = open.drain(..).partition(|b| gone(b));
        bands.extend(ended);
        *open = on;
        for l in &s.layers {
            let place = Place {
                at,
                z: l.z,
                spot: s.spot,
            };
            match open.iter_mut().find(|b| b.ply == l.ply) {
                Some(b) => b.along.push(place),
                None => open.push(Band {
                    ply: l.ply,
                    along: vec![place],
                }),
            }
        }
    };
    let mut before = laid.sample(line.start())?;
    let mut gone = 0.0;
    add(&mut open, &mut bands, gone, &before);
    for w in line.points.windows(2) {
        let long = w[0].distance(w[1]);
        let sample = |share: f64| laid.sample(laid.skin.at(w[0].lerp(w[1], share), None).point);
        let count = (long / step).ceil().max(1.0) as usize;
        for k in 1..=count {
            let (from, to) = ((k - 1) as f64 / count as f64, k as f64 / count as f64);
            let next = sample(to)?;
            if !same(&before, &next) {
                let (mut low, mut high) = (from, to);
                for _ in 0..HALVINGS {
                    let middle = 0.5 * (low + high);
                    match same(&before, &sample(middle)?) {
                        true => low = middle,
                        false => high = middle,
                    }
                }
                add(&mut open, &mut bands, gone + low * long, &sample(low)?);
                add(&mut open, &mut bands, gone + high * long, &sample(high)?);
            }
            add(&mut open, &mut bands, gone + to * long, &next);
            before = next;
        }
        gone += long;
    }
    bands.extend(open);
    bands.sort_by(|a, b| {
        let start = |b: &Band| b.along[0].at;
        a.ply.cmp(&b.ply).then(start(a).total_cmp(&start(b)))
    });
    Ok(bands)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area::Area;
    use crate::rosette::Rosette;
    use crate::test_skins::{carbon, close, plate, rectangle, skin, v};
    use crate::zones::LaidPly;
    use kangal_composite::Layer;

    #[test]
    fn a_ply_in_the_middle_lifts_the_one_above_it() {
        let s = skin(&plate(200.0, 50.0));
        let whole = Area::whole(&s, 0.01).unwrap();
        let areas = [
            whole.clone(),
            rectangle(&s, [70.3, 130.0], [0.0, 50.0]),
            whole,
        ];
        let ply = |area| LaidPly {
            layer: Layer::new(0, 0.0),
            area,
        };
        let plies = areas.map(ply);
        let laid = Laid {
            skin: &s,
            plies: &plies,
            materials: &[carbon()],
            rosette: &Rosette::Direction(DVec3::X),
            cloths: &[],
            thicker_by_shear: false,
            slant: 0.0,
        };
        let line = Side {
            points: vec![v(0.0, 20.0, 0.0), v(200.0, 20.0, 0.0)],
        };
        let own = section(&laid, &line).unwrap();
        assert_eq!(own.iter().map(|b| b.ply).collect::<Vec<_>>(), [0, 1, 2]);
        let ends = [own[1].along[0].at, own[1].along[own[1].along.len() - 1].at];
        close(ends[0], 70.3, 1e-3);
        close(ends[1], 130.0, 1e-3);
        // Lengths times thicknesses are the cut area of the plies.
        let area = |b: &Band| -> f64 {
            let each = b.along.windows(2);
            each.map(|w| (w[1].at - w[0].at) * (w[0].z[1] - w[0].z[0]))
                .sum()
        };
        let all: f64 = own.iter().map(area).sum();
        close(all, 0.25 * (200.0 + 59.7 + 200.0), 1e-3);
        let height = |x: f64| {
            let near = |p: &&Place| (p.at - x).abs() < 0.51;
            own[2].along.iter().find(near).unwrap().z[1]
        };
        close(height(20.0), 0.5, 1e-12);
        close(height(100.0), 0.75, 1e-12);
        let [low, high] = own[2].along[0].sides(10.0);
        assert_eq!((low, high), (v(0.0, 20.0, 2.5), v(0.0, 20.0, 5.0)));
    }
}
