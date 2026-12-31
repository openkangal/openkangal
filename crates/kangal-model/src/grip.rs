// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grips: arrows in the view that set a number of a dialog
//! (docs/design/grips.md). A command says where its grips stand; here is how
//! the ray through the cursor becomes a value, and how that value is made a
//! round one or caught on a face.

use crate::units::{NumberFormat, Quantity};
use glam::DVec3;
use kangal_kernel::geom::Ray;
use std::f64::consts::{PI, TAU};

pub mod places;

/// How near, in pixels, the arrow must come to something to catch on it, and
/// the least a step of the value moves it on the screen.
pub const NEAR: f64 = 8.0;

/// The sine of the angle to the view under which the ray through the cursor
/// says too little of the place on the arrow (10 degrees).
const EDGE_ON: f64 = 0.173_648_177_666_930_35;

/// What a grip moves on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// Along `dir` (unit) from `at`, where the value is 0.
    Line { at: DVec3, dir: DVec3 },
    /// Round `centre`: `x` (unit) is the direction of the value 0, `normal`
    /// (unit, square to it) the axis it turns about, right-handed. `radius`
    /// is where the grip is drawn.
    Circle {
        centre: DVec3,
        normal: DVec3,
        x: DVec3,
        radius: f64,
    },
    /// An arrow at `at` along `dir`: a click turns it round.
    Flip { at: DVec3, dir: DVec3 },
}

/// A grip of a command: the row of its dialog, and where it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub field: &'static str,
    pub way: Way,
    /// The value per millimetre along the line, or per radian of the circle.
    pub per: f64,
    /// What the value may be.
    pub range: (f64, f64),
}

impl Grip {
    pub fn line(field: &'static str, at: DVec3, dir: DVec3) -> Grip {
        Grip {
            field,
            way: Way::Line { at, dir },
            per: 1.0,
            range: (f64::NEG_INFINITY, f64::INFINITY),
        }
    }

    pub fn circle(
        field: &'static str,
        centre: DVec3,
        normal: DVec3,
        x: DVec3,
        radius: f64,
    ) -> Grip {
        Grip {
            field,
            way: Way::Circle {
                centre,
                normal,
                x,
                radius,
            },
            per: 1.0,
            range: (0.0, TAU),
        }
    }

    pub fn flip(field: &'static str, at: DVec3, dir: DVec3) -> Grip {
        Grip {
            way: Way::Flip { at, dir },
            ..Grip::line(field, at, dir)
        }
    }

    pub fn per(self, per: f64) -> Grip {
        Grip { per, ..self }
    }

    pub fn range(self, min: f64, max: f64) -> Grip {
        Grip {
            range: (min, max),
            ..self
        }
    }

    /// Whether every number of it can be used: a direction of no length or a
    /// value that does not move with the arrow makes no grip.
    pub fn is_sound(&self) -> bool {
        let unit = |v: DVec3| (v.length() - 1.0).abs() < 1e-6;
        let ways = match self.way {
            Way::Line { at, dir } | Way::Flip { at, dir } => at.is_finite() && unit(dir),
            Way::Circle {
                centre,
                normal,
                x,
                radius,
            } => {
                let square = normal.dot(x).abs() < 1e-6;
                centre.is_finite() && unit(normal) && unit(x) && square && radius > 0.0
            }
        };
        ways && self.per.is_finite() && self.per.abs() > 1e-9
    }

    /// Where its arrow head stands for `value`.
    pub fn head(&self, value: f64) -> DVec3 {
        match self.way {
            Way::Line { at, dir } => at + dir * (value / self.per),
            Way::Flip { at, .. } => at,
            Way::Circle { .. } => self.on_circle(value / self.per),
        }
    }

    /// The direction it moves in at `value`.
    pub fn heading(&self, value: f64) -> DVec3 {
        match self.way {
            Way::Line { dir, .. } | Way::Flip { dir, .. } => dir,
            Way::Circle { normal, x, .. } => {
                let (sin, cos) = (value / self.per).sin_cos();
                normal.cross(x) * cos - x * sin
            }
        }
    }

    fn on_circle(&self, angle: f64) -> DVec3 {
        let Way::Circle {
            centre,
            normal,
            x,
            radius,
        } = self.way
        else {
            return DVec3::ZERO;
        };
        let (sin, cos) = angle.sin_cos();
        centre + (x * cos + normal.cross(x) * sin) * radius
    }

    /// The value of a point of space: the nearest place on the line, the
    /// direction on the circle (the turn nearest to `near`).
    pub fn value_at(&self, p: DVec3, near: f64) -> Option<f64> {
        let t = match self.way {
            Way::Line { at, dir } => dir.dot(p - at),
            Way::Circle {
                centre, normal, x, ..
            } => {
                let last = near / self.per;
                last + wrap(angle_of(centre, normal, x, p)? - last)
            }
            Way::Flip { .. } => return None,
        };
        Some(self.per * t).filter(|v| v.is_finite())
    }

    /// The change of the value while the head moves by a millimetre.
    fn per_mm(&self) -> f64 {
        match self.way {
            Way::Circle { radius, .. } => self.per / radius,
            _ => self.per,
        }
    }
}

/// `a` taken into (-pi, pi].
pub fn wrap(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r > PI {
        r - TAU
    } else {
        r
    }
}

fn angle_of(centre: DVec3, normal: DVec3, x: DVec3, p: DVec3) -> Option<f64> {
    let v = p - centre;
    let (a, b) = (v.dot(x), v.dot(normal.cross(x)));
    (a.hypot(b) > 1e-9).then(|| b.atan2(a))
}

/// The place on the line `at + t dir` nearest to the ray; `None` when the
/// two are parallel.
pub fn along(at: DVec3, dir: DVec3, ray: &Ray) -> Option<f64> {
    let d = ray.dir.try_normalize()?;
    let w = at - ray.origin;
    let b = dir.dot(d);
    let q = 1.0 - b * b;
    (q > 1e-12).then(|| (b * d.dot(w) - dir.dot(w)) / q)
}

/// Where the ray meets the plane through `p` square to `normal`, in front of
/// the eye when there is one (`perspective`).
fn on_plane(p: DVec3, normal: DVec3, ray: &Ray, perspective: bool) -> Option<DVec3> {
    let b = normal.dot(ray.dir);
    if b.abs() < 1e-12 {
        return None;
    }
    let s = normal.dot(p - ray.origin) / b;
    (s > 0.0 || !perspective).then(|| ray.origin + ray.dir * s)
}

/// The cursor during a drag, as a front end reports it.
#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    /// From the eye through the cursor.
    pub ray: Ray,
    pub perspective: bool,
    /// The millimetres one pixel is at the grip.
    pub pixel: f64,
    /// How many pixels the cursor stands above where it was pressed.
    pub up: f64,
    /// Shift is held: no round steps and no catching.
    pub fine: bool,
}

/// How a drag reads the cursor, chosen at the press and kept.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reading {
    Ray,
    /// The circle is seen edge on: along its tangent where it was pressed.
    Tangent {
        at: DVec3,
        dir: DVec3,
    },
    /// The arrow points at the eye: up on the screen is more.
    Up,
}

/// A drag of a grip. The value goes from what it was by as much as the
/// cursor has moved, so nothing jumps at the press.
#[derive(Clone, Debug)]
pub struct Hold {
    pub grip: Grip,
    /// The value at the press.
    pub from: f64,
    reading: Reading,
    /// The place read last, and how far it is from that at the press.
    last: Option<f64>,
    moved: f64,
}

impl Hold {
    /// `None` for a grip that is clicked and not dragged.
    pub fn start(grip: Grip, value: f64, at: &Pointer) -> Option<Hold> {
        let view = at.ray.dir.try_normalize()?;
        let away = |d: DVec3| d.cross(view).length() >= EDGE_ON;
        let reading = match grip.way {
            Way::Flip { .. } => return None,
            Way::Line { dir, .. } => match away(dir) {
                true => Reading::Ray,
                false => Reading::Up,
            },
            Way::Circle { normal, .. } => {
                let dir = grip.heading(value);
                if normal.dot(view).abs() >= EDGE_ON {
                    Reading::Ray
                } else if away(dir) {
                    Reading::Tangent {
                        at: grip.head(value),
                        dir,
                    }
                } else {
                    Reading::Up
                }
            }
        };
        let mut hold = Hold {
            grip,
            from: value,
            reading,
            last: None,
            moved: 0.0,
        };
        hold.last = hold.read(at);
        Some(hold)
    }

    /// The place on the line, or the angle on the circle, under the cursor.
    fn read(&self, at: &Pointer) -> Option<f64> {
        let radius = match self.grip.way {
            Way::Circle { radius, .. } => radius,
            _ => 1.0,
        };
        match (self.reading, self.grip.way) {
            (Reading::Up, _) => Some(at.up * at.pixel / radius),
            (Reading::Tangent { at: p, dir }, _) => along(p, dir, &at.ray).map(|t| t / radius),
            (Reading::Ray, Way::Line { at: p, dir }) => along(p, dir, &at.ray),
            (
                Reading::Ray,
                Way::Circle {
                    centre, normal, x, ..
                },
            ) => {
                let p = on_plane(centre, normal, &at.ray, at.perspective)?;
                angle_of(centre, normal, x, p)
            }
            (Reading::Ray, Way::Flip { .. }) => None,
        }
    }

    /// The value under the cursor, not yet a round one. Where the cursor
    /// says nothing (past the horizon) the value stays.
    pub fn follow(&mut self, at: &Pointer) -> f64 {
        if let Some(now) = self.read(at) {
            if let Some(last) = self.last {
                let turns = matches!(self.grip.way, Way::Circle { .. });
                let by = now - last;
                self.moved += match turns && self.reading == Reading::Ray {
                    true => wrap(by),
                    false => by,
                };
            }
            self.last = Some(now);
        }
        self.from + self.grip.per * self.moved
    }
}

/// Something a grip on a line catches on: the value there, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Catch<T> {
    pub value: f64,
    pub what: T,
}

/// How a dragged value is made one a person would type.
#[derive(Clone, Copy, Debug)]
pub struct Rounding {
    pub format: NumberFormat,
    pub quantity: Quantity,
    /// The step in the shown unit; `None`: it follows the zoom.
    pub step: Option<f64>,
}

impl Rounding {
    /// `value` caught on the nearest of `catches`, else on a step, inside
    /// the range of `grip`; and which of them it was caught on.
    pub fn apply<T>(
        &self,
        grip: &Grip,
        value: f64,
        at: &Pointer,
        catches: &[Catch<T>],
    ) -> (f64, Option<usize>) {
        let pixel = (grip.per_mm() * at.pixel).abs();
        let (min, max) = grip.range;
        if !at.fine {
            let near = catches
                .iter()
                .enumerate()
                .map(|(i, c)| (i, c.value, (c.value - value).abs()))
                .filter(|(_, v, d)| *d <= NEAR * pixel && *v >= min && *v <= max)
                .min_by(|a, b| a.2.total_cmp(&b.2));
            if let Some((i, v, _)) = near {
                return (v, Some(i));
            }
        }
        let (f, q) = (&self.format, self.quantity);
        let shown = f.to_display(q, value);
        let round = if at.fine {
            Decade {
                mantissa: 1.0,
                exponent: -(f.decimals(q) as i32),
            }
            .nearest(shown)
        } else if let Some(step) = self.step {
            (shown / step).round() * step
        } else {
            step(pixel / f.factor(q).abs()).map_or(shown, |d| d.nearest(shown))
        };
        (f.from_display(q, round).clamp(min, max), None)
    }
}

/// A round number: 1, 2 or 5 times a power of ten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decade {
    pub mantissa: f64,
    pub exponent: i32,
}

impl Decade {
    pub fn value(self) -> f64 {
        self.times(1.0)
    }

    /// `n` of them, as near as a number typed by hand is: a division by a
    /// whole power of ten, not a product with a rounded tenth.
    fn times(self, n: f64) -> f64 {
        let k = n * self.mantissa;
        match self.exponent {
            e if e < 0 => k / 10f64.powi(-e),
            e => k * 10f64.powi(e),
        }
    }

    pub fn nearest(self, v: f64) -> f64 {
        self.times((v / self.value()).round())
    }
}

/// The smallest round step that moves the arrow by [`NEAR`] pixels at least,
/// where one pixel is `pixel` of the shown unit.
pub fn step(pixel: f64) -> Option<Decade> {
    let least = NEAR * pixel;
    if !(least.is_finite() && least > 0.0) {
        return None;
    }
    let e = least.log10().floor() as i32;
    [(1.0, e), (2.0, e), (5.0, e), (1.0, e + 1)]
        .map(|(mantissa, exponent)| Decade { mantissa, exponent })
        .into_iter()
        .find(|d| d.value() >= least * (1.0 - 1e-12))
}

#[cfg(test)]
mod tests;
