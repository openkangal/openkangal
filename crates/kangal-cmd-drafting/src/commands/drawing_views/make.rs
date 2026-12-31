// SPDX-License-Identifier: AGPL-3.0-or-later
//! The view of the dialog's values (docs/design/drafting.md, "Views"): its
//! frame, its scale and its kind, not yet in the drawing.

use super::super::{view_place, view_set};
use super::frames::{front_on, plane_frame, turned};
use super::{DetailShape, ViewCommand, Which};
use crate::command::Cx;
use crate::drawing::{self, Direction, Frame, View, ViewCache, ViewKind};
use crate::drawing_cut::{self, CutPin};
use crate::drawing_dim::GeomRef;
use crate::drawing_shape::Region;
use crate::drawing_source::{KeptView, Resolved};
use crate::drawing_view as dv;
use crate::view_pictures::{corner_frame, CORNERS};
use glam::{DVec2, DVec3};
use kangal_kernel::hlr::ViewFrame;

impl ViewCommand {
    /// The named views of the document a Front View shows.
    pub(super) fn named_views<'a>(&self, cx: &'a Cx) -> &'a [KeptView] {
        let shown = self.listed(cx).filter(|_| self.which == Which::Front);
        shown.map_or(&[], |r| r.views.as_slice())
    }

    pub(super) fn looks_as(&self, v: &KeptView) -> bool {
        self.named.as_ref() == Some(&v.name)
    }

    /// The source document chosen in the list.
    pub(super) fn listed<'a>(&self, cx: &'a Cx) -> Option<&'a Resolved> {
        let id = cx.drawing.open.get(self.source?)?;
        cx.drawing.get(id)
    }

    /// Makes the view, not yet in the drawing (`id` 0, at the origin).
    pub(super) fn make(&self, cx: &Cx) -> Result<(View, Option<Resolved>), &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let sheet = d.active();
        let parent = match self.parent {
            Some(p) => Some(d.view(p).ok_or("err_drw_no_parent")?.1.clone()),
            None => None,
        };
        if parent.is_none() && self.has_parent_box() && self.which != Which::Isometric {
            return Err("err_drw_no_parent");
        }
        // The document shown.
        let (source, resolved) = match (&parent, self.which) {
            (Some(p), _) => (
                p.source.clone(),
                p.source
                    .as_deref()
                    .and_then(|id| cx.drawing.get(id))
                    .cloned(),
            ),
            (None, Which::Front) if self.reference.is_some() => {
                let r = self.reference.as_ref().expect("checked");
                (Some(r.link.id.clone()), cx.drawing.get(&r.link.id).cloned())
            }
            _ => {
                let r = self.listed(cx).ok_or("err_drw_no_source")?;
                (Some(r.link.id.clone()), Some(r.clone()))
            }
        };
        // A view of an unfolded one shows the flat pattern too.
        let unfolded = parent
            .as_ref()
            .map_or(self.which == Which::Unfolded, |p| p.look.unfolded);
        let flat = resolved.as_ref().and_then(|r| r.flat.clone());
        if unfolded && resolved.is_some() && flat.is_none() {
            return Err("err_drw_no_flat");
        }
        let resolved = resolved.map(|r| r.shown(unfolded).into_owned());
        let centre = resolved
            .as_ref()
            .and_then(|r| r.bounds)
            .map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) / 2.0);
        let pf = parent.as_ref().map(|p| p.frame.view_frame());
        // The cut line goes through the hole centres it was clicked beside.
        let (cut, pins) = match (&parent, self.which) {
            (Some(p), Which::Section) => self.pinned_cut(p),
            _ => (self.cut_points(), Vec::new()),
        };
        let frame = match self.which {
            Which::Front => match &self.reference {
                Some(r) => front_on(&r.plane, centre).ok_or("err_drw_reference")?,
                None => match self.named_views(cx).iter().find(|v| self.looks_as(v)) {
                    Some(v) => view_set::frame_as(v, centre).ok_or("err_drw_reference")?,
                    None => plane_frame(self.plane, centre),
                },
            },
            Which::Unfolded => {
                let plane = &flat.as_ref().ok_or("err_drw_no_flat")?.plane;
                ViewFrame {
                    origin: centre,
                    x: if self.flip { -plane.x } else { plane.x },
                    y: plane.y,
                }
            }
            Which::Projection => dv::projection_frame(
                pf.as_ref().expect("a parent"),
                Direction::ALL[self.direction],
            ),
            Which::Isometric => {
                let front = pf.unwrap_or_else(|| dv::model_front(centre));
                let corner = CORNERS[self.corner.min(CORNERS.len() - 1)];
                corner_frame(&front, corner, self.half_depth)
            }
            Which::Auxiliary => dv::auxiliary_frame(
                pf.as_ref().expect("a parent"),
                self.angle.to_degrees(),
                self.flip,
            )
            .ok_or("err_drw_line")?,
            Which::Section => {
                dv::section_frame(pf.as_ref().expect("a parent"), cut[0], cut[1], self.flip)
                    .ok_or("err_drw_line")?
            }
            Which::Detail => {
                let small = match self.shape {
                    DetailShape::Circle => self.radius <= 0.0,
                    DetailShape::Rectangle => self.half.min_element() <= 0.0,
                    DetailShape::Outline => false,
                };
                if small {
                    return Err("err_drw_radius");
                }
                pf.expect("a parent")
            }
        };
        let frame = match self.which {
            Which::Front | Which::Unfolded | Which::Isometric => turned(&frame, self.turn),
            _ => frame,
        };
        let default_scale = match (&parent, self.which) {
            (Some(p), Which::Detail) => p.scale * 2.0,
            (Some(p), _) => p.scale,
            (None, Which::Front | Which::Unfolded) if sheet.views.is_empty() || self.fit => {
                let shown = resolved.as_ref().and_then(|r| r.bounds);
                shown.map_or(sheet.scale, |b| {
                    let size = dv::size_in(&frame, b);
                    match view_set::set_of(self.others).0 {
                        [] => view_place::first_scale(sheet, size, self.fit),
                        views => view_set::scale(sheet, views, size, self.fit),
                    }
                })
            }
            (None, _) => sheet.scale,
        };
        let scale = if self.scale.trim().is_empty() {
            default_scale
        } else {
            drawing::parse_scale(&self.scale).ok_or("err_drw_scale")?
        };
        let kind = match self.which {
            Which::Front | Which::Unfolded => ViewKind::Front,
            Which::Projection => ViewKind::Projection {
                parent: self.parent.expect("a parent"),
                direction: Direction::ALL[self.direction],
            },
            Which::Isometric => ViewKind::Isometric {
                parent: self.parent,
            },
            Which::Auxiliary => ViewKind::Auxiliary {
                parent: self.parent.expect("a parent"),
                angle: self.angle.to_degrees(),
                flip: self.flip,
                edge: self.edge.clone(),
            },
            Which::Section => ViewKind::Section {
                parent: self.parent.expect("a parent"),
                from: cut[0].to_array(),
                to: cut[1].to_array(),
                flip: self.flip,
                aligned: self.aligned && cut.len() > 2,
                steps: cut[2..].iter().map(|p| p.to_array()).collect(),
                pins,
            },
            Which::Detail => self.detail(parent.as_ref().expect("a parent"))?,
        };
        let mut view = View {
            id: 0,
            name: String::new(),
            kind,
            source,
            frame: Frame::of(&frame),
            scale,
            position: [0.0, 0.0],
            ident: String::new(),
            hidden_lines: false,
            axes: false,
            center_marks: false,
            threads: false,
            look: Default::default(),
            shape: Default::default(),
            cache: ViewCache::default(),
            dimensions: Vec::new(),
            gdt: Vec::new(),
            annotations: Vec::new(),
            units: cx.doc.units(),
            drawn: cx.doc.drawing().and_then(|d| d.style),
            house: cx.doc.drawing().map(|d| d.words).unwrap_or_default(),
            extra: Default::default(),
        };
        self.rows.dress.put_on(&mut view);
        view.look.unfolded = unfolded;
        Ok((view, resolved))
    }

    /// The points of the cut line as given.
    pub(super) fn cut_points(&self) -> Vec<DVec2> {
        let mut out = vec![self.from, self.to];
        if self.stepped || self.aligned {
            out.extend(self.steps.iter().map(|p| DVec2::from_array(*p)));
        }
        out
    }

    /// How far from a hole centre of `parent` a point still means it: a
    /// clicked one 1 mm of the sheet, a typed one not at all.
    fn near(&self, parent: &View) -> f64 {
        if self.clicks > 0 {
            1.0 / parent.scale
        } else {
            1e-6
        }
    }

    /// The points of the cut line on the hole centres of `parent` they are
    /// beside, and which these are.
    pub(super) fn pinned_cut(&self, parent: &View) -> (Vec<DVec2>, Vec<CutPin>) {
        let mut points = self.cut_points();
        let pins = drawing_cut::pin(parent, &mut points, self.aligned, self.near(parent));
        (points, pins)
    }

    /// The hole centre of `parent` that `center` is beside.
    pub(super) fn pinned_centre(&self, parent: &View, center: DVec2) -> Option<GeomRef> {
        drawing_cut::centre_at(parent, center, self.near(parent))
    }

    /// The detail of `parent` as given; its centre follows the hole it is on.
    fn detail(&self, parent: &View) -> Result<ViewKind, &'static str> {
        let mut center = self.center;
        let mut outline = Vec::new();
        if self.shape == DetailShape::Outline {
            let Region::Outline { points } = self.outline.region()? else {
                return Err("err_drw_outline_few");
            };
            let corners = || points.iter().map(|p| DVec2::from_array(*p));
            let lo = corners().reduce(DVec2::min).unwrap_or_default();
            let hi = corners().reduce(DVec2::max).unwrap_or_default();
            center = (lo + hi) / 2.0;
            outline = points;
        }
        let pin = self.pinned_centre(parent, center);
        if let (Some(p), true) = (&pin, outline.is_empty()) {
            center = p.point();
        }
        Ok(ViewKind::Detail {
            parent: parent.id,
            center: center.to_array(),
            radius: self.radius,
            half: (self.shape == DetailShape::Rectangle).then(|| self.half.to_array()),
            outline,
            pin,
        })
    }
}
