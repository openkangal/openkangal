// SPDX-License-Identifier: AGPL-3.0-or-later
// 3D view shaders. See docs/design/renderer.md.

struct Uniforms {
    view_proj: mat4x4<f32>,
    // World-to-view rotation (upper 3x3 used) for normals.
    view_rot: mat4x4<f32>,
    // xyz: light direction in view space (normalised).
    light: vec4<f32>,
    // Zebra analysis: x 1 when on, y the number of stripes, z their
    // direction in the view (radians), w the dark share of a stripe (0 to 1)
    // and 1 more when the lamps stand in space.
    zebra: vec4<f32>,
    // xyz: offset of a preview toward the viewer (world units), so that it
    // is not lost in the faces it lies on.
    pull: vec4<f32>,
    // xyz: the eye in world space; w 1 in a perspective view (the zebra
    // then reflects the ray from the eye to each point), 0 in a parallel
    // one (every ray runs along the view's -z).
    eye: vec4<f32>,
    // Even light, the lamp's share, shine, 1 for a lighter sky.
    tone: vec4<f32>,
    // The second lamp: direction in view space, its share.
    light2: vec4<f32>,
    // Fading with distance: how much, the depth where it begins, the depth
    // where it is whole; the colours it fades into, top and bottom.
    fog: vec4<f32>,
    fog_top: vec4<f32>,
    fog_bottom: vec4<f32>,
    // xyz: the camera target, where depth is 0.
    aim: vec4<f32>,
    // Width and height of the picture, width of lines, size of points (px).
    screen: vec4<f32>,
    // rgb: colour of hidden edges when w is 1.
    hidden: vec4<f32>,
    // A section: a plane takes the side where dot(xyz, p) > w.
    cuts: array<vec4<f32>, 3>,
    // x 1: a section is on; y 1: only what all planes take is taken;
    // z: pixels between hatch lines (0: none); w: how far beyond a plane a
    // point in it may come to lie.
    cut: vec4<f32>,
    // rgb: colour of the cut when w is 1.
    cap: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

// ---- section and distance --------------------------------------------------------

// Does the section take the point away? The planes stand `less` nearer.
fn taken_from(p: vec3<f32>, less: f32) -> bool {
    let a = dot(u.cuts[0].xyz, p) > u.cuts[0].w - less;
    let b = dot(u.cuts[1].xyz, p) > u.cuts[1].w - less;
    let c = dot(u.cuts[2].xyz, p) > u.cuts[2].w - less;
    if (u.cut.y > 0.5) {
        return a && b && c;
    }
    return a || b || c;
}

fn taken(p: vec3<f32>) -> bool {
    return taken_from(p, 0.0);
}

// The colour as far away as `world` is: nearer to the background's.
fn faded(rgb: vec3<f32>, world: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    if (!(u.fog.x > 0.0)) {
        return rgb;
    }
    let z = (u.view_rot * vec4<f32>(world - u.aim.xyz, 0.0)).z;
    let far = clamp((u.fog.y - z) / max(u.fog.y - u.fog.z, 1e-6), 0.0, 1.0);
    let behind = mix(u.fog_top.rgb, u.fog_bottom.rgb, clamp(at.y / u.screen.y, 0.0, 1.0));
    return mix(rgb, behind, u.fog.x * far);
}

// ---- faces and preview --------------------------------------------------------

struct MeshIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    // Of faces that coincide the one with the lowest number is seen.
    @location(3) layer: f32,
};

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    // Taken inside the triangle: a pixel only partly on it would read the
    // normal and the place past its border, and flash bright beside an edge.
    @location(0) @interpolate(perspective, centroid) normal: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(perspective, centroid) world: vec3<f32>,
};

// A face goes back by as much as it falls away over a pixel, so that a line
// on it is seen, but never by more than this many pixels: a wall seen
// almost edge-on falls away without end, and what lies close behind the
// body would show where the wall meets it.
const MOST_BACK: f32 = 3.0;

// How far back the point goes, for `clip.z`; `n` is its normal in the view.
// Each layer adds half a pixel, more on a slanted face: the triangles of two
// faces that coincide differ by less (`pixels_back` in kangal-core says the same).
fn pushed(clip: vec4<f32>, n: vec3<f32>, world: vec3<f32>, layer: f32) -> f32 {
    var ray = vec3<f32>(0.0, 0.0, -1.0);
    if (u.eye.w > 0.5) {
        let at = (u.view_rot * vec4<f32>(world - u.eye.xyz, 0.0)).xyz;
        ray = vec3<f32>(at.xy / max(-at.z, 1e-6), -1.0);
    }
    let falls = min(length(n.xy) / max(abs(dot(n, ray)), 1e-6), MOST_BACK);
    // The view's right and its way in, in the world.
    let m = u.view_rot;
    let right = vec4<f32>(m[0].x, m[1].x, m[2].x, 0.0);
    let inward = vec4<f32>(-m[0].z, -m[1].z, -m[2].z, 0.0);
    // What a pixel's width of way in adds to the depth: the same for every
    // point, in a perspective view too.
    let into = u.view_proj * inward;
    let pixel = 2.0 / max(abs((u.view_proj * right).x) * u.screen.x, 1e-12);
    let back = falls + 0.5 * layer * (1.0 + falls);
    return back * (into.z * clip.w - clip.z * into.w) * pixel;
}

@vertex
fn vs_mesh(v: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip = u.view_proj * vec4<f32>(v.position, 1.0);
    out.normal = (u.view_rot * vec4<f32>(v.normal, 0.0)).xyz;
    out.color = v.color;
    out.world = v.position;
    out.clip.z += pushed(out.clip, out.normal, v.position, v.layer);
    return out;
}

// A preview: pulled toward the viewer by a few pixels, so that a preview
// lying on a face (Control Points on its input surface, a fillet on its
// body) does not fight with it for depth where the tessellations differ.
@vertex
fn vs_preview(v: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip = u.view_proj * vec4<f32>(v.position + u.pull.xyz, 1.0);
    out.normal = (u.view_rot * vec4<f32>(v.normal, 0.0)).xyz;
    out.color = v.color;
    out.world = v.position;
    return out;
}

// A unit normal that never divides by zero: a degenerate triangle (or a
// zero vertex normal) gives a zero vector, whose normalize() is NaN and
// draws black pixels in shading and zebra. Such a normal faces the viewer.
fn safe_normal(v: vec3<f32>) -> vec3<f32> {
    let len2 = dot(v, v);
    if (!(len2 > 1e-20)) {
        return vec3<f32>(0.0, 0.0, 1.0);
    }
    return v * inverseSqrt(len2);
}

// A face seen from behind (only sheets are drawn so: solids cull back
// faces) is lit with its normal turned to the viewer.
fn lit(v: MeshOut, front: bool) -> vec4<f32> {
    let unit = safe_normal(v.normal);
    let n = select(-unit, unit, front);
    // Zebra: parallel light bars reflected in the surface. The ray from
    // the eye (in view space: (0, 0, -1) in a parallel view, from the eye
    // to the point in a perspective one) is reflected about the exact
    // vertex normal, r = d - 2 (d . n) n; the stripes are the bars of one
    // coordinate of r along the chosen direction. In a parallel view
    // r.xy = (2 nz nx, 2 nz ny). Lamps in space: the ray is turned back into
    // the world, and its y and z are taken, which are the right and the up of
    // the view from the front.
    var d = vec3<f32>(0.0, 0.0, -1.0);
    if (u.eye.w > 0.5) {
        d = safe_normal((u.view_rot * vec4<f32>(v.world - u.eye.xyz, 0.0)).xyz);
    }
    let ray = d - 2.0 * dot(d, n) * n;
    let world = vec4<f32>(ray, 0.0) * u.view_rot;
    let r = select(ray.xy, world.yz, u.zebra.w >= 1.0);
    let x = dot(r, vec2<f32>(cos(u.zebra.z), sin(u.zebra.z))) * u.zebra.y * 0.5 + 0.5;
    let width = max(fwidth(x), 1e-4);
    let dark = 0.5 * fract(u.zebra.w);
    let bar = smoothstep(dark - width, dark + width, abs(fract(x) - 0.5));
    if (u.zebra.x > 0.5) {
        let stripe = mix(0.04, 0.96, bar);
        let rgb = mix(vec3<f32>(stripe), v.color.rgb, 0.1);
        return vec4<f32>(rgb * v.color.a, v.color.a);
    }
    // The sky lights what looks up more than what looks down.
    let sky = mix(1.0, 1.0 + 0.45 * n.y, u.tone.w);
    let shade = u.tone.x * sky + u.tone.y * clamp(dot(n, u.light.xyz), 0.0, 1.0)
        + u.light2.w * clamp(dot(n, u.light2.xyz), 0.0, 1.0);
    var rgb = v.color.rgb * shade;
    if (u.tone.z > 0.0) {
        let half_way = safe_normal(u.light.xyz + vec3<f32>(0.0, 0.0, 1.0));
        rgb += vec3<f32>(u.tone.z * pow(max(dot(n, half_way), 0.0), 40.0));
    }
    // Premultiplied alpha, gamma-space colours (like egui).
    return vec4<f32>(faded(rgb, v.world, v.clip.xy) * v.color.a, v.color.a);
}

@fragment
fn fs_mesh(v: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return lit(v, front);
}

@fragment
fn fs_mesh_cut(v: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let color = lit(v, front);
    if (taken(v.world)) {
        discard;
    }
    return color;
}

// A face that only hides: it fills the depth and leaves the picture.
@fragment
fn fs_nothing() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

@fragment
fn fs_nothing_cut(v: MeshOut) -> @location(0) vec4<f32> {
    if (taken(v.world)) {
        discard;
    }
    return vec4<f32>(0.0);
}

// A wall that is counted (gpu/fill.rs). One that lies in the plane counts
// where the line of sight enters there, and not where it leaves: the body
// behind the plane is whole, the one before it is gone.
@fragment
fn fs_count(v: MeshOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (taken_from(v.world, select(2.0 * u.cut.w, 0.0, front))) {
        discard;
    }
    return vec4<f32>(0.0);
}

// The filled cut and the box about a body, where they are.
@vertex
fn vs_fill(v: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip = u.view_proj * vec4<f32>(v.position, 1.0);
    out.normal = v.normal;
    out.color = v.color;
    out.world = v.position;
    return out;
}

@fragment
fn fs_fill(v: MeshOut) -> @location(0) vec4<f32> {
    var rgb = mix(v.color.rgb * 0.92, u.cap.rgb, u.cap.w);
    if (u.cut.z > 0.0 && fract((v.clip.x + v.clip.y) / u.cut.z) * u.cut.z < 1.2) {
        rgb *= 0.55;
    }
    return vec4<f32>(faded(rgb, v.world, v.clip.xy) * v.color.a, v.color.a);
}

// ---- lines --------------------------------------------------------------------

struct LineIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) world: vec3<f32>,
    // Across a point, from -1 to 1.
    @location(2) across: vec2<f32>,
};

fn line_out(clip: vec4<f32>, color: vec4<f32>, world: vec3<f32>) -> LineOut {
    var out: LineOut;
    out.clip = clip;
    out.color = color;
    out.world = world;
    out.across = vec2<f32>(0.0);
    return out;
}

// Half a pixel or so toward the viewer: along a sharply bent nose the
// faces beside an edge cover it here and there.
fn near_clip(p: vec3<f32>) -> vec4<f32> {
    return u.view_proj * vec4<f32>(p + 0.25 * u.pull.xyz, 1.0);
}

@vertex
fn vs_line(v: LineIn) -> LineOut {
    return line_out(near_clip(v.position), v.color, v.position);
}

// The outline of a cut, in front of the filled cut it bounds.
@vertex
fn vs_outline(v: LineIn) -> LineOut {
    let clip = u.view_proj * vec4<f32>(v.position + 1.5 * u.pull.xyz, 1.0);
    return line_out(clip, v.color, v.position);
}

struct WideIn {
    @location(0) a: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) b: vec3<f32>,
};

// A line as a strip as wide as set: four corners, two at each end.
@vertex
fn vs_wide(@builtin(vertex_index) i: u32, v: WideIn) -> LineOut {
    var a = near_clip(v.a);
    var b = near_clip(v.b);
    var wa = v.a;
    var wb = v.b;
    // The part behind the eye (perspective) has no place on the screen.
    let least = 1e-3 * max(max(a.w, b.w), 1e-6);
    if (a.w < least && b.w > least) {
        let t = (least - a.w) / (b.w - a.w);
        a = mix(a, b, t);
        wa = mix(wa, wb, t);
    } else if (b.w < least && a.w > least) {
        let t = (least - b.w) / (a.w - b.w);
        b = mix(b, a, t);
        wb = mix(wb, wa, t);
    }
    let along = (b.xy / b.w - a.xy / a.w) * u.screen.xy;
    let len = length(along);
    var dir = vec2<f32>(1.0, 0.0);
    if (len > 1e-6) {
        dir = along / len;
    }
    let side = f32(i & 1u) * 2.0 - 1.0;
    let end = f32((i >> 1u) & 1u);
    let at = mix(a, b, end);
    // Half the width to the side; a little past the end closes corners.
    let px = (vec2<f32>(-dir.y, dir.x) * side + dir * (end * 2.0 - 1.0) * 0.5)
        * 0.5 * u.screen.z;
    let clip = vec4<f32>(at.xy + px * 2.0 / u.screen.xy * at.w, at.zw);
    return line_out(clip, v.color, mix(wa, wb, end));
}

// A point as a dot of the size set.
@vertex
fn vs_point(@builtin(vertex_index) i: u32, v: LineIn) -> LineOut {
    let corner = vec2<f32>(f32(i & 1u), f32((i >> 1u) & 1u)) * 2.0 - 1.0;
    let at = u.view_proj * vec4<f32>(v.position + 0.75 * u.pull.xyz, 1.0);
    let clip = vec4<f32>(at.xy + corner * u.screen.w / u.screen.xy * at.w, at.zw);
    var out = line_out(clip, v.color, v.position);
    out.across = corner;
    return out;
}

@fragment
fn fs_line(v: LineOut) -> @location(0) vec4<f32> {
    return vec4<f32>(faded(v.color.rgb, v.world, v.clip.xy) * v.color.a, v.color.a);
}

// An edge of the model: a section cuts it.
@fragment
fn fs_edge(v: LineOut) -> @location(0) vec4<f32> {
    if (u.cut.x > 0.5 && taken(v.world)) {
        discard;
    }
    return vec4<f32>(faded(v.color.rgb, v.world, v.clip.xy) * v.color.a, v.color.a);
}

@fragment
fn fs_point(v: LineOut) -> @location(0) vec4<f32> {
    if (dot(v.across, v.across) > 1.0 || (u.cut.x > 0.5 && taken(v.world))) {
        discard;
    }
    return vec4<f32>(faded(v.color.rgb, v.world, v.clip.xy) * v.color.a, v.color.a);
}

// Edges behind faces (Hidden Edges): light and faint, or in the colour set.
@fragment
fn fs_hidden_edge(v: LineOut) -> @location(0) vec4<f32> {
    if (u.cut.x > 0.5 && taken(v.world)) {
        discard;
    }
    let faint = mix(v.color.rgb, vec3<f32>(0.85, 0.88, 0.95), 0.6);
    let rgb = mix(faint, u.hidden.rgb, u.hidden.w);
    let a = v.color.a * mix(0.45, 0.8, u.hidden.w);
    return vec4<f32>(rgb * a, a);
}
