// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tools that look at the model without a window: a shaded picture, and
//! what lies under a point of a picture.

use super::*;
use crate::look::Look;
use crate::ray::{self, Ray};

pub(super) const TOOLS: &[&str] = &["render_shaded", "pick_point"];

const VIEWS: [&str; 8] = [
    "iso", "front", "back", "left", "right", "top", "bottom", "sketch",
];

/// The arguments that say from where a picture looks, and at what.
pub(super) fn look_props(mut own: Value) -> Value {
    own["view"] = json!({"type": "string", "enum": VIEWS, "description": "Standard view (default iso; sketch = normal to the sketch being edited)"});
    own["from"] = json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Instead of view: look from this side, the direction [x, y, z] from the model to the eye"});
    own["on"] = feature_prop("Fill the picture with this feature instead of the whole model");
    own["zoom"] =
        json!({"type": "number", "description": "So many times nearer (2) or farther (0.5)"});
    own
}

/// `look_props` of a picture that follows the section of the view.
fn cut_props(own: Value) -> Value {
    let mut own = look_props(own);
    own["whole"] = json!({"type": "boolean", "description": "The whole model although a Section is on (default false: cut open as in the window)"});
    own
}

/// What these arguments say.
pub(super) fn look_of<'a>(s: &Session, args: &'a Args) -> Result<Look<'a>, String> {
    let on = args.get("on").filter(|v| !v.is_null());
    let zoom = opt_number(args, "zoom", 1.0)?;
    if zoom <= 0.0 {
        return Err("'zoom' must be greater than 0".into());
    }
    Ok(Look {
        from: triple(args, "from")?,
        on: on.map(|v| feature(s, Some(v))).transpose()?,
        zoom,
        whole: flag(args, "whole")?,
        ..Look::from(opt_string(args, "view")?.unwrap_or("iso"))
    })
}

pub(super) fn definitions() -> Vec<Value> {
    vec![
        tool(
            "render_shaded",
            "A shaded PNG picture of the model in a standard view or from any side, of all or of one feature, with the colours of its faces, its sharp \
             edges, visible sketches, the preview of the running command and the colours of results (their scale is overlay.legend of get_state). Needs no window: use it to see \
             what was made (hidden faces are hidden, which the wireframe of render does not show). While a Section is on (view_section) the model is cut open, its cut filled. Of a drawing: \
             the active sheet as it is printed.",
            schema(
                cut_props(json!({
                    "size": {"type": "integer", "description": "Width and height in pixels, 64 to 2048 (default 600); of a drawing the longer side (default 1600)"},
                    "path": {"type": "string", "description": "Write the PNG to this file instead of answering with it"},
                    "overwrite": overwrite_prop(),
                })),
                &[],
            ),
        ),
        tool(
            "pick_point",
            "What lies under a point of a picture: the faces the line of sight goes through, nearest first \
             (or with kind edge the edges beside it that are seen), each with its name and the point hit. \
             Give x and y in pixels of a picture of render or render_shaded with the same view (from, on, zoom) and size; or \
             give origin and direction in the model (mm). While Draft or Curvature Analysis is open, 'reading' is \
             its value there, as beside the cursor; in the Results of a study click a point for a probe. With click the nearest one is clicked, as with the \
             mouse.",
            schema(
                cut_props(json!({
                    "size": {"type": "integer", "description": "The size the picture was made with (default 600)"},
                    "x": {"type": "number", "description": "Pixels from the left"},
                    "y": {"type": "number", "description": "Pixels from the top"},
                    "origin": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Where the line starts, mm (instead of x and y)"},
                    "direction": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Where it goes"},
                    "kind": {"type": "string", "enum": ["face", "edge"], "description": "What to look for (default face)"},
                    "click": {"type": "boolean", "description": "Click the nearest hit (default false)"},
                    "additive": additive_prop(),
                })),
                &[],
            ),
        ),
    ]
}

/// The usual size of a picture of a model, and of a drawing, whose texts
/// have to be read.
const MODEL: u32 = 600;
const SHEET: u32 = 1600;

fn size_of(args: &Args, usual: u32) -> Result<u32, String> {
    match args.get("size") {
        None | Some(Value::Null) => Ok(usual),
        Some(_) => {
            let max = u64::from(crate::shade::MAX_SIZE);
            integer(args, "size").map(|v| v.clamp(64, max) as u32)
        }
    }
}

fn triple(args: &Args, key: &str) -> Result<Option<kangal_core::DVec3>, String> {
    let Some(v) = args.get(key).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let at: [f64; 3] = serde_json::from_value(v.clone())
        .map_err(|_| format!("'{key}' is a list of three numbers"))?;
    Ok(Some(at.into()))
}

fn ray_of(s: &Session, args: &Args) -> Result<Ray, String> {
    if let (Some(from), Some(dir)) = (triple(args, "origin")?, triple(args, "direction")?) {
        return Ray::through(from, dir, 0.5);
    }
    let (Ok(x), Ok(y)) = (number(args, "x"), number(args, "y")) else {
        return Err("give x and y in pixels, or origin and direction".into());
    };
    Ray::at_pixel(s, look_of(s, args)?, size_of(args, MODEL)?, [x, y])
}

fn pick(s: &mut Workspace, args: &Args) -> Result<Value, String> {
    let edge = match opt_string(args, "kind")? {
        None | Some("face") => false,
        Some("edge") => true,
        Some(other) => return Err(format!("unknown kind '{other}': face or edge")),
    };
    let ray = ray_of(s, args)?;
    let hits = ray::hits(s, &ray, edge);
    let rows: Vec<Value> = hits.iter().map(|h| ray::json(s, h)).collect();
    let mut out = json!({"count": rows.len(), "hits": rows});
    let is_filled = !edge && hits.first().is_some_and(|h| ray.is_filled(h));
    if is_filled {
        out["filled_cut"] = json!(true);
    }
    let sight = kangal_core::kernel::geom::Ray {
        origin: ray.from,
        dir: ray.dir,
    };
    if let Some(reading) = s.read_at(&sight) {
        out["reading"] = json!(reading);
    }
    if flag(args, "click")? {
        let hit = hits.first().ok_or("nothing lies there to click")?;
        // As in the window: the filled cut hides what lies behind it.
        if is_filled {
            return Err(
                "the filled cut of the section lies there; 'whole' true looks at the whole model"
                    .into(),
            );
        }
        let additive = flag(args, "additive")?;
        match hit.sub {
            Some(sub) => s.click_sub_at(hit.feature, sub, hit.at, additive),
            None => s.click_at(hit.feature, hit.at, additive),
        }
        out["clicked"] = out["hits"][0].clone();
        out["prompt"] = json!(s.prompt());
        if let Some(e) = s.error {
            out["error"] = json!(tr(s.lang, e));
        }
    }
    Ok(out)
}

pub(super) fn call(h: &mut Handler, s: &mut Workspace, name: &str, args: &Args) -> Reply {
    if name == "pick_point" {
        return match pick(s, args) {
            Ok(v) => Reply::ok(v.to_string()),
            Err(e) => Reply::error(e),
        };
    }
    let draw = || match s.drawing_sheet() {
        Some(sheet) => size_of(args, SHEET).and_then(|n| crate::sheet_picture::png(&sheet, n)),
        None => look_of(s, args).and_then(|look| crate::shade::png(s, look, size_of(args, MODEL)?)),
    };
    let picture = kangal_core::progress::stoppable(draw)
        .unwrap_or_else(|_| Err("the picture was stopped".to_owned()));
    let path = match opt_string(args, "path") {
        Ok(path) => path,
        Err(e) => return Reply::error(e),
    };
    match (picture, path) {
        (Ok(png), None) => Reply::picture(png),
        (Ok(png), Some(path)) => match h.store(path, &png) {
            Ok(()) => Reply::ok(json!({"wrote": path, "bytes": png.len()}).to_string()),
            Err(e) => Reply::error(e),
        },
        (Err(e), _) => Reply::error(e),
    }
}
