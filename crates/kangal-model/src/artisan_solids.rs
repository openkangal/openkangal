// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dress-up blocks of Artisan (artisan-core.md §18): holes, shell,
//! thickness and draft on a body, with its faces given by index and chosen
//! by direction. Each wraps the operation of the Part Design tool of the
//! same name.

use crate::artisan_geometry::Shape;
use crate::artisan_limits::limit_of;
use crate::artisan_nodes::{input_shape, kplane, list, node, num, opt, port};
use crate::doc::{FeatureId, Hole, HoleBottom, HoleType, Limit, ThreadStandard};
use crate::i18n::{tr, Lang};
use glam::DVec2;
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{GeometryKind, Value, ValueType as T};
use kangal_kernel::boolean::{subtract, unite, BooleanResult};
use kangal_kernel::brep::Solid;
use kangal_kernel::draft::DraftSpec;
use kangal_kernel::face_grid::FaceGrid;
use kangal_kernel::shell::ShellSpec;
use kangal_kernel::thickness::ThicknessSpec;

/// The most tools one block joins to a body.
const MAX_TOOLS: usize = 1000;

pub(crate) fn body_in(c: &Call, i: usize) -> Result<Solid, String> {
    input_shape(c, i, &[GeometryKind::Body], |s| Ok(s.solid.clone()))
}

pub(crate) fn set_body(c: &mut Call, solid: Solid) -> Result<(), String> {
    c.set(0, Shape::new(GeometryKind::Body, solid, None)?.into_value());
    Ok(())
}

/// The body on input `i` as it came: nothing was asked for.
fn pass(c: &mut Call, why: &str) -> Result<(), String> {
    c.warn(format!("{why}; the body is passed on as it is"));
    let g = c.geometry(0)?;
    c.set(0, Value::Geometry(g));
    Ok(())
}

/// `body` with every tool added or taken away; None when nothing is left
/// or the run was cancelled.
pub fn joined(
    c: &mut Call,
    mut body: Solid,
    tools: &[Solid],
    add: bool,
) -> Result<Option<Solid>, String> {
    if tools.len() > MAX_TOOLS {
        let n = tools.len();
        return Err(format!("{n} tools are above the limit of {MAX_TOOLS}"));
    }
    let run = if add { unite } else { subtract };
    for (k, t) in tools.iter().enumerate() {
        if c.cancelled() {
            return Ok(None);
        }
        match run(&body, t).map_err(|e| format!("place {}: {e}", k + 1))? {
            BooleanResult::Solid { solid, .. } => body = solid,
            BooleanResult::Empty => {
                c.warn(format!("nothing is left after place {}", k + 1));
                return Ok(None);
            }
        }
    }
    Ok(Some(body))
}

// ---- Holes ----

/// The option `name` as one of `choices`.
pub fn choice<V: Copy>(c: &Call, name: &str, choices: &[(&str, V)]) -> Result<V, String> {
    let text = c.option_text(name).trim().to_ascii_lowercase();
    let found = choices.iter().find(|(n, _)| *n == text);
    found.map(|(_, v)| *v).ok_or_else(|| {
        let names: Vec<&str> = choices.iter().map(|(n, _)| *n).collect();
        format!("'{text}' is not one of {}", names.join(", "))
    })
}

/// Gives `hole` the thread of this designation: a hole drilled for it, as
/// the command does. An empty name is no thread.
fn give_thread(hole: &mut Hole, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(());
    }
    let standards = [
        ThreadStandard::MetricCoarse,
        ThreadStandard::MetricFine,
        ThreadStandard::UnifiedCoarse,
        ThreadStandard::UnifiedFine,
        ThreadStandard::PipeParallel,
        ThreadStandard::PipeTaper,
    ];
    for standard in standards {
        let mut rows = crate::thread::table(standard).iter();
        if let Some(row) = rows.position(|s| s.name.eq_ignore_ascii_case(name)) {
            hole.thread.threaded = true;
            hole.thread.standard = standard;
            hole.set_thread_size(row);
            return Ok(());
        }
    }
    Err(format!(
        "no thread table has a size '{name}' (such as M8 or M10x1)"
    ))
}

fn hole(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let limit = limit_of(c, 7, Some(&body))?;
    let up_to = limit.is_some();
    let mut spec = Hole {
        kind: choice(
            c,
            "type",
            &[
                ("simple", HoleType::Simple),
                ("counterbored", HoleType::Counterbored),
                ("countersunk", HoleType::Countersunk),
            ],
        )?,
        bottom: choice(
            c,
            "bottom",
            &[("flat", HoleBottom::Flat), ("v", HoleBottom::V)],
        )?,
        diameter: c.num(2)?,
        head_diameter: c.num(4)?,
        head_depth: c.num(5)?,
        head_angle: c.num(6)?,
        limit: limit.unwrap_or(Limit::dimension(0.0)),
        ..Hole::new(FeatureId(0))
    };
    give_thread(&mut spec, &c.option_text("thread"))?;
    let depth = c.num(3)?;
    let mut tools = Vec::new();
    for v in c.list(1) {
        let Value::Plane(p) = v else {
            return Err("a hole is placed by a plane or a point".into());
        };
        let plane = kplane(&p)?;
        tools.push(if up_to {
            crate::artisan_limits::hole(&body, &spec, &plane)?
        } else {
            crate::hole::blind_solid(&spec, &plane, DVec2::ZERO, depth)
                .map_err(|key| tr(Lang::En, key).to_owned())?
        });
    }
    if tools.is_empty() {
        return pass(c, "no place for a hole");
    }
    match joined(c, body, &tools, false)? {
        Some(solid) => set_body(c, solid),
        None => Ok(()),
    }
}

// ---- Faces ----

/// The face indices on input `i`, each once and checked.
pub(crate) fn face_ids(c: &Call, i: usize, solid: &Solid) -> Result<Vec<usize>, String> {
    let count = solid.faces.len();
    let mut out = Vec::new();
    for v in c.list(i) {
        let Value::Integer(k) = v else {
            return Err("a face is given by its index".into());
        };
        let f = usize::try_from(k).ok().filter(|f| *f < count);
        let f = f.ok_or_else(|| {
            format!("there is no face {k}: the body has {count} faces, counted from 0")
        })?;
        if !out.contains(&f) {
            out.push(f);
        }
    }
    Ok(out)
}

fn faces_toward(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let direction = c.vec3(1)?;
    let direction = direction
        .try_normalize()
        .ok_or("the direction has no length")?;
    let least = c.num(2)?.cos() - 1e-9;
    let mut chosen = Vec::new();
    for f in 0..body.faces.len() {
        let props = kangal_kernel::measure::face_properties(&body, f)
            .ok_or_else(|| format!("face {f} cannot be measured"))?;
        let grid = FaceGrid::new(&body, f).map_err(|e| format!("face {f}: {e}"))?;
        let normal = grid.normal(grid.uv_of(props.centroid));
        if normal.dot(direction) >= least {
            chosen.push((props.centroid.dot(direction), f));
        }
    }
    // The outermost first.
    chosen.sort_by(|a, b| b.0.total_cmp(&a.0));
    let outermost = c.option_bool("outermost");
    let last = chosen.first().map(|x| x.0);
    chosen.retain(|x| !outermost || last.is_some_and(|l| l - x.0 <= kangal_kernel::tol::LINEAR));
    if chosen.is_empty() {
        c.warn("no face looks that way");
    }
    let indices = chosen.iter().map(|x| Value::Integer(x.1 as i64));
    let indices = indices.collect();
    c.set_list(0, indices);
    Ok(())
}

// ---- Shell, thickness, draft ----

fn shell(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let open = face_ids(c, 1, &body)?;
    let spec = ShellSpec::new(c.num(2)?, c.num(3)?).with_removed(open);
    let made = kangal_kernel::shell::shell(&body, &spec).map_err(|e| format!("no shell: {e}"))?;
    set_body(c, made.solid)
}

fn thickness(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let faces = face_ids(c, 1, &body)?;
    let by = c.num(2)?;
    if faces.is_empty() {
        return pass(c, "no face to move");
    }
    let spec = ThicknessSpec {
        faces: faces.into_iter().map(|f| (f, by)).collect(),
        ..ThicknessSpec::default()
    };
    let made = kangal_kernel::thickness::thickness(&body, &spec)
        .map_err(|e| format!("no thickness: {e}"))?;
    set_body(c, made.solid)
}

fn draft(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let faces = face_ids(c, 1, &body)?;
    let angle = c.num(2)?;
    let neutral = kplane(&c.plane(3)?)?;
    if faces.is_empty() || angle == 0.0 {
        return pass(c, "nothing to draft");
    }
    let spec = DraftSpec::new(faces, angle, neutral);
    let made = kangal_kernel::draft::draft(&body, &spec).map_err(|e| format!("no draft: {e}"))?;
    set_body(c, made.solid)
}

/// The dress-up blocks, for the part's registry.
pub fn solid_nodes() -> Vec<NodeDef> {
    let g = Group::Solids;
    let body = || port("body", T::Body, "The body.");
    let out = || vec![port("body", T::Body, "The changed body.")];
    let faces = |summary| list("faces", T::Integer, summary);
    let length = |name, v: f64, summary| port(name, T::Number, summary).default(num(v));
    vec![
        node(
            "solid.hole@1",
            "Hole",
            g,
            "Drills a hole of a given depth into a body at every place, against the normal of the place's plane; a point drills downwards.",
            vec![
                body(),
                list("places", T::Plane, "Planes or points on the body."),
                length("diameter", 10.0, "The diameter."),
                length("depth", 10.0, "How deep the straight part ends, from the place."),
                length("head", 16.0, "The diameter of a counterbore or countersink."),
                length("head_depth", 5.0, "How deep a counterbore is."),
                length(
                    "head_angle",
                    std::f64::consts::FRAC_PI_2,
                    "The full angle of a countersink, in radians.",
                ),
                crate::artisan_limits::up_to_port(),
            ],
            out(),
            vec![
                opt(
                    "type",
                    Value::Text("simple".into()),
                    "The form of the hole: simple, counterbored or countersunk.",
                ),
                opt(
                    "bottom",
                    Value::Text("flat".into()),
                    "The end of the hole: flat, or v for a drill's point.",
                ),
                crate::artisan_limits::end_option(),
                opt(
                    "thread",
                    Value::Text(String::new()),
                    "The size of a thread, such as M8: the hole gets the diameter it is cut in.",
                ),
            ],
            hole,
        ),
        node(
            "body.faces_toward@1",
            "Faces by direction",
            Group::Topology,
            "Gives the indices of the faces of a body that look in a direction, the outermost first.",
            vec![
                body(),
                port("direction", T::Vector, "Where they look.")
                    .default(Value::Vector(glam::DVec3::Z)),
                port("angle", T::Number, "How far off they may look, in radians.")
                    .default(num(1e-3)),
            ],
            vec![list("indices", T::Integer, "The indices of the faces.")],
            vec![opt(
                "outermost",
                Value::Bool(false),
                "Give only the faces that lie farthest that way.",
            )],
            faces_toward,
        ),
        node(
            "solid.shell@1",
            "Shell",
            g,
            "Hollows a body out to a wall thickness, open at some faces.",
            vec![
                body(),
                faces("The faces left open (none: a closed hollow).").optional(),
                length("inside", 1.0, "The wall inside the old faces."),
                length("outside", 0.0, "The wall outside the old faces."),
            ],
            out(),
            vec![],
            shell,
        ),
        node(
            "solid.thickness@1",
            "Thickness",
            g,
            "Moves faces of a body outwards, or inwards below zero.",
            vec![
                body(),
                faces("The faces that move."),
                length("thickness", 1.0, "How far."),
            ],
            out(),
            vec![],
            thickness,
        ),
        node(
            "solid.draft@1",
            "Draft",
            g,
            "Tilts faces of a body so that it leaves a mould along the normal of a plane.",
            vec![
                body(),
                faces("The faces that tilt."),
                length("angle", 0.05, "The angle, in radians."),
                port("neutral", T::Plane, "Where the faces keep their place; its normal is the pulling direction.")
                    .default(crate::artisan_nodes::xy()),
            ],
            out(),
            vec![],
            draft,
        ),
    ]
}
