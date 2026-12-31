# Freeform Shape: entry point

**Freeform Shape** (code id `freeform`) is the home of advanced free-form
modelling. What it holds today: Rebuild, control-point editing, Match Curve and
Match Surface. The details are in [freeform-core.md](freeform-core.md).

## 1. What it is

The subject is:
- curve and surface structure: rebuild, refit, degree, knots;
- control-point editing;
- matching and blending of high continuity;
- deformations;
- quality analyses: curvature comb, zebra, connect checker.

How it is built:
- the **behaviour** is rebuilt in our own kernel;
- it behaves in the usual way of free-form programs;
- names, help text and icons are our own.

## 2. Decisions

1. **One document, one tree.** There are no separate "modelling systems" and
   no separate model-manager layer.
   - Each body carries a kind (B-rep solid, surface, later SubD cage, mesh,
     implicit).
   - Each command declares which kinds it accepts.
   - The Session, tree and journal keep identity, units, history and
     dependencies.
   - Established programs do it the same way (ARCHITECTURE D13).
2. **Link modes.**
   - Reference: refer to an input without changing it.
   - Convert: a visible parametric feature with a tolerance and a measured
     deviation.
   - Bake: an action that cuts the link.
   - Live link: one-way re-run only. No product has general two-way sync.
3. **Control points are a feature.** Edits are stored as displacements keyed
   by control-point index on a structure fixed by **Rebuild**. An upstream
   change re-applies the edit. If the structure no longer matches, the feature
   goes stale with a warning, never an error.
4. **Analyses come from exact derivatives**, never from mesh normals.
5. **Native Rust only**, so that wasm keeps building.
   - Do not use OCCT, CGAL, OpenSubdiv C++, OpenVDB C++, CUDA, truck or curvo
     as kernel dependencies.
   - Algorithms come from papers.
   - GPU work goes through wgpu compute in f32, for display only. Exact results
     stay in f64 on the CPU.

## 3. Legal bounds

- **Allowed:** reproducing command behaviour, plain command names and menu
  structure (Lotus v. Borland; SAS v WPL).
- **Never copy:** anybody's help text, icons, UI artwork or code.
  Do not decompile.
- **Names to avoid:** product names and coined tool names of other programs.
  Feature names are the usual ones where one exists: Control Points.1,
  Match Surface.1, Blend.1, Shape Morphing.1, Wrap Surface.1.

## 4. Not built

Blend surfaces and multi-side matches of the Freeform kind, fairing,
deformations (cage, shape morphing, wrap, bend, twist, taper), subdivision
cages, flattening, mesh tools and 3DM exchange.
