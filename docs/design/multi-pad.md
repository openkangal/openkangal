# Multi-Pad and Multi-Pocket

Multi-Pad extrudes the regions ("extrusion domains") of one sketch
each by its own lengths; Multi-Pocket cuts them. OpenKangal stores them as a
Pad or Pocket whose `Extrusion::domains` lists a length pair per
region. The tree names them MultiPad.n / MultiPocket.n and
Definition opens the Multi-Pad dialog again (`commands::multi_pad`).

## Domains

A domain is a region the profile finder makes (`kangal_kernel::profile::regions`):
an outer loop with its holes. An island inside a hole is its own domain, so
a plate with a bore and a pin standing in the bore is three domains with a
separate rectangle beside it. A domain is named by the element that names
its caps, the smallest element id of its outer loop (naming.md), so the
lengths stay with their region when other elements are added or the kernel
lists the regions in another order. The outlines of a face or a curve are
numbered in the order of its edges, so there the lengths stay as long as the
face keeps its edges. A region not listed takes the
extrusion's `first` / `second` lengths; the dialog lists every region.

## Tool

`extrude::multi_tool`: each region is extruded alone through the ordinary
pad code (`tool_of`) with its lengths, and the prisms are united. Faces keep
the pad naming: sides by their element, caps by the region's cap element.
Both limits must be Dimension, along the sketch normal, not mirrored
(`err_multi_dimension_only`).

## Dialog

Profile (a sketch, a planar face or a planar curve, part-options.md §2;
some of a sketch's outlines under More), Reverse Direction, Domains (the count), Domain (the
list: Extrusion domain.1 ...), Length and Second limit: Length of the domain
picked in the list, Note. At most 40 domains (`err_mp_too_many`). An empty
profile box is no error: OK says what is missing.

## Not built

- Up to next / last / plane / surface per domain (none are planned).
- A distinct tree icon for MultiPad features (they show the Pad icon).
