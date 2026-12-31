<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Mechanisms

Joints, drives, simulation, graphs of speed, traces and swept volumes.

**Begin.** In a product: kin_mechanism, the joints between two parts each, one fixed part (kin_fixed), then kin_simulation.

**Tools.** `tool_sets {"on": "assembly"}` lists those that are not in the first set.

**Limits.**

- It moves the parts without forces; for forces take the study Mechanism (aim vibration).

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Assembly Design › JOINTS**

- `kin_revolute`: Joins two parts so that they turn about an axis (a hinge, a bearing)
- `kin_prismatic`: Joins two parts so that one slides along the other
- `kin_cylindrical`: Joins two parts so that they turn about an axis and slide along it
- `kin_gear`: Couples the angles of two revolute joints by the teeth of two wheels
- `kin_rigid`: Joins two parts so that they move as one
- `kin_spherical`: Joins two parts so that they turn any way about a common point (a ball joint)
- `kin_planar`: Joins two parts so that one slides and turns on a plane of the other
- `kin_universal`: Joins two shafts at an angle so that one turns the other (a universal joint)
- `kin_screw`: Joins two parts so that one moves along an axis as it turns about it (a thread)
- `kin_rack`: Couples a revolute joint and a prismatic one: a pinion moves its rack
- `kin_cable`: Couples two prismatic joints: one part moves as far as a cable between them lets it
- `kin_even`: Joins two shafts at an angle so that both turn alike at every moment (a constant-velocity joint)
- `kin_belt`: Couples the wheels of a belt or a chain, and says how long it is
- `kin_point_curve`: Keeps a point of one part on a curve of another
- `kin_rolling`: Lets the curve of one part roll on that of another
- `kin_from_constraints`: Makes the joints of a mechanism from the assembly constraints two parts already have
- `kin_joint_edit`: Changes the command of a joint, its limits, direction, law and zero, or the ratio of a gear, a rack or a cable
- `kin_mechanism`: Makes a new, empty mechanism in the active product

**Assembly Design › SIMULATION**

- `kin_fixed`: Chooses the part of a mechanism that stays where it is
- `kin_analysis`: Shows the degrees of freedom and the joints of a mechanism, and what is missing before it can be simulated
- `kin_simulation`: Moves a mechanism by its commands: by hand with a slider, in steps, or played
- `kin_trace`: Shows the path a point of a part takes while the mechanism moves, and measures it
- `kin_graph`: Draws the way, the speed and the acceleration of a joint or a point while the mechanism moves
- `kin_distance`: Shows how near two components come to each other while the mechanism moves
- `kin_clashes`: Lists which parts run into each other while the mechanism moves, from where to where, and how deep
- `kin_swept`: Makes the space a component takes while the mechanism moves

## Then

[Assembly](assembly.md), [Vibration and rotation](vibration.md). More: [the chapter of the guide](../assembly.md).
