# OpenKangal logo

A kangal puppy, standing, above the name. The kangal is the shepherd dog of Anatolia.

| File | What |
|---|---|
| `openkangal-lockup.png`, `openkangal-lockup-dark.png` | Dog and name, for light and for dark backgrounds |
| `openkangal-dog.png` | The dog alone, transparent |
| `png/openkangal-icon-{16,32,48,64,128,256,512}.png` | The program icon: the head on a blue tile |
| `openkangal.ico`, `openkangal.res` | The icon for Windows; `.res` is linked into the program |
| `source/original.jpg` | The artwork as the project owner gave it |
| `source/wordmark.png`, `source/wordmark-dark.png` | The name alone, cut from it and recoloured to go with the program |

The icon shows the head because the whole dog cannot be made out at 16 px. There is no
vector form yet: the artwork is a picture of 2000 x 2000.

Colours: the blue of the program's icons, `#0062C8` on light and `#5AAAFF` on dark; icon
tile `#3D73AE`; near-black `#1F2328`, off-white `#F4F6FA`.

`make.py` (Python 3 with Pillow; not needed to build the program) makes the lockups and
icons from the dog and the name. Run it after a change and commit what it writes:

```bash
python assets/logo/make.py
```

Copyright of the logo stays with the project owner; it is part of the OpenKangal
identity and is not a general-purpose asset.
