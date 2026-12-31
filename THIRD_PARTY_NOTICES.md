# Third-Party Notices

MKTrainerVI is Copyright (C) 2026 mikakod and contributors and is licensed
under the GNU General Public License, version 3 or later (GPL-3.0-or-later).
The full license text is in [LICENSE](LICENSE).

MKTrainerVI incorporates research, data, and select features inspired by or
adapted from several community projects. This file collects the notices and
license texts for the projects whose code, research, or data is used by
MKTrainerVI or shipped with it.

Using this code? MKTrainerVI is created by mikakod and contributors and
licensed under GPL-3.0-or-later. If you use or adapt it, keep the author
credits and these notices, including worldsmith by worldsmithh, Kerosene,
openrage, and gtadb.org. Release your changes under the same license and see
[LICENSE](LICENSE) for the full terms. The WorldSmith attribution term below
applies to any fork or adaptation that keeps its code or art.

## WorldSmithTrainer

MKTrainerVI includes research and select features inspired by or adapted from
WorldSmithTrainer by **worldsmithh and the worldsmith contributors**.

- Source: <https://github.com/worldsmithh/WorldSmithTrainerVI>
- License: GPL-3.0-or-later (see [LICENSE](LICENSE))

Additional term (GPL-3.0 section 7(b), preservation of author attributions):
every copy, fork, port, translation, adaptation, or other work that takes code,
addresses, signatures, methods, or texts from WorldSmithTrainer must keep this
notice and must visibly credit **"worldsmith by worldsmithh"** in its
documentation and in its about / credits text, including any in-game credits
screen.

## Kerosene

MKTrainerVI also builds on Kerosene by **ACDevkit** and the Kerosene
contributors, using their research, native information and catalog data.
The Public controls use item and preset IDs, action IDs, groupings and a
small set of police vehicle selections. Kerosene also documents the unarmed
selection and weather controls used for loadouts and visual moods. The local
name lookup uses their descriptions of [text tables](https://kerosene.gg/research/formats/text-tables/),
[item records](https://kerosene.gg/research/formats/item-catalog/) and
[weapon label types](https://github.com/ACDevkit/Kerosene/blob/main/tools/re/gen_weapons.py).
The bundled Public clothing, scenario, police vehicle and weapon labels are
trainer descriptions. The MIT license below applies to
Kerosene's contributions. It does not license the underlying game assets.

- Source: <https://github.com/ACDevkit/Kerosene>
- Project page: <https://kerosene.gg>
- License: MIT

```text
MIT License

Copyright (c) 2026 ACDevkit and the Kerosene contributors (https://github.com/ACDevkit/Kerosene, https://kerosene.gg)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## openrage

The trainer uses openrage's merged script table for native names, identifiers
and calling conventions for law, character condition, save status, ammunition,
world time, graphics, doors, streaming, vehicles and item names. The model
and product lookups use its registry field descriptions. The weapon name
lookup uses its item component registry location. Teleport checks use `_IS_FOCUS_SET`
and `IS_LOAD_SCENE_ACTIVE`. No openrage code is included.

- Source: <https://github.com/ragetools/openrage>
- License: MIT

```text
MIT License

Copyright (c) 2026 OpenRage contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## GTA VI Landmarks Data (gtadb)

`resources/shipped/locations.txt` is derived from **"GTA VI Landmarks Data"**
by **gtadb.org and contributors**.

- Source: <https://map.gtadb.org>
- License: Creative Commons Attribution 4.0 International (CC BY 4.0)
- License text: <https://creativecommons.org/licenses/by/4.0/>
- Changes: reformatted; regions and categories added; only places with a
  position kept. Positions are community-placed and approximate until checked
  in game.

## Local name matching

The trainer implements the public-domain MurmurHash3 algorithm by Austin
Appleby for matching user-supplied names to model identifiers. The local
index is generated on the user's machine.

## Rust dependencies

The runtime uses [windows-sys and windows-link](https://github.com/microsoft/windows-rs).
Their MIT notice follows. [png](https://github.com/image-rs/image-png)
and [toml](https://github.com/toml-rs/toml) are build dependencies.

```text
MIT License

Copyright (c) Microsoft Corporation.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE
```
