<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Composites

Plies on a surface, laminates, ply book, cutting patterns.

**Begin.** In a part with a surface: cmp_layup, choose the surface and the direction of 0 degrees, write the laminate, for example [45/-45/0/90]s.

**Limits.**

- Cloth on strongly curved surfaces shears: the ply book shows where.
- Whether it holds: a study Thin Part (new_analysis, ana_case_thin_part) with Walls are of: The plies of its Layup. guide/composites has the steps.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › LAYUP**

- `cmp_layup`: Lays plies of composite material on a surface and makes their solid
- `cmp_layup_mirror`: Lays the plies of a layup again on the other side of a plane, and keeps both alike

**Part Design › PLIES**

- `cmp_core_sample`: Shows the layers met at a point of a layup, as if a core were drilled there
- `cmp_thickness`: Shows where a layup has which plies, how thick it is there, and how its fibres are shared among the directions
- `cmp_ply_book`: Lists every ply with its cloth, mass and shear, and saves the flat patterns for the cutter
- `cmp_roll`: Lays the flat patterns of a layup on their rolls, with the length used, the waste, the price and a kit list
- `cmp_calculator`: Computes a laminate under forces, moments and heat, without a part

## Then

[Surfaces](surface.md), [Strength](strength.md). More: [the chapter of the guide](../composites.md).
