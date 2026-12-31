<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Life and cracks

Fatigue, weld fatigue, crack growth, creep: how long it lasts.

**Begin.** Compute a static study first; the life study takes its stresses over a wire of the study map.

**Tools.** `tool_sets {"on": "analysis"}` lists those that are not in the first set.

**Limits.**

- The material needs fatigue, crack or creep values; materials says which it has.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Analysis › STUDIES**

- `ana_case_fatigue`: Adds a case that tells how often the loads of another case can come and go before the part cracks
- `ana_case_crack_growth`: Adds a case about a crack that was found or has to be reckoned with: whether the part holds, how large the crack may become and how many cycles that takes
- `ana_case_crack`: Adds a case that puts a crack into the mesh of the part and computes how hard its front is pulled at every place, whether it holds, and how the front grows
- `ana_case_creep_life`: Adds a case that says how long a hot part under load lasts, over any course of loads and temperatures, and how far it creeps
- `ana_case_weld_fatigue`: Adds a case that says how many times the loads can come until a weld cracks at its toe or from its root
- `ana_case_random_life`: Adds a case that says how long a part lasts under a random vibration, a steady swing, or both

**Analysis › CRACKS**

- `ana_crack_place`: Says where in the part the crack of a case is
- `ana_crack_blocks`: Types the unlike loads of one repeat that make a crack grow, block by block

**Analysis › Weld Toes**

- `ana_weld_toe`: Says where a weld ends on a plate, of which class it is and how the stress beside it is read
- `ana_weld_root`: Judges a seam that is not welded through where it cracks from inside: by the force in its throat

## Then

[Strength](strength.md), [Vibration and rotation](vibration.md). More: [the chapter of the guide](../analysis.md).
