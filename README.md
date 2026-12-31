<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/openkangal-lockup-dark.png">
    <img src="assets/logo/openkangal-lockup.png" alt="OpenKangal: a kangal puppy above the name" width="300">
  </picture>
</p>

<p align="center">
  <b>Don’t draw it. Design it.</b>
</p>

<p align="center">
  Open-source parametric CAD and engineering analysis, written in Rust<br>
  with its own geometry kernel, constraint solver and solvers for analysis.
</p>

<p align="center">
  <a href="#build-and-run">Build and run</a> ·
  <a href="docs/guide/README.md">Guide</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="docs/TOOLS.md">Tool reference</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="docs/rules/README.md">How we work</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="assets/showcase/gearbox.png">
    <img src="assets/showcase/gearbox.webp" alt="An 8-speed gearbox is designed in OpenKangal: a gear from its sketch, eight pairs on two shafts, bearings and housing, the housing cut open, the gears turning" width="960">
  </picture>
  <br>
  <sub>An 8-speed gearbox, built step by step in OpenKangal: 48 parts, eight gear pairs with true involute teeth. Sped up.</sub>
</p>

OpenKangal works in the way of the large CAD programs: command → selection → value → OK, or
selection → command, with a specification tree and workbenches, in a window with one
ribbon. It runs on the desktop and in the browser. The name comes from the kangal, the
shepherd dog of Anatolia: strong, calm and reliable.

**Why OpenKangal**

- **One model from sketch to result.** Design a part, put it in an assembly, analyse it
  and draw it without leaving the program or converting a file.
- **Our own core.** The geometry kernel, the constraint solver and the solvers for
  analysis are written in Rust in this repository, open to read and to check.
- **Results you can check.** Problems with known answers are solved by the program and
  published with their errors.
- **It works without a window.** Started as `openkangal --mcp` the program never opens one.
  An AI agent or a script draws, analyses and saves with it through the same commands as you, and you open the result
  in the window. The file formats are documented.

> OpenKangal is an independent project. It contains no code, text or pictures of another
> CAD program and belongs to no maker of one.

**State:** 0.1.1 is the first release, an early version. It does a great deal, and some of it goes wrong:
read the [known faults](docs/KNOWN-FAULTS.md) before you rely on a result, and
[how to judge one](docs/guide/trust.md). How versions are counted: [ADR-0008](docs/adr/0008-versioning.md).

## Download

The packages lie on the [page of the releases](https://github.com/openkangal/openkangal/releases): for Windows and
Linux (64 bit), and the version for the browser, which you put on a web server of your own. Unpack the archive and start
`openkangal.exe`, on Linux `openkangal`. The programs are not signed yet, so Windows warns before the first start;
`SHA256SUMS.txt` beside them tells whether a file arrived whole. The Linux package needs Ubuntu 24.04 or a system as new. For macOS there is no package yet:
[build it yourself](#build-and-run). The program is tested on Windows; Linux and macOS are not tested regularly.

## A look inside

**A small jet engine, cut open:** compressor wheel in blue, combustor in orange, turbine in red. A design study made in OpenKangal,
sized, drawn, put together and partly analysed in one program; it has not been built.

![A small jet engine with about a quarter of its housing taken away: compressor wheel, combustor, shaft and turbine](assets/showcase/engine.png)

| A flask of several bodies, whole and in section | Teeth of the gearbox in mesh |
|---|---|
| ![A flask with cap, sleeve and base beside its section](assets/showcase/flask.png) | ![Blue and orange gears of the gearbox in mesh, a red shift collar behind them](assets/showcase/gearbox-teeth.png) |

**An assembly in vibration:** a bearing bracket bolted to its base, in the shape of its
lowest natural frequency. Red moves most; the white lines are the shape at rest.

![First natural shape of a bolted bearing bracket](assets/showcase/bearing-vibration.png)

| A design graph that changes a thickness until the stress is low enough | A vase built by blocks and wires |
|---|---|
| ![Blocks of a design graph: thickness, study, limit and the way back](crates/kangal-app/tests/snapshots/design_graph.png) | ![A vase built by blocks beside its 3D view](crates/kangal-app/tests/snapshots/artisan_vase.png) |

## What it does

**Design**

- **Sketcher** with automatic constraints, dimensions, dragging and projection of 3D
  edges, solved by our own constraint solver.
- **Part Design:** Pad, Pocket, Shaft, Groove, Hole, Rib, Slot, lofts, fillets,
  chamfers, drafts, shells, patterns, and several bodies with boolean operations.
- **Surfaces and free-form shapes, sheet metal, composites**, and standard parts such
  as screws, bearings and profiles by family and size.
- **Assemblies** with constraints, clash and kinematics; **drawings** with views,
  dimensions and tolerances.
- **Parameters and formulas** (`Pad.1\FirstLimit\Length = H * 2`), design tables,
  materials, exact measuring and mass properties.
- **Artisan**, a canvas of blocks and wires that builds geometry, and **Generative
  Texture** for lattices and textures.
- **Manufacturability:** a part checked against machining, printing, sheet metal,
  moulding and casting.

**Analysis**

- A map of studies that hand results to each other: static, nonlinear, frequency,
  buckling, vibration and shock, impact and drop, mechanisms, thin parts and frames,
  heat, flow, sound, electric fields, fatigue, cracks, rotors and shape optimisation,
  on parts and assemblies.
- 53 problems with known answers are solved by the program and listed with their
  errors ([docs/verification.md](docs/verification.md)). Computed values are no
  substitute for a test or for the judgement of an engineer.
- A **design graph** changes a design, analyses it and goes on from the result.

**Files and automation**

- Native files are specified and have a JSON Schema ([docs/format](docs/format/)).
  Until version 1.0.0 a new version may not open files of an earlier one, and commands
  may change; each release says so at the top with what to do (keep the old program, or
  save as STEP first), and from 1.0.0 on your files stay readable.
- Import of STL, STEP and IGES; export to STEP, IGES, STL, OBJ and 3MF, drawings to PDF.
- Every action is recorded in a journal; [macros](docs/guide/macros.md) are readable
  scripts and [plugins](docs/guide/plugins.md) folders of scripts that add commands.
- An MCP server gives AI agents the same commands, state and help as the window.

Every command with its steps and limits: [docs/TOOLS.md](docs/TOOLS.md). What comes
next: [docs/ROADMAP.md](docs/ROADMAP.md).

## Build and run

You need a current stable [Rust](https://rustup.rs) toolchain. On Linux also the
packages `libxkbcommon-dev`, `libwayland-dev` and `libgtk-3-dev`. The first build takes
several minutes.

```bash
cargo run --release -p kangal-app
```

In the browser (needs [trunk](https://trunkrs.dev), run from `crates/kangal-app`):

```bash
trunk serve --release
```

The program is developed and tested on Windows; Linux and macOS are built from the
same code but not tested regularly. Tests and checks:
[docs/DEVELOPING.md](docs/DEVELOPING.md).

## First steps

[Your first part in ten minutes](docs/guide/start.md), then the
[guide](docs/guide/README.md) by what you want to do.

Press **F2** over a tool for what it does and how to use it, or **Ctrl+K** to search
for one. The mouse:

| Gesture | Result |
|---------|--------|
| Middle button drag | Pan |
| Middle click | Centre the view (and the rotation) on the point clicked |
| Middle + left or right button drag | Rotate; starting outside the rotation disc rolls the view |
| Ctrl + middle drag, or wheel | Zoom about the cursor |
| Alt + left drag / Alt + right drag | Rotate / pan (devices without a middle button) |

## Use with an AI agent

Tell your AI assistant what you need, and it draws, checks and computes it in OpenKangal; you open the result and change it by
hand. How to connect it, seven habits that help and three requests to copy, for people who have never done it:
[Work with your AI assistant](docs/guide/assistant.md).

For programs and scripts: `openkangal --mcp` opens no window and offers every command as an MCP tool. Over stdio, most
clients take this entry:

```json
{
  "mcpServers": {
    "openkangal": { "command": "/path/to/openkangal", "args": ["--mcp"] }
  }
}
```

To let an agent work in the window you are looking at, start `openkangal --mcp-port 8765`
and give the client the address `http://127.0.0.1:8765/mcp`. The port is off by default
and local only; whoever can connect to it can drive the program. How to work with it, with
eighteen recipes that run as they stand: [docs/guide/agents.md](docs/guide/agents.md). Working on
the code itself: [AGENTS.md](AGENTS.md).

## Repository

| Folder | Content |
|---|---|
| [crates/](crates/) | The program: kernel, solvers, documents, commands, window, MCP server ([map](docs/ARCHITECTURE.md#8-layout)) |
| [docs/rules/](docs/rules/README.md) | How we work: where a suggestion or a fault belongs, how it is judged, what holds on each branch of the program |
| [docs/](docs/README.md) | Guides, tool reference, file formats, architecture, design notes, plan |
| [assets/](assets/) | The [logo](assets/logo/) and the [pictures of this page](assets/showcase/) |
| [tools/](tools/) | Scripts for conformance cases and the list of third-party software |
| [xtask/](xtask/) | Chores of the repository: `cargo xtask` |

## Feedback

What we know to go wrong, and the way round it: [known faults](docs/KNOWN-FAULTS.md). Open an issue for a problem, an idea or something that works otherwise than you expect. Or use Help > Report a
Problem in the program: it goes to the project without an account, you see everything that would be sent, and nothing leaves
your computer before you press Send. A
security problem is reported privately, see [SECURITY.md](SECURITY.md). Everybody may propose code;
not every proposal is taken in, and the rights in it go to the project owner: [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

[GNU Affero General Public License v3.0 or later](LICENSE). The project owner keeps the
right to license OpenKangal under other terms as well
([ADR-0004](docs/adr/0004-licence.md)). Libraries and the bundled font, each under its
own licence: [THIRD-PARTY.md](THIRD-PARTY.md).
