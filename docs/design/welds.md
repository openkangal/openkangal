# Welds as things of a product

**Weld** (`asm_weld`) puts a weld between two parts of a product; **Weld List**
(`asm_weld_list`) lists them. Where a weld runs, how large it is and how it is
made stands in one place. The list, the mass of the product, the symbol on a
drawing and the connection of a study read it there.

## What is kept

`Product::welds` holds a `Seam` for each: the faces of both parts, the edges
when they were chosen, the bead (kind and size), free ends, pieces, process,
quality and the density of the filler. No length and no line is kept: they
follow the parts. A bead different on each side of a plate is two welds.

The `number` is what a drawing and a study point at. `Product::next_weld` only
rises, so that a number never comes to mean another weld.

## Size of a fillet

Throat `a` and leg `z` are both in use and differ by 1.41 in a right corner.
So every size carries its letter, in the tree, the list and on the drawing, and
the dialog converts when the way of giving it is changed.

    A = z1 z2 sin(th) / 2          th: the angle of the corner
    c = sqrt(z1^2 + z2^2 - 2 z1 z2 cos th)
    a = z1 z2 sin(th) / c          equal legs: a = z cos(th / 2)

A face raised by h adds a circular segment of width c. Plates apart by q take
q from one leg; the smaller throat of the two ways counts.

## Butt welds

Plates `t` thick, gap `g`, land `k`, `h = t - k`; `b` is the angle of one plate:

| Groove | Section |
|---|---|
| Square | `g t` |
| V, whole angle `u` | `g t + h^2 tan(u/2)` |
| V from both sides | `g t + h^2 tan(u/2) / 2` |
| One plate bevelled | `g t + h^2 tan(b) / 2` |
| Round root, one plate | `g t + S` |
| Round root, both | `g t + 2 S` |

    S = r^2/2 (pi/2 - b - sin b cos b) + r cos(b) H + H^2 tan(b)/2
    H = h - r (1 - sin b), not below zero

One that does not go through is a groove as deep as it holds, without a land.

## The prepared edge

**Weld Edge** (`weld_edge`, Modify in a part; `kangal-model/src/weld_edge.rs`) bevels the
narrow side of a plate. It is a chamfer of two lengths, so files and lists need nothing new:
`h = t - c` along the thickness `t` over the land `c` (`(t - c) / 2` from both sides) and
`h tan b` on the face, `b` the angle of this plate. The side is the flat face picked; its two
longest straight edges, side by side, give `t`. One plate loses `h^2 tan(b) / 2` for each
bevel: two plates lose what the groove holds beyond `g t`.

| t 10, c 2, over 100 | One plate loses |
|---|---|
| 30 degrees, one side (V of 60) | 1847.52 mm3 |
| 45 degrees, one side (half V) | 3200 mm3 |
| 30 degrees, both sides (double V) | 923.76 mm3 |

The lengths do not follow a later change of the thickness. No form is proposed for a
thickness: that stands in a standard that is bought.

## Length and metal

The line is that of the studies (`welds/lines.rs` in `kangal-model`). The
metal is the section times the way of the section's middle, not of the corner:
round a tube of radius 20 a leg of 5 takes 8 % more. Steps on an arc are
lengthened from the chord to the arc by the turn of the normals.

Pieces of length `l` with `e` clear between them:
`n = floor((L + e) / (l + e))`, the rest shared by both ends; on a closed line
`n = floor(L / (l + e))` and the gaps grow. They are written `n x l (e)`. The gap
is the clear one, never the distance from middle to middle.

The throat to start from is `0.7 t` of the thinner plate, up to the next half
millimetre and not under 3: a proposal, no proof. Strength is judged in a study.

## Who reads it

- `Live::seams` holds each weld as it lies on the parts shown now
  (`welds::Now`): lines, length, metal, throat left over a gap, and what is
  wrong. It is made with the view of the product.
- The mass of the product has the metal, unless a part it lies on is set not to
  weigh or a mass typed for both parts has it. It is no row of the parts list.
- Measure Inertia has the same metal, that of the products inside too
  (`Live::metal`, `welds/metal.rs`): straight lines through the middle of the
  section, the volume shared out by their length, `m L² / 12` across a line and
  nothing about it. So its values are not marked exact. Of picked components a
  weld counts where all that it joins is among them.
- The tree has a row for each with its size and its problem.
- A Welding Symbol with a number (`AnnotKind::Weld::seam`) takes kind, size,
  pieces, closed line, site and process when its view is updated. The side is
  the drawing's own. The symbol of a weld that is gone or
  runs nowhere keeps its last signs with a `?` before the size, on paper too; the
  row of the view and the check of the drawing tell it. J and U
  grooves have no sign in our drawings: such a weld is refused there.
- A Weld in a study with a number (`WeldValues::seam`) takes the form whenever
  the study looks at its product. The study still says which faces it joins. A
  weld in pieces or with free ends is refused when the study is computed: it
  would be counted as whole and look too strong.
- The list gives wire `m / 0.9` and time `m / rate / share`; the three numbers
  are typed there.

## Known answers

| Case | Answer |
|---|---|
| Leg 5, right corner | area 12.5, throat 3.5355 |
| Throat 5 over 100 | leg 7.0711, 2500 mm3, 0.01963 kg |
| Throat 5 at 60 / 120 degrees | area 14.4338 / 43.3013 |
| Legs 5 and 8 | area 20, throat 4.2400 |
| Throat 5 raised by 1 | 6.7197 mm2 more |
| Leg 5 round a tube of radius 20 | 1701.70 mm3 |
| V of 60 degrees, t 10, g 2, k 1, over 100 | 6676.5 mm3, 0.05241 kg |
| 50 long, 50 clear, along 400 | 4 pieces, 25 left at each end |
| Throat 5 over a gap of 1 / 2 | 4.606 / 4.121 |
| 0.03925 kg | wire 0.04361 kg, 2.62 minutes |

## Not there yet

- Welds between bodies of one part, and on free-form faces.
- Plug, spot, edge and surfacing welds.
- The prepared edge with a round root (J, U), on curved edges, and on the cut list.
- Passes, room for the torch, pieces that alternate from side to side.
- The metal shown in the view while no dialog is open.
- Metal above the faces of a butt weld.
- Symbols after other rules than ISO 2553; signs for J and U.
- Costs; the smallest throat by plate thickness of a shop, for which there is no
  open source.
- Metal inside a corner of the line (a box welded all round) is not counted.
