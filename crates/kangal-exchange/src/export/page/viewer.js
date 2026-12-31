// SPDX-License-Identifier: AGPL-3.0-or-later
// The page of a hand-over (docs/design/hand-over.md, "A page to look at").
// It draws the binary glTF that stands in the page itself. It asks no other
// place for anything, and names go in as text, never as HTML.
(() => {
  "use strict";
  const byId = (id) => document.getElementById(id);
  const canvas = byId("view");
  const say = (text) => { byId("note").textContent = text; };

  // ---- the file ------------------------------------------------------------
  const raw = atob(byId("m").textContent.trim());
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  const words = new DataView(bytes.buffer);
  const headLength = words.getUint32(12, true);
  const head = JSON.parse(new TextDecoder().decode(bytes.subarray(20, 20 + headLength)));
  const data = 20 + headLength + 8;

  const gl = canvas.getContext("webgl2", { antialias: true, alpha: false });
  if (!gl) {
    say("This browser cannot draw in three dimensions (WebGL 2).");
    return;
  }

  // ---- matrices, column by column --------------------------------------------
  const ONE = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  const times = (a, b) => {
    const m = new Array(16).fill(0);
    for (let c = 0; c < 4; c++)
      for (let r = 0; r < 4; r++)
        for (let k = 0; k < 4; k++) m[4 * c + r] += a[4 * k + r] * b[4 * c + k];
    return m;
  };
  const turned = ([x, y, z, w]) => [
    1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w), 0,
    2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w), 0,
    2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y), 0,
    0, 0, 0, 1,
  ];
  const put = (m, p) => [0, 1, 2].map((r) => m[r] * p[0] + m[4 + r] * p[1] + m[8 + r] * p[2] + m[12 + r]);

  // ---- what there is to draw ----------------------------------------------------
  const parent = new Map();
  const shown = [];
  const boxes = new Map();
  const things = [];
  const walk = [[head.scenes[head.scene].nodes[0], ONE]];
  while (walk.length) {
    const [n, above] = walk.pop();
    const node = head.nodes[n];
    let here = above;
    if (node.rotation) here = times(here, turned(node.rotation));
    if (node.matrix) here = times(here, node.matrix);
    shown[n] = true;
    if (node.mesh !== undefined) things.push({ node: n, mesh: node.mesh, at: here });
    for (const c of node.children || []) {
      parent.set(c, n);
      walk.push([c, here]);
    }
  }

  const fill = (target, view) => {
    const b = gl.createBuffer();
    gl.bindBuffer(target, b);
    const v = head.bufferViews[view];
    gl.bufferData(target, bytes.subarray(data + v.byteOffset, data + v.byteOffset + v.byteLength), gl.STATIC_DRAW);
    return b;
  };
  const points = fill(gl.ARRAY_BUFFER, 0);
  const corners = fill(gl.ELEMENT_ARRAY_BUFFER, 1);
  const meshes = head.meshes.map((mesh) => mesh.primitives.map((p) => {
    const at = head.accessors[p.attributes.POSITION];
    const normal = head.accessors[p.attributes.NORMAL];
    const index = head.accessors[p.indices];
    const material = head.materials[p.material];
    const array = gl.createVertexArray();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, points);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 12, at.byteOffset);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 12, normal.byteOffset);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, corners);
    gl.bindVertexArray(null);
    return {
      array, count: index.count, from: index.byteOffset, low: at.min, high: at.max,
      colour: material.pbrMetallicRoughness.baseColorFactor, open: !!material.doubleSided,
    };
  }));

  // ---- drawing -----------------------------------------------------------------
  const compile = (kind, source) => {
    const s = gl.createShader(kind);
    gl.shaderSource(s, source);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    return s;
  };
  const program = gl.createProgram();
  gl.attachShader(program, compile(gl.VERTEX_SHADER, `#version 300 es
    layout(location = 0) in vec3 at;
    layout(location = 1) in vec3 normal;
    uniform mat4 model, camera;
    uniform mat3 turn;
    out vec3 place, facing;
    void main() {
      vec4 p = model * vec4(at, 1.0);
      place = p.xyz;
      facing = turn * mat3(model) * normal;
      gl_Position = camera * p;
    }`));
  gl.attachShader(program, compile(gl.FRAGMENT_SHADER, `#version 300 es
    precision highp float;
    in vec3 place, facing;
    uniform vec4 cut;
    uniform vec3 colour, mark;
    uniform bool cutting, open, chosen, naming;
    out vec4 pixel;
    void main() {
      if (cutting && dot(place, cut.xyz) > cut.w) discard;
      if (naming) { pixel = vec4(mark, 1.0); return; }
      vec3 c = chosen ? mix(colour, vec3(1.0, 0.35, 0.02), 0.6) : colour;
      if (cutting && !open && !gl_FrontFacing) {
        c = c * 0.75;
      } else {
        vec3 n = normalize(facing);
        if (!gl_FrontFacing) n = -n;
        float key = max(dot(n, normalize(vec3(0.4, 0.6, 0.8))), 0.0);
        float side = max(dot(n, normalize(vec3(-0.7, 0.1, 0.4))), 0.0);
        c = c * (0.30 + 0.62 * key + 0.18 * side);
      }
      pixel = vec4(pow(min(c, vec3(1.0)), vec3(1.0 / 2.2)), 1.0);
    }`));
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  const at = {};
  for (const name of ["model", "camera", "turn", "cut", "colour", "mark", "cutting", "open", "chosen", "naming"])
    at[name] = gl.getUniformLocation(program, name);
  gl.enable(gl.DEPTH_TEST);

  const eye = { yaw: -0.6, pitch: 0.5, target: [0, 0, 0], half: 1, reach: 1 };
  const cut = { axis: "", at: 0 };
  // The axes of the model in the scene, whose Y is up.
  const AXES = { x: [1, 0, 0], y: [0, 0, -1], z: [0, 1, 0] };
  let chosen = -1;
  let paper = [1, 1, 1];

  // The rows of the camera: to the right, up, towards the eye.
  const rows = () => {
    const [cy, sy, cp, sp] = [Math.cos(eye.yaw), Math.sin(eye.yaw), Math.cos(eye.pitch), Math.sin(eye.pitch)];
    return [[cy, 0, sy], [sp * sy, cp, -sp * cy], [-cp * sy, sp, cp * cy]];
  };
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const under = (n) => {
    for (let k = n; k !== undefined; k = parent.get(k)) if (k === chosen) return true;
    return false;
  };

  const render = (naming) => {
    const wide = canvas.width / Math.max(canvas.height, 1);
    const [r, u, f] = rows();
    const t = eye.target;
    const [sx, sy, sz] = [1 / (eye.half * wide), 1 / eye.half, -1 / (eye.reach * 2)];
    const camera = [
      r[0] * sx, u[0] * sy, f[0] * sz, 0, r[1] * sx, u[1] * sy, f[1] * sz, 0,
      r[2] * sx, u[2] * sy, f[2] * sz, 0, -dot(r, t) * sx, -dot(u, t) * sy, -dot(f, t) * sz, 1,
    ];
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(...(naming ? [0, 0, 0] : paper), 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.uniformMatrix4fv(at.camera, false, camera);
    gl.uniformMatrix3fv(at.turn, false, [r[0], u[0], f[0], r[1], u[1], f[1], r[2], u[2], f[2]]);
    gl.uniform1i(at.cutting, cut.axis ? 1 : 0);
    gl.uniform4f(at.cut, ...(AXES[cut.axis] || [0, 0, 0]), cut.at);
    gl.uniform1i(at.naming, naming ? 1 : 0);
    things.forEach((thing, k) => {
      if (!shown[thing.node]) return;
      gl.uniformMatrix4fv(at.model, false, thing.at);
      gl.uniform1i(at.chosen, chosen >= 0 && under(thing.node) ? 1 : 0);
      const id = k + 1;
      gl.uniform3f(at.mark, (id & 255) / 255, ((id >> 8) & 255) / 255, ((id >> 16) & 255) / 255);
      for (const p of meshes[thing.mesh]) {
        gl.uniform3f(at.colour, p.colour[0], p.colour[1], p.colour[2]);
        gl.uniform1i(at.open, p.open ? 1 : 0);
        gl.bindVertexArray(p.array);
        gl.drawElements(gl.TRIANGLES, p.count, gl.UNSIGNED_INT, p.from);
      }
    });
    gl.bindVertexArray(null);
  };

  let waiting = false;
  const draw = () => {
    if (waiting) return;
    waiting = true;
    requestAnimationFrame(() => {
      waiting = false;
      render(false);
    });
  };

  // What is under a point of the canvas: drawn once more, each body in a
  // colour that is its number.
  const underPoint = (x, y) => {
    const [w, h] = [canvas.width, canvas.height];
    const picture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, picture);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, w, h);
    const depth = gl.createRenderbuffer();
    gl.bindRenderbuffer(gl.RENDERBUFFER, depth);
    gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h);
    const frame = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, picture, 0);
    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth);
    render(true);
    const pixel = new Uint8Array(4);
    gl.readPixels(x, h - 1 - y, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteFramebuffer(frame);
    gl.deleteRenderbuffer(depth);
    gl.deleteTexture(picture);
    const id = pixel[0] + 256 * pixel[1] + 65536 * pixel[2];
    return id > 0 ? things[id - 1].node : -1;
  };

  // ---- the box and the views ---------------------------------------------------
  const box = () => {
    const [low, high] = [[Infinity, Infinity, Infinity], [-Infinity, -Infinity, -Infinity]];
    for (const thing of things) {
      if (!shown[thing.node]) continue;
      if (!boxes.has(thing)) {
        const [a, b] = [[Infinity, Infinity, Infinity], [-Infinity, -Infinity, -Infinity]];
        for (const p of meshes[thing.mesh])
          for (let k = 0; k < 8; k++) {
            const q = put(thing.at, [0, 1, 2].map((i) => ((k >> i) & 1 ? p.high[i] : p.low[i])));
            for (let i = 0; i < 3; i++) {
              a[i] = Math.min(a[i], q[i]);
              b[i] = Math.max(b[i], q[i]);
            }
          }
        boxes.set(thing, [a, b]);
      }
      const [a, b] = boxes.get(thing);
      for (let i = 0; i < 3; i++) {
        low[i] = Math.min(low[i], a[i]);
        high[i] = Math.max(high[i], b[i]);
      }
    }
    return low[0] <= high[0] ? [low, high] : null;
  };
  const whole = box();
  eye.reach = Math.max(Math.hypot(...[0, 1, 2].map((i) => whole[1][i] - whole[0][i])), 1e-9);
  const fit = () => {
    const now = box();
    if (!now) return;
    const [low, high] = now;
    eye.target = [0, 1, 2].map((i) => (low[i] + high[i]) / 2);
    const size = [0, 1, 2].map((i) => (high[i] - low[i]) / 2);
    const [r, u] = rows();
    const reach = (d) => size[0] * Math.abs(d[0]) + size[1] * Math.abs(d[1]) + size[2] * Math.abs(d[2]);
    const wide = canvas.width / Math.max(canvas.height, 1);
    eye.half = Math.max(reach(u), reach(r) / wide, 1e-9) * 1.08;
    draw();
  };
  const quarter = Math.PI / 2;
  const VIEWS = {
    front: [0, 0], back: [Math.PI, 0], right: [-quarter, 0], left: [quarter, 0],
    top: [0, quarter], bottom: [0, -quarter], aslant: [-0.6, 0.5],
  };
  for (const [name, [yaw, pitch]] of Object.entries(VIEWS))
    byId(name).addEventListener("click", () => {
      [eye.yaw, eye.pitch] = [yaw, pitch];
      fit();
    });
  byId("fit").addEventListener("click", fit);

  // ---- the cut --------------------------------------------------------------------
  const slider = byId("depth");
  const cutNow = () => {
    cut.axis = byId("cut").value;
    slider.disabled = !cut.axis;
    if (cut.axis) {
      const n = AXES[cut.axis];
      const ends = [dot(n, whole[0]), dot(n, whole[1])].sort((a, b) => a - b);
      cut.at = ends[0] + (ends[1] - ends[0]) * (slider.value / slider.max);
    }
    draw();
  };
  byId("cut").addEventListener("change", cutNow);
  slider.addEventListener("input", cutNow);

  // ---- the hand --------------------------------------------------------------------
  const hands = new Map();
  let moved = 0;
  const shift = (dx, dy) => {
    const unit = (2 * eye.half) / canvas.clientHeight;
    const [r, u] = rows();
    eye.target = eye.target.map((v, i) => v - r[i] * dx * unit + u[i] * dy * unit);
  };
  const zoom = (by, x, y) => {
    const unit = (2 * eye.half) / canvas.clientHeight;
    const [dx, dy] = [x - canvas.clientWidth / 2, y - canvas.clientHeight / 2];
    const [r, u] = rows();
    const keep = 1 - by;
    eye.target = eye.target.map((v, i) => v + (r[i] * dx - u[i] * dy) * unit * keep);
    eye.half = Math.min(Math.max(eye.half * by, eye.reach * 1e-5), eye.reach * 20);
  };
  canvas.addEventListener("pointerdown", (e) => {
    canvas.setPointerCapture(e.pointerId);
    hands.set(e.pointerId, [e.offsetX, e.offsetY]);
    if (hands.size === 1) moved = 0;
  });
  canvas.addEventListener("pointermove", (e) => {
    const was = hands.get(e.pointerId);
    if (!was) return;
    const [dx, dy] = [e.offsetX - was[0], e.offsetY - was[1]];
    moved += Math.abs(dx) + Math.abs(dy);
    if (hands.size === 2) {
      const other = [...hands.entries()].find(([id]) => id !== e.pointerId)[1];
      const far = (p) => Math.max(Math.hypot(p[0] - other[0], p[1] - other[1]), 1);
      zoom(far(was) / far([e.offsetX, e.offsetY]), (e.offsetX + other[0]) / 2, (e.offsetY + other[1]) / 2);
      shift(dx / 2, dy / 2);
    } else if (e.shiftKey || e.buttons & 6) {
      shift(dx, dy);
    } else {
      eye.yaw += dx * 0.008;
      eye.pitch = Math.min(Math.max(eye.pitch + dy * 0.008, -quarter), quarter);
    }
    hands.set(e.pointerId, [e.offsetX, e.offsetY]);
    draw();
  });
  const lift = (e) => {
    if (!hands.delete(e.pointerId) || hands.size || moved > 4 || e.type !== "pointerup" || e.button !== 0) return;
    const by = canvas.width / canvas.clientWidth;
    choose(underPoint(Math.floor(e.offsetX * by), Math.floor(e.offsetY * by)));
  };
  canvas.addEventListener("pointerup", lift);
  canvas.addEventListener("pointercancel", lift);
  canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    const lines = e.deltaMode === 1 ? 30 : 1;
    zoom(Math.exp(Math.max(-200, Math.min(200, e.deltaY * lines)) * 0.0015), e.offsetX, e.offsetY);
    draw();
  }, { passive: false });
  canvas.addEventListener("keydown", (e) => {
    const step = 0.1;
    const middle = [canvas.clientWidth / 2, canvas.clientHeight / 2];
    const keys = {
      ArrowLeft: () => { eye.yaw -= step; }, ArrowRight: () => { eye.yaw += step; },
      ArrowUp: () => { eye.pitch = Math.max(eye.pitch - step, -quarter); },
      ArrowDown: () => { eye.pitch = Math.min(eye.pitch + step, quarter); },
      "+": () => zoom(0.85, ...middle), "-": () => zoom(1 / 0.85, ...middle),
      f: fit, Escape: () => choose(-1),
    };
    if (!keys[e.key]) return;
    e.preventDefault();
    keys[e.key]();
    draw();
  });

  // ---- the tree --------------------------------------------------------------------
  const lines = new Map();
  const any = (n) => {
    const below = head.nodes[n].children || [];
    return below.length ? below.some((c) => shown[c]) : shown[n];
  };
  const tick = (n) => {
    const line = lines.get(n);
    if (line) line.tick.checked = shown[n];
  };
  const show = (n, on) => {
    const all = [n];
    while (all.length) {
      const k = all.pop();
      shown[k] = on;
      tick(k);
      for (const c of head.nodes[k].children || []) all.push(c);
    }
    for (let k = parent.get(n); k !== undefined; k = parent.get(k)) {
      shown[k] = any(k) || (head.nodes[k].mesh !== undefined && shown[k]);
      tick(k);
    }
    draw();
  };
  const choose = (n) => {
    const before = lines.get(chosen);
    if (before) before.row.classList.remove("chosen");
    chosen = n;
    const node = n >= 0 ? head.nodes[n] : null;
    // A body says nothing of its part: that stands on the node above it.
    let about = node && node.extras;
    if (node && !about && parent.has(n)) about = head.nodes[parent.get(n)].extras;
    byId("name").textContent = node ? node.name || "" : "";
    byId("number").textContent = (about && about.partNumber) || "";
    byId("words").textContent = (about && about.description) || "";
    if (node) {
      const way = [];
      for (let k = parent.get(n); k !== undefined; k = parent.get(k)) way.unshift(k);
      for (const k of way) if (lines.has(k)) lines.get(k).open(true);
      const line = lines.get(n);
      if (line) {
        line.row.classList.add("chosen");
        line.row.scrollIntoView({ block: "nearest" });
      }
    }
    draw();
  };
  // The lines below one are made when it is opened first.
  const line = (n, into, depth) => {
    const node = head.nodes[n];
    const below = node.children || [];
    const item = document.createElement("li");
    const row = document.createElement("div");
    const fold = document.createElement("button");
    fold.type = "button";
    fold.className = "fold";
    fold.textContent = below.length ? "+" : "";
    fold.disabled = !below.length;
    fold.setAttribute("aria-label", "Open or close");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = shown[n];
    box.setAttribute("aria-label", "Show " + (node.name || "body"));
    box.addEventListener("change", () => show(n, box.checked));
    const name = document.createElement("button");
    name.type = "button";
    name.className = "name";
    name.textContent = node.name || "Body";
    name.addEventListener("click", () => choose(n));
    row.append(fold, box, name);
    item.append(row);
    into.append(item);
    let list = null;
    const open = (on) => {
      if (!below.length) return;
      if (on && !list) {
        list = document.createElement("ul");
        item.append(list);
        for (const c of below) line(c, list, depth + 1);
      }
      if (list) list.hidden = !on;
      fold.textContent = on ? "\u2212" : "+";
      fold.setAttribute("aria-expanded", String(on));
    };
    fold.addEventListener("click", () => open(!list || list.hidden));
    lines.set(n, { row, tick: box, open });
    if (depth < 1) open(true);
  };
  const top = head.scenes[head.scene].nodes[0];
  for (const n of head.nodes[top].children) line(n, byId("tree"), 0);

  // ---- the size --------------------------------------------------------------------
  const size = () => {
    const by = window.devicePixelRatio || 1;
    canvas.width = Math.max(1, Math.round(canvas.clientWidth * by));
    canvas.height = Math.max(1, Math.round(canvas.clientHeight * by));
    const [r, g, b] = getComputedStyle(canvas).backgroundColor.match(/[\d.]+/g).map(Number);
    paper = [r / 255, g / 255, b / 255];
    draw();
  };
  new ResizeObserver(size).observe(canvas);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", size);
  size();
  cutNow();
  fit();
})();
