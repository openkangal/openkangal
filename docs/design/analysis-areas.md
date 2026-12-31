# Design note: the fields of analysis

The aim: what an engineer finds in a large family of simulation programs is to be found
here too, as general tools in one program, joined end to end. The methods are our own,
from open books and papers; nothing is copied, and commands are named after the task.

| Field | What belongs to it |
|---|---|
| Structures | static, contact, nonlinear, buckling, vibration, responses, thin parts, frames, composites |
| Impact | explicit time steps, breaking material, drop |
| Fatigue and cracks | stress and strain life, histories, welds, crack growth |
| Rotors, turning wheels, bearings | critical speeds, unbalance, bladed wheels, bearing life |
| Gaps of what turns | the gap between rotor and housing over a run from cold to hot ([running-gap.md](running-gap.md)) |
| Friction that squeals | steady sliding on what turns, and the friction from which a motion grows ([response-by-modes.md](response-by-modes.md)); Squeal study |
| Linkages with masses | drives, contacts |
| Heat | steady, over time, radiation, electric heating, turning surfaces, walls with a cooling film |
| Flow | in and around bodies, turbulence, gas, rotating zones, particles carried |
| Burning | equilibrium, reaction rates, flames in the flow |
| Networks of pipes, machines and heat | steady and over time, liquids and gases |
| Wheels and blades | sizing, shapes, one passage, meshes for it |
| Grains and free surfaces | bulk solids, wear, splashing liquids ([grains-and-free-surfaces.md](grains-and-free-surfaces.md)); Bulk Flow study, Splashing study |
| Two fluids in one room | sloshing, filling, emptying, cavitation, surface tension ([flow-two-fluids.md](flow-two-fluids.md)); Free Surface study, Cavitation study |
| Things that float | draught, heel, the arm that turns back, loose liquid, bending in still water ([floating.md](floating.md)); Floating study |
| Closed rooms | gas, liquid or both shut in by faces that move, a hole ([closed-rooms.md](closed-rooms.md)); a load of nonlinear cases and blows |
| Sheet forming and polymer materials | stamping, springback, thinning; material values from measured curves |
| Additive manufacturing | layers, warping, residual stress, supports, orientation ([additive.md](additive.md)) |
| Shape optimisation, design studies | topology, sizes, searches, sensitivity |
| Sound | rooms, silencers, sound sent out, judging a sound by the ear |
| Electric and magnetic fields, low frequency | charge, magnets, coils, losses, forces |
| Electric machines | maps of compressors and turbines are in [machine-maps.md](machine-maps.md); for motors see Not built |
| High frequency | antennas, antennas on large bodies ([waves-on-bodies.md](waves-on-bodies.md)), wave guides, connectors, resistance and inductance of conductors, filters |
| Electronics | cooling of boards, life of solder and leads under heat and vibration ([boards.md](boards.md)) |
| Light | lenses, tolerances, lamps, light in a room ([optics.md](optics.md)) |
| Materials | library, sources, calibration |
| Data and processes | vault, revisions, change requests, studies kept with their inputs |

A field counts as covered when it has: an engine compared with known answers, a study in
the window, results that other studies can take, help, report, and a trial by hand on a
real part. A certified code generator, a certified safety method or a qualified material
table is not something code alone can give; where a field needs one, the tool says that it
has none.

## Not built

- Blasts.
- In a shaft with a small gap: rubbing itself, creep and the dynamics of the shaft in it.
- Linkages with bodies that bend.
- Polymer flow: extrusion, blow moulding, filling a mould.
- Ice growing on wings and blades and its effect.
- Studies of robustness under scatter.
- Sizing of electric motors, their maps of efficiency and heat.
- Layout of schematics and boards.
- Light on the scale of its wave: wave guides, gratings.
- Choice of a material by its properties.
- System models: controllers, electric drives, reduced models, exchange with other
  programs by an open standard.
- Safety: failure modes, fault trees, hazard lists beside the model.
- Models from scans of bodies and parts.
- State machines and block diagrams to tested code.
- Orbits and missions: tracks, sight lines, radio links.
- Chips and atoms: supply and heat of a chip, first-principles material values. These
  need chip data and methods far from a design program.
