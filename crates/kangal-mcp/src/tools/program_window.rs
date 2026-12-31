// SPDX-License-Identifier: AGPL-3.0-or-later
//! `program_window` and `recent_files`: the window of the program and its
//! start page (docs/design/interface-customize.md).

use super::*;
use kangal_core::interface::program_window::{CanvasFill, WindowOrder, SMALLEST};

pub(super) const TOOLS: &[&str] = &["program_window", "recent_files"];
const ACTIONS: &[&str] = &[
    "resize",
    "maximize",
    "restore",
    "close_tools",
    "filter_tree",
    "canvas",
];

pub(super) fn definitions() -> Vec<Value> {
    vec![
        tool(
            "program_window",
            "The window of the running program: its size, whether it is maximized, the size of the screen, and what the filter \
             of the tree holds. resize takes width and height (as the window counts them; a screenshot may \
             have more pixels), maximize and restore change it; the next frame shows it, so read it again \
             with the next call. close_tools closes the windows that lie over the model: macros, plugins, tool \
             library, Customize; dialogs of commands stay (cancel). filter_tree leaves the rows of the tree that \
             have every word of text, without text all rows are there again; get_state always tells the whole tree. \
             canvas shares the window between the canvas of a graph and the 3D view, as fill says: whole, split \
             or strip; 'canvas' in the answer is how it was drawn last, null while no graph shows. \
             The view alone: run_command full_screen. Without a window ('window' is null) only filter_tree does \
             anything.",
            schema(
                json!({
                    "action": {"type": "string", "enum": ACTIONS},
                    "width": {"type": "number", "description": "resize: the width inside the frame"},
                    "height": {"type": "number", "description": "resize: the height inside the frame"},
                    "fill": {"type": "string", "enum": CanvasFill::ALL.map(CanvasFill::key), "description": "canvas: whole window, split with the 3D view, or a strip beside it"},
                    "text": {"type": "string", "description": "filter_tree: the words"},
                }),
                &[],
            ),
        ),
        tool(
            "recent_files",
            "The files on the start page, the one used last first, each with its location for open_file. \
             'out_of_reach' counts those this server may not open; they are not named. forget takes a \
             location off the list; the file itself stays.",
            schema(
                json!({"forget": {"type": "string", "description": "The location to take off the list"}}),
                &[],
            ),
        ),
    ]
}

fn window_json(s: &Session) -> Value {
    let interface = s.interface();
    let window = interface.program_window();
    json!({
        "window": window.map(|w| json!({
            "width": w.size[0],
            "height": w.size[1],
            "maximized": w.maximized,
            "screen": w.screen,
            "smallest": SMALLEST,
        })),
        "tree_filter": interface.tree_filter(),
        "canvas": canvas_json(s),
    })
}

/// How the canvas of a graph shares the window; null while none shows.
pub(super) fn canvas_json(s: &Session) -> Value {
    let canvas = s.interface().graph_canvas();
    canvas.map_or(Value::Null, |c| json!({"fill": c.fill.key()}))
}

fn share_canvas(s: &mut Workspace, fill: &str) -> Result<(), String> {
    let known = CanvasFill::ALL.into_iter().find(|f| f.key() == fill);
    let fill = known.ok_or("'fill' is whole, split or strip")?;
    s.interface_mut().order_canvas(fill)
}

/// The box above the tree, opened as its command does, with `text` in it.
fn filter_tree(s: &mut Workspace, text: Option<&str>) -> Result<(), String> {
    let text = text.filter(|t| !t.is_empty());
    if text.is_some() && s.interface().tree_filter().is_none() && !s.run("tree_filter") {
        return Err(state::refusal(s, "tree_filter"));
    }
    s.interface_mut().set_tree_filter(text.map(str::to_owned));
    Ok(())
}

fn window(s: &mut Workspace, args: &Args) -> Result<Value, String> {
    match opt_string(args, "action")? {
        None => {}
        Some("resize") => {
            let size = [number(args, "width")?, number(args, "height")?];
            s.interface_mut().order_window(WindowOrder::Size(size))?;
        }
        Some(how @ ("maximize" | "restore")) => {
            let order = WindowOrder::Maximized(how == "maximize");
            s.interface_mut().order_window(order)?;
        }
        Some("close_tools") => s.interface_mut().close_tool_windows(),
        Some("filter_tree") => filter_tree(s, opt_string(args, "text")?)?,
        Some("canvas") => share_canvas(s, string(args, "fill")?)?,
        Some(other) => return Err(format!("there is no action '{other}'")),
    }
    Ok(window_json(s))
}

fn recent(h: &mut Handler, s: &mut Workspace, args: &Args) -> Result<Value, String> {
    let forget = opt_string(args, "forget")?;
    let listed = s.interface().recent_files().to_vec();
    let all = listed.len();
    let mut files = listed;
    files.retain(|f| h.reaches(&f.location));
    let out_of_reach = all - files.len();
    if let Some(location) = forget {
        if !files.iter().any(|f| f.location == location) {
            return Err(format!("'{location}' is not on the list"));
        }
        s.interface_mut().forget_file(location);
        files.retain(|f| f.location != location);
    }
    let files = files.iter();
    let files = files.map(|f| json!({"name": f.name, "location": f.location}));
    Ok(json!({"files": files.collect::<Vec<_>>(), "out_of_reach": out_of_reach}))
}

pub(super) fn call(h: &mut Handler, s: &mut Workspace, name: &str, args: &Args) -> Reply {
    let done = match name {
        "recent_files" => recent(h, s, args),
        _ => window(s, args),
    };
    match done {
        Ok(v) => Reply::ok(v.to_string()),
        Err(why) => Reply::error(why),
    }
}
