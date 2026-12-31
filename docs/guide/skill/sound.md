<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Sound

Resonances of rooms, silencers, noise of parts, fans and pipes.

**Begin.** As strength: new_analysis and a study of the map. Sent Sound takes the motion of a harmonic study.

**Tools.** `tool_sets {"on": "analysis"}` lists those that are not in the first set.

**Limits.**

- Flow Noise is an estimate by formulas, not a computed sound field.
- Sound Through a Panel holds for endless flat panels, not for the shape of the part.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Analysis › STUDIES**

- `ana_case_room_modes`: Adds a case that finds the frequencies at which the air or liquid in a space rings, and where it is loud then
- `ana_case_room_sound`: Adds a case that finds how loud it is in a space at given frequencies, and what a silencer keeps back
- `ana_case_sent_sound`: Adds a case that finds the sound a swinging part sends out: its power, the level at places around it and the directions
- `ana_case_filled_part`: Adds a case that finds the natural frequencies of a part together with the air or liquid it holds
- `ana_case_flow_noise`: Adds a case that estimates how loud a fan, a free jet of air or a straight pipe with flow is, from published rules
- `ana_case_judged_sound`: Adds a case that says how a sound is felt: how loud, how sharp, how rough, and whether a tone stands out of it
- `ana_case_sound_on_body`: Adds a case that finds the sound pressure on a hard part in the open when sound from far away meets it
- `ana_case_sound_through`: Adds a case that estimates how much sound one or two flat panels keep back, in thirds of an octave and as one rated number

**Analysis › SOUND**

- `ana_room_opening`: Says where the space of a sound study ends in a hole of the part, and whether that hole is open

**Analysis › SOUND IN A SPACE**

- `ana_room_source`: Makes sound with a wall that swings, or lets a wave in through a hole
- `ana_room_absorber`: Gives walls that swallow a part of the sound
- `ana_room_endless`: Lets the space go on for ever at a hole: nothing comes back
- `ana_room_point_source`: Puts a small source of sound somewhere in the space
- `ana_sound_microphone`: Listens at a place: its level gets a line of its own in the curves and a row in the table

**Analysis › SOUND SENT OUT**

- `ana_sounding_faces`: Lets only some faces of a swinging part send out sound; the others are taken as still

**Analysis › SOLUTION**

- `ana_sound_file`: Writes the sound of a Judged Sound study as a WAV file for any player

## Then

[Vibration and rotation](vibration.md), [Flow and heat](flow_heat.md). More: [the chapter of the guide](../analysis.md).
