# Roadmap

Where OpenKangal stands and where it goes. There are no dates. Single open points stand in
the [backlog](BACKLOG.md); what a release holds stands in the [changelog](../CHANGELOG.md).

## Today

The first release is 0.1.1. In the program are parametric parts, surfaces,
sheet metal, composites, products with constraints, drawings, node graphs and generative
bodies, one analysis document for strength, vibration, heat, flow and more, macros and
plugins, and the same commands for scripts and AI agents. [TOOLS.md](TOOLS.md) lists every
command with its limits, [verification.md](verification.md) what was held against known
answers.

## Next

1. **Repairs of the first release.** What people report comes before new work. A package for
   macOS follows when it can be built and tried; Linux is to be tested regularly.
2. **Robust geometry.** Fewer refusals of booleans, fillets, shells and offsets, above all
   where faces nearly touch and on imported free-form solids. A refusal stays better than a
   broken solid.
3. **Speed on large documents.** Opening, updating, drawing views and clash checks of
   products with many parts.
4. **Depth before breadth.** Existing commands get the options that daily work asks for
   before new workbenches are added.
5. **Trust in results.** More problems with known answers, clearer remarks on what a study
   leaves out, results that say how sure they are.

## Later

- Stronger links between design and analysis: loops that change a design, compute it and go
  on, with real catalogue items as parameters.
- Checks for manufacture and cost while a part is drawn.
- Several people on one vault, with rights and approval. Today a vault is a folder.
- Plugins in a sandbox (WebAssembly) beside today's scripts.
- More languages. The texts are ready for it; the window is English for now.

## What 1.0 means

- The file formats are frozen, and later versions read them.
- The interface for plugins and scripts is stable.
- Everyday part, assembly and drawing work passes on real products of about fifty parts,
  and STEP files open in other programs with the same volumes and faces.
- Guide and developer documents are complete; there are installers and a hosted web build.

## What we do not plan

- Reading closed file formats directly: STEP is the way.
- Running macros written for other programs.
- Native plugin libraries.
- A copy of another program's look, icons or texts.

## Principles that decide the order

Shared mechanisms come before single commands, robust before many, and a need met while a
real part is drawn before an entry on a list. The [vision](VISION.md) says why.

## Taking part

Pick something from the [backlog](BACKLOG.md) or open an issue and say what you want to do.
[CONTRIBUTING.md](../CONTRIBUTING.md) says how, and why outside code cannot be merged yet.
