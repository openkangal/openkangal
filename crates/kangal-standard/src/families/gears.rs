// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spur gears with involute teeth and toothed pulleys. Both are drawn as plain
//! discs, a gear with its teeth on demand
//! (docs/design/standard-parts.md section 9).

use crate::family::{About, Choice, Family, Group, Input, Refusal, Source, ThreadLook};
use crate::material::{ALUMINIUM, STEEL};
use crate::part::{Data, Dimension, Seat};
use crate::shape::{circle, Body, Outline, Shape};
use glam::DVec2;
use kangal_kernel::bspline::{BsplineCurve2, Interpolation};
use kangal_kernel::profile::Region;
use std::f64::consts::PI;

const fn input(key: &'static str, name: &'static str, length: bool, usual: f64) -> Input {
    Input {
        key,
        name,
        length,
        usual,
    }
}

const MODULE: Input = input("module", "Module", true, 2.0);
const TEETH: Input = input("teeth", "Teeth", false, 20.0);
const WIDTH: Input = input("width", "Width", true, 20.0);
const BORE: Input = input("bore", "Inner diameter", true, 10.0);
const MATE: Input = input("mate", "Teeth of the other gear", false, 40.0);
const PITCH: Input = input("pitch", "Pitch of the belt", true, 5.0);
const BELOW: Input = input("below", "From the pitch line to the teeth", true, 0.44);

/// Angle of the flanks, degrees.
const FLANK: f64 = 20.0;
/// Fewer teeth in touch than this run rough.
const SMOOTH: f64 = 1.2;
/// The curves of a region are numbered by what they are; that of the bore.
const HOLE: usize = 50;

pub static SPUR_GEAR: Gear = Gear {
    about: About {
        id: "spur_gear",
        name: "Spur gear",
        standard: "",
        group: Group::Gears,
        words: &["involute", "cog", "pinion", "wheel"],
        source: Source {
            compared: &["computed; tip and root of the usual profile from general knowledge"],
            to_check: &["da", "df"],
        },
    },
};

pub static TOOTHED_PULLEY: Pulley = Pulley {
    about: About {
        id: "toothed_pulley",
        name: "Toothed pulley",
        standard: "",
        group: Group::Gears,
        words: &["timing", "belt", "synchronous", "wheel"],
        source: Source {
            compared: &["computed from the pitch"],
            to_check: &["u", "da"],
        },
    },
};

pub struct Gear {
    about: About,
}

pub struct Pulley {
    about: About,
}

/// A whole number of teeth.
fn teeth(choice: &Choice, input: &Input) -> Result<f64, Refusal> {
    let z = choice.value(input);
    if z.fract() != 0.0 || !(6.0..=400.0).contains(&z) {
        return Err(Refusal::Value("There must be 6 to 400 whole teeth"));
    }
    Ok(z)
}

/// Width and bore of a disc whose rim ends at the diameter `floor`.
fn disc(choice: &Choice, floor: f64) -> Result<[f64; 2], Refusal> {
    let [width, bore] = [&WIDTH, &BORE].map(|i| choice.value(i));
    if width <= 0.0 {
        return Err(Refusal::Value("The width must be above zero"));
    }
    if !(bore > 0.0 && bore < 0.95 * floor) {
        return Err(Refusal::Value(
            "The bore must be above zero and leave a rim below the teeth",
        ));
    }
    Ok([width, bore])
}

fn with_bore(mut region: Region, bore: f64) -> Region {
    let mut hole = circle(DVec2::ZERO, 0.5 * bore).outer.reversed();
    hole.src = vec![HOLE];
    region.holes.push(hole);
    region
}

struct Teeth {
    module: f64,
    count: f64,
}

/// `tan a - a`: how far an involute has turned at the angle `a`.
fn turned(a: f64) -> f64 {
    a.tan() - a
}

impl Teeth {
    fn of(choice: &Choice) -> Result<Teeth, Refusal> {
        let module = choice.value(&MODULE);
        if !(0.1..=50.0).contains(&module) {
            return Err(Refusal::Value("The module must be 0.1 to 50 mm"));
        }
        let count = teeth(choice, &TEETH)?;
        Ok(Teeth { module, count })
    }

    /// Diameters: where they roll, of the tips, the roots and the base circle.
    fn pitch(&self) -> f64 {
        self.module * self.count
    }

    fn tip(&self) -> f64 {
        self.pitch() + 2.0 * self.module
    }

    fn root(&self) -> f64 {
        self.pitch() - 2.5 * self.module
    }

    fn base(&self) -> f64 {
        self.pitch() * FLANK.to_radians().cos()
    }

    /// Below this a tool cuts into the foot of the flank.
    fn is_undercut(&self) -> bool {
        self.count < 2.0 / FLANK.to_radians().sin().powi(2)
    }

    /// Half the angle a tooth takes at the radius `r`, on its flank.
    fn half(&self, r: f64) -> f64 {
        let own = (0.5 * self.base() / r).min(1.0).acos();
        0.5 * PI / self.count + turned(FLANK.to_radians()) - turned(own)
    }

    /// How many teeth are in touch with another gear, on the mean.
    fn in_touch(&self, other: &Teeth) -> f64 {
        let flank = FLANK.to_radians();
        let reach = |t: &Teeth| (0.25 * (t.tip().powi(2) - t.base().powi(2))).sqrt();
        let apart = 0.5 * (self.pitch() + other.pitch());
        (reach(self) + reach(other) - apart * flank.sin()) / (PI * self.module * flank.cos())
    }

    /// The outline with all teeth, the first on X. Curves of one kind have one
    /// number: foot 0 and 4, flank 1 and 3, tip 2, root 5.
    fn outline(&self) -> Result<Region, Refusal> {
        const POINTS: u32 = 12;
        let (root, tip) = (0.5 * self.root(), 0.5 * self.tip());
        let low = root.max(0.5 * self.base());
        if self.half(tip) <= 0.0 {
            return Err(Refusal::Value("So few teeth run out into a point"));
        }
        // Even steps of the angle the flank unrolls by.
        let base = 0.5 * self.base();
        let unrolled = |r: f64| ((r / base).powi(2) - 1.0).max(0.0).sqrt();
        let (from, to) = (unrolled(low), unrolled(tip));
        let flank: Vec<[f64; 2]> = (0..=POINTS)
            .map(|k| from + (to - from) * f64::from(k) / f64::from(POINTS))
            .map(|w| base * w.hypot(1.0))
            .map(|r| [r, self.half(r)])
            .collect();
        let step = 2.0 * PI / self.count;
        let at = |r: f64, a: f64| DVec2::new(r * a.cos(), r * a.sin());
        let mut kinds = Vec::new();
        let first = at(root, -self.half(low));
        let mut outline = Outline::start(first.x, first.y);
        let foot = low > root + 1e-9;
        for k in 0..self.count as u32 {
            let middle = step * f64::from(k);
            let side = |sign: f64| -> Vec<DVec2> {
                let points = flank.iter().map(|[r, half]| at(*r, middle + sign * half));
                points.collect()
            };
            let (up, mut down) = (side(-1.0), side(1.0));
            down.reverse();
            if foot {
                outline = outline.line(up[0].x, up[0].y);
                kinds.push(0);
            }
            outline = outline.spline(smooth(&up)?);
            outline = outline.arc([0.0; 2], true, down[0].x, down[0].y);
            outline = outline.spline(smooth(&down)?);
            kinds.extend([1, 2, 3]);
            if foot {
                let p = at(root, middle + self.half(low));
                outline = outline.line(p.x, p.y);
                kinds.push(4);
            }
            let next = at(root, middle + step - self.half(low));
            outline = outline.arc([0.0; 2], true, next.x, next.y);
            kinds.push(5);
        }
        let mut region = outline.region();
        region.outer.src = kinds;
        Ok(region)
    }
}

fn smooth(points: &[DVec2]) -> Result<BsplineCurve2, Refusal> {
    BsplineCurve2::interpolate(points, &Interpolation::default())
        .map_err(|e| Refusal::Shape(e.to_string()))
}

impl Family for Gear {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn inputs(&self, _size: &str) -> Vec<Input> {
        vec![MODULE, TEETH, WIDTH, BORE, MATE]
    }

    fn has_teeth(&self) -> bool {
        true
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let t = Teeth::of(choice)?;
        let [width, bore] = disc(choice, t.root())?;
        let mate = Teeth {
            module: t.module,
            count: teeth(choice, &MATE)?,
        };
        let name = format!(
            "{} - module {}, {} teeth, {width} wide, bore {bore}",
            self.about.name, t.module, t.count
        );
        let mut data = Data::new(name, STEEL, Seat::on(bore));
        let touch = t.in_touch(&mate);
        data.dimensions = vec![
            Dimension::new("m", "Module", t.module),
            Dimension::other("z", "Teeth", t.count, "-"),
            Dimension::new("dp", "Pitch diameter", t.pitch()),
            Dimension::new("da", "Diameter of the tips", t.tip()),
            Dimension::new("df", "Diameter of the roots", t.root()),
            Dimension::new("db", "Diameter of the base circle", t.base()),
            Dimension::new(
                "st",
                "Thickness of a tooth on the pitch circle",
                0.5 * PI * t.module,
            ),
            Dimension::new("w", "Width", width),
            Dimension::new("d1", "Bore", bore),
            Dimension::new(
                "a",
                "Distance to the axis of the other gear",
                0.5 * (t.pitch() + mate.pitch()),
            ),
            Dimension::other("e", "Teeth in touch with it", touch, "-"),
        ];
        if t.is_undercut() {
            data.notes
                .push("So few teeth are undercut at the foot; that is not drawn");
        }
        if touch < SMOOTH {
            data.notes
                .push("Too few teeth are in touch with the other gear to run smoothly");
        }
        Ok(data)
    }

    /// Plain: a disc of the pitch diameter, which weighs about as much and
    /// touches the other gear without reaching into it.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let t = Teeth::of(choice)?;
        let [width, bore] = disc(choice, t.root())?;
        let region = match choice.thread {
            ThreadLook::Cosmetic => circle(DVec2::ZERO, 0.5 * t.pitch()),
            ThreadLook::Modelled => t.outline()?,
        };
        let body = Body::plate(0, with_bore(region, bore), 0.0, width);
        Ok(Shape::new(body, Vec::new()))
    }
}

/// Diameters of a toothed pulley: of the pitch line in the belt, and outside.
fn belt(choice: &Choice) -> Result<[f64; 2], Refusal> {
    let [pitch, below] = [&PITCH, &BELOW].map(|i| choice.value(i));
    if !(1.0..=50.0).contains(&pitch) || !(0.0..0.5 * pitch).contains(&below) {
        return Err(Refusal::Value(
            "The pitch must be 1 to 50 mm, and its line less than half of it above the teeth",
        ));
    }
    let across = pitch * teeth(choice, &TEETH)? / PI;
    Ok([across, across - 2.0 * below])
}

impl Family for Pulley {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn inputs(&self, _size: &str) -> Vec<Input> {
        vec![PITCH, TEETH, WIDTH, BORE, BELOW]
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let [across, outside] = belt(choice)?;
        // The gaps between the teeth are about half a pitch deep.
        let [width, bore] = disc(choice, outside - choice.value(&PITCH))?;
        let [pitch, count, below] = [&PITCH, &TEETH, &BELOW].map(|i| choice.value(i));
        let name = format!(
            "{} - pitch {pitch}, {count} teeth, {width} wide, bore {bore}",
            self.about.name
        );
        let mut data = Data::new(name, ALUMINIUM, Seat::on(bore));
        data.dimensions = vec![
            Dimension::new("p", "Pitch", pitch),
            Dimension::other("z", "Teeth", count, "-"),
            Dimension::new("dp", "Pitch diameter", across),
            Dimension::new("da", "Outer diameter", outside),
            Dimension::new("w", "Width", width),
            Dimension::new("d1", "Bore", bore),
        ];
        if below > 0.0 {
            let name = "From the pitch line to the teeth";
            data.dimensions.push(Dimension::new("u", name, below));
        }
        data.notes
            .push("Drawn as a plain disc: the shape of the teeth depends on the kind of belt");
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let [_, outside] = belt(choice)?;
        let [width, bore] = disc(choice, outside - choice.value(&PITCH))?;
        let region = with_bore(circle(DVec2::ZERO, 0.5 * outside), bore);
        Ok(Shape::new(Body::plate(0, region, 0.0, width), Vec::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(count: f64) -> Teeth {
        Teeth { module: 2.0, count }
    }

    fn close(found: f64, wanted: f64) {
        assert!((found - wanted).abs() < 1e-6 * wanted, "{found} {wanted}");
    }

    #[test]
    fn a_gear_of_module_two_by_hand() {
        let t = of(20.0);
        close(t.pitch(), 40.0);
        close(t.tip(), 44.0);
        close(t.root(), 35.0);
        close(t.base(), 37.587_705);
        close(t.in_touch(&of(40.0)), 1.635_186);
        assert!(of(17.0).is_undercut() && !of(18.0).is_undercut());
    }

    /// On the pitch circle a tooth is as thick as the gap beside it, and the
    /// flank drawn goes through that place.
    #[test]
    fn a_tooth_is_as_thick_as_its_gap() {
        for count in [20.0, 60.0] {
            let t = of(count);
            let r = 0.5 * t.pitch();
            close(2.0 * t.half(r) * r, PI);
            let region = t.outline().unwrap();
            assert_eq!(region.outer.src.len(), region.outer.points.len());
            let area = region.outer.exact_area();
            let disc = |d: f64| PI / 4.0 * d * d;
            assert!(area > disc(t.root()) && area < disc(t.tip()));
            // Between them about as much as the plain disc has.
            assert!((area / disc(t.pitch()) - 1.0).abs() < 0.05, "{area}");
        }
    }

    #[test]
    fn a_pulley_by_its_pitch() {
        let choice = Choice::new("toothed_pulley", "").with("teeth", 60.0);
        close(belt(&choice).unwrap()[0], 95.492_966);
    }
}
