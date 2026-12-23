Shipped display catalogs for MKTrainerVI (feature `shipped`).

These files ship with the DLL and with the source release. Cold start should
already offer spawn/find paths for vehicles, people, weapons, places, clothes,
scenarios, and radio songs — players should not have to discover everything
before the lists fill.

vehicle-profiles.vec contains two-dimensional, theme-colored vehicle illustrations.
The menu looks these up by the 64-bit model ID. Each entry contains an ASCII
model label and six layers of simplified polygon outlines measured from a local
installation. The diagrams omit paint, liveries and optional parts. They contain
no game textures, 3D meshes, or archive data. The little-endian format starts
with a u32 count and sorted (u64 model ID, u32 body offset) records. See
core/src/preview_card.rs for path decoding and the catalog coverage test.

world-models.tsv maps model hashes to searchable prop and building names.
weapons.tsv maps a base weapon item and optional loadout preset ID to
category, group and display name for Weapon List. It stores display and
preset IDs only.
workshop.tsv maps a slot ID and an item ID to a workshop label. Item zero
names the slot. Use the item ID from the vehicle part record for lookup.
The model name hash identifies the visual component and can differ from
the item ID. Label numbers follow the component variant where available,
independently of the menu position. Paint entries use palette RGB values.
Both tables contain display data only.

## Sources

Most static lists come from Kerosene (MIT, ACDevkit) and are solid as-is:

- vehicles.cache.txt — named vehicle catalog (runtime-validated)
- vehicles.names.txt — model TAB display (joaat overlay for scan caches)
- police.vehicles.txt — police, sheriff and coast-guard spawn versions
  (base model hash, display name, preset ids). Spawn Vehicle > Police.
- peds.cache.txt / ped-models.tsv — ped display names (MurmurHash3_x64_128 lo64)
- weapons.tsv — Weapon List names, categories and item IDs (from Kerosene
  src/weapons_catalog.inc, MIT)
- locations.txt — named places (CC BY 4.0: GTA VI Landmarks Data by gtadb.org;
  reformatted from Kerosene's copy). Teleport > Locations.
- scenarios.txt — scenario animation hashes (from Kerosene animations_data, MIT)
- clothes.catalog.txt — wardrobe item catalog (from Kerosene wardrobe_catalog, MIT)

Kerosene: <https://github.com/ACDevkit/Kerosene> (MIT).
GTA VI Landmarks Data: <https://map.gtadb.org> (CC BY 4.0,
<https://creativecommons.org/licenses/by/4.0/>). Full notices are in
`THIRD_PARTY_NOTICES.md` at the repository root.

Kerosene has **no** radio song library. Songs are harvested from local
playtesting runs and folded here with `tools/gen_shipped_catalogs.py`
(`copy_radio`):

- radio_stations.txt — station key hash → display name (e.g. `a7e557a1 VCRR`),
  so station labels resolve on cold start without an external `radio_names.txt`.
- songs.cache.txt — **playable** cold paths: `liveHex stationHex Artist - Song`.
  This is what Find Song can Enter-start without a prior listen. Keep this
  current; it is the song equivalent of the vehicle/ped caches.
- radio_songs.txt — broader **title catalog** (`trackHex stationHex name`).
  Catalog hashes are a different space than live ids. Rows that are not also
  in songs.cache are often real songs not yet heard as a playable
  (station, live) pair — including tracks that only unlock later in the
  story — or non-songs (ads / talk / bumpers) that still carry labels.
  Separately: live airtime you have already heard that never gets a proper
  Artist - Song title is almost always ads/talk, not an untitled song.

Optional in the settings folder (not shipped): `radio_names.txt` (extra
hash→label). Player-side caches in that folder still override or extend
these files.

When a local run grows a better `songs.cache.txt` (or vehicle/ped cache),
copy it back here and rebuild the release. Do not add raw RPF extracts.
