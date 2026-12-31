# Local data and contributions

MKTrainerVI is for offline single-player sessions. Use a lawfully obtained copy on an officially supported platform where modding is permitted. Check the [official platforms](https://www.rockstargames.com/VI) and [mod guidelines](https://www.rockstargames.com/community-resources/mod-guidelines). The trainer checks game compatibility but cannot verify that a session is offline. Remove it before online play.

## What appears on first use

Change the menu language under **Settings > Language**. Vehicle search accepts English keywords such as `plane`, `boat`, `bike` and `police` in every menu language.

| Menu | Where the choices come from |
| --- | --- |
| Spawn Vehicle and NPC Model | Background discovery fills local lists. The trainer checks registered vehicles and looks up model and manufacturer names in the running game. Missing names can appear as a class and ID. Police selections keep their own descriptions. |
| Props and Buildings | Discovery adds objects as you travel. The menu can show size and ID until a name is available. |
| Find Song | The trainer remembers tracks it recognizes during playback. A new library can be empty. Stations may have numbers. Audio stays with its original source. |
| Known Locations | Community coordinates are approximate. See the [credits](../THIRD_PARTY_NOTICES.md). |
| Wardrobe and Scenarios | The menu includes descriptions and IDs for a selection of actions. The game supplies the clothing and animations. Some actions require an identified model. |
| Weapon List and Parts | The trainer looks up each weapon and its variants separately. It keeps short descriptions for unresolved names. The workshop uses the current vehicle's available parts and numbers unlabeled choices. |

The [resource inventory](../resources/shipped/README.txt) lists the controls, credits and community locations included in the Public build. The trainer checks GitHub for updates. That check does not send local catalogs or download missing entries.

## Sharing a code

Copying a code puts it on your clipboard. The trainer does not publish it. Vehicle, outfit and scene codes include the saved name and model IDs. Scenes also include in-game positions and rotations. Check names for personal information before sending a code. Theme codes contain appearance settings.

## Upgrading from an earlier version

Since 0.3.0, the trainer builds vehicle, NPC, world object and song lists on your computer. An existing list can make a menu look different from a fresh install. Keep a backup of your own labels before resetting anything. You can use the trainer without downloading a catalog or extracting game files.

## Managing your lists

The trainer keeps its files beside `settings.txt`, normally in `mods\mktrainervi\`. Close the game before editing. Use only labels you have permission to use. Keep your lists and caches local.

- Keep your existing `vehicles.cache.txt`. The background scan checks registered vehicles when you enter the world, so you don't have to encounter each model first. It preserves custom names. If you have an older named catalog, the trainer leaves it intact and saves discoveries in `vehicles.scan.cache.txt`.
- If an old scan contains thousands of unrelated entries, the trainer skips it and keeps a copy ending in `.pre-refresh.bak` before rebuilding. Custom names carry over for confirmed vehicles.
- The trainer checks loaded text tables for vehicle and weapon names and saves matches in `catalog-names.cache.txt`. It checks named weapon variants separately and fills in missing names after you enter the world. You can keep your existing caches. If a trailer has no display name, the trainer can use its model identifier to make a readable label.
- If you change the game's language, restart to refresh those names. The language of the trainer menu is a separate setting.
- To rebuild a damaged cache, rename just that file by adding `.bak` and restart. Keep the original if you added labels by hand.
- For optional local model labels, put one lowercase identifier per line in `world-names.txt`. The trainer builds `world-names.idx` on a background worker. Changing the list refreshes the index on restart. A name match does not make an unavailable model spawnable.
- For a local station label, put the hexadecimal station ID, a space and your label in `radio_stations.txt`. The trainer also reads `radio_names.txt`. Learned playback entries go in `songs.cache.txt`. Saved tracks are separate.
- Optional local `workshop.tsv` rows use a hexadecimal slot ID, a hexadecimal item ID and a short label separated by tabs. Item zero labels the slot. These rows change names only.

## Before opening an issue or pull request

Describe the steps and menu choices in text. Use synthetic data for examples. Keep game files, screenshots of game content, copied dialogue, localization tables, executable fragments, credentials, personal settings and caches out of reports and submissions. Do not link unofficial game downloads or access-control workarounds.

For code or data contributions, identify the creator, source, applicable license, changes made and any required credit. For translations, write your own wording. A license on a tool does not establish rights to all of its inputs.

For rights concerns, [open an issue](https://github.com/mikakod/MKTrainerVI/issues/new) identifying the file or release, the work involved and the change requested. This is a public page. Do not post personal details or attach protected material.
