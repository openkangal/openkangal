# Design note: analysis behaviour as measured in a reference program

Measured on a reference program through its automation interface only. The sources are kept apart: **M** measured, **D** from
documentation, in our own words, **R** our recommendation.

## 1. New analysis and tree (M)

The analysis is a separate document linked to the part. With the analysis
workbench active, linking a part creates a mesh part, a solid property and a
material by itself. A case comes from the first-case choice.

```
Analysis Manager
  Finite Element Model.1
    Nodes and Elements
      OCTREE Tetrahedron Mesh.1 : <part>
    Properties.1 / 3D Property.1
    Materials.1 / Material.1        (isotropic, points at the part's material)
    Axes.1
    Static Case
      Restraints.1                  (empty)
      Loads.1                       (empty)
      Static Case Solution.1
      Sensors.1 / Energy            (the only automatic sensor)
```

| Case | Sets | Automatic sensor |
|------|------|------------------|
| Static Case | Restraints, Loads, Static Case Solution, Sensors | Energy |
| Frequency Case | Restraints, Masses, Frequency Case Solution, Sensors | Frequency |
| Free Frequency Case | Masses, Frequency Case Solution, Sensors (no Restraints) | Frequency |

Set numbers run over the whole document (a second static case has
`Restraints.2`). A compute adds internal "computed" sets under restraints,
loads and solution. Automation left two identical mesh parts; the scripts
keep one.

## 2. Mesh defaults

| Value | Default (M) |
|-------|-------------|
| Element | **linear** tetrahedron (TE4) |
| Size | (longest bounding box edge + 0.2 mm) / 16: rule inferred, exact on 80, 100 and 200 mm parts |
| Absolute sag | 0.16 x size |
| Minimum size for sag | size / 8 |
| Interior size | off (stored value = size) |
| Proportional sag | off (stored 0.2) |
| Minimum Jacobian, minimum geometry size | 0.3, 0.1 mm |
| Quality criterion, max attempts | shape factor, 3 |

Local size and local sag on faces and edges exist (D); not measured.

## 3. Restraints and loads

Each is a tree node with a support list. Names are `<name>.n`; values start
at zero (M).

| Command | Default name | Default values (M) |
|---------|--------------|--------------------|
| Clamp | Clamp.1 | all six degrees of freedom |
| Surface Slider, Slider, Sliding Pivot, Pivot, Ball Joint | same words | global axis where there is one |
| User-defined, Isostatic | User-defined Restraint.1, Isostatic.1 | |
| Pressure | Pressure.1 | 0 Pa; positive pushes into the face, negative pulls |
| Distributed Force | Distributed Force.1 | 0, 0, 0 N, global axes; the value is the total over the support |
| Moment | Moment.1 | 0, global axes |
| Bearing Load | Bearing Load.1 | 180 deg, radial, outward, 0 |
| Line / Surface / Volume Force Density | same words | 0, global axes |
| Acceleration, Rotation Force | same words | 0 |
| Enforced Displacement, Temperature Field | same words | 0 |

## 4. Compute

| Item | Behaviour |
|------|-----------|
| Choices (D) | All; Mesh Only; selected case solutions; selection by restraint; optional preview of the cost |
| Static solver (M) | direct sparse; clamps become kinematic constraints |
| Frequency (M) | 10 modes, relative tolerance 1e-3 |
| Results (M) | two files (results, computations) named after the analysis, in the temporary folder unless set otherwise; a 1400-element case writes about 12 MB |
| Report (M) | nodes, elements, quality, material, constraint count, load resultant, strain energy, applied against reaction forces and moments, frequencies with modal participation |
| Images (M) | Deformed mesh.1, Translational displacement magnitude.1, Von Mises stress (nodal values).1 |

## 5. Out of date and lost references (M)

| Change after a compute | Result |
|------------------------|--------|
| Load value | results dropped (report: case not computed) until recompute |
| Young modulus of the part material | same |
| Pad length | same; recompute remeshes, face supports survive |
| Loaded face deleted (hole removed) | the load keeps its support entry; compute refuses as below |
| Energy sensor in all of these | **keeps the old value** until the next compute |

The tree's update marks are a GUI matter and were not seen.

## 6. Refusals and errors (M, paraphrased)

| Situation | Compute |
|-----------|---------|
| Nothing defined, or a load without restraint | fails: singularity in translation, a restraint or connection is missing |
| Frequency Case without restraint | same failure (Free Frequency is its own case type) |
| Restraint or load without support | fails at once, names the feature, asks to select a support |
| Clamp and no load, or a zero load | **succeeds**, energy 0, no warning seen |
| No material on the part | link call reports failure; compute: material type not supported |
| No mesh part | fails: no mesh element on the supports of 3D Property.1, use a smaller size |
| No solid property | fails: no property found, check the model |

A Model Checker command lists each body with mesh part, property and
material and says whether the model is consistent (D).

## 7. Reference numbers (M)

Steel: E 200 GPa, nu 0.266, rho 7860 kg/m3, yield 250 MPa. Sizes in mm.
Von Mises in MPa at the node nearest a probe; the maximum at a clamp is a
singularity and grows with refinement.

| Part, mesh | Nodes / elements | Energy J | Max disp mm | Max VM | Probe VM |
|---|---|---|---|---|---|
| Cantilever, default 12.5 TE4 | 153 / 358 | 0.0563 | 0.565 | 54 | 22 (mid top) |
| Cantilever, 5 TE10 | 3546 / 1821 | 0.1593 | 1.594 | 118 | 59.8 |
| Cantilever, 2.5 TE10 | 23850 / 14577 | 0.1594 | 1.595 | 129 | 60.0 |
| L bracket, default 5 TE4 | 920 / 2826 | 0.0503 | 0.206 | 51 | 40 (upright back) |
| L bracket, 4 TE10 | 11670 / 6747 | 0.0842 | 0.345 | 122 | 61.5 |
| L bracket, 2 TE10 | 53693 / 33051 | 0.0843 | 0.345 | 144 | 61.5 |
| Plate, default 12.5 TE4 | 350 / 871 | 0.1029 | 0.0206 | 40 | 36 (hole side) |
| Plate, 5 TE10 | 16450 / 9169 | 0.1044 | 0.0209 | 65 | 65 |
| Plate, 2.5 TE10 | 63870 / 37255 | 0.1045 | 0.0209 | 64 | 62 |

Cantilever frequencies (Hz), modes 1 to 6:

| Mesh | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| default TE4 | 344.3 | 561.0 | 2097 | 3280 | 5828 | 6349 |
| 5 TE10 | 204.2 | 405.5 | 1265 | 2434 | 2987 | 3483 |
| 2.5 TE10 | 204.1 | 405.3 | 1264 | 2433 | 2968 | 3480 |

Hand checks: tip deflection 1.6 mm, first mode 203.7 Hz, bending stress 60
MPa at mid length, plate peak 62.7 MPa. The parabolic runs agree; the
default linear mesh is far too stiff (35 % of the deflection, first mode
69 % high). Reactions balance the applied loads in every run.

## 8. Unknown

The first-case dialog's effect in the interface (only its existence and its
"keep as default" box were seen), tree and toolbar update marks, warnings
shown only as pop-ups, image colour map and deformation scale, local mesh
and adaptivity defaults, the error estimate, buckling (automation refused the
case), sensors other than the automatic ones, and whether the interface ever
creates two mesh parts.

## 9. Recommended defaults for OpenKangal (R)

| Item | Recommendation | Against the reference |
|------|----------------|---------------|
| Tree and names | as in section 1, one mesh part per body | same |
| Element order | **parabolic** | differs: linear is badly wrong in bending |
| Size, sag | longest edge / 16, sag 0.16 x size, floor size / 8 | same rule, without the 0.2 mm |
| Curved faces | also cap element angle (at least 8 per full circle) | addition |
| First case | Static, offered in the new-analysis dialog | same |
| Restraint, load values | zero, global axes, pressure positive into the face | same |
| Empty or zero load | compute, but warn | adds a warning |
| Missing support, restraint, material, mesh | refuse before meshing, naming the feature, listing all problems | earlier, all at once |
| Solver | direct sparse; 10 modes | same |
| Out of date | mark results and sensors; never show a sensor value as current | stricter |
| Results store | beside the analysis file, deletable | differs from a temporary folder |

To verify OpenKangal, compare probe stresses and energy against the TE10
rows with OpenKangal's own converged mesh, not the maximum at clamps. Between
refinements the bracket and cantilever probes agree within about 2 %; the
plate's hole probe varies 5 %, so give it that margin.
