// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the Stiffener, Rib, Slot and Multi-sections features
//! (docs/design/features.md).

use super::{FeatureId, ProfileSource, Reference};
use serde::{Deserialize, Serialize};

/// How a stiffener is made from its profile (the stiffener modes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StiffenerMode {
    /// The profile is thickened along the sketch normal and extruded in the
    /// sketch plane, square to the profile, to the material.
    #[default]
    FromSide,
    /// The profile is thickened in the sketch plane, square to its curves,
    /// and extruded along the sketch normal to the material.
    FromTop,
}

impl StiffenerMode {
    /// In the order of the dialog's Mode list.
    pub const ALL: [StiffenerMode; 2] = [StiffenerMode::FromSide, StiffenerMode::FromTop];
}

/// A stiffener: a rib made from an open (or closed)
/// profile of lines and arcs, thickened and extruded until it meets the
/// material of the body; the open ends of the profile are prolonged along
/// their tangents to the material (docs/design/stiffener.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stiffener {
    /// The sketch whose profile is used.
    pub sketch: FeatureId,
    pub mode: StiffenerMode,
    /// The thickness on the first side (mm; parameter `Thickness1`); with
    /// `neutral`, the whole thickness, half on each side.
    pub thickness1: f64,
    /// The thickness on the second side (mm; parameter `Thickness2`);
    /// unused with `neutral`.
    pub thickness2: f64,
    /// Neutral Fiber: the thickness is symmetric about the profile.
    pub neutral: bool,
    /// The thickness's Reverse Direction: Thickness1 goes to the other side.
    pub reverse_thickness: bool,
    /// The depth's Reverse Direction: the extrusion goes to the other side
    /// of the profile (From Side) or of the sketch plane (From Top) than the
    /// one the material is on.
    pub reverse_depth: bool,
    /// What a moulded part needs: leaning sides and rounds.
    #[serde(default, skip_serializing_if = "RibMould::is_plain")]
    pub mould: RibMould,
}

/// Leaning sides and rounds of a stiffener (docs/design/stiffener.md §8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RibMould {
    /// How far each side leans, so that the rib is thinner at its top
    /// (radians; parameter `Lean`); From Top only.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lean: f64,
    /// Where a leaning rib has its thickness.
    #[serde(default, skip_serializing_if = "HeldAt::is_top")]
    pub held: HeldAt,
    /// The radius where it stands on the part (mm; parameter `FootRadius`);
    /// 0: sharp.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub foot: f64,
    /// Where it meets walls and other ribs too, not only what it stands on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub around: bool,
    /// The radius of the edges of its top (mm; parameter `TopRadius`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub top: f64,
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

impl RibMould {
    pub fn is_plain(&self) -> bool {
        *self == RibMould::default()
    }
}

/// Where a leaning rib has the thickness given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeldAt {
    #[default]
    Top,
    /// At the highest place it stands on.
    Foot,
}

impl HeldAt {
    pub const ALL: [HeldAt; 2] = [HeldAt::Top, HeldAt::Foot];

    fn is_top(&self) -> bool {
        *self == HeldAt::Top
    }
}

impl Stiffener {
    /// The values a new dialog starts with (From Side, Neutral
    /// Fiber, 1 mm).
    pub fn new(sketch: FeatureId) -> Stiffener {
        Stiffener {
            sketch,
            mode: StiffenerMode::FromSide,
            thickness1: 1.0,
            thickness2: 1.0,
            neutral: true,
            reverse_thickness: false,
            reverse_depth: false,
            mould: RibMould::default(),
        }
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        std::iter::once(self.sketch)
    }

    /// The thicknesses on the first and second side: (Thickness1,
    /// Thickness2), half the first on each side with Neutral Fiber, swapped
    /// by the thickness's Reverse Direction.
    pub fn sides(&self) -> (f64, f64) {
        let (a, b) = if self.neutral {
            (self.thickness1 / 2.0, self.thickness1 / 2.0)
        } else {
            (self.thickness1, self.thickness2)
        };
        if self.reverse_thickness {
            (b, a)
        } else {
            (a, b)
        }
    }
}

/// How the profile of a rib or slot turns along its center curve (the
/// Profile control).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileControl {
    /// The profile keeps its angle to the center curve's tangent (a
    /// rotation-minimizing frame).
    #[default]
    KeepAngle,
    /// The profile keeps its angle to a direction (`reference`: a plane, a
    /// planar face, a straight edge or line).
    PullingDirection,
    /// The profile keeps its angle to the normal of a surface (`reference`:
    /// a face or a plane).
    ReferenceSurface,
}

impl ProfileControl {
    /// In the order of the dialog's Profile control list.
    pub const ALL: [ProfileControl; 3] = [
        ProfileControl::KeepAngle,
        ProfileControl::PullingDirection,
        ProfileControl::ReferenceSurface,
    ];
}

/// A rib or a slot: the profile of a sketch swept
/// along a center curve, added to the body (Rib) or removed from it
/// (Slot). The profile is closed, or open and thickened (Thick Profile);
/// the center curve is a sketch, a sketch element's chain or an edge
/// chain of the body, tangent-continuous (docs/design/rib_slot.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rib {
    /// The sketch whose profile is swept.
    pub sketch: FeatureId,
    /// The center curve: a sketch (`Plane`), a sketch element (its chain)
    /// or an edge of the body (its tangent chain); `None` until one is
    /// picked.
    pub center: Option<Reference>,
    pub control: ProfileControl,
    /// The pulling direction or the reference surface; unused with Keep
    /// angle.
    pub reference: Option<Reference>,
    /// Move profile to path: the profile is carried to the start of the
    /// center curve, its plane square to the tangent there.
    pub move_profile: bool,
    /// Merge ends: the open ends are carried on along their tangents up to
    /// the material (a rib) or out of it (a slot).
    pub merge_ends: bool,
    /// Thick Profile: the profile's curves are thickened (an open profile
    /// becomes usable).
    pub thick: bool,
    /// The thickness on the first side (mm; parameter `Thickness1`); with
    /// `neutral`, the whole thickness, half on each side.
    pub thickness1: f64,
    /// The thickness on the second side (mm; parameter `Thickness2`);
    /// unused with `neutral`.
    pub thickness2: f64,
    /// Neutral Fiber: the thickness is symmetric about the profile.
    pub neutral: bool,
    /// What of `sketch` is the profile, or a face or curve in its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<ProfileSource>,
    /// The turn of the profile about the center curve over its whole
    /// length (radians; parameter `Twist`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub twist: f64,
    /// Corners, a path of points, a section without a sketch and what else most
    /// leave alone.
    #[serde(default, skip_serializing_if = "super::RibMore::is_plain")]
    pub more: super::RibMore,
}

/// A slot holds the same definition as a rib; it removes the swept
/// profile instead of adding it.
pub type Slot = Rib;

impl Rib {
    /// The values a new dialog starts with (Keep angle, no thick
    /// profile, Thickness1 1 mm, Thickness2 0 mm).
    pub fn new(sketch: FeatureId) -> Rib {
        Rib {
            sketch,
            center: None,
            control: ProfileControl::KeepAngle,
            reference: None,
            move_profile: false,
            merge_ends: false,
            thick: false,
            thickness1: 1.0,
            thickness2: 0.0,
            neutral: false,
            profile: None,
            twist: 0.0,
            more: super::RibMore::default(),
        }
    }

    /// A tube or bar: its section is given by numbers or from stock.
    pub fn bar(section: super::BarSection) -> Rib {
        Rib {
            more: super::RibMore {
                section: Some(section),
                ..super::RibMore::default()
            },
            ..Rib::new(FeatureId(0))
        }
    }

    /// Is the profile taken from `sketch` (not from a face or a curve, and not
    /// given by numbers)?
    pub fn profile_in_sketch(&self) -> bool {
        self.more.section.is_none() && super::profile_source::in_sketch(&self.profile)
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let drawn = self.more.section.is_none().then_some(self.sketch);
        drawn
            .into_iter()
            .chain(self.more.guide.iter().flat_map(|r| r.features()))
            .chain(self.profile.iter().flat_map(|p| p.features()))
            .chain(self.center.iter().flat_map(|r| r.features()))
            .chain(self.reference.iter().flat_map(|r| r.features()))
    }

    /// The thicknesses to the left and to the right of the profile's
    /// travel: (Thickness1, Thickness2), half the first on each side with
    /// Neutral Fiber.
    pub fn sides(&self) -> (f64, f64) {
        crate::thin_profile::sides(self.thickness1, self.thickness2, self.neutral)
    }
}
/// How the sections of a multi-sections solid are coupled (the
/// Coupling tab).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionCoupling {
    /// The sections are spread over each other by the ratio of their
    /// length; their vertex counts may differ.
    #[default]
    Ratio,
    /// The points where the tangent of a section breaks are coupled; every
    /// section needs as many.
    Tangency,
    /// Corners and places where only the curvature jumps are paired by where
    /// they are and how far they turn; one without a partner is not coupled.
    TangencyCurvature,
    /// Every vertex is coupled; every section needs as many.
    Vertices,
}

impl SectionCoupling {
    /// In the order of the dialog's Coupling list.
    pub const ALL: [SectionCoupling; 4] = [
        SectionCoupling::Ratio,
        SectionCoupling::Tangency,
        SectionCoupling::TangencyCurvature,
        SectionCoupling::Vertices,
    ];

    pub(crate) fn kernel(self) -> kangal_kernel::bspline::Coupling {
        use kangal_kernel::bspline::Coupling;
        match self {
            SectionCoupling::Ratio => Coupling::Ratio,
            SectionCoupling::Tangency => Coupling::Tangency,
            SectionCoupling::TangencyCurvature => Coupling::Curvature,
            SectionCoupling::Vertices => Coupling::Vertex,
        }
    }
}

/// One section of a multi-sections solid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultiSection {
    /// A sketch (`Plane` with the sketch's id: its one closed profile) or
    /// a planar face of the body (`Sub`: its outer boundary).
    pub profile: Reference,
    /// The closing point: the start of curve `i` of the section, counted
    /// along its boundary; `None`: chosen to line up with the neighbouring
    /// sections.
    pub closing: Option<u32>,
    /// The section runs the other way round than the automatic direction.
    pub reversed: bool,
    /// A face of the body the solid stays tangent to at this section (the
    /// first and the last section only).
    pub tangent: Option<Reference>,
}

impl MultiSection {
    pub fn new(profile: Reference) -> MultiSection {
        MultiSection {
            profile,
            closing: None,
            reversed: false,
            tangent: None,
        }
    }
}

/// A multi-sections solid or a removed multi-sections solid (
/// Multi-sections Solid and Removed Multi-sections Solid): a solid through
/// two or more closed planar sections, in order, bounded by the skin
/// through them and the planar caps of the first and last section, added
/// to the body or removed from it (docs/design/multi_sections.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultiSections {
    /// The sections, in order.
    pub sections: Vec<MultiSection>,
    pub coupling: SectionCoupling,
    /// Guide curves the solid passes through (sketches, sketch curves or
    /// edges), each crossing every section.
    pub guides: Vec<Reference>,
    /// The spine (a sketch, a sketch curve or an edge); `None`: computed.
    pub spine: Option<Reference>,
    /// Relimitation: the solid ends on the first section (the
    /// "Relimited on start section"). Matters only with guides or a spine.
    pub relimit_start: bool,
    /// The solid ends on the last section.
    pub relimit_end: bool,
    /// Smooth parameters: angular correction on: corners of the guides and the
    /// spine that turn less than it are smoothed, sharper ones stay.
    pub smooth_angular: bool,
    /// The angular correction (radians; parameter `AngularCorrection`).
    pub angular_correction: f64,
    /// Smooth parameters: deviation on: the guides and the spine are smoothed
    /// within it (within 0.01 mm by the angular correction alone).
    pub smooth_deviation: bool,
    /// The deviation (mm; parameter `Deviation`).
    pub deviation: f64,
}

/// A removed multi-sections solid holds the same definition; it removes
/// the solid instead of adding it.
pub type RemovedMultiSections = MultiSections;

impl MultiSections {
    /// The values a new dialog starts with (ratio coupling,
    /// relimited on both sections, smoothing off with 0.5 deg and
    /// 0.001 mm).
    pub fn new() -> MultiSections {
        MultiSections {
            sections: Vec::new(),
            coupling: SectionCoupling::Ratio,
            guides: Vec::new(),
            spine: None,
            relimit_start: true,
            relimit_end: true,
            smooth_angular: false,
            angular_correction: 0.5_f64.to_radians(),
            smooth_deviation: false,
            deviation: 0.001,
        }
    }

    /// Every reference it holds.
    fn all_references(&self) -> impl Iterator<Item = &Reference> + '_ {
        self.sections
            .iter()
            .flat_map(|s| std::iter::once(&s.profile).chain(s.tangent.iter()))
            .chain(self.guides.iter())
            .chain(self.spine.iter())
    }

    /// Every reference it holds, to change.
    pub fn references_mut(&mut self) -> Vec<&mut Reference> {
        let mut out = Vec::new();
        for s in &mut self.sections {
            out.push(&mut s.profile);
            out.extend(s.tangent.iter_mut());
        }
        out.extend(self.guides.iter_mut());
        out.extend(self.spine.iter_mut());
        out
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.all_references().flat_map(|r| r.features())
    }
}

impl Default for MultiSections {
    fn default() -> Self {
        MultiSections::new()
    }
}
