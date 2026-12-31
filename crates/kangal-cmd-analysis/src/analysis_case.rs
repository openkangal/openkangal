// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study says, as `kangal-analysis` takes it: the mesh settings on the
//! faces and edges of the solid, the restraints and the loads in its units
//! (docs/design/analysis-options.md).

use crate::analysis::{
    self, turned_axes, Analysis, ElementOrder, Filling, Item, LocalSize, MeshPart, ShortAt, Study,
    Support, SupportAxes,
};
use crate::analysis_axes::{directions, in_part};
use crate::analysis_source::Source;
use crate::analysis_standing::{refuse_edges, refuse_standing};
use crate::analysis_state::{corner_of, edge_of, face_of};
use crate::analysis_symbols::turning_line;
use crate::build::Shape;
use crate::doc::FeatureId;
use crate::joined_faces;
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::{
    Action, AnalysisError, Axes, Bias, BodySize, BodySkin, EdgeDivisions, Hold, Influence, Layers,
    MeshDetail, MeshSpec, Method, Narrow, Region, Rings, Sweep,
};
use kangal_kernel::geom::Frame;
use kangal_kernel::surface::{Cone, Cylinder, Surface};
use std::sync::Arc;

/// mm in a metre: accelerations and moments.
pub(crate) const MM: f64 = 1000.0;

/// The settings the mesh of `study` on `solid` is made with: `mesh`, and that the
/// cuts of a sector are to be meshed alike.
pub(crate) fn mesh_spec_of(
    a: &Analysis,
    study: &Study,
    mesh: &MeshPart,
    solid: &Shape,
    source: &Source,
) -> MeshSpec {
    let mut spec = mesh_spec(mesh, solid, source);
    spec.detail.turned = crate::forms::sides_alike(a, study, solid);
    spec
}

/// The settings of `mesh` on `solid`: the proposed sizes where none was given. A
/// size may hold in another body of `source`.
pub(crate) fn mesh_spec(mesh: &MeshPart, solid: &Shape, source: &Source) -> MeshSpec {
    let mut spec = MeshSpec::of_size(size_of(mesh, solid));
    if let Some(sag) = mesh.sag {
        spec.sag = sag;
    }
    spec.parabolic = mesh.order == ElementOrder::Parabolic;
    let detail = &mut spec.detail;
    detail.min_size = mesh.detail.min_size;
    let usual = mesh.detail.fineness.is_medium();
    detail.per_circle = (mesh.detail.per_circle).or((!usual).then(|| mesh.detail.around()));
    detail.growth = (mesh.detail.growth).or((!usual).then(|| mesh.detail.grows_by()));
    detail.across = mesh.detail.across;
    detail.leave_out = mesh.detail.leave_out;
    detail.joined = joined_faces::of(mesh, solid);
    detail.method = match mesh.detail.filling {
        Filling::Tetrahedra => Method::Tetrahedra,
        Filling::SweptWherePossible => Method::SweptIfPossible(Sweep::default()),
        Filling::Swept => Method::Swept(Sweep::default()),
    };
    detail.in_any_case = joined_faces::in_any_case(mesh, solid);
    for local in &mesh.local_sizes {
        let size = local.what.size;
        if let Some(analysis::Region::Body { body, beyond }) = local.what.region {
            detail.bodies.extend(in_body(source, body, beyond, size));
            continue;
        }
        if add_control(detail, &local.what, || faces(solid, &local.supports)) {
            continue;
        }
        spec.local_sizes
            .extend(faces(solid, &local.supports).into_iter().map(|f| (f, size)));
        let edges = local.supports.iter().filter_map(|s| edge_of(solid, s));
        for edge in edges {
            match local.what.divisions {
                Some(d) => detail.divisions.push(EdgeDivisions {
                    edge,
                    count: d.count as usize,
                    bias: crowding(d.ratio, d.short),
                }),
                None => detail.edge_sizes.push((edge, size)),
            }
        }
    }
    // The last one given counts when an edge has two.
    let mut seen = Vec::new();
    detail.divisions.reverse();
    detail.divisions.retain(|d| {
        let new = !seen.contains(&d.edge);
        seen.push(d.edge);
        new
    });
    spec
}

/// Adds a size region or layers to `detail`; false when `what` is a size. Joined
/// faces have none and are there already.
fn add_control(detail: &mut MeshDetail, what: &LocalSize, faces: impl Fn() -> Vec<usize>) -> bool {
    if what.joined.is_some() {
        return true;
    }
    if let Some(s) = what.swept {
        let of = |from| Sweep {
            from,
            layers: s.count.map(|n| n as usize),
            bias: crowding(s.ratio, s.short),
        };
        // A face of another body says nothing of this one.
        if let Some(from) = faces().first() {
            detail.method = match detail.method {
                Method::SweptIfPossible(_) => Method::SweptIfPossible(of(Some(*from))),
                _ => Method::Swept(of(Some(*from))),
            };
        }
        return true;
    }
    if let Some(r) = what.rings {
        let faces = faces();
        if !faces.is_empty() {
            detail.rings.push(Rings {
                faces,
                around: r.around as usize,
                width: r.width,
                count: r.count.map(|n| n as usize),
            });
        }
        return true;
    }
    if let Some(r) = what.region {
        detail.influences.extend(region(r).map(|region| Influence {
            region,
            size: what.size,
        }));
    } else if let Some(l) = what.layers {
        detail.layers.push(Layers {
            faces: faces(),
            first: l.first,
            growth: l.growth,
            count: l.count as usize,
        });
    } else {
        return false;
    }
    true
}

/// The size in the solid shown under `body`; none when it is gone, which
/// the study says before it is computed.
fn in_body(source: &Source, body: FeatureId, beyond: f64, size: f64) -> Option<BodySize> {
    let solid = source.solid(Some(body))?;
    let triangles = solid.mesh.tris.iter().map(|t| t.p).collect();
    Some(BodySize {
        skin: Arc::new(BodySkin::new(triangles)?),
        beyond,
        size,
    })
}

/// A region as the mesher takes it; `None` for one without length and for a
/// body, which is no simple shape.
pub(crate) fn region(r: analysis::Region) -> Option<Region> {
    Some(match r {
        analysis::Region::Ball { center, radius } => Region::Sphere {
            center: center.into(),
            radius,
        },
        analysis::Region::Box {
            center,
            sides,
            turned,
        } => {
            let [x, y, z] = turned_axes(turned);
            let half = DVec3::from(sides) / 2.0;
            Region::Box {
                frame: Frame {
                    origin: DVec3::from(center) - x * half.x - y * half.y - z * half.z,
                    x,
                    y,
                    z,
                },
                size: sides.into(),
            }
        }
        analysis::Region::Body { .. } => return None,
        analysis::Region::Cylinder { ends, radius } => {
            let [from, to] = ends.map(DVec3::from);
            let axis = (to - from).try_normalize()?;
            Region::Cylinder {
                frame: Frame::new(from, axis, axis.any_orthonormal_vector())?,
                radius,
                height: from.distance(to),
            }
        }
    })
}

/// `ratio`: the longest over the shortest, which are at `short`.
fn crowding(ratio: f64, short: ShortAt) -> Bias {
    if ratio == 1.0 {
        return Bias::Even;
    }
    match short {
        ShortAt::BothEnds => Bias::BothEnds(ratio),
        ShortAt::Middle => Bias::Middle(ratio),
        ShortAt::Start => Bias::Start(ratio),
        ShortAt::End => Bias::End(ratio),
    }
}

/// The element size proposed for `solid`, mm.
pub(crate) fn proposed_size(solid: &Shape) -> f64 {
    let (lo, hi) = solid.mesh.bounds().unwrap_or_default();
    kangal_analysis::default_size(&[lo, hi])
}

/// The element size of `mesh`: the one given, else the one proposed for
/// `solid` as fine as the mesh is.
pub(crate) fn size_of(mesh: &MeshPart, solid: &Shape) -> f64 {
    let proposed = || proposed_size(solid) * mesh.detail.fineness.size();
    mesh.size.unwrap_or_else(proposed)
}

/// The faces of `solid` that `supports` stand on, each once. An edge is no
/// face.
pub(crate) fn faces(solid: &Shape, supports: &[Support]) -> Vec<usize> {
    let whole = supports.iter().filter(|s| s.edge.is_none());
    let mut out: Vec<usize> = whole.filter_map(|s| face_of(solid, s)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The edges and corners of `solid` that `supports` stand on, each once.
pub(crate) fn narrow(solid: &Shape, supports: &[Support]) -> Vec<Narrow> {
    let mut out: Vec<Narrow> = Vec::new();
    for s in supports {
        let edge = edge_of(solid, s).map(Narrow::Edge);
        let one = edge.or_else(|| corner_of(solid, s).map(Narrow::Corner));
        out.extend(one.filter(|n| !out.contains(n)));
    }
    out
}

/// The directions of a restraint on `supports`; `None`: the first face has
/// none of its own.
pub(crate) fn axes_of(solid: &Shape, axes: SupportAxes, supports: &[Support]) -> Option<Axes> {
    if axes == SupportAxes::Part {
        return Some(Axes::Part);
    }
    let first = supports.iter().find_map(|s| face_of(solid, s))?;
    match &solid.solid.faces.get(first)?.surface {
        Surface::Plane(f) => Some(Axes::Turned([f.x, f.y, f.x.cross(f.y)])),
        Surface::Cylinder(Cylinder { frame, .. }) | Surface::Cone(Cone { frame, .. }) => {
            Some(Axes::Around {
                point: frame.origin,
                direction: frame.z,
            })
        }
        _ => None,
    }
}

/// A point of the axis of a round face, the direction of the axis, and the radius of
/// a cylinder (0 for the others).
pub(crate) fn round_axis(solid: &Shape, face: usize) -> Option<(DVec3, DVec3, f64)> {
    let (frame, radius) = match &solid.solid.faces.get(face)?.surface {
        Surface::Cylinder(c) => (&c.frame, c.radius),
        Surface::Cone(c) => (&c.frame, 0.0),
        Surface::Torus(t) => (&t.frame, 0.0),
        _ => return None,
    };
    Some((frame.origin, frame.z.normalize(), radius))
}

const NO_AXES: AnalysisError =
    AnalysisError::BadInput("the directions of the first face, which is neither flat nor round");
const NO_AXIS: AnalysisError =
    AnalysisError::BadInput("a face that is no cylinder has no axis for a bearing");

/// What holds in restraint `r`, whose faces are `supports` of `solid`.
pub(crate) fn hold(
    r: &analysis::Restraint,
    solid: &Shape,
    supports: &[Support],
) -> Result<Hold, AnalysisError> {
    Ok(match *r {
        analysis::Restraint::Clamp => Hold::Clamp,
        analysis::Restraint::SurfaceSlider => Hold::Slide,
        analysis::Restraint::Directions { axes, values } => Hold::Directions {
            axes: axes_of(solid, axes, supports).ok_or(NO_AXES)?,
            values,
        },
        analysis::Restraint::Elastic { across, along } => Hold::Elastic { across, along },
        analysis::Restraint::Resting { across, along } => Hold::Resting { across, along },
        // The motions come with the loads (engines/detail.rs).
        analysis::Restraint::AsInStudy => Hold::Carried,
        // A joint of a structure (point_holds.rs).
        analysis::Restraint::Point(_) => {
            return Err(AnalysisError::BadInput(
                "a support that holds from a point, which this study does not know yet",
            ))
        }
        // Of a rotor case (engines/rotor/mod.rs).
        analysis::Restraint::ShaftBearing { .. } | analysis::Restraint::Wheel => {
            return Err(AnalysisError::BadInput("a bearing outside a rotor case"))
        }
    })
}

pub(crate) fn restraints(
    a: &Analysis,
    study: &Study,
    solid: &Shape,
) -> Result<Vec<kangal_analysis::Restraint>, AnalysisError> {
    restraints_of(a, study.restraints.iter(), solid)
}

/// Those of `items`, which stand on `solid`.
pub(crate) fn restraints_of<'i>(
    a: &Analysis,
    items: impl Iterator<Item = &'i Item<analysis::Restraint>>,
    solid: &Shape,
) -> Result<Vec<kangal_analysis::Restraint>, AnalysisError> {
    let of = |r: &Item<analysis::Restraint>| {
        let supports = a.with_groups(&r.supports, &r.groups);
        Ok(kangal_analysis::Restraint {
            hold: hold(&r.what, solid, &supports)?,
            faces: faces(solid, &supports),
            narrow: narrow(solid, &supports),
        })
    };
    items.map(of).collect()
}

/// What a load does to the faces it stands on, the first of which is `first`
/// of `solid`; `None` for one on the mass or the temperature.
pub(crate) fn action_on_faces(
    load: &analysis::Load,
    solid: &Shape,
    first: Option<usize>,
) -> Result<Option<Action>, AnalysisError> {
    Ok(Some(match *load {
        analysis::Load::Pressure(p) => Action::Pressure(p),
        analysis::Load::DistributedForce(f) => Action::Force(f.into()),
        analysis::Load::NormalForce(f) => Action::NormalForce(f),
        analysis::Load::Remote {
            force,
            moment,
            at,
            axes,
            follows,
        } => {
            let own = directions(solid, axes, first).ok_or(NO_AXES)?;
            Action::Remote {
                force: in_part(own, force),
                moment: in_part(own, moment) * MM,
                at: at.map(DVec3::from),
                follows,
            }
        }
        analysis::Load::Bearing(force) => {
            let axis = first.and_then(|f| crate::analysis_symbols::axis_of(solid, f));
            let (point, direction) = axis.ok_or(NO_AXIS)?;
            Action::Bearing {
                force: force.into(),
                point,
                direction,
            }
        }
        analysis::Load::Form(f) if f.of.id == analysis::PRESSURE_ALONG.id => {
            return Ok(crate::analysis_standing::pressure_along(&f));
        }
        analysis::Load::Liquid { density, level, up } => {
            let up = DVec3::from(up).normalize_or_zero();
            Action::Liquid {
                surface: up * level,
                down: -up,
                density,
                pull: analysis::Load::GRAVITY * MM,
            }
        }
        analysis::Load::Acceleration(_)
        | analysis::Load::Rotation { .. }
        | analysis::Load::Temperature(_)
        // Of a study of heat (engines/heat.rs).
        | analysis::Load::FixedTemperature(_)
        | analysis::Load::HeatFlow(_)
        | analysis::Load::HeatFlux(_)
        | analysis::Load::Convection { .. }
        | analysis::Load::Radiation { .. }
        | analysis::Load::HeatSource(_)
        | analysis::Load::StillAir { .. }
        | analysis::Load::FrictionHeat(_)
        | analysis::Load::HeatSymmetry
        | analysis::Load::MovingHeat(_)
        | analysis::Load::Voltage(_)
        | analysis::Load::Current { .. }
        // Of a flow (engines/flow).
        | analysis::Load::Inlet { .. }
        | analysis::Load::OpenEnd { .. }
        | analysis::Load::Zone(_)
        | analysis::Load::MovingWall { .. }
        // Read by the engine of its kind.
        | analysis::Load::Form(_) => return Ok(None),
    }))
}

/// A turning speed in rad/s.
pub(crate) fn per_second(turns_per_minute: f64) -> f64 {
    turns_per_minute * std::f64::consts::TAU / 60.0
}

/// The loads of `study` on a body of `material`, for engines that know faces
/// only and nothing that is carried.
pub(crate) fn loads(
    a: &Analysis,
    study: &Study,
    solid: &Shape,
    material: &Material,
) -> Result<Vec<kangal_analysis::Load>, AnalysisError> {
    refuse_standing(study)?;
    let mut out = Vec::new();
    for l in &study.loads {
        let supports = a.with_groups(&l.supports, &l.groups);
        refuse_edges(l, &supports)?;
        out.extend(load_on(l, &supports, solid, material)?);
    }
    Ok(out)
}

/// Load `l`, which stands on the faces among `supports`; `None`: the engine of
/// its kind reads it.
pub(crate) fn load_on(
    l: &Item<analysis::Load>,
    supports: &[Support],
    solid: &Shape,
    material: &Material,
) -> Result<Option<kangal_analysis::Load>, AnalysisError> {
    let density = material.density;
    let on = faces(solid, supports);
    let on_faces = action_on_faces(&l.what, solid, on.first().copied())?;
    let action = match (on_faces, l.what) {
        (Some(action), _) => action,
        (None, analysis::Load::Acceleration(pull)) => Action::Gravity {
            pull: DVec3::from(pull) * MM,
            density,
        },
        (
            None,
            analysis::Load::Rotation {
                speed,
                spin_up,
                point,
                direction,
            },
        ) => {
            let (point, direction) = turning_line(solid, supports, point.into(), direction.into());
            Action::Spin {
                point,
                direction,
                speed: per_second(speed),
                spin_up,
                density,
            }
        }
        (None, analysis::Load::Temperature(rise)) => Action::Heat {
            rise,
            expansion: material.thermal_expansion,
        },
        (None, _) => return Ok(None),
    };
    let faces = if action.on_body() { Vec::new() } else { on };
    Ok(Some(kangal_analysis::Load { action, faces }))
}
