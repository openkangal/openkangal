// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pointer tools on the sheet of a drawing (docs/design/drafting.md, "17.
//! A drawing by its things"): the same calls as in a sketch and on a solid,
//! as events of the sheet.

use super::*;
use kangal_core::view_parts::{PartKind, PartName};

const NAMES: &str = "a part of a view is named Edge.n, Thread.n or Axis.n, a point of it \
                     Edge.n.start, .end, .middle or .center (list_subs or find_subs of the view)";

/// The part `click_sub` names: `name`, or `kind` with `index`.
fn part_name(args: &Args) -> Result<PartName, String> {
    if let Some(name) = opt_string(args, "name")? {
        return PartName::parse(name).ok_or_else(|| format!("no part is called '{name}': {NAMES}"));
    }
    let kind = string(args, "kind").map_err(|_| format!("give 'name': {NAMES}"))?;
    let known = PartKind::ALL
        .into_iter()
        .find(|k| k.word().eq_ignore_ascii_case(kind))
        .ok_or("in a drawing 'kind' is edge, thread or axis")?;
    Ok(PartName::whole(known, integer(args, "index")? as usize))
}

/// `click_sub`: a click on a line, circle or point of a view.
pub(super) fn click_part(s: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    let view = feature(s, args.get("feature"))
        .map_err(|why| format!("in a drawing 'feature' names the view: {why}"))?;
    if args.get("at").is_some_and(|v| !v.is_null()) {
        return Err(
            "'at' is a point of the model; on a sheet click a place with sketch_point".into(),
        );
    }
    let name = part_name(args)?;
    let place = s
        .drawing_click_part(view, name)
        .map_err(|r| r.text(s.lang))?;
    let [x, y] = [place.at.x, place.at.y].map(state::fmt);
    let mut note = format!("clicked {name} at ({x}, {y}) on the sheet");
    if place.near_vertex {
        note += "; an end or a centre is so near there that a tool which takes points takes it";
    }
    Ok(vec![note])
}

/// `sketch_point`: a click at a place of the sheet.
pub(super) fn click_at(s: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    s.drawing_click(xy_arg(args, "at")?);
    Ok(vec![])
}

/// `sketch_hover`: the cursor over a place of the sheet.
pub(super) fn hover(s: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    match s.drawing_hover(xy_arg(args, "at")?) {
        true => Ok(vec![]),
        false => Err(tr(s.lang, "refuse_no_sheet_point").to_owned()),
    }
}

/// `drag`: views, dimensions, notes, tables and blocks, each `by` a way, all
/// of them or none.
pub(super) fn drag(s: &mut Workspace, targets: &[Value]) -> Result<Vec<String>, String> {
    let read = |t: &Value| -> Result<(FeatureId, DVec2), String> {
        let t = t.as_object().ok_or("every target must be an object")?;
        let thing = feature(s, t.get("feature")).map_err(|why| {
            format!("in a drawing a target is {{\"feature\", \"by\": [x, y]}}: {why}")
        })?;
        Ok((thing, point2_arg(t, "by")?))
    };
    let moves = targets.iter().map(read).collect::<Result<Vec<_>, _>>()?;
    match s.drawing_move_all(&moves) {
        Ok(()) => Ok(vec![]),
        Err((thing, why)) => {
            let (name, why) = (state::feature_name(s, thing), why.text(s.lang));
            Err(format!("{name}: {why}; nothing was moved"))
        }
    }
}
