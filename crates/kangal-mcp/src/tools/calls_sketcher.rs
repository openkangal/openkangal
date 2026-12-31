// SPDX-License-Identifier: AGPL-3.0-or-later
//! Calls of the sketcher: pointer, values, handles and drags.

use super::*;
use kangal_core::command::AimKind;
use kangal_core::session::forced_snap::SnapKind;

/// How a point of a sketch tool is held, beside what the tolerance finds.
enum Snap {
    /// The nearest point of this kind.
    Point(SnapKind),
    /// The segment runs so to the element at a place.
    Aim(AimKind),
    /// On the curve or the direction found at a place (Ctrl held).
    Hold,
    /// To nothing (Shift held).
    Off,
}

/// The names of the snaps of `sketch_point`.
pub(super) const SNAPS: [&str; 9] = [
    "end_point",
    "middle",
    "center",
    "crossing",
    "parallel",
    "perpendicular",
    "tangent",
    "hold",
    "off",
];

fn snap(args: &Args) -> Result<Option<Snap>, String> {
    Ok(Some(match opt_string(args, "snap")? {
        None => return Ok(None),
        Some("end_point") => Snap::Point(SnapKind::EndPoint),
        Some("middle") => Snap::Point(SnapKind::Middle),
        Some("center") => Snap::Point(SnapKind::Center),
        Some("crossing") => Snap::Point(SnapKind::Crossing),
        Some("parallel") => Snap::Aim(AimKind::Parallel),
        Some("perpendicular") => Snap::Aim(AimKind::Perpendicular),
        Some("tangent") => Snap::Aim(AimKind::Tangent),
        Some("hold") => Snap::Hold,
        Some("off") => Snap::Off,
        Some(other) => return Err(format!("unknown snap '{other}': {}", SNAPS.join(", "))),
    }))
}

/// A click at `p`, held as the contextual menu and the keys of the window
/// hold it; `look`: where the element or the curve it is held to lies.
fn click_snapped(
    s: &mut Workspace,
    p: DVec2,
    tol: f64,
    snap: Option<Snap>,
    look: DVec2,
) -> Result<Vec<String>, String> {
    match snap {
        Some(Snap::Point(kind)) => s.force_snap(kind),
        Some(Snap::Aim(kind)) => {
            if !s.can_aim() {
                return Err("only a segment that has its first point can be aimed".into());
            }
            s.menu_opened_at(look);
            s.aim_snap(kind);
            if s.aim().is_none_or(|aim| aim.kind != kind) {
                let why = s.notice_text();
                return Err(why.unwrap_or_else(|| "nothing lies there to aim at".into()));
            }
        }
        Some(Snap::Hold) => s.hold_snap(true, Some(look), tol),
        Some(Snap::Off) => s.set_smartpick_off(true),
        None => {}
    }
    s.point(p, tol);
    match snap {
        Some(Snap::Hold) => s.hold_snap(false, None, tol),
        Some(Snap::Off) => s.set_smartpick_off(false),
        _ => {}
    }
    Ok(vec![])
}

pub(super) fn sketcher_calls(
    h: &mut Handler,
    s: &mut Workspace,
    name: &str,
    args: &Args,
) -> Option<Reply> {
    Some(match name {
        // ---- sketcher
        "sketch_double_click" => mutate(h, s, |_, s| {
            active_sketch(s)?;
            s.double_click();
            Ok(vec![])
        }),
        "sketch_point" if s.is_drawing() => {
            mutate(h, s, |_, s| super::calls_drawing::click_at(s, args))
        }
        "sketch_hover" if s.is_drawing() => {
            mutate(h, s, |_, s| super::calls_drawing::hover(s, args))
        }
        "sketch_point" => mutate(h, s, |_, s| {
            let p = xy_arg(args, "at")?;
            let tol = opt_number(args, "tolerance", DEFAULT_TOLERANCE)?;
            let snap = snap(args)?;
            let look = args.get("snap_at").filter(|v| !v.is_null());
            let look = look.map(|_| xy_arg(args, "snap_at")).transpose()?;
            active_sketch(s)?;
            if !s.request().point {
                return Err(
                    "no command is waiting for a point: start a sketch tool (line, profile, ...) first"
                        .into(),
                );
            }
            click_snapped(s, p, tol, snap, look.unwrap_or(p))
        }),
        "sketch_hover" => mutate(h, s, |_, s| {
            let p = xy_arg(args, "at")?;
            let tol = opt_number(args, "tolerance", DEFAULT_TOLERANCE)?;
            s.hover(p, tol);
            Ok(vec![])
        }),
        "set_value_field" => mutate(h, s, |_, s| {
            let key = string(args, "key")?;
            let fields = s.live_fields();
            let Some(field) = fields.iter().find(|f| f.key == key) else {
                let keys: Vec<&str> = fields.iter().map(|f| f.key).collect();
                return Err(if keys.is_empty() {
                    "no sketch tool with value fields is running: start line, rectangle or circle"
                        .into()
                } else {
                    format!("no value field '{key}'; fields: {}", keys.join(", "))
                });
            };
            let value = match args.get("value") {
                None | Some(Value::Null) => None,
                Some(_) => {
                    let v = number(args, "value")?;
                    Some(match field.value {
                        FieldValue::Angle(_) => FieldValue::Angle(v.to_radians()),
                        _ => FieldValue::Length(v),
                    })
                }
            };
            match flag(args, "hold")? {
                true => s.set_live_held(key, value),
                false => s.set_live(key, value),
            }
            Ok(vec![])
        }),
        "click_element" => short(h, s, args, |_, s| {
            if args.contains_key("sketch") {
                let sketch = feature(s, args.get("sketch"))?;
                let id = ElementId(id32(args, "element")?);
                if s.cx
                    .doc
                    .sketch(sketch)
                    .and_then(|sk| sk.element(id))
                    .is_none()
                {
                    return Err(format!("that sketch has no element {}", id.0));
                }
                s.click_sketch_element(sketch, id, flag(args, "additive")?);
                return Ok(vec![]);
            }
            let id = element(s, id32(args, "element")?)?;
            s.click_element(id, flag(args, "additive")?);
            Ok(vec![])
        }),
        "click_handle" => short(h, s, args, |_, s| {
            let index = usize::try_from(integer(args, "index")?).map_err(|e| e.to_string())?;
            s.click_handle(index);
            Ok(vec![])
        }),
        "drag_handle" => short(h, s, args, |_, s| {
            let index = usize::try_from(integer(args, "index")?).map_err(|e| e.to_string())?;
            let by: Option<Vec<f64>> = args
                .get("by")
                .and_then(Value::as_array)
                .and_then(|a| a.iter().map(Value::as_f64).collect());
            let by = match by {
                Some(v) if v.len() == 3 && v.iter().all(|c| c.is_finite()) => {
                    kangal_core::DVec3::new(v[0], v[1], v[2])
                }
                _ => return Err("'by' must be [x, y, z] in mm".into()),
            };
            if !s.drags_handles() {
                return Err("the running command does not move its handles by drags".into());
            }
            s.drag_handle(index, by);
            Ok(vec![])
        }),
        "move_grip" => short(h, s, args, |_, s| {
            use kangal_core::session::GripTo;
            let field = string(args, "field")?;
            let shown = s.grips();
            let Some(grip) = shown.iter().find(|g| g.grip.field == field) else {
                let names: Vec<&str> = shown.iter().map(|g| g.grip.field).collect();
                return Err(match names.is_empty() {
                    true => "nothing in the view can be pulled now".into(),
                    false => format!("no arrow '{field}': there are {}", names.join(", ")),
                });
            };
            let to = match (args.get("value"), args.get("at")) {
                (Some(v), None) => {
                    let v = v.as_f64().ok_or("'value' must be a number")?;
                    // Angles are given in degrees, as in set_field.
                    GripTo::Value(match is_angle(s, grip.grip.field) {
                        true => v.to_radians(),
                        false => v,
                    })
                }
                (None, Some(p)) => {
                    let p: Option<Vec<f64>> = p
                        .as_array()
                        .and_then(|a| a.iter().map(Value::as_f64).collect());
                    match p.as_deref() {
                        Some(&[x, y, z]) => GripTo::Point(kangal_core::DVec3::new(x, y, z)),
                        _ => return Err("'at' must be [x, y, z] in mm".into()),
                    }
                }
                _ => return Err("give either 'value' or 'at'".into()),
            };
            s.move_grip(field, to)
                .map_err(|key| tr(s.lang, key).to_owned())?;
            Ok(vec![])
        }),
        "click_frame" => short(h, s, args, |_, s| {
            use kangal_core::reference::{FramePart, FrameRef};
            let code = string(args, "part")?;
            let part = FramePart::ALL
                .into_iter()
                .find(|p| p.code() == code)
                .ok_or_else(|| format!("unknown part '{code}': origin, x, y, z, xy, yz or zx"))?;
            let system = match args.get("system") {
                None | Some(Value::Null) => None,
                v => Some(feature(s, v)?),
            };
            if let Some(id) = system {
                if !matches!(
                    s.cx.doc.feature(id).map(|f| &f.kind),
                    Some(kangal_core::doc::FeatureKind::AxisSystem(_))
                ) {
                    return Err("'system' must be an Axis System feature".into());
                }
            } else if part.is_plane() {
                return Err("the origin planes are features: use click_feature".into());
            }
            s.click_frame(FrameRef { system, part }, flag(args, "additive")?);
            Ok(vec![])
        }),
        "click_point" => short(h, s, args, |_, s| {
            active_sketch(s)?;
            let at = element_part(s, args.get("element"), string(args, "part")?)?;
            s.click_point(at, flag(args, "additive")?);
            Ok(vec![])
        }),
        "click_constraint" => mutate(h, s, |_, s| {
            let id = constraint(s, id32(args, "constraint")?)?;
            s.try_click_constraint(id, flag(args, "additive")?)
                .map_err(|r| r.text(s.lang))?;
            Ok(vec![])
        }),
        "edit_constraint" => mutate(h, s, |_, s| {
            let id = constraint(s, id32(args, "constraint")?)?;
            if args.get("active").is_some_and(|v| !v.is_null()) {
                return match s.set_constraint_deactivated(id, !flag(args, "active")?) {
                    true => Ok(vec![]),
                    false => Err("this constraint cannot be changed now".into()),
                };
            }
            s.try_edit_constraint(id).map_err(|r| r.text(s.lang))?;
            Ok(vec![])
        }),
        "edit_point" => mutate(h, s, |_, s| {
            active_sketch(s)?;
            let at = element_part(s, args.get("element"), "start")?;
            s.try_edit_point(at).map_err(|r| r.text(s.lang))?;
            Ok(vec![])
        }),
        "drag" => mutate(h, s, |_, s| {
            let targets = args
                .get("targets")
                .and_then(Value::as_array)
                .ok_or("'targets' must be an array")?;
            if s.is_drawing() {
                return super::calls_drawing::drag(s, targets);
            }
            let sketch_id = active_sketch(s)?;
            let steps = match args.get("steps") {
                None | Some(Value::Null) => 10,
                Some(_) => integer(args, "steps")?.clamp(1, 1000) as usize,
            };
            let sketch = s.cx.doc.sketch(sketch_id).ok_or("no sketch")?;
            let mut moves = Vec::new();
            for t in targets {
                let t = t.as_object().ok_or("every target must be an object")?;
                let part = string(t, "part")?;
                if !matches!(part, "start" | "end" | "center" | "centre") {
                    return Err(format!(
                        "part '{part}' cannot be dragged (start, end or center)"
                    ));
                }
                let r = element_part(s, t.get("element"), part)?;
                let from = point_of(sketch, r)
                    .ok_or_else(|| format!("{} has no such point", state::ref_name(s, r)))?;
                let to = xy_arg(t, "to")?;
                moves.push((r, from, to));
            }
            if !s.drag_start() {
                return Err("dragging needs the Sketcher with no command running".into());
            }
            for k in 1..=steps {
                let t = k as f64 / steps as f64;
                let drags: Vec<Drag> = moves
                    .iter()
                    .map(|(point, from, to)| Drag {
                        point: *point,
                        to: from.lerp(*to, t),
                    })
                    .collect();
                s.drag(&drags);
            }
            s.drag_end();
            Ok(vec![])
        }),
        "sketch_drag" => mutate(h, s, |_, s| {
            active_sketch(s)?;
            let tol = opt_number(args, "tolerance", 0.0)?;
            let (from, to) = (point2_arg(args, "from")?, point2_arg(args, "to")?);
            let steps = match args.get("steps") {
                None | Some(Value::Null) => 10,
                Some(_) => integer(args, "steps")?.clamp(1, 1000) as usize,
            };
            s.try_command_drag_start(from, tol)
                .map_err(|r| r.text(s.lang))?;
            for k in 1..=steps {
                s.hover(from.lerp(to, k as f64 / steps as f64), tol);
            }
            s.command_drag_end(to, tol);
            Ok(vec![])
        }),
        "drag_label" => mutate(h, s, |_, s| {
            let id = constraint(s, id32(args, "constraint")?)?;
            let at = xy_arg(args, "at")?;
            if !s.drag_start() {
                return Err("dragging needs the Sketcher with no command running".into());
            }
            s.drag_label(id, at);
            s.drag_end();
            Ok(vec![])
        }),
        _ => return None,
    })
}

/// Is row `field` of the open dialog an angle?
fn is_angle(s: &Session, field: &str) -> bool {
    let rows = s.dialog().unwrap_or_default();
    let row = rows.iter().find(|r| r.key == field);
    row.is_some_and(|r| matches!(r.value, FieldValue::Angle(_)))
}
