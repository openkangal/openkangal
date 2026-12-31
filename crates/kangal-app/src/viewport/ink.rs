// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the user's settings of the view make of a frame: the colours of the
//! selection, and the light, distance and section as the shader reads them
//! (docs/design/view-display.md).

use super::*;
use kangal_core::view_settings::{Faces, Keep, Lights};

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The colour of what is selected (`SELECTED` unless set).
pub(super) fn selected_ink(session: &Session) -> Color32 {
    rgb(session.cx.view.selected)
}

/// The colour of what is under the cursor (`PRESELECTED` unless set).
pub(super) fn preselected_ink(session: &Session) -> Color32 {
    rgb(session.cx.view.preselected)
}

/// Whether faces hide what is behind them in the style shown.
pub(super) fn faces_hide(session: &Session) -> bool {
    session.cx.render_style().hides()
}

/// The colour of unselected solid edges.
pub(super) fn edge_color(session: &Session) -> Color32 {
    // Where no lit face lies behind an edge, it is on the background.
    if session.cx.render_style().faces == Faces::Shaded {
        EDGE
    } else {
        palette(session).wire
    }
}

/// Whether round faces get an outline: where lines alone show the shape.
pub(super) fn outlines_round_faces(session: &Session) -> bool {
    let style = session.cx.render_style();
    style.faces == Faces::Hiding && style.any_edges()
}

/// What parts of the solids the style draws; `moving` while the view moves.
pub(super) fn layers(session: &Session, moving: bool) -> gpu::Layers {
    use kangal_core::view_settings::Moving;
    let style = session.cx.render_style();
    let section = &session.cx.view.section;
    let light = moving && session.cx.view.moving == Moving::FacesOnly && style.hides();
    gpu::Layers {
        faces: style.hides(),
        hiding: style.faces == Faces::Hiding,
        edges: (style.any_edges() || style.isos > 0) && !light,
        hidden_edges: style.hidden_edges && !light,
        cut: section.cuts(),
        caps: section.caps,
    }
}

/// The colours of the background, top and bottom.
pub(super) fn background(session: &Session) -> [Color32; 2] {
    let (top, bottom) = if session.space_swapped() {
        kangal_core::options::SWAPPED_SPACE_COLORS.into()
    } else {
        let o = session.options();
        o.background_colors().into()
    };
    [rgb(top), rgb(bottom)]
}

/// Writes the settings into the uniforms of a picture of `size` pixels,
/// whose model lies within `reach` millimetres of the camera target.
pub(super) fn set_uniforms(
    u: &mut gpu::Uniforms,
    session: &Session,
    size: [f32; 2],
    ppp: f32,
    reach: f64,
) {
    let v = &session.cx.view;
    let light = v.light().as_vec3();
    let part = |percent: u8| f32::from(percent) / 100.0;
    let (even, lamp) = (part(v.ambient), part(v.light_strength));
    u.light = [light.x, light.y, light.z, 0.0];
    u.tone = match v.lights {
        // Nothing but even light: bright enough to see by.
        Lights::None => [(even + 0.5).min(1.0), 0.0, 0.0, 0.0],
        Lights::One | Lights::Two => [even, lamp, part(v.shine), 0.0],
        Lights::Sky => [even, lamp, part(v.shine), 1.0],
    };
    if v.lights == Lights::Two {
        // From the other side, a little lower, half as strong.
        let l = Vec3::new(-light.x, 0.3 * light.y, light.z).normalize_or_zero();
        u.light2 = [l.x, l.y, l.z, 0.5 * lamp];
    }
    if v.depth {
        u.fog = [part(v.depth_strength), reach as f32, -reach as f32, 0.0];
        let [top, bottom] = background(session);
        u.fog_top = paint_gpu::rgba(top);
        u.fog_bottom = paint_gpu::rgba(bottom);
    }
    // Lines of width 1 are the thinnest there are, whatever the screen.
    let width = match v.edge_width {
        0 | 1 => 1.0,
        w => f32::from(w) * ppp,
    };
    u.screen = [size[0], size[1], width, f32::from(v.point_size) * ppp];
    if let Some(c) = v.hidden {
        u.hidden = paint_gpu::rgba(rgb(c));
    }
    let section = &v.section;
    if !section.cuts() {
        return;
    }
    let any = section.keep == Keep::Any;
    // A plane that is off takes nothing; where only what all take is
    // taken, it takes everything, so that it has no say.
    u.cuts = [[0.0, 0.0, 0.0, if any { -1.0 } else { 1.0 }]; 3];
    // A face lying in the plane stays.
    let slack = reach.max(1.0) * 1.0e-6;
    for (slot, cut) in u.cuts.iter_mut().zip(section.active()) {
        let n = -cut.kept();
        let [x, y, z] = n.as_vec3().to_array();
        *slot = [x, y, z, (n.dot(cut.at()) + slack) as f32];
    }
    let hatch = if section.hatch { 9.0 * ppp } else { 0.0 };
    u.cut = [1.0, f32::from(u8::from(any)), hatch, slack as f32];
    if let Some(c) = section.cap {
        u.cap = paint_gpu::rgba(rgb(c));
    }
}
