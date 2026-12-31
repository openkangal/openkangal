// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bladed wheel in the terms a designer sets: diameters, widths, blade
//! angles, thicknesses (docs/design/bladed-wheel.md). [`WheelSpec::wheel`]
//! turns them into the flow path, the blades and the turned bodies.
//!
//! Lengths in mm, angles in radians. The wheel stands with its back on
//! z = 0, its front at the larger z. A radial wheel has its eye in front and
//! its rim at the back whichever way the flow runs; an axial one is passed
//! from the front to the back. A diffuser is flat: its flow runs outwards
//! between two plates, from the vanes' edge `front_tip` to `back_tip`; the
//! plates reach from `front_hub` to `back_hub`.

use crate::blade::camber::CamberSpec;
use crate::blade::{
    Angles, BladeShape, Camber, Course, Fibre, Load, Loaded, Meridian, Middle, Section, Skin,
    Stacking, Still, Tail, Thickness, Wall,
};
use crate::shaping::change::Change;
use crate::shaping::Shaping;
use crate::wheel::{self, Built, Outer, Row, Turned, Wheel, WheelError};
use glam::DVec2;
use kangal_kernel::geom::Mesh;
use serde::{Deserialize, Serialize};
use std::fmt::Debug;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WheelKind {
    #[default]
    RadialCompressor,
    RadialTurbine,
    AxialTurbine,
    GuideVanes,
    AxialFan,
    Pump,
    /// The standing vanes around a radial compressor wheel.
    Diffuser,
}

impl WheelKind {
    pub const ALL: [WheelKind; 7] = [
        WheelKind::RadialCompressor,
        WheelKind::RadialTurbine,
        WheelKind::AxialTurbine,
        WheelKind::GuideVanes,
        WheelKind::AxialFan,
        WheelKind::Pump,
        WheelKind::Diffuser,
    ];

    /// Where the fluid has no whirl, for blades shaped by their load.
    fn still(self) -> Still {
        match self {
            WheelKind::RadialCompressor
            | WheelKind::AxialFan
            | WheelKind::Pump
            | WheelKind::RadialTurbine => Still::Front,
            WheelKind::AxialTurbine => Still::Back,
            WheelKind::GuideVanes | WheelKind::Diffuser => Still::Blades,
        }
    }

    /// The blades end on the rim of a disc.
    pub fn radial(self) -> bool {
        matches!(
            self,
            WheelKind::RadialCompressor | WheelKind::RadialTurbine | WheelKind::Pump
        )
    }

    /// How the angles of the front and the back edge turn the camber, with
    /// the flow from front to back and the rotation positive: blades that
    /// drive the flow lean back, those it drives turn it the other way.
    fn senses(self) -> [f64; 2] {
        match self {
            WheelKind::RadialCompressor | WheelKind::AxialFan | WheelKind::Pump => [-1.0, -1.0],
            WheelKind::AxialTurbine => [1.0, -1.0],
            WheelKind::GuideVanes | WheelKind::RadialTurbine | WheelKind::Diffuser => [1.0, 1.0],
        }
    }
}

/// The hub and the casing line, and where the blades start and end on each.
pub(crate) type Path = [(Meridian, [f64; 2]); 2];

/// How the lines from the hub to the tip of a blade run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fibres {
    #[default]
    Free,
    Straight,
    Radial,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WheelSpec {
    pub kind: WheelKind,
    /// Turns clockwise seen from the front.
    pub clockwise: bool,
    /// Diameters of the flow path at the front: hub and casing.
    pub front_hub: f64,
    pub front_tip: f64,
    /// The same at the back. A radial wheel's rim has the one diameter
    /// `back_tip`, and `back_hub` is not used.
    pub back_hub: f64,
    pub back_tip: f64,
    /// Width of the flow path at the rim of a radial wheel.
    pub width: f64,
    /// Length along the axis: of the blades of a radial wheel, of the hub
    /// of an axial one.
    pub length: f64,
    /// Length of an axial blade along the axis, at the hub and at the tip.
    pub chords: [f64; 2],
    pub blades: u32,
    /// Part of the blade length at which a splitter between every two full
    /// blades starts; 0 without splitters.
    pub splitters: f64,
    /// Blade angles from the direction of the flow path at the hub, half
    /// way and at the tip, positive the way this kind of wheel turns.
    pub front_angles: [f64; 3],
    pub back_angles: [f64; 3],
    /// Largest thickness at the hub and at the tip.
    pub thickness: [f64; 2],
    /// Thickness at the leading and the trailing edge over the largest.
    pub edges: [f64; 2],
    /// Where along the blade it is thickest.
    pub thickest_at: f64,
    /// Length of the elliptic edges in half thicknesses; 1 is round.
    pub nose: f64,
    pub fibres: Fibres,
    /// Where the sections are lined up (0 front, 1 back) and the lean of
    /// that line.
    pub stacking: f64,
    pub lean: f64,
    /// Turns more towards the front (up to 1) or the back (down to -1).
    pub loading: f64,
    pub fillet: f64,
    /// Gap between free tips and the casing.
    pub clearance: f64,
    /// Thickness of a ring around the blades (the cover of a closed wheel);
    /// 0: the tips are free.
    pub ring: f64,
    pub bore: f64,
    /// Thickness of a radial wheel's disc at its rim.
    pub disc: f64,
    /// How far the hub of a radial wheel stands out before the blades.
    pub boss: f64,
    /// The thickness of a known section instead of the typed one.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub section: Section,
    /// How the angles run from the front to the back.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub middle: Middle,
    /// Changes of the curves by hand.
    #[serde(default, skip_serializing_if = "Shaping::is_none")]
    pub hand: Shaping,
}

fn is_usual<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn deg(v: [f64; 3]) -> [f64; 3] {
    v.map(f64::to_radians)
}

impl WheelSpec {
    /// A sound wheel of each kind to start from.
    pub fn preset(kind: WheelKind) -> WheelSpec {
        let radial = WheelSpec {
            kind,
            clockwise: false,
            front_hub: 13.0,
            front_tip: 47.0,
            back_hub: 13.0,
            back_tip: 66.0,
            width: 4.3,
            length: 24.5,
            chords: [10.0, 10.0],
            blades: 7,
            splitters: 0.38,
            front_angles: deg([28.0, 50.0, 62.0]),
            back_angles: deg([35.0; 3]),
            thickness: [1.4, 0.7],
            edges: [1.0, 1.0],
            thickest_at: 0.5,
            nose: 2.0,
            fibres: Fibres::Free,
            stacking: 1.0,
            lean: 0.0,
            loading: 0.0,
            fillet: 0.8,
            clearance: 0.3,
            ring: 0.0,
            bore: 6.0,
            disc: 2.5,
            boss: 4.0,
            section: Section::Typed,
            middle: Middle::Angles,
            hand: Shaping::default(),
        };
        let axial = WheelSpec {
            front_hub: 40.4,
            front_tip: 66.0,
            back_hub: 40.4,
            back_tip: 66.0,
            length: 12.0,
            chords: [9.5, 9.0],
            blades: 21,
            splitters: 0.0,
            front_angles: deg([44.0, 17.0, -10.0]),
            back_angles: deg([39.0, 47.0, 53.0]),
            thickness: [2.0, 1.2],
            edges: [0.5, 0.35],
            thickest_at: 0.3,
            nose: 1.0,
            stacking: 0.5,
            fillet: 0.6,
            ..radial.clone()
        };
        match kind {
            WheelKind::RadialCompressor => radial,
            WheelKind::RadialTurbine => WheelSpec {
                front_tip: 48.0,
                front_hub: 16.0,
                width: 6.0,
                length: 24.0,
                blades: 11,
                splitters: 0.0,
                front_angles: deg([25.0, 48.0, 58.0]),
                back_angles: [0.0; 3],
                thickness: [2.0, 1.0],
                nose: 1.0,
                ..radial
            },
            WheelKind::AxialTurbine => axial,
            WheelKind::GuideVanes => WheelSpec {
                length: 14.0,
                chords: [11.0, 11.0],
                blades: 15,
                front_angles: [0.0; 3],
                back_angles: deg([61.0, 54.0, 48.0]),
                thickness: [2.0, 2.2],
                clearance: 0.0,
                ring: 2.5,
                bore: 35.0,
                ..axial
            },
            WheelKind::AxialFan => WheelSpec {
                front_hub: 80.0,
                front_tip: 200.0,
                back_hub: 80.0,
                back_tip: 200.0,
                length: 36.0,
                chords: [28.0, 20.0],
                blades: 9,
                front_angles: deg([54.0, 67.0, 72.0]),
                back_angles: deg([20.0, 57.0, 66.0]),
                thickness: [4.0, 2.5],
                fillet: 2.0,
                clearance: 1.0,
                bore: 20.0,
                ..axial
            },
            WheelKind::Pump => WheelSpec {
                front_hub: 30.0,
                front_tip: 86.0,
                back_tip: 200.0,
                width: 14.0,
                length: 34.0,
                blades: 6,
                splitters: 0.0,
                front_angles: deg([45.0, 63.0, 70.0]),
                back_angles: deg([65.0; 3]),
                thickness: [4.0, 4.0],
                nose: 2.0,
                fillet: 2.0,
                clearance: 0.0,
                ring: 4.0,
                bore: 20.0,
                disc: 5.0,
                boss: 6.0,
                ..radial
            },
            WheelKind::Diffuser => WheelSpec {
                front_hub: 67.5,
                front_tip: 72.6,
                back_tip: 99.0,
                back_hub: 104.0,
                blades: 15,
                splitters: 0.0,
                front_angles: deg([68.0; 3]),
                back_angles: deg([48.0; 3]),
                // Thin where the flow meets them, wedges behind.
                thickness: [2.0, 2.0],
                edges: [0.4, 0.9],
                thickest_at: 0.7,
                nose: 2.0,
                stacking: 0.0,
                fillet: 0.4,
                clearance: 0.0,
                bore: 0.0,
                boss: 0.0,
                ..radial
            },
        }
    }

    /// Whether every value is usable; the name of the first that is not.
    fn check(&self) -> Result<(), WheelError> {
        let bad = |name| Err(WheelError::BadValue(name));
        let all = [
            ("front_hub", self.front_hub),
            ("front_tip", self.front_tip),
            ("back_tip", self.back_tip),
            ("length", self.length),
            ("thickness", self.thickness[0]),
            ("thickness", self.thickness[1]),
            ("nose", self.nose),
        ];
        for (name, v) in all {
            if !(v.is_finite() && v > 1e-3 && v < 1e5) {
                return bad(name);
            }
        }
        for (name, v) in [
            ("fillet", self.fillet),
            ("clearance", self.clearance),
            ("ring", self.ring),
            ("bore", self.bore),
        ] {
            if !(v.is_finite() && v >= 0.0) {
                return bad(name);
            }
        }
        let angles = self.front_angles.iter().chain(&self.back_angles);
        if angles.into_iter().any(|a| !a.is_finite() || a.abs() > 1.48) {
            return bad("angles");
        }
        if self.front_tip <= self.front_hub {
            return bad(if self.flat() { "plates" } else { "front_tip" });
        }
        if !(3..=200).contains(&self.blades) {
            return bad("blades");
        }
        if !(0.0..0.9).contains(&self.splitters) {
            return bad("splitters");
        }
        if !(0.1..=0.9).contains(&self.thickest_at) {
            return bad("thickest_at");
        }
        if self.edges.iter().any(|e| !(0.05..=1.0).contains(e)) {
            return bad("edges");
        }
        if !(0.0..=1.0).contains(&self.stacking) || self.lean.abs() > 1.2 {
            return bad("lean");
        }
        if self.loading.abs() > 1.0 {
            return bad("loading");
        }
        if let Middle::Loaded { hub, tip } = &self.middle {
            if !(hub.is_sound() && tip.is_sound()) {
                return bad("load");
            }
        }
        if self.flat() {
            if self.back_tip <= self.front_tip || self.back_hub <= self.back_tip {
                return bad("plates");
            }
            if !(self.width > 1e-3 && self.width.is_finite()) {
                return bad("width");
            }
            if !(self.disc > 1e-3 && self.disc.is_finite()) {
                return bad("disc");
            }
        } else if self.kind.radial() {
            if self.back_tip <= self.front_tip {
                return bad("back_tip");
            }
            if !(self.width > 1e-3 && self.width < self.length) {
                return bad("width");
            }
            if !(self.disc > 1e-3 && self.disc.is_finite()) {
                return bad("disc");
            }
            if !(self.boss.is_finite() && self.boss >= 0.0) {
                return bad("boss");
            }
            if self.bore >= self.front_hub {
                return bad("bore");
            }
        } else {
            if self.back_hub <= 1e-3 || self.back_tip <= self.back_hub {
                return bad("back_hub");
            }
            if self.bore >= self.front_hub.min(self.back_hub) {
                return bad("bore");
            }
            if self.chords.iter().any(|c| !(*c > 1e-3 && *c < self.length)) {
                return bad("chords");
            }
        }
        Ok(())
    }

    /// The flow runs outwards between two plates.
    fn flat(&self) -> bool {
        self.kind == WheelKind::Diffuser
    }

    /// The lines of the two plates of a diffuser, from the inside out.
    fn plates(&self) -> Path {
        let [inner, outer] = [self.front_hub, self.back_hub].map(|d| d / 2.0);
        let along = |d: f64| (d / 2.0 - inner) / (outer - inner);
        let vanes = [along(self.front_tip), along(self.back_tip)];
        [self.disc, self.disc + self.width].map(|z| {
            let line = Meridian::line(DVec2::new(inner, z), DVec2::new(outer, z));
            (line, vanes)
        })
    }

    /// The outline of the hub from the end of its wall on.
    fn hub_outline(&self, hub: &Meridian) -> Vec<DVec2> {
        if self.flat() {
            let below = |t: f64| DVec2::new(hub.point(t).x, 0.0);
            return vec![below(1.0), below(0.0)];
        }
        let radial = self.kind.radial();
        let front = hub.point(0.0).y;
        let bore = self.bore / 2.0;
        let top = if radial {
            front.max(self.disc + self.length + self.boss)
        } else {
            front
        };
        let mut outline = vec![DVec2::new(bore, 0.0), DVec2::new(bore, top)];
        if radial {
            outline.insert(0, DVec2::new(self.back_tip / 2.0, 0.0));
        }
        if top > front + 1e-3 {
            outline.push(DVec2::new(hub.point(0.0).x, top));
        } else {
            outline[if radial { 2 } else { 1 }].y = front;
        }
        outline
    }

    /// The lines from the front to the back, before a change by hand.
    pub(crate) fn sized_path(&self) -> Result<Path, WheelError> {
        if self.flat() {
            return Ok(self.plates());
        }
        if self.kind.radial() {
            let back = self.disc;
            let front = back + self.length;
            let r2 = self.back_tip / 2.0;
            // Room before the blades for the fillet around their noses; the
            // rest of the boss is a plain cylinder.
            let before = self
                .boss
                .min(0.2 * self.length)
                .max(0.4 + 1.6 * self.fillet);
            // Both lines go on to the same radius behind the blades.
            let beyond = 0.06 * r2;
            let line = |r1: f64, z2: f64| -> Result<(Meridian, [f64; 2]), WheelError> {
                let m = bend(DVec2::new(r1, front), DVec2::new(r2, z2), [before, beyond])
                    .ok_or(WheelError::BadValue("length"))?;
                let end = m.at_radius(r2).ok_or(WheelError::BadValue("back_tip"))?;
                let start = m.closest(DVec2::new(r1, front));
                Ok((m, [start, end]))
            };
            return Ok([
                line(self.front_hub / 2.0, back)?,
                line(self.front_tip / 2.0, back + self.width)?,
            ]);
        }
        let line = |front: f64, back: f64, chord: f64| {
            let edge = 0.5 * (1.0 - chord / self.length);
            let m = Meridian::line(
                DVec2::new(front / 2.0, self.length),
                DVec2::new(back / 2.0, 0.0),
            );
            (m, [edge, 1.0 - edge])
        };
        Ok([
            line(self.front_hub, self.back_hub, self.chords[0]),
            line(self.front_tip, self.back_tip, self.chords[1]),
        ])
    }

    /// The camber angles, signed for the camber surface.
    pub(crate) fn angles(&self) -> [Angles; 3] {
        let turn = if self.clockwise { -1.0 } else { 1.0 };
        let [front, back] = self.kind.senses().map(|s| s * turn);
        [0, 1, 2].map(|k| Angles {
            inlet: front * self.front_angles[k],
            outlet: back * self.back_angles[k],
        })
    }

    /// The sign of a positive angle at the back edge in the camber surface.
    pub(crate) fn back_sense(&self) -> f64 {
        let [_, back] = self.kind.senses();
        if self.clockwise {
            -back
        } else {
            back
        }
    }

    /// The largest turn of a flank along one of its lines from hub to tip, rad: a cutter laid
    /// along it cuts in by [`crate::blade::flank::cuts_in`].
    pub fn flank_turn(&self) -> Result<f64, WheelError> {
        let camber = self.camber(self.path()?)?;
        Ok(crate::blade::flank::largest_turn(&camber)[0])
    }

    /// How the angles run at the hub, half way and at the tip.
    pub(crate) fn courses(&self, [hub, casing]: &Path) -> [Course; 3] {
        [0.0, 0.5, 1.0].map(|s| match self.middle {
            Middle::Angles => Course::Turning(self.loading),
            Middle::EvenLoad => Course::EvenLoad,
            Middle::Loaded {
                hub: low,
                tip: high,
            } => {
                let mix = |a: f64, b: f64| a + (b - a) * s;
                Course::Loaded(Box::new(Loaded {
                    load: Load {
                        full_from: mix(low.full_from, high.full_from),
                        full_to: mix(low.full_to, high.full_to),
                    },
                    still: self.kind.still(),
                    hub: hub.clone(),
                    casing: casing.clone(),
                    s,
                }))
            }
        })
    }

    pub(crate) fn camber(&self, path: Path) -> Result<Camber, WheelError> {
        let courses = self.courses(&path);
        let [hub, casing] = path;
        Ok(Camber::new(CamberSpec {
            hub,
            casing,
            angles: self.angles(),
            courses,
            changes: self.angle_changes()?,
            fibre: match self.fibres {
                Fibres::Free => Fibre::Free,
                Fibres::Straight => Fibre::Straight,
                Fibres::Radial => Fibre::Radial,
            },
            stacking: Stacking {
                at: self.stacking,
                lean: if self.clockwise {
                    -self.lean
                } else {
                    self.lean
                },
            },
        }))
    }

    /// The thickness with these changes.
    pub(crate) fn blade_thickness(&self, changes: [Option<Change>; 2]) -> Thickness {
        let part = |f: f64| self.thickness.map(|t| t * f);
        Thickness {
            leading: part(self.edges[0]),
            largest: self.thickness,
            trailing: part(self.edges[1]),
            largest_at: self.thickest_at,
            section: self.section,
            changes,
        }
    }

    fn row(&self, camber: Camber, thickness: Thickness) -> Row {
        Row {
            count: self.blades as usize,
            skin: Skin::new(BladeShape {
                camber,
                thickness,
                nose: self.nose,
                tail: if self.kind.radial() {
                    Tail::Cut
                } else {
                    Tail::Nose(1.0)
                },
            }),
        }
    }

    /// The parts of the wheel.
    pub fn wheel(&self) -> Result<Wheel, WheelError> {
        self.check()?;
        let path = self.path()?;
        let [(hub, [_, hub_end]), (casing, [_, casing_end])] = &path;
        let radial = self.kind.radial();
        let outline = self.hub_outline(hub);
        let end = |e: f64| if radial { e } else { 1.0 };
        let camber = self.camber(path.clone())?;
        let thickness = self.blade_thickness(self.thickness_changes()?);
        let splitter = (self.splitters > 0.0).then(|| camber.starting_at(self.splitters));
        let rows = std::iter::once(camber)
            .chain(splitter)
            .map(|c| self.row(c, thickness.clone()))
            .collect();
        let outer = if self.ring > 0.0 {
            // The cover runs beside the casing at the ring's thickness.
            let cover = casing
                .shifted(|_| self.ring)
                .ok_or(WheelError::BadValue("ring"))?;
            let back = if radial {
                cover
                    .at_radius(self.back_tip / 2.0)
                    .ok_or(WheelError::BadValue("ring"))?
            } else {
                1.0
            };
            Outer::Ring(Turned {
                wall: Wall {
                    line: casing.clone(),
                    side: -1.0,
                    fillet: self.fillet,
                },
                end: end(*casing_end),
                outline: Vec::new(),
                cover: Some((cover, back)),
            })
        } else {
            // Without a gap the tips stand on the casing itself.
            let line = if self.clearance > 0.0 {
                casing
                    .shifted(|_| -self.clearance)
                    .ok_or(WheelError::BadValue("clearance"))?
            } else {
                casing.clone()
            };
            Outer::Tip(Wall {
                line,
                side: -1.0,
                fillet: 0.0,
            })
        };
        Ok(Wheel {
            hub: Turned {
                wall: Wall {
                    line: hub.clone(),
                    side: 1.0,
                    fillet: self.fillet,
                },
                end: end(*hub_end),
                outline,
                cover: None,
            },
            outer,
            casing: casing.clone(),
            rim: radial.then_some(self.back_tip / 2.0),
            rows,
        })
    }
}

/// A quarter turn from the axial direction at `from` to the radial one at
/// `to`, close to an ellipse and without curvature at its ends, that goes on
/// `before` and `beyond` them. One polynomial: the blades laid out along it
/// are as smooth.
fn bend(from: DVec2, to: DVec2, [before, beyond]: [f64; 2]) -> Option<Meridian> {
    // The way along one axis of a Bezier curve whose other half of points
    // keeps the direction of the end.
    let way = |t: f64| {
        let u = 1.0 - t;
        let mix = [5.0 * u.powi(4) * t, 10.0 * u.powi(3) * t * t];
        let rest = t.powi(3) * (10.0 * u * u + 5.0 * u * t + t * t);
        0.28 * mix[0] + 0.56 * mix[1] + rest
    };
    let size = (to - from).abs();
    // How far past its end the parameter runs for a length along the end.
    let past = |part: f64| {
        let (mut lo, mut hi) = (0.0, 0.5);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if -way(-mid) < part {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    };
    let (t0, t1) = (-past(before / size.y), 1.0 + past(beyond / size.x));
    Meridian::polynomial(5, |x| {
        let t = t0 + (t1 - t0) * x;
        DVec2::new(
            to.x - (to.x - from.x) * way(1.0 - t),
            from.y - (from.y - to.y) * way(t),
        )
    })
}

/// The wheel of a specification. The last ones are kept: a preview, its
/// check and the update after it ask for the same wheel.
pub fn build(spec: &WheelSpec) -> Result<Arc<Built>, WheelError> {
    kept("bladed_wheel", spec, || wheel::build(&spec.wheel()?))
}

/// The wheel in triangles without its fillets, in a fraction of a second.
pub fn draft(spec: &WheelSpec) -> Result<Mesh, WheelError> {
    wheel::draft(&spec.wheel()?)
}

/// The room the fluid takes in one sector of the wheel.
pub fn passage(spec: &WheelSpec) -> Result<Arc<Built>, WheelError> {
    kept("wheel_passage", spec, || wheel::passage(&spec.wheel()?))
}

/// The housing around the blades, `thickness` thick.
pub fn casing(spec: &WheelSpec, thickness: f64) -> Result<Arc<Built>, WheelError> {
    kept("wheel_casing", &(spec, thickness), || {
        wheel::casing(&spec.wheel()?, thickness)
    })
}

fn kept(
    name: &'static str,
    values: &dyn Debug,
    make: impl FnOnce() -> Result<Built, WheelError>,
) -> Result<Arc<Built>, WheelError> {
    kangal_kernel::recent::run(name, &[], values, || make().map(Arc::new))
}
