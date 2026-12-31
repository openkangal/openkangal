// SPDX-License-Identifier: AGPL-3.0-or-later
//! Views kept with a part under a name (docs/design/view-display.md,
//! "Named views"): where the view looked from, and the section that was on.

use crate::asm_constraint::Member;
use crate::product::{ComponentId, Product};
use crate::view_settings::{CameraState, Cut, Keep, Section, MAX_CUTS};
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A named view as the file has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedView {
    pub name: String,
    /// The point in the middle of the view, mm.
    pub target: [f64; 3],
    /// The rotation from the part's axes to the view's (x right, y up, z
    /// towards the viewer): a unit quaternion x, y, z, w.
    pub rotation: [f64; 4],
    /// How much of the part the view takes in from top to bottom, mm.
    pub height: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub perspective: bool,
    /// The planes of the section that was on; empty: none was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<ViewCut>,
    /// The planes cut a corner out instead of leaving what all of them
    /// keep.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub corner: bool,
    /// Where the components of a product were, when the view keeps them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrangement: Option<Arrangement>,
    /// What it brings back when it is taken; none: all it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brings: Option<Brings>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// The one thing a named view brings back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Brings {
    /// The section: several cuts kept by their names.
    Cut,
    /// The places and looks of the components.
    Places,
    /// The camera.
    View,
}

/// The colour and the clearness an instance had.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceLook {
    pub component: ComponentId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u8>,
}

/// The places of the components of a product and which are hidden: with it
/// a named view is a scene (docs/design/view-display.md, "Named views").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Arrangement {
    /// Every component where it was, in the frame of the product that holds
    /// it.
    pub places: Vec<Member>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<ComponentId>,
    /// The instances with a look of their own; `None` in a view kept before
    /// there were any, which leaves them as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub looks: Option<Vec<InstanceLook>>,
}

impl Arrangement {
    pub fn of(p: &Product) -> Arrangement {
        let all = p.all();
        Arrangement {
            places: (all.iter())
                .map(|c| Member {
                    component: c.id,
                    at: c.placement,
                })
                .collect(),
            hidden: all.iter().filter(|c| c.hidden).map(|c| c.id).collect(),
            looks: Some(
                (all.iter())
                    .filter(|c| c.color.is_some() || c.opacity.is_some())
                    .map(|c| InstanceLook {
                        component: c.id,
                        color: c.color,
                        opacity: c.opacity,
                    })
                    .collect(),
            ),
        }
    }

    /// Puts the components of `p` back as they were; one made since stays
    /// as it is, one deleted is passed over. Whether anything changed.
    pub fn apply(&self, p: &mut Product) -> bool {
        let mut changed = false;
        for m in &self.places {
            let Some(c) = p.component_mut(m.component) else {
                continue;
            };
            let hidden = self.hidden.contains(&m.component);
            let usable = m.at.transform().is_some();
            if usable && c.placement != m.at {
                c.placement = m.at;
                changed = true;
            }
            changed |= std::mem::replace(&mut c.hidden, hidden) != hidden;
            if let Some(looks) = &self.looks {
                let own = looks.iter().find(|l| l.component == m.component);
                let look = own.map_or((None, None), |l| (l.color, l.opacity));
                changed |= (c.color, c.opacity) != look;
                (c.color, c.opacity) = look;
            }
        }
        changed
    }
}

/// A cutting plane of a named view: what lies on the side of `normal` is
/// not drawn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewCut {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
}

impl NamedView {
    pub fn new(name: String, camera: &CameraState, section: &Section) -> NamedView {
        let cuts = section.active().map(|c| ViewCut {
            origin: c.at().to_array(),
            normal: (-c.kept()).to_array(),
        });
        NamedView {
            name,
            target: camera.target.to_array(),
            rotation: camera.rot.to_array(),
            height: camera.height,
            perspective: camera.perspective,
            cuts: cuts.collect(),
            corner: section.cuts() && section.keep == Keep::Any,
            arrangement: None,
            brings: None,
            extra: Map::new(),
        }
    }

    /// Where the view looks from; `None` when the file has no usable one.
    pub fn camera(&self) -> Option<CameraState> {
        let target = DVec3::from_array(self.target);
        let rot = DQuat::from_array(self.rotation);
        let usable = target.is_finite()
            && rot.is_finite()
            && rot.length() > 0.5
            && self.height.is_finite()
            && self.height > 0.0;
        usable.then(|| CameraState {
            target,
            rot: rot.normalize(),
            height: self.height,
            perspective: self.perspective,
        })
    }

    /// The view as a drawing takes it.
    pub fn kept(&self) -> crate::drawing_source::KeptView {
        let axes = self.camera().and_then(|camera| {
            let x = camera.in_model(DVec3::X).try_normalize()?;
            // Square to x to the last digit.
            let y = camera.in_model(DVec3::Y);
            Some([x, (y - x * y.dot(x)).try_normalize()?])
        });
        crate::drawing_source::KeptView {
            name: self.name.clone(),
            axes,
        }
    }

    /// `now` with the planes the view was kept with; `None` when it was
    /// kept without.
    pub fn section(&self, now: Section) -> Option<Section> {
        let mut section = Section {
            on: true,
            keep: if self.corner { Keep::Any } else { Keep::Common },
            ..now
        };
        let mut read = (self.cuts.iter().take(MAX_CUTS))
            .filter_map(|c| {
                Cut::new(DVec3::from_array(c.origin), DVec3::from_array(c.normal))
                    .filter(|c| c.origin.is_finite() && c.normal.is_finite())
            })
            .peekable();
        read.peek()?;
        for slot in &mut section.cuts {
            match read.next() {
                Some(cut) => *slot = cut,
                None => slot.on = false,
            }
        }
        Some(section)
    }
}

/// The first of `View.1`, `View.2`... no view of `views` has.
pub fn free_name(views: &[NamedView]) -> String {
    (1..)
        .map(|n| format!("View.{n}"))
        .find(|name| views.iter().all(|v| v.name != *name))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_view_comes_back_with_its_section() {
        let camera = CameraState {
            target: DVec3::new(12.0, -4.0, 30.0),
            rot: DQuat::from_rotation_y(0.7),
            height: 220.0,
            perspective: true,
        };
        let mut section = Section {
            on: true,
            ..Section::default()
        };
        section.cuts[0].offset = 15.0;
        section.cuts[1].on = true;
        section.cuts[1].flip = true;
        section.keep = Keep::Any;
        let view = NamedView::new("Bore".into(), &camera, &section);
        let text = serde_json::to_string(&view).unwrap();
        let view: NamedView = serde_json::from_str(&text).unwrap();
        let back = view.camera().unwrap();
        assert!((back.target - camera.target).length() < 1e-12);
        assert!(back.rot.dot(camera.rot).abs() > 1.0 - 1e-12);
        let cut = view.section(Section::default()).unwrap();
        for p in [
            DVec3::new(20.0, 5.0, 0.0),
            DVec3::new(20.0, -5.0, 0.0),
            DVec3::new(10.0, 5.0, 0.0),
        ] {
            assert_eq!(cut.keeps(p, 0.0), section.keeps(p, 0.0), "{p}");
        }
        // A view without a section says nothing about one.
        let plain = NamedView::new("Plain".into(), &camera, &Section::default());
        assert_eq!(plain.section(section), None);
        assert_eq!(plain.brings, None);
    }

    #[test]
    fn a_damaged_view_has_no_camera() {
        let text = r#"{"name": "Bad", "target": [0, 0, 0], "rotation": [0, 0, 0, 0], "height": 1}"#;
        let view: NamedView = serde_json::from_str(text).unwrap();
        assert_eq!(view.camera(), None);
        assert_eq!(view.kept().axes, None);
        assert_eq!(free_name(&[view]), "View.1");
    }
}
