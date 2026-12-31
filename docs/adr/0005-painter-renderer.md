# ADR-0005: Depth-sorted painter rendering at the start

- **Status:** Superseded on 2026-11-16 by [design/renderer.md](../design/renderer.md). The painter path remains as a fallback when no wgpu device is available.
- **Context:** The 3D view needs to work on desktop and web from the first slice. A
  GPU render pass inside egui is more code and more API risk than the start needs.
- **Decision:** The view projects triangles and edges on the CPU, sorts them by
  depth and draws them with the egui painter. Back faces are culled. Picking is CPU
  ray casting against the display mesh.
- **Why:** Backend-independent, runs on wasm unchanged, a few hundred lines.
- **Consequences:** No depth buffer: intersecting or mutually overlapping geometry can
  be drawn in the wrong order, and large models will be slow. Acceptable for prisms;
  A wgpu renderer replaces it. Picking stays independent of the renderer.
