// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part origin, axes and planes by name.

use super::{FramePart, FrameRef};
use crate::doc::{Document, FeatureKind};
use kangal_kernel::geom::Plane;

/// An absolute axis or origin plane that a selection box's context menu
/// offers (X Axis / Y Axis / Z Axis, XY / YZ / ZX Plane), so a box
/// that wants an axis, a direction or a plane takes one without an axis
/// system. An axis is stored as `Reference::Frame` of the part origin
/// (`system: None`), a plane as the origin plane feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbsoluteRef {
    XAxis,
    YAxis,
    ZAxis,
    XyPlane,
    YzPlane,
    ZxPlane,
}

impl AbsoluteRef {
    /// In the menu's order.
    pub const ALL: [AbsoluteRef; 6] = [
        AbsoluteRef::XAxis,
        AbsoluteRef::YAxis,
        AbsoluteRef::ZAxis,
        AbsoluteRef::XyPlane,
        AbsoluteRef::YzPlane,
        AbsoluteRef::ZxPlane,
    ];

    /// The i18n key of its menu entry.
    pub fn key(self) -> &'static str {
        match self {
            AbsoluteRef::XAxis => "frame_x_axis",
            AbsoluteRef::YAxis => "frame_y_axis",
            AbsoluteRef::ZAxis => "frame_z_axis",
            AbsoluteRef::XyPlane => "slot_xy_plane",
            AbsoluteRef::YzPlane => "slot_yz_plane",
            AbsoluteRef::ZxPlane => "slot_zx_plane",
        }
    }

    /// The entry named `text` as a user or an agent writes it: `X Axis`,
    /// `x axis`, `X`; `XY Plane`, `xy plane`, `xy` (case and spaces do not
    /// matter).
    pub fn from_name(text: &str) -> Option<AbsoluteRef> {
        let t: String = text
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '_')
            .collect::<String>()
            .to_ascii_lowercase();
        let t = t
            .strip_suffix("axis")
            .or_else(|| t.strip_suffix("plane"))
            .unwrap_or(&t);
        Some(match t {
            "x" => AbsoluteRef::XAxis,
            "y" => AbsoluteRef::YAxis,
            "z" => AbsoluteRef::ZAxis,
            "xy" => AbsoluteRef::XyPlane,
            "yz" => AbsoluteRef::YzPlane,
            "zx" => AbsoluteRef::ZxPlane,
            _ => return None,
        })
    }

    /// What it stands for in `doc`: an arrow of the part origin, or the
    /// origin plane feature (`None` if the document has lost it).
    pub fn item(self, doc: &Document) -> Option<crate::command::SelItem> {
        use crate::command::SelItem;
        let plane = match self {
            AbsoluteRef::XAxis => return Some(SelItem::Frame(FrameRef::origin(FramePart::X))),
            AbsoluteRef::YAxis => return Some(SelItem::Frame(FrameRef::origin(FramePart::Y))),
            AbsoluteRef::ZAxis => return Some(SelItem::Frame(FrameRef::origin(FramePart::Z))),
            AbsoluteRef::XyPlane => Plane::XY,
            AbsoluteRef::YzPlane => Plane::YZ,
            AbsoluteRef::ZxPlane => Plane::ZX,
        };
        doc.state
            .features
            .iter()
            .find(|f| f.kind == FeatureKind::Plane(plane) && doc.container_of(f.id).is_none())
            .map(|f| SelItem::Feature(f.id))
    }
}
