// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an eye sees of a lit scene: rays from it back along the light. A
//! mirror and glass send them on; a matt face shows the light the run found
//! there, over pi, so all light that came through lenses and over other walls
//! is in it; faces that shine and the sky show themselves. Lamps that are
//! points have no size and are not seen.

use super::colour::Colouring;
use super::glare::{daylight, place_of, unified, Bright};
use super::run::{facing, scattered, Lit};
use super::scene::{Finish, Met, Scene, Want};
use super::sky::Sky;
use super::source::{Pattern, Shape, Source};
use super::tree::Tree;
use crate::error::OpticsError;
use crate::random::Random;
use crate::surface::{mirrored, refracted, Ray};
use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, PI};

/// nm: glass bends all light as this.
const SEEN_AT: f64 = 555.0;
/// A ray from the eye meets so many faces at most.
const MEETINGS: usize = 200;
/// Weaker ones end.
const WEAK: f64 = 1e-3;
/// The view for the glare: so many pixels over half a turn, each looked at so
/// often along both sides.
const WIDE: usize = 181;
const TWICE: usize = 2;
/// What is brighter than so many times the mean glares.
const GLARES: f64 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub at: DVec3,
    /// Where it looks.
    pub along: DVec3,
    /// Upwards, about.
    pub up: DVec3,
}

/// A picture as a camera would take it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The angle over its width, rad.
    pub wide: f64,
    pub pixels: [usize; 2],
    /// Rays along each side of a pixel.
    pub each: usize,
}

#[derive(Clone, Debug)]
pub struct Seen {
    /// Row by row from the top, in cd/m² (the second value of each).
    pub picture: Vec<Colouring>,
    /// Light at the eye, lx.
    pub lux: f64,
    /// The mean brightness without what glares, cd/m².
    pub background: f64,
    pub brightest: f64,
    pub glaring: Vec<Bright>,
    pub unified: Option<f64>,
    pub daylight: f64,
}

/// A lamp whose faces can be seen.
struct Shining<'a> {
    pattern: &'a Pattern,
    /// cd/m² along the normal of a matt one: lm/m² over pi.
    level: f64,
    colour: Colouring,
}

struct Looking<'a> {
    scene: &'a Scene,
    lit: &'a Lit,
    lamps: Vec<Shining<'a>>,
    /// The triangles of all lamps, and the lamp of each.
    triangles: Vec<[DVec3; 3]>,
    of: Vec<usize>,
    tree: Tree,
    skies: Vec<(Sky, Colouring)>,
    /// What a coloured face reflects of white light.
    tints: Vec<f64>,
}

/// A colour of the brightness 1.
fn even(c: Colouring) -> Colouring {
    let y = c.xyz[1];
    match y > 0.0 {
        true => Colouring {
            xyz: c.xyz.map(|v| v / y),
        },
        false => Colouring { xyz: [1.0; 3] },
    }
}

fn area(all: &[[DVec3; 3]]) -> f64 {
    let one = |[a, b, c]: &[DVec3; 3]| 0.5 * (*b - *a).cross(*c - *a).length();
    all.iter().map(one).sum()
}

/// How bright a face that shines by `pattern` is under the angle `a` from its
/// normal, against a matt one of the same light. `turned` says in which half
/// plane the eye is, counted from a direction.
fn against_matt(pattern: &Pattern, a: f64, turned: impl Fn(DVec3) -> f64) -> f64 {
    // Close to the face its area seen goes to nothing.
    let cos = a.cos().max(1e-3);
    match pattern {
        Pattern::Matt => 1.0,
        // The intensity over that of a matt face, over the area seen.
        Pattern::Even => 0.5 / cos,
        Pattern::Cone(half) => {
            let half = half.min(FRAC_PI_2);
            let whole = 2.0 * (1.0 - half.cos());
            f64::from(u8::from(a <= half)) / (whole * cos)
        }
        Pattern::Table(points) => {
            let at = |x: f64| super::spectrum::between(points, x).max(0.0);
            const STEPS: usize = 180;
            let step = FRAC_PI_2 / STEPS as f64;
            let ring = |i: usize| {
                let x = step * (i as f64 + 0.5);
                at(x) * x.sin() * step
            };
            let whole = 2.0 * (0..STEPS).map(ring).sum::<f64>();
            if whole > 0.0 {
                at(a) / (whole * cos)
            } else {
                0.0
            }
        }
        Pattern::Measured { table, zero } => {
            PI * table.at(turned(*zero), a) / (table.lumens() * cos)
        }
        Pattern::Sky(_) | Pattern::Sun(_) => 0.0,
    }
}

impl<'a> Looking<'a> {
    fn new(scene: &'a Scene, sources: &'a [Source], lit: &'a Lit) -> Looking<'a> {
        let mut out = Looking {
            scene,
            lit,
            lamps: Vec::new(),
            triangles: Vec::new(),
            of: Vec::new(),
            tree: Tree::default(),
            skies: Vec::new(),
            tints: (0..scene.face_count())
                .map(|f| scene.tint_seen(f))
                .collect(),
        };
        for s in sources.iter().filter(|s| s.lumens > 0.0) {
            let colour = even(s.spectrum.colouring());
            match (&s.shape, &s.pattern) {
                (Shape::Faces(all), pattern) => {
                    // mm² in m².
                    let level = s.lumens / (PI * 1e-6 * area(all));
                    out.of.resize(out.of.len() + all.len(), out.lamps.len());
                    out.triangles.extend(all);
                    out.lamps.push(Shining {
                        pattern,
                        level,
                        colour,
                    });
                }
                (Shape::Into(_), Pattern::Sky(sky)) => out.skies.push((*sky, colour)),
                _ => {}
            }
        }
        out.tree = Tree::new(&out.triangles);
        out
    }

    /// The lamp seen along `ray` within `far`, cd/m².
    fn lamp(&self, ray: &Ray, far: f64) -> Colouring {
        let mut out = Colouring::default();
        let front = |t: usize| {
            let [a, b, c] = self.triangles[t];
            ray.along.dot((b - a).cross(c - a)) < 0.0
        };
        let hit = (self.tree).first(&self.triangles, ray, [1e-6, far + 1e-3], &front);
        let Some(hit) = hit else { return out };
        let [a, b, c] = self.triangles[hit.triangle];
        let normal = (b - a).cross(c - a).normalize_or(-ray.along);
        let lamp = &self.lamps[self.of[hit.triangle]];
        let to_eye = -ray.along;
        let angle = to_eye.dot(normal).clamp(-1.0, 1.0).acos();
        let turned = |zero: DVec3| {
            let flat = (zero - normal * zero.dot(normal)).try_normalize();
            let flat = flat.unwrap_or_else(|| normal.any_orthonormal_vector());
            to_eye.dot(flat.cross(normal)).atan2(to_eye.dot(flat))
        };
        let level = lamp.level * against_matt(lamp.pattern, angle, turned);
        out.add(lamp.colour.xyz, level);
        out
    }

    /// The matt light of the face at `met`, cd/m².
    fn matt(&self, met: &Met) -> Colouring {
        let shares = self.lit.grid.sharing(met.hit.triangle, met.hit.shares);
        let level: f64 = shares.iter().map(|(n, w)| self.lit.thrown[*n] * w).sum();
        let mut out = Colouring::default();
        out.add(even(self.lit.thrown_colours[met.face]).xyz, level / PI);
        out
    }

    /// What comes along `ray` against its direction, cd/m².
    fn seen(&self, mut ray: Ray, chance: &mut Random) -> Colouring {
        let mut out = Colouring::default();
        let mut left = 1.0;
        let mut inside = self.scene.body_at(ray.at);
        for _ in 0..MEETINGS {
            let want = inside.map_or(Want::Into, Want::Out);
            let met = self.scene.meet(&ray, want, [1e-6, f64::INFINITY]);
            if inside.is_none() {
                let far = met.map_or(f64::INFINITY, |m| m.hit.far);
                out.add(self.lamp(&ray, far).xyz, left);
            }
            let Some(met) = met else {
                if inside.is_none() {
                    for (sky, colour) in &self.skies {
                        out.add(colour.xyz, left * sky.luminance(ray.along));
                    }
                }
                return out;
            };
            if let Some(body) = inside {
                left *= self.scene.left_after(body, met.far);
                // Milk hides what is behind it by the light it throws aside.
                if let Some(milk) = self.scene.milk_of(body) {
                    left *= (-met.far / milk.free).exp();
                }
            }
            let (next, decides) = self.scene.behind(inside, &ray, &met);
            let towards = facing(met.normal, ray.along);
            let exact = mirrored(ray.along, met.normal);
            ray.at = met.at;
            match self.scene.finish(decides.face) {
                Finish::Opaque {
                    reflects,
                    mirror,
                    rough,
                } => {
                    out.add(self.matt(&decides).xyz, left);
                    left *= reflects * mirror * self.tints[decides.face];
                    ray.along = scattered(exact, towards, rough, chance);
                }
                Finish::Clear { coating, rough } => {
                    let behind = next.map(|n| n.body);
                    let n1 = self.scene.index(inside, SEEN_AT);
                    let n2 = self.scene.index(behind, SEEN_AT);
                    let cos = ray.along.dot(met.normal);
                    let shares = coating.shares(n1, n2, cos, SEEN_AT);
                    let draw = chance.part();
                    let on = refracted(ray.along, met.normal, n1, n2);
                    if draw >= shares.reflected + shares.passed {
                        return out;
                    }
                    match on.filter(|on| draw >= shares.reflected && on.dot(towards) < 0.0) {
                        Some(on) => {
                            inside = behind;
                            // A beam that gets narrower gets brighter.
                            left *= (n1 / n2).powi(2);
                            ray.along = scattered(on, -towards, rough, chance);
                        }
                        None => ray.along = scattered(exact, towards, rough, chance),
                    }
                }
            }
            if left < WEAK {
                return out;
            }
        }
        out
    }
}

/// Computes the rows of a picture on all threads.
fn rows<T: Send>(
    count: usize,
    row: &(dyn Fn(usize) -> T + Sync),
    go_on: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<T>, OpticsError> {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let next = AtomicUsize::new(0);
    let work = || {
        let mut own = Vec::new();
        loop {
            let i = next.fetch_add(1, Relaxed);
            if i >= count || !go_on() {
                return own;
            }
            own.push((i, row(i)));
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    let mut all = std::thread::scope(|scope| {
        // One is left for the window.
        let others = kangal_limits::threads().saturating_sub(2);
        let hands: Vec<_> = (0..others).map(|_| scope.spawn(work)).collect();
        let mut all = work();
        for h in hands {
            all.extend(h.join().expect("a row of the picture does not panic"));
        }
        all
    });
    #[cfg(target_arch = "wasm32")]
    let mut all = work();
    if all.len() < count {
        return Err(OpticsError::Stopped);
    }
    all.sort_unstable_by_key(|(i, _)| *i);
    Ok(all.into_iter().map(|r| r.1).collect())
}

/// Looks at the scene as `lit` found it. `go_on`: false stops it.
pub fn look(
    scene: &Scene,
    sources: &[Source],
    lit: &Lit,
    eye: &Eye,
    view: &View,
    seed: u64,
    go_on: &(dyn Fn() -> bool + Sync),
) -> Result<Seen, OpticsError> {
    let along = eye.along.try_normalize();
    let along = along.ok_or(OpticsError::Value("where the eye looks"))?;
    let up = (eye.up - along * eye.up.dot(along)).try_normalize();
    let up = up.unwrap_or_else(|| along.any_orthonormal_vector());
    let side = along.cross(up);
    let own = Looking::new(scene, sources, lit);
    let [wide, high] = view.pixels;
    let good = view.wide > 0.0 && view.wide < PI && wide > 0 && high > 0 && view.each > 0;
    if !good {
        return Err(OpticsError::Value("the angle of the picture"));
    }
    let pixel = 2.0 * (0.5 * view.wide).tan() / wide as f64;
    let mean = |chance: &mut Random, each: usize, ray: &dyn Fn([f64; 2]) -> Option<DVec3>| {
        let mut sum = Colouring::default();
        for k in 0..each * each {
            let at = [k % each, k / each].map(|i| (i as f64 + chance.part()) / each as f64);
            if let Some(to) = ray(at) {
                let seen = own.seen(Ray::new(eye.at, to), chance);
                sum.add(seen.xyz, 1.0 / (each * each) as f64);
            }
        }
        sum
    };
    let row = |r: usize| -> Vec<Colouring> {
        let mut chance = Random::row(seed, r as u64);
        let one = |c: usize| {
            let to = |[u, v]: [f64; 2]| {
                let x = pixel * (c as f64 + u - 0.5 * wide as f64);
                let y = pixel * (0.5 * high as f64 - r as f64 - v);
                Some(along + side * x + up * y)
            };
            mean(&mut chance, view.each, &to)
        };
        (0..wide).map(one).collect()
    };
    let picture = rows(high, &row, go_on)?.concat();

    // The half space before the eye: the distance from the middle is the angle.
    let step = PI / WIDE as f64;
    let place = |r: f64, c: f64| {
        let (x, y) = (step * c - FRAC_PI_2, FRAC_PI_2 - step * r);
        let angle = x.hypot(y);
        (angle < FRAC_PI_2).then(|| {
            let part = if angle > 1e-9 {
                angle.sin() / angle
            } else {
                1.0
            };
            (
                along * angle.cos() + (side * x + up * y) * part,
                part * step * step,
            )
        })
    };
    let row = |r: usize| -> Vec<f64> {
        let mut chance = Random::row(seed ^ 0x5eed, r as u64);
        let one = |c: usize| {
            let to = |[u, v]: [f64; 2]| Some(place(r as f64 + v, c as f64 + u)?.0);
            mean(&mut chance, TWICE, &to).xyz[1]
        };
        (0..WIDE).map(one).collect()
    };
    let levels = rows(WIDE, &row, go_on)?.concat();
    let of = |i: usize| place((i / WIDE) as f64 + 0.5, (i % WIDE) as f64 + 0.5);
    let places: Vec<Option<(DVec3, f64)>> = (0..levels.len()).map(of).collect();
    let places = &places[..];
    let cells = || {
        levels
            .iter()
            .zip(places)
            .filter_map(|(l, p)| Some((*l, (*p)?)))
    };
    let lux: f64 = cells().map(|(l, (to, w))| l * w * to.dot(along)).sum();
    let all: f64 = cells().map(|(l, (_, w))| l * w).sum();
    let round: f64 = cells().map(|(_, (_, w))| w).sum();
    let limit = GLARES * all / round;
    let mut glaring = Vec::new();
    let mut without = lux;
    for group in groups(&levels, WIDE, |i| levels[i] > limit && places[i].is_some()) {
        let (mut light, mut angle, mut towards) = (0.0, 0.0, DVec3::ZERO);
        for (to, w, l) in group.iter().filter_map(|i| {
            let (to, w) = places[*i]?;
            Some((to, w, levels[*i]))
        }) {
            light += l * w;
            angle += w;
            towards += to * (l * w);
            without -= l * w * to.dot(along);
        }
        glaring.push(Bright {
            luminance: light / angle,
            angle,
            place: place_of(towards.normalize_or(along), along, up),
        });
    }
    let background = (without / PI).max(0.0);
    Ok(Seen {
        picture,
        lux,
        background,
        brightest: levels.iter().copied().fold(0.0, kangal_field::larger),
        unified: unified(background, &glaring),
        daylight: daylight(lux, &glaring),
        glaring,
    })
}

/// The pixels `is_in` says, those that touch each other together.
fn groups(all: &[f64], wide: usize, is_in: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
    let mut open: Vec<bool> = (0..all.len()).map(is_in).collect();
    let mut out = Vec::new();
    for first in 0..open.len() {
        if !std::mem::take(&mut open[first]) {
            continue;
        }
        let mut group = vec![first];
        let mut at = 0;
        while let Some(i) = group.get(at).copied() {
            at += 1;
            let (r, c) = (i / wide, i % wide);
            for y in r.saturating_sub(1)..=(r + 1).min(all.len() / wide - 1) {
                for x in c.saturating_sub(1)..=(c + 1).min(wide - 1) {
                    let next = y * wide + x;
                    if std::mem::take(&mut open[next]) {
                        group.push(next);
                    }
                }
            }
        }
        out.push(group);
    }
    out
}

#[cfg(test)]
#[path = "eye_tests.rs"]
mod tests;
