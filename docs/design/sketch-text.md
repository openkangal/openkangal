<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# Design note: Text outlines in a sketch

- **Code:** Text is in the CREATE group of the Sketcher: `kangal-sketch/src/text_outline.rs`
  reads the font, `kangal-cmd-sketch/src/commands/text_lines.rs` is the command.

## The command

Its window takes the text, the height of the capitals, the point it stands on
(picked, clicked or typed), the angle, whether that point is the start, the
middle or the end of the line, extra space between the letters and another
font file. The outlines show while the text is typed. The result is one undo
step. With "Hold the letters together" the outlines and a construction base
line form one Fix Together set; the base line carries the constraint to the
picked point and stays level or upright when the text was typed so. Without it
every outline is closed by its own constraints and may be reshaped. The sketch
keeps outlines, not the text: to change the wording, delete the set and set
the text again.

## Reading the font

A line of text becomes closed outlines of ordinary sketch elements: straight
strokes are lines, the quadratic and cubic pieces of the font are splines by
control points of degree 2 and 3, which are those curves exactly. So a Pad, a
Pocket or an offset of the text needs nothing of its own. The height asked for
is that of the capitals, as on drawings.

The reader is the crate `skrifa` (MIT or Apache-2.0), which the window
already brings along.

## Fonts and their licence

- The default is Roboto Regular (Apache-2.0), the one font the program ships.
- Another font is read from a file the user names. It is never copied into the
  repository or into the part: the part keeps the outlines, so it opens the
  same on a computer without the font. Whether outlines of a font may be used
  in a product is between the user and the font's licence.
- A character the font does not have is refused with its reason; nothing is put
  in its place.

## Limits

- Pairs of letters keep the distance the font gives each letter by itself
  (no kerning), and scripts that join or reorder their letters are not shaped.
