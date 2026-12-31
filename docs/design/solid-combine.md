# Solid Combine

Solid Combine: the solid common to the extrusions of two
profiles, each extruded along its own direction through everything. A
part drawn as two views (a front outline and a top outline) becomes the
solid both views agree on, in one feature.

## Behaviour

- Inputs: *First component* profile and *Second component* profile,
  each a sketch with a closed profile (the same profile rules as a Pad:
  several regions, holes, `err_open_profile`), a planar face or a closed
  planar curve of a surface workbench (part-options.md §2).
- Each profile is extruded along the normal of its plane, or along the
  direction in its box under More (a line, a straight edge, a plane's
  normal, an axis), both ways, far enough to pass the other profile whole.
  A point the prisms share lies no farther along either direction than the
  span of both profiles divided by the sine of the angle between the
  directions; the prisms reach 10 mm beyond that. The common part of the two prisms is the tool; it adds material
  like a Pad (united with the body, or the body's first solid).
- Parallel directions are refused (`err_solid_combine_parallel`, below
  about a twentieth of a degree): the common part would have no end along
  them. A direction in the plane of its own profile is refused
  (`err_direction_in_plane`). The same component twice is refused
  (`err_solid_combine_same`); one sketch along two directions is not. Prisms
  that
  do not meet are refused (`err_solid_combine_empty`).
- The dialog opens at once with the first box active; a pick fills the
  active box and moves to the next empty one; an empty box is never an
  error.

## Names

A face swept by an element of the first profile is `Side` of that
element; one swept by the second profile is `OtherSide` of its element,
so the two never clash. Pieces are numbered as usual.
