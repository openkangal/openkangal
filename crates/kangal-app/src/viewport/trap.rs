// SPDX-License-Identifier: AGPL-3.0-or-later
//! The selection trap: what lies inside, across or outside the outline
//! drawn (docs/design/selection.md). The drag itself is in `trap_draw.rs`.

use super::*;

/// Do segments `a b` and `c d` cross?
fn segments_cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let side = |p: Pos2, q: Pos2, r: Pos2| (q - p).x * (r - p).y - (q - p).y * (r - p).x;
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Does segment `a b` lie in or cross `rect`?
fn segment_touches_rect(a: Pos2, b: Pos2, rect: Rect) -> bool {
    if rect.contains(a) || rect.contains(b) {
        return true;
    }
    let c = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
    ];
    (0..4).any(|i| segments_cross(a, b, c[i], c[(i + 1) % 4]))
}

/// The outline of a trap on the screen.
pub(super) enum Area {
    Rect(Rect),
    /// A closed outline through these points (a polygon, a free hand).
    Outline(Vec<Pos2>),
}

impl Area {
    pub(super) fn contains(&self, p: Pos2) -> bool {
        match self {
            Area::Rect(rect) => rect.contains(p),
            Area::Outline(points) => {
                let n = points.len();
                let mut inside = false;
                for i in 0..n {
                    let (a, b) = (points[i], points[(i + 1) % n]);
                    if (a.y > p.y) != (b.y > p.y)
                        && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
                    {
                        inside = !inside;
                    }
                }
                inside
            }
        }
    }

    /// Whether segment `a b` crosses the outline.
    fn crosses(&self, a: Pos2, b: Pos2) -> bool {
        match self {
            Area::Rect(rect) => {
                segment_touches_rect(a, b, *rect) && !(rect.contains(a) && rect.contains(b))
            }
            Area::Outline(points) => {
                let n = points.len();
                (0..n).any(|i| segments_cross(a, b, points[i], points[(i + 1) % n]))
            }
        }
    }

    fn holds(&self, [a, b]: [Pos2; 2]) -> bool {
        self.contains(a) && self.contains(b) && !self.crosses(a, b)
    }

    fn touches(&self, [a, b]: [Pos2; 2]) -> bool {
        self.contains(a) || self.contains(b) || self.crosses(a, b)
    }

    /// Whether a trap of `mode` catches an object drawn as `segments`.
    pub(super) fn catches(&self, mode: TrapMode, segments: &[[Pos2; 2]]) -> bool {
        let mut all = segments.iter();
        !segments.is_empty()
            && match mode {
                TrapMode::Inside => all.all(|s| self.holds(*s)),
                TrapMode::Intersecting => all.any(|s| self.touches(*s)),
                TrapMode::Outside => !all.any(|s| self.touches(*s)),
                TrapMode::OutsideIntersecting => !all.all(|s| self.holds(*s)),
            }
    }
}

impl Viewport {
    /// What a selection trap over `area` (screen) catches: elements of the
    /// sketch being edited, or else visible planes, sketches and solids.
    pub(super) fn trapped(&self, session: &Session, center: Pos2, area: &Area) -> Vec<SelItem> {
        let mode = session.cx.trap;
        let caught = |segments: &[[Pos2; 2]]| area.catches(mode, segments);
        let screen =
            |a: DVec3, b: DVec3| [self.cam.project(center, a).0, self.cam.project(center, b).0];
        let on_plane = |plane: &Plane, curve: &SketchEntity| -> Vec<[Pos2; 2]> {
            self.curve_segments(session, center, plane, curve)
                .into_iter()
                .map(|[a, b]| screen(plane.point(a, 0.0), plane.point(b, 0.0)))
                .collect()
        };
        let doc = &session.cx.doc;
        if let Some(sketch_id) = session.cx.active_sketch {
            let (Some(sketch), Some(plane)) =
                (doc.sketch(sketch_id), session.cx.sketch_plane(sketch_id))
            else {
                return Vec::new();
            };
            return sketch
                .elements
                .iter()
                .filter(|e| caught(&on_plane(&plane, &e.curve)))
                .map(|e| SelItem::Element {
                    sketch: sketch_id,
                    id: e.id,
                })
                .collect();
        }
        let mut out = Vec::new();
        // Reference elements (features.md §16): as they are drawn.
        let elements = session.visible().elements;
        for f in doc.state.features.iter().filter(|f| session.is_shown(f.id)) {
            let segments: Vec<[Pos2; 2]> = match &f.kind {
                FeatureKind::GeometricalSet(_)
                | FeatureKind::AxisSystems
                | FeatureKind::SheetMetalParameters(_)
                | FeatureKind::SurfaceCheck(_)
                | FeatureKind::Law(_) => continue,
                FeatureKind::RefPoint(_) | FeatureKind::RefLine(_) | FeatureKind::RefPlane(_) => {
                    match elements.iter().find(|e| e.id == f.id) {
                        Some(e) => element_segments(e)
                            .into_iter()
                            .map(|[a, b]| screen(a, b))
                            .collect(),
                        None => continue,
                    }
                }
                FeatureKind::Plane(plane) => {
                    let lines = self.plane_lines(plane, session.visible().plane_squares);
                    lines.map(|[a, b]| screen(a, b)).to_vec()
                }
                FeatureKind::Sketch(sketch) => match session.cx.sketch_plane(f.id) {
                    Some(plane) => sketch
                        .elements
                        .iter()
                        .flat_map(|e| on_plane(&plane, &e.curve))
                        .collect(),
                    None => continue,
                },
                // A pad or pocket: the edges of the faces it made in its
                // body's solid.
                FeatureKind::Pad(_)
                | FeatureKind::Pocket(_)
                | FeatureKind::Shaft(_)
                | FeatureKind::Groove(_)
                | FeatureKind::Chamfer(_)
                | FeatureKind::EdgeFillet(_)
                | FeatureKind::Shell(_)
                | FeatureKind::DraftAngle(_)
                | FeatureKind::Stiffener(_)
                | FeatureKind::ThreadTap(_)
                | FeatureKind::Rib(_)
                | FeatureKind::Slot(_)
                | FeatureKind::MultiSections(_)
                | FeatureKind::RemovedMultiSections(_)
                | FeatureKind::Split(_)
                | FeatureKind::ThickSurface(_)
                | FeatureKind::Layup(_)
                | FeatureKind::CloseSurface(_)
                | FeatureKind::DatumSolid(_)
                | FeatureKind::Piece(_)
                | FeatureKind::MouldHalves(_)
                | FeatureKind::SmWallOnEdge(_)
                | FeatureKind::SmWall(_)
                | FeatureKind::SmCutout(_)
                | FeatureKind::SmFlange(_)
                | FeatureKind::SmBendFromFlat(_)
                | FeatureKind::SmCorners(_)
                | FeatureKind::SmClose(_)
                | FeatureKind::SmRolled(_)
                | FeatureKind::SmTransition(_)
                | FeatureKind::SmFromSolid(_)
                | FeatureKind::SmStamp(_)
                | FeatureKind::SmMark(_)
                | FeatureKind::SmOutline(_)
                | FeatureKind::SolidConversion(_)
                | FeatureKind::RemoveFace(_)
                | FeatureKind::ReplaceFace(_)
                | FeatureKind::MoveFace(_)
                | FeatureKind::RemoveLump(_)
                | FeatureKind::SolidCombine(_)
                | FeatureKind::SewSurface(_)
                | FeatureKind::TritangentFillet(_)
                | FeatureKind::FaceFillet(_)
                | FeatureKind::BladedWheel(_)
                | FeatureKind::Volute(_)
                | FeatureKind::MouldHoles(_)
                | FeatureKind::Lens(_)
                | FeatureKind::StandardPart(_)
                | FeatureKind::Frame(_)
                | FeatureKind::CableBundle(_)
                | FeatureKind::PipeRun(_)
                | FeatureKind::Hose(_)
                // new-tool: solid edges
                | FeatureKind::Thickness(_)
                | FeatureKind::Hole(_)
                | FeatureKind::RectPattern(_)
                | FeatureKind::CircPattern(_)
                | FeatureKind::UserPattern(_)
                | FeatureKind::Mirror(_) => match session.cx.build.shape(f.id) {
                    Some(shape) => {
                        let mut owned = vec![false; shape.solid.edges.len()];
                        for face in shape.faces_of(f.id) {
                            for ce in shape.solid.faces[face].loops.iter().flatten() {
                                owned[ce.edge] = true;
                            }
                        }
                        shape
                            .mesh
                            .each_edge()
                            .filter(|(_, e)| owned.get(*e) == Some(&true))
                            .map(|([a, b], _)| screen(a, b))
                            .collect()
                    }
                    None => continue,
                },
                // An extract's sheet, wire or points: all its edges (it is
                // a body of its own), or its points (a point body has no
                // edges), unless its set is hidden.
                FeatureKind::Extract(_)
                | FeatureKind::SurfaceExtrude(_)
                | FeatureKind::SurfaceRevolve(_)
                | FeatureKind::Circle(_)
                | FeatureKind::Polyline(_)
                | FeatureKind::Sphere(_)
                | FeatureKind::Helix(_)
                | FeatureKind::Spline(_)
                | FeatureKind::Parallel(_)
                | FeatureKind::Sweep(_)
                | FeatureKind::MultiSectionsSurface(_)
                | FeatureKind::Fill(_)
                | FeatureKind::SurfaceOffset(_)
                | FeatureKind::Extrapolate(_)
                | FeatureKind::Blend(_)
                | FeatureKind::SurfaceFillet(_)
                | FeatureKind::SkinFillet(_)
                | FeatureKind::Develop(_)
                | FeatureKind::CurveSmooth(_)
                | FeatureKind::TableCurve(_)
                | FeatureKind::FormFinding(_)
                | FeatureKind::CurveOffset3D(_)
                | FeatureKind::Combine(_)
                | FeatureKind::ReflectLine(_)
                | FeatureKind::Spine(_)
                | FeatureKind::IsoCurve(_)
                | FeatureKind::Spiral(_)
                | FeatureKind::PointRepetition(_)
                | FeatureKind::ConnectCurve(_)
                | FeatureKind::Network(_)
                | FeatureKind::Corner(_)
                | FeatureKind::Deform(_)
                | FeatureKind::Near(_)
                | FeatureKind::Untrim(_)
                | FeatureKind::SurfacePattern(_)
                | FeatureKind::CageSkin(_)
                | FeatureKind::Extremum(_)
                | FeatureKind::ExtremumPolar(_)
                | FeatureKind::Rebuild(_)
                | FeatureKind::ControlPoints(_)
                | FeatureKind::MatchCurve(_)
                | FeatureKind::MatchSurface(_)
                | FeatureKind::Cylinder(_)
                | FeatureKind::Intersection(_)
                | FeatureKind::Projection(_)
                | FeatureKind::Boundary(_)
                | FeatureKind::Join(_)
                | FeatureKind::Healing(_)
                | FeatureKind::Invert(_)
                | FeatureKind::Disassemble(_)
                | FeatureKind::SurfaceSplit(_)
                | FeatureKind::Trim(_)
                | FeatureKind::Moved(_)
                | FeatureKind::DatumShape(_)
                | FeatureKind::Artisan(_) => match session.cx.build.shape(f.id) {
                    Some(shape) if !doc.hidden_in_set(f.id) => {
                        if shape.solid.kind() == Some(BodyKind::Point) {
                            shape
                                .solid
                                .vertices
                                .iter()
                                .map(|p| screen(*p, *p))
                                .collect()
                        } else {
                            shape
                                .mesh
                                .each_edge()
                                .map(|([a, b], _)| screen(a, b))
                                .collect()
                        }
                    }
                    _ => continue,
                },
                // An imported mesh has no edges: the corners of its
                // triangles; so are the Generative Texture results.
                FeatureKind::Mesh(_)
                | FeatureKind::Implicit(_)
                | FeatureKind::MeshConversion(_) => match session.cx.build.shape(f.id) {
                    Some(shape) if !doc.hidden_in_set(f.id) => shape
                        .mesh
                        .each_corners()
                        .flatten()
                        .map(|p| screen(p, p))
                        .collect(),
                    _ => continue,
                },
                // An axis system: its three arrows (origin.rs).
                FeatureKind::AxisSystem(_) => {
                    match elements.iter().find(|e| e.id == f.id).map(|e| e.geometry) {
                        Some(kangal_core::reference::Resolved::Frame { origin, x, y, z }) => self
                            .frame_arrows(origin, [x, y, z], origin::SYSTEM_ARROW)
                            .into_iter()
                            .step_by(4)
                            .map(|(a, b, _)| screen(a, b))
                            .collect(),
                        _ => continue,
                    }
                }
                FeatureKind::Body
                | FeatureKind::Translation(_)
                | FeatureKind::Rotation(_)
                | FeatureKind::Symmetry(_)
                | FeatureKind::Scaling(_)
                | FeatureKind::AxisToAxis(_)
                | FeatureKind::Affinity(_)
                | FeatureKind::Add(_)
                | FeatureKind::Remove(_)
                | FeatureKind::Intersect(_)
                | FeatureKind::Assemble(_)
                | FeatureKind::UnionTrim(_)
                | FeatureKind::Measure(_) => continue,
            };
            if caught(&segments) {
                out.push(SelItem::Feature(f.id));
            }
        }
        out
    }
}
