// SPDX-License-Identifier: AGPL-3.0-or-later
//! The chain of sizes behind a gap of a product (docs/design/tolerance-chain.md, "In
//! space"): what the constraints make of the sizes of the parts, over
//! `kangal_solve::rigid_chain`. The parts with other sizes are made elsewhere (the
//! workspace has their documents); here they are only elements in other places.

mod faces;
mod rooms;

pub use faces::{errors, FaceError, Way};

use crate::asm_constraint::{model_of, options, v3, ConstraintId, Element, ElementRef, Model};
use crate::asm_flexible::AsBuilt;
use crate::asm_sides::Side;
use crate::product::{ComponentId, Product};
use glam::DVec3;
use kangal_solve::rigid::RigidOptions;
use kangal_solve::rigid_chain::{Chain, Gauge, NoChain, State, Varied};
use rooms::Joint;

/// A gap of a product.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    pub product: &'a Product,
    pub built: AsBuilt<'a>,
    /// The sub-product whose components move, `None` the product itself.
    pub owner: Option<ComponentId>,
    pub from: &'a ElementRef,
    pub to: &'a ElementRef,
    /// The way across the gap from the first to the second, in the view's space;
    /// `None`: the angle between the two is asked for.
    pub way: Option<DVec3>,
}

/// What another size does.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Elements lie elsewhere: with the size smaller, and larger, in the view's space.
    Elements([Vec<(ElementRef, Element)>; 2]),
    /// The value of a constraint.
    Value(ConstraintId),
}

/// A size that is not exact.
#[derive(Clone, Debug, PartialEq)]
pub struct Changed {
    /// How far it was changed to either side.
    pub step: f64,
    pub what: What,
}

/// Why a gap has no chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The two are not of components that the constraints can place.
    Elements,
    /// The constraints do not hold: Update comes first.
    NotUpdated,
    /// Nothing holds this component in the way of the gap.
    Free(ComponentId),
    /// The two are parallel.
    Flat,
    /// This size, by its index, changes what a constraint is.
    Other(usize),
}

/// The chain of a gap.
#[derive(Clone, Debug)]
pub struct SpaceChain {
    chain: Chain,
    joints: Vec<Joint>,
    model: Bodies,
}

#[derive(Clone, Debug)]
struct Bodies {
    rigid: kangal_solve::rigid::Rigid,
    gauge: Gauge,
    components: Vec<ComponentId>,
}

impl Bodies {
    fn refused(&self, why: NoChain) -> Refused {
        match why {
            NoChain::Free(body) => Refused::Free(self.components[body]),
            NoChain::Flat => Refused::Flat,
            NoChain::Other(i) => Refused::Other(i),
        }
    }
}

/// Relations that are off by more than this do not hold, mm.
const HOLDS: f64 = 1e-6;

impl Asked<'_> {
    fn model(&self, built: &AsBuilt, product: &Product) -> Model {
        model_of(product, built, self.owner, &|_| true)
    }

    /// The gap in the bodies' own coordinates. `points`: where on the two it is
    /// measured, a place of each in the view's space.
    fn gauge(&self, built: &AsBuilt, bodies: &[ComponentId], points: [DVec3; 2]) -> Option<Gauge> {
        let sides = [self.from, self.to].map(|e| {
            let side = Side::of(self.product, &self.built, self.owner, bodies, e)?;
            Some((side, built.element(e)?))
        });
        let [Some((sa, a)), Some((sb, b))] = sides else {
            return None;
        };
        let Some(way) = self.way else {
            let of =
                |s: &Side, e: &Element| Some((s.body, v3(s.to_body.direction(e.direction()?))));
            return Some(Gauge::Angle {
                a: of(&sa, &a)?,
                b: of(&sb, &b)?,
            });
        };
        let through = |s: &Side, at: DVec3, n: DVec3| {
            (s.body, v3(s.to_body.point(at)), v3(s.to_body.direction(n)))
        };
        let at = |s: &Side, p: DVec3| (s.body, v3(s.to_body.point(p)));
        let along = |n: DVec3, way: DVec3| if n.dot(way) < 0.0 { -n } else { n };
        let (pa, pb) = (nearest(&a, points[0]), nearest(&b, points[1]));
        Some(match (a, b) {
            (Element::Plane { origin, normal }, _) => Gauge::Along {
                from: through(&sa, origin, along(normal, way)),
                to: at(&sb, pb),
            },
            // Seen from the second: the same length.
            (_, Element::Plane { origin, normal }) => Gauge::Along {
                from: through(&sb, origin, along(normal, -way)),
                to: at(&sa, pa),
            },
            _ => Gauge::Along {
                from: through(&sa, pa, way),
                to: at(&sb, pb),
            },
        })
    }
}

/// The place of `e` nearest to `p`; the one it is itself for a point.
fn nearest(e: &Element, p: DVec3) -> DVec3 {
    match *e {
        Element::Plane { origin, normal } => {
            let n = normal.normalize_or_zero();
            p - n * n.dot(p - origin)
        }
        Element::Line { origin, dir }
        | Element::Cylinder { origin, dir, .. }
        | Element::Cone {
            tip: origin, dir, ..
        } => {
            let d = dir.normalize_or_zero();
            origin + d * d.dot(p - origin)
        }
        Element::Point(p) | Element::Sphere { center: p, .. } => p,
        Element::Frame { origin, .. } => origin,
    }
}

impl SpaceChain {
    /// The chain of the gap `asked` for over the sizes `changed`.
    pub fn new(asked: &Asked, changed: &[Changed]) -> Result<SpaceChain, Refused> {
        let settings: RigidOptions = options();
        let model = asked.model(&asked.built, asked.product);
        let mut rigid = model.rigid;
        if rigid.analyse(&settings).residual > HOLDS || !rigid.solve(&settings).converged {
            return Err(Refused::NotUpdated);
        }
        let points = [asked.from, asked.to].map(|e| {
            let own = asked.built.element(e).map(|e| nearest(&e, DVec3::ZERO));
            faces::middle(&asked.built, e).or(own)
        });
        let [Some(a), Some(b)] = points else {
            return Err(Refused::Elements);
        };
        let gauge = asked.gauge(&asked.built, &model.bodies, [a, b]);
        let gauge = gauge.ok_or(Refused::Elements)?;
        let state = |product: &Product, elements: &[(ElementRef, Element)]| {
            let built = AsBuilt {
                changed: elements,
                ..asked.built
            };
            Some(State {
                relations: asked.model(&built, product).rigid.relations,
                gauge: asked.gauge(&built, &model.bodies, [a, b])?,
            })
        };
        let mut varied = Vec::with_capacity(changed.len());
        for (i, c) in changed.iter().enumerate() {
            let states = match &c.what {
                What::Elements(two) => two.each_ref().map(|e| state(asked.product, e)),
                What::Value(id) => [-1.0, 1.0].map(|side| {
                    let mut other = asked.product.clone();
                    let k = other.constraint_mut(*id)?;
                    let (path, _, v) = k.param()?;
                    k.set_param(path, v + side * c.step);
                    state(&other, &[])
                }),
            };
            let [Some(low), Some(high)] = states else {
                return Err(Refused::Other(i));
            };
            varied.push(Varied {
                step: c.step,
                states: [low, high],
            });
        }
        let joints = rooms::joints(asked, &model.bodies, &model.tagged, changed);
        let bodies = Bodies {
            rigid: rigid.clone(),
            gauge,
            components: model.bodies,
        };
        let chain = Chain::new(rigid, gauge, &varied, &settings);
        let chain = chain.map_err(|why| bodies.refused(why))?;
        Ok(SpaceChain {
            chain,
            joints,
            model: bodies,
        })
    }

    /// The gap in the model, mm or rad.
    pub fn value(&self) -> f64 {
        self.chain.value
    }

    /// How much it grows with each size.
    pub fn slopes(&self) -> &[f64] {
        &self.chain.slopes
    }

    /// The gap with every size off by so much.
    pub fn solved(&self, off: &[f64]) -> Option<f64> {
        self.chain.solved(off)
    }

    /// How many products can be drawn while someone waits.
    pub fn drawn(&self) -> usize {
        (400_000_000 / self.chain.work()).clamp(200, 10_000)
    }

    /// The constraints whose joints have room, or may have with these limits.
    pub fn joints(&self) -> impl Iterator<Item = ConstraintId> + '_ {
        self.joints.iter().map(|j| j.constraint)
    }

    /// How far the gap goes to either side when the parts are pushed to the bad side
    /// in their joints: with the sizes in their middle, and with the loosest ones.
    /// `sizes`: the lower and the upper deviation of each.
    pub fn play(&self, sizes: &[(f64, f64)]) -> Result<[f64; 2], Refused> {
        let rooms: Vec<_> = self.joints.iter().map(|j| j.room).collect();
        let reach = |of: &dyn Fn(f64, (f64, f64)) -> f64| {
            let play = |j: &Joint| {
                let own = j.grows.iter().zip(sizes).map(|(g, s)| of(*g, *s));
                (j.play + own.sum::<f64>()).max(0.0)
            };
            let plays: Vec<f64> = self.joints.iter().map(play).collect();
            let (rigid, gauge) = (&self.model.rigid, &self.model.gauge);
            kangal_solve::rigid_room::reach(rigid, gauge, &rooms, &plays, &options())
        };
        let middle = reach(&|g, (low, up)| g * (low + up) / 2.0);
        let most = reach(&|g, (low, up)| (g * low).max(g * up));
        let named = |why| self.model.refused(why);
        Ok([middle.map_err(named)?, most.map_err(named)?])
    }
}

#[cfg(test)]
mod tests;
