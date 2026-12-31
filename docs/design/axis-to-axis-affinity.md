# Axis To Axis and Affinity

Part Design's TRANSFORM group has two whole-body transformations
Axis To Axis and Affinity. Both reuse the Translation / Rotation / Symmetry / Scaling
dialog (`commands::body_transform::BodyTransform`) and its rules: the body in
work (or the feature's body on redefinition) changes, the feature goes at the
end of the body, the faces keep their names (transform.md §2), one undo step.

## Axis To Axis

`FeatureKind::AxisToAxis(AxisToAxis { reference, target })`, both
`Reference`s to an axis system: `Reference::Plane(id)` of an `AxisSystem`
feature, or `Reference::Frame(FrameRef)` (an arrow or plane of a system, or
of the part origin when `system` is `None`). The selection filter
`SelFilter::AxisSystem` takes an axis system in the tree or any part of one
in the view.

`transformation::frame_of` gives a frame `(origin, [x, y, z])`; the part
origin is the identity frame. A left-handed system is used as its
right-handed frame (`z = x × y`), so the move is always a motion, never a
mirror. `frame_to_frame(from, to)` is the motion that
takes `from` onto `to`: `rot = B·Aᵀ` (A, B the axis matrices as columns),
`translation = to.origin − rot·from.origin`; the kernel applies it with
`Solid::transformed`.

The feature depends on both systems: editing either moves the body at the
next update, and `users_of(system)` lists the feature.

## Affinity

`FeatureKind::Affinity(Affinity { origin, plane, axis, ratios: [x, y, z] })`.
`origin`: a point (default the part origin); `plane`: the XY plane of the
affinity (default the part's XY plane); `axis`: the X direction, projected
into the plane (default the plane's own X). Y is `z × x`, Z the plane normal.
Ratios must be finite and above 0 (`err_affinity_ratio`); an axis normal to
the plane is refused (`err_affinity_axis_normal`).

The kernel has no general affine map of analytic surfaces, so the affinity
is decomposed (`affinity_steps`) into kernel scalings: first uniform by the
ratio two or three axes share (none when no ratio is shared), then along each
axis whose ratio differs from it (`Scaling::along`). A cylinder or cone along
Z survives equal X and Y ratios; a scaling across one, or any scaling of a
sphere or torus, is refused by the kernel and reported as
`err_affinity_surface` with the face named, as Scaling does. Turning such faces into B-spline surfaces would be the general way; OpenKangal does not.

The three ratios are parameters (`Ratio X`, `Ratio Y`, `Ratio Z`).

## Not built

- Axis To Axis on a geometrical set's surfaces (GSD keeps its own
  transformations).
- Affinity of curved faces across their axis (needs a B-spline fallback).
