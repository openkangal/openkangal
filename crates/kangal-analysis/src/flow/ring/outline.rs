// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the room of a passage needs to know of the bodies, found by asking where
//! their material is: how large the wheel is, where its hub ends, which side of the
//! housing the fluid is on.

use super::super::skins::Skins;
use super::super::PER_MM;
use super::case::{Leaves, RingCase};
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::Walls;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Places asked over one passage, and steps along the axis and away from it.
const AROUND: usize = 16;
const STEPS: usize = 240;
/// A length that does not matter, over the radius of the wheel.
pub(super) const HAIR: f64 = 1e-4;
/// Under this part of the radius of the wheel there is no bore and no shaft.
const THIN: f64 = 0.03;

/// The axis with the way of the fluid along it, m.
#[derive(Clone, Copy, Debug)]
pub(super) struct Way {
    pub through: DVec3,
    /// Unit.
    pub on: DVec3,
    /// Where angles begin, and a quarter turn further.
    pub zero: DVec3,
    pub quarter: DVec3,
    /// The angle of one passage.
    pub pitch: f64,
}

impl Way {
    pub fn of(case: &RingCase) -> Result<Way, AnalysisError> {
        let axis = case.axis.try_normalize();
        let axis = axis.ok_or(AnalysisError::BadInput("the axis of the wheel"))?;
        let on = if case.along { axis } else { -axis };
        let zero = on.any_orthonormal_vector();
        Ok(Way {
            through: case.through * PER_MM,
            on,
            zero,
            quarter: on.cross(zero),
            pitch: TAU / f64::from(case.blades),
        })
    }

    pub fn at(&self, [q, r]: [f64; 2], angle: f64) -> DVec3 {
        let out = self.zero * angle.cos() + self.quarter * angle.sin();
        self.through + self.on * q + out * r
    }

    /// Along the axis, and away from it.
    pub fn flat(&self, p: DVec3) -> [f64; 2] {
        let v = p - self.through;
        let q = v.dot(self.on);
        [q, (v - self.on * q).length()]
    }

    pub fn angle(&self, p: DVec3) -> f64 {
        let v = p - self.through;
        v.dot(self.quarter).atan2(v.dot(self.zero))
    }
}

/// Of the housing.
#[derive(Clone, Debug)]
pub(super) struct Housing {
    pub ends: [f64; 2],
    /// Where the room can end in its material all along, and its largest radius, m.
    pub within: f64,
    pub far: f64,
    /// Its bore at either end.
    pub bores: [f64; 2],
    /// By steps along the axis the bore; infinite where it has no material.
    bore: Vec<f64>,
    /// The numbers of faces the fluid does not touch.
    outer: Vec<u32>,
}

impl Housing {
    /// Is `flat`, which is not in the material, outside of the housing? `face`: the
    /// nearest of its faces.
    pub fn is_beyond(&self, [q, r]: [f64; 2], face: u32) -> bool {
        self.outer.binary_search(&face).is_ok() && r > self.bore_at(q)
    }

    /// The larger bore of the two steps beside `q`.
    fn bore_at(&self, q: f64) -> f64 {
        let [low, high] = self.ends;
        let t = (q - low) / (high - low) * self.bore.len() as f64 - 0.5;
        let last = self.bore.len() - 1;
        let k = |t: f64| self.bore[(t.max(0.0) as usize).min(last)];
        k(t.floor()).max(k(t.ceil()))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Outline {
    /// The radius of the wheel, m.
    pub tip: f64,
    /// Where it begins and ends along the way of the fluid.
    pub ends: [f64; 2],
    /// The hole for its shaft, 0: none.
    pub bore: f64,
    /// The hub at either end of the wheel, 0: it runs out or is no hub.
    pub hub: [f64; 2],
    /// The largest hub between the blades.
    pub widest_hub: f64,
    /// Where the back of a wheel the fluid leaves outwards stands at its rim.
    pub floor: f64,
    pub housing: Option<Housing>,
}

/// Material of the wheel by place.
struct Wheel<'a> {
    walls: &'a dyn Walls,
    way: &'a Way,
}

impl Wheel<'_> {
    /// Is there material all around at this place?
    fn is_round(&self, flat: [f64; 2]) -> bool {
        (0..AROUND).all(|k| {
            let angle = self.way.pitch * (k as f64 + 0.37) / AROUND as f64;
            self.walls.nearest(self.way.at(flat, angle)).distance <= 0.0
        })
    }

    /// How far out the material that begins at `from` is whole all around.
    fn hub(&self, q: f64, from: f64, to: f64) -> f64 {
        let r = |k: usize| from + (to - from) * k as f64 / STEPS as f64;
        let whole = (0..=STEPS).take_while(|k| self.is_round([q, r(*k)])).last();
        whole.map_or(0.0, r)
    }
}

impl Outline {
    /// `turns` and `still`: the walls of the wheel and of the housing. `first`: the
    /// number of the first face of each body.
    pub fn find(
        case: &RingCase,
        way: &Way,
        skins: &Skins,
        turns: &dyn Walls,
        still: Option<&dyn Walls>,
        wall: impl Fn(usize, usize) -> Option<u32>,
    ) -> Result<Outline, AnalysisError> {
        let of = |stands: bool| {
            let all = skins.of_bodies.iter().zip(&case.still);
            all.filter(move |(_, s)| **s == stands)
                .flat_map(|(r, _)| skins.nodes[r[0][0]..r[0][1]].iter())
                .map(|n| way.flat(*n * PER_MM))
        };
        let mut tip = 0.0_f64;
        let mut bore = f64::MAX;
        let mut ends = [f64::MAX, f64::MIN];
        for [q, r] in of(false) {
            (tip, bore) = (tip.max(r), bore.min(r));
            ends = [ends[0].min(q), ends[1].max(q)];
        }
        if tip <= 0.0 || ends[1] <= ends[0] {
            return Err(AnalysisError::Condition(
                "no body turns: a housing alone has no blades".into(),
            ));
        }
        let hair = HAIR * tip;
        if bore < THIN * tip {
            bore = 0.0;
        }
        let wheel = Wheel { walls: turns, way };
        let from = if bore > 0.0 { bore + hair } else { hair };
        let length = ends[1] - ends[0];
        let hub = [ends[0] + 1e-2 * length, ends[1] - 1e-2 * length]
            .map(|q| wheel.hub(q, from, tip - hair))
            .map(|r| if r > THIN * tip { r } else { 0.0 });
        let widest_hub = (1..10)
            .map(|k| wheel.hub(ends[0] + 0.1 * length * f64::from(k), from, tip - hair))
            .filter(|r| *r < 0.98 * tip)
            .fold(0.0, kangal_field::larger);
        let floor = match case.leaves {
            Leaves::Along => ends[1],
            Leaves::Outwards => {
                let q = |k: usize| ends[1] - hair - (length - hair) * k as f64 / STEPS as f64;
                let solid = (0..=STEPS).take_while(|k| wheel.is_round([q(*k), 0.99 * tip]));
                // Without a back the wall stands right behind the blades.
                solid.last().map_or(ends[1] + 0.01 * tip, |k| q(k) + hair)
            }
        };
        let housing = match still {
            None => None,
            Some(walls) => {
                let nodes: Vec<[f64; 2]> = of(true).collect();
                let cut = case.cut.map(|c| c.map(|c| c * PER_MM));
                let mut own = Housing::find(way, walls, &nodes, cut)?;
                own.outer = outer_faces(&own, case, way, skins, wall);
                Some(own)
            }
        };
        Ok(Outline {
            tip,
            ends,
            bore,
            hub,
            widest_hub,
            floor,
            housing,
        })
    }
}

impl Housing {
    /// `cut`: where the room ends before the housing does, m.
    fn find(
        way: &Way,
        walls: &dyn Walls,
        nodes: &[[f64; 2]],
        cut: [Option<f64>; 2],
    ) -> Result<Housing, AnalysisError> {
        let ends = nodes.iter().fold([f64::MAX, f64::MIN], |e, n| {
            [e[0].min(n[0]), e[1].max(n[0])]
        });
        let ends = [
            cut[0].map_or(ends[0], |c| c.max(ends[0])),
            cut[1].map_or(ends[1], |c| c.min(ends[1])),
        ];
        if ends[1] <= ends[0] {
            return Err(AnalysisError::Condition(
                "the housing does not reach every row of blades".into(),
            ));
        }
        let far = nodes.iter().map(|n| n[1]).fold(0.0, kangal_field::larger);
        let solid =
            |q: f64, r: f64| walls.nearest(way.at([q, r], 0.37 * way.pitch)).distance <= 0.0;
        let place = |k: usize, of: f64| (k as f64 + 0.5) / STEPS as f64 * of;
        let mut bore = Vec::with_capacity(STEPS);
        let mut within = f64::INFINITY;
        for i in 0..STEPS {
            let q = ends[0] + place(i, ends[1] - ends[0]);
            let first = (0..STEPS).map(|k| place(k, far)).find(|r| solid(q, *r));
            bore.push(first.unwrap_or(f64::INFINITY));
            if first.is_some() {
                let last = (0..STEPS).rev().map(|k| place(k, far));
                within = last
                    .into_iter()
                    .find(|r| solid(q, *r))
                    .unwrap_or(far)
                    .min(within);
            }
        }
        if !within.is_finite() {
            return Err(AnalysisError::Condition(
                "the body that stands still is not round about the axis".into(),
            ));
        }
        Ok(Housing {
            ends,
            within,
            far,
            bores: [bore[0], bore[STEPS - 1]],
            bore,
            outer: Vec::new(),
        })
    }
}

/// The faces of the housing whose larger part looks away from the fluid.
fn outer_faces(
    own: &Housing,
    case: &RingCase,
    way: &Way,
    skins: &Skins,
    wall: impl Fn(usize, usize) -> Option<u32>,
) -> Vec<u32> {
    let step = 2.0 * (own.ends[1] - own.ends[0]) / STEPS as f64;
    let mut votes: BTreeMap<u32, f64> = BTreeMap::new();
    for (t, corners) in skins.triangles.iter().enumerate() {
        let body = skins.body[t] as usize;
        let stands = case.still.get(body).copied().unwrap_or(false);
        let Some(face) = wall(body, skins.faces[t] as usize).filter(|_| stands) else {
            continue;
        };
        let [a, b, c] = corners.map(|n| skins.nodes[n as usize] * PER_MM);
        let across = 0.5 * (b - a).cross(c - a);
        let beside = (a + b + c) / 3.0 + across.normalize_or_zero() * step;
        let [q, r] = way.flat(beside);
        let inside = (own.ends[0]..own.ends[1]).contains(&q);
        if !inside && case.cut.iter().any(|c| c.is_some()) {
            // Beside another row, or an end of the housing the room does not see.
            continue;
        }
        let sign = if inside && r > own.bore_at(q) {
            1.0
        } else {
            -1.0
        };
        *votes.entry(face).or_default() += sign * across.length();
    }
    (votes.into_iter())
        .filter(|(_, v)| *v > 0.0)
        .map(|(f, _)| f)
        .collect()
}
