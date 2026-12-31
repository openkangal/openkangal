# What bulk grains do beside pushing and rubbing

The Bulk Flow study ([grains-and-free-surfaces.md](grains-and-free-surfaces.md)) can be asked for
more. The computing is in `kangal-particles/src/grains/`, the settings are
`kangal-model/src/analysis/forms/bulk_deep.rs`, the window side is
`kangal-cmd-analysis/src/forms/bulk/{deep,told,deep_words}.rs`. A case that asks for none of it
gives the numbers it gave before.

| Asked for | How | Where |
|---|---|---|
| Soft grains that stick | Johnson, Kendall and Roberts 1971 by the radius of the contact, which each contact keeps from step to step; it holds on until `d = -d_c`. Friction holds up to `mu (F + 2 F_c)` | `soft.rs`, `law.rs` |
| Damp grains | a bridge in every contact that has touched (Willett et al. 2000, the short form), and what the water slows down | `damp.rs`, `waters.rs` |
| One for many | same density, stiffness, bounce and friction; stickiness and surface tension grow with the size (Bierwisch et al. 2009) | `standin.rs` |
| Heat | through contacts and gaps, to warm walls and the gas; one temperature in a grain | `warm.rs`, `paths.rs` |
| Breaking | Tavares 2022: strengths by chance, blows that tire, sizes of the pieces from one number | `breaking.rs` |
| Fibres | balls held by small beams (Potyondy and Cundall 2004, Chen et al. 2022) that snap | `bonds.rs` |
| Flat faces | the volume two bodies share, times a stiffness by length | `flat/` |
| Parts the grains move | a hinge, with the step of the grains | `walls/swing.rs` |
| Walls that wear away | the grains are followed again on the worn wall | `walls/worn.rs` |
| Blows and work | from the first touch to the last, by who met whom | `blows.rs` |
| Friction out of a heap | nine small heaps and a plane through their slopes | `heap.rs` |

## Choices

* **Water is neither made nor lost.** A new contact takes a sixth of what each grain had at the
  start, never more than is left; a bridge that breaks gives each half of it back. Both balls of a
  pair work out their push by themselves, so the sharing is done afterwards, one contact after the
  other. Bridges to walls only borrow the water. More than a tenth of the radius cubed in a bridge
  is refused: that is mud.
* **Softer grains stick too well.** What holds in a blow goes with `w^(5/3) E^(-2/3)`. When the true
  stiffness is told, the work is taken `(E'/E)^(2/5)` times, and contacts lead heat as the true ones
  do. The notes say so.
* **Larger grains flow out slower** through the same opening. The notes say by how much it has to
  be wider; the opening is not known to the study, so nothing is corrected silently.
* **Heat goes on alone.** Hours of warming cannot be followed step by step. A heap at rest (2 mm/s
  on average) keeps its contacts, and only the temperatures go on. A heap that still moves is told,
  not computed.
* **A grain that breaks goes on whole.** Pieces have the volume of their grain, so they do not fit
  into its place without being pressed into each other, and no known answer says what that does to
  the pushes. The study tells which grains break first and into what sizes.
* **Strengths** are measured against hard steel, so a wall takes no part of a blow and two grains
  share it by halves.
* **Flat faces.** Two bodies are parted along the face or pair of edges with the least overlap.
  With a face, the faces of the other body that look at it are cut to it, and the push is the sum
  of depth by area; so a body that tips does not win energy. Edge on edge it is the volume both
  share, cut out of them: with the cube of the depth instead, blocks that turned from edge to face
  were thrown up again, and a heap never came to rest. The triangles of a wall are treated
  alike, all that look one way as one contact. A wall more than 5 % of the body deep is not counted:
  it is the side of a wall whose top the body stands on.
* **Work.** Work of walls and weight, with what comes in, has to be found again in motion, springs
  and losses. What is not found is told in per cent. Bonds are not in it, so it is not told with
  fibres.

## Not there

Pieces that are followed, sheets and tablets in the window (the engine takes any net of bonds),
parts that move freely, sticky, damp or warm grains with flat faces, radiation, walls that warm up,
caking that grows with time, readings through planes.

## Known answers

Unit tests beside each part, whole runs in `tests/grains/deep.rs`:

| Case | Value |
|---|---|
| Soft: 5 MPa, 0.5 mm, 0.1 J/m² | pull 235.6 µN, lets go 0.9408 µm apart |
| Bridge on balls of 1 mm | breaks at 0.2201 mm, 452.4 µN at touch |
| Outflow at four times the size | 0.6127 of the true one; 8.4 mm wider gives it |
| Twenty balls in a row on a warm rod | 0.8691, 0.4980, 0.1103 |
| Quartz of 3 mm at 100 J/kg | 51.5 % break |
| Fibre of ten balls, 1 mN at its end | 0.19358 mm, closed form of a beam |
| Flap with 2 N at 0.15 m | 17.01 degrees |
| Block on a slope of 30 degrees, friction 0.4 | slides as `g (sin - 0.4 cos)`; at 20 degrees it stays |
| Ball that bounces to rest | the blows lose what it had |
