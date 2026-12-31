# Vision and Principles

## The goal

> **Build a modern, extensible, open-source, Rust-based CAD program whose
> licence is entirely in our own hands.**

This sentence is the project's compass. A decision that weakens any of these
properties is the wrong decision.

| Property | What it means | How it is protected |
|----------|---------------|---------------------|
| **The usual way of CAD** | The usage logic is that of large CAD programs: command → selection → value → OK, selection → command, specification tree, workbenches, contextual menus, mouse scheme | Every behaviour is what a trained CAD user expects |
| **Modern** | Visual language, performance, a web build, use by AI agents, immediate feedback | egui + GPU renderer, wasm, MCP interface |
| **Extensible** | New commands, workbenches and file formats can be added without touching the core | Table-driven workbenches, the `Command` trait, a plugin API (see [DEVELOPING.md](DEVELOPING.md)) |
| **Open source** | Source, documentation, roadmap and decision records are public | GitHub repository, [ROADMAP.md](ROADMAP.md), [adr/](adr/) |
| **Rust-based** | One language from kernel to interface; no C/C++ kernel dependency | Our own B-rep kernel (`kangal-kernel`) |
| **Licence is ours** | Public licence AGPL-3.0-or-later; the project owner owns it completely and can also license or sell it under other terms; we depend on nobody | The ownership, dependency and clean-room rules below ([ADR-0004](adr/0004-licence.md)) |

## Licence and ownership rules

0. **AGPL-3.0-or-later in public, full ownership in private.** Everyone gets OpenKangal
   under the AGPL, so nobody else can close it. The project owner keeps the right to
   offer it under other terms (dual licensing), which is what makes selling possible.
1. **Core functions are our code.** The geometry kernel, constraint solvers, document
   model, file readers/writers and interaction logic are written in this repository.
   No external library is depended on in these areas.
2. **Dependencies are permissively licensed only:** MIT, Apache-2.0, BSD, ISC, Zlib,
   BSL-1.0, Unicode, 0BSD, Unlicense; fonts: Apache-2.0 or MIT (the bundled one is Roboto, Apache-2.0).
   **Forbidden:** copyleft licences (GPL, LGPL, AGPL, MPL) and commercial or
   source-available licences — a copyleft dependency would be compatible with our
   public licence but would bind any commercially licensed edition. The rule is
   enforced in CI by `deny.toml`.
3. **Dependencies are for auxiliary work:** windowing, GPU access, serialisation,
   math types. If a dependency disappears, the substance of the product must survive.
4. **Clean room.** The code, icons, help texts, screenshots and file-format
   internals of other programs are never copied. Behaviour is redesigned from the usage logic anyone
   can observe and from public standards (ISO 10303 STEP, IGES, DXF). Icons are
   original artwork.
5. **Trademark.** Names of other programs belong to their owners. They are not used in the product name, logo or promotion, and are named only where a file format or a licence needs it. Closed files of other programs are not read directly; exchange goes through STEP.
6. **Contributors assign their rights.** Whoever adds to the code gives up all rights
   in the part they add, in favour of the project owner
   ([legal/CLA.md](legal/CLA.md)), and may go on using that part. No outside
   contribution is merged without it. Third-party GPL code is never copied
   in, because it could not be assigned.
7. **The name and logo** "OpenKangal" are not covered by the AGPL; trademark use stays
   with the project owner.

## Design principles

1. **Front ends do not model.** The GUI, agents and tests use the same `Session` API;
   the GUI contains no command-specific code ([ARCHITECTURE.md](ARCHITECTURE.md) §3).
2. **Shared mechanism first, command second.** When a behaviour is needed a second
   time it moves into shared infrastructure; one-off shortcuts are not written.
3. **An untested flow does not work.** Every command has a headless flow test, every
   GUI behaviour a click test, every kernel operation a topology and measure check.
4. **Global product.** No assumption about a machine, operating system or language;
   desktop (Windows, Linux, macOS) and web build together; all text is translatable.
5. **Real geometry.** The model is a true B-rep, not a triangle mesh; meshes are for
   display only. STEP exchange and exact measurement depend on this.
6. **Backward-compatible files.** The file format is versioned; a part saved by
   any release always opens in the later ones. Files from before the first release of
   OpenKangal are not read.
7. **Open records.** Decisions are kept as ADRs, what is planned in the roadmap, what is
   open in the backlog.

## Out of scope (for now)

- A PLM / PDM server with users and permissions.
- Running macros of other CAD programs.
- Reading closed file formats directly.
- The V6 / 3DEXPERIENCE interaction model.
