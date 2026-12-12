<h1 align="center">MKTrainerVI - WIP</h1>

<p align="center">
  <img src="https://img.shields.io/badge/LAUNCHERS-DARNER%20%C2%B7%20LARP%20%C2%B7%20VICTORY-17a398?style=for-the-badge" alt="Darner, Larp, and VIctory">
  <img src="https://img.shields.io/badge/MENU-F11-3ce8b5?style=for-the-badge&labelColor=0e1117" alt="F11">
  <img src="https://img.shields.io/badge/UI-OBSIDIAN%20%26%20MINT-0e1117?style=for-the-badge" alt="Obsidian and Mint">
   <p align="center">
  <a href="https://ko-fi.com/mikakod">
    <img src="https://ko-fi.com/img/githubbutton_sm.svg" alt="If you'd like to support future updates and more mods like this, you can buy me a coffee on Ko-fi" />
  </a>
</p>

</p>

<h3 align="center">An unobtrusive in-game trainer/mod menu built for various VIctory forks.</h3>
<p align="center">Glassmorphic UI, live search, custom modifier hotkeys, Alt + mouse menu control, and direct script-thread integration.</p>

<p align="center">

</p>

---


## Highlights

- **Obsidian & Mint UI:** Two-zone floating command card rendered with anti-aliased rounded borders, soft drop shadows, capsule switches, inline slider tracks, and a custom `140×46` header logo (`resources/MenuLogo280x92.png`).
- **Shipped catalogs:** Release builds embed vehicle/ped names, weapon/loadout paths, named locations, scenario animations, a clothes catalog, and a radio song cache on purpose — Spawn / People / Find Song open cold with lists ready. Player-side caches beside the log still override or extend them. Runtime validation hides models the game rejects.
- **Loadouts · NPC Inspector · Scenarios · Locations · Looks:** Clear-then-give weapon presets (no Give All), director tools on a selected ped (Play As refuses mission/story cast), scenario anims, gtadb named teleports, and Character Look / clothes-catalog on NPCs.
- **Customizable ESP (`World > ESP`):** Configurable range (`50 m`–`400 m`), box styles (`Corners`, `Glow corners`, `Full box`, `Minimal`), loot styles (`Gold emission` through walls, `Category glow`, `Beacon`, `Minimal`), colour themes (`Tactical`, `Soft pastel`, `High contrast`), box proportions (`Tall`, `Slim`, `Natural`), and labels (`Full`, `Compact`, `Off`).
- **Contextual Prompts:** While the menu is closed, compact prompts offer one-key actions when relevant (flipped car, locked car, active tracker, wanted level) — press **`F6`** to act immediately or **`F11`** to jump straight to that option.
- **Global Search & Named Slots:** Press **`Tab`** on any menu page to search every section, or press **`Tab`** on an occupied **Saved Positions** slot to assign a custom label.
- **Flexible Hotkeys (`Settings > Hotkeys`):** Rebind Menu Toggle (`F11`), Prompt Action (`F6`), First Person (`F5`), plus optional Off-by-default binds for Noclip, Heal, Repair Car, Teleport to Waypoint, Clear Wanted, Autopilot, God Mode, Never Wanted, Instant Escape, Give Weapons, Summon Personal Vehicle, ESP, Next Song, and Previous Song. Press **`Enter`** to capture any key or modifier combo (`Ctrl+Y`, `Shift+1`, `Alt+F1`, etc.), or **`Left` / `Right`** to cycle `F1`–`F12`.
- **Noclip & Flight:** Fly with `WASD` + `Space`/`Ctrl` (`Shift` 3× boost), change speeds mid-flight with **`PgUp` / `PgDn`** (or **`LB` / `RB`** on controller), and return anytime with **Return to Noclip Start**.
- **First Person in Vehicles (`Player > Camera & HUD`):** Off by default. Enable it and stepping into a vehicle switches to first person; stepping out restores your previous camera. It only takes over when First Person is off, so a camera you enabled by hand is left alone — and turning First Person off while driving quietly cancels the automatic hold. Turning it on while already in a vehicle switches immediately.
- **Radio control:** Root page: **Station**, **Now Playing**, **Duration**, **Find Song**, **Playback**, **Stations**, **Library**, **Radio On / Off**, **Mission Score**, **Stop Score**. **Playback** holds next / previous song, restart, back / forward 15s, and repeat; **Stations** holds next / previous station, skip 30s, freeze station, and nearest car radio; **Library** holds Saved Tracks and Capture Current Track. Packaged builds already embed a playable song cache (`songs.cache.txt`) plus a title list (`radio_songs.txt`), so Find Song opens cold with station+track paths. Listening still grows that library further; optional `radio_names.txt` beside the log adds extra hash→label rows.
- **Clean Unload:** If you're using **Play as** or **Play as Nearest Person**, confirming **Unload MKTrainerVI** first switches you back to your original character. If the game won't switch (for example during a mission or in a car), the menu explains why and stays available. Confirm Unload again when you're ready. The trainer then restores active toggles and removes its hooks.

---


## Preview Images

| | | | |
| :---: | :---: | :---: | :---: |
| <a href="https://github.com/user-attachments/assets/852d5ae2-199a-4533-990e-c04a2939dd16"><img width="180" alt="menu-root" src="https://github.com/user-attachments/assets/852d5ae2-199a-4533-990e-c04a2939dd16"></a> | <a href="https://github.com/user-attachments/assets/6f00bc70-195d-4c25-9aea-25549c71ccc8"><img width="180" alt="menu-player" src="https://github.com/user-attachments/assets/6f00bc70-195d-4c25-9aea-25549c71ccc8"></a> | <a href="https://github.com/user-attachments/assets/0dcbb616-e841-40ce-9469-3d197151d8f2"><img width="180" alt="menu-people" src="https://github.com/user-attachments/assets/0dcbb616-e841-40ce-9469-3d197151d8f2"></a> | <a href="https://github.com/user-attachments/assets/f1695632-3190-4884-a067-f0097204d071"><img width="180" alt="menu-character" src="https://github.com/user-attachments/assets/f1695632-3190-4884-a067-f0097204d071"></a> |
| <a href="https://github.com/user-attachments/assets/9530a880-e88f-4844-aca8-786eeed18b47"><img width="180" alt="menu-vehicles" src="https://github.com/user-attachments/assets/9530a880-e88f-4844-aca8-786eeed18b47"></a> | <a href="https://github.com/user-attachments/assets/992c9eca-16d4-4243-8803-633fad299e46"><img width="180" alt="menu-garage" src="https://github.com/user-attachments/assets/992c9eca-16d4-4243-8803-633fad299e46"></a> | <a href="https://github.com/user-attachments/assets/38ef7438-aa59-4dd8-a96e-9b044c980602"><img width="180" alt="menu-weapons" src="https://github.com/user-attachments/assets/38ef7438-aa59-4dd8-a96e-9b044c980602"></a> | <a href="https://github.com/user-attachments/assets/b37c3b7c-1541-4cb4-bbb6-2924ef38568b"><img width="180" alt="menu-police" src="https://github.com/user-attachments/assets/b37c3b7c-1541-4cb4-bbb6-2924ef38568b"></a> |
| <a href="https://github.com/user-attachments/assets/d88be466-b2f6-4c9c-aa66-8f2ea1cd449a"><img width="180" alt="menu-world" src="https://github.com/user-attachments/assets/d88be466-b2f6-4c9c-aa66-8f2ea1cd449a"></a> | <a href="https://github.com/user-attachments/assets/aa9d1805-bf04-475f-ab97-0a015aa86b45"><img width="180" alt="menu-atmosphere" src="https://github.com/user-attachments/assets/aa9d1805-bf04-475f-ab97-0a015aa86b45"></a> | <a href="https://github.com/user-attachments/assets/c4f17076-e7f5-43a2-9b50-a1dea9954c59"><img width="180" alt="menu-esp" src="https://github.com/user-attachments/assets/c4f17076-e7f5-43a2-9b50-a1dea9954c59"></a> | <a href="https://github.com/user-attachments/assets/daefa5f2-d30b-4947-af74-017fdf4b10ca"><img width="180" alt="menu-teleport" src="https://github.com/user-attachments/assets/daefa5f2-d30b-4947-af74-017fdf4b10ca"></a> |
| <a href="https://github.com/user-attachments/assets/e957afdf-ce68-4c1d-a61c-d5a1fae78a52"><img width="180" alt="menu-radio" src="https://github.com/user-attachments/assets/e957afdf-ce68-4c1d-a61c-d5a1fae78a52"></a> | <a href="https://github.com/user-attachments/assets/b412a20d-ef7e-4897-8910-610d81880300"><img width="180" alt="menu-search" src="https://github.com/user-attachments/assets/b412a20d-ef7e-4897-8910-610d81880300"></a> | <a href="https://github.com/user-attachments/assets/829c7da3-660d-4fd4-bc90-386eba6fa5d3"><img width="180" alt="menu-settings" src="https://github.com/user-attachments/assets/829c7da3-660d-4fd4-bc90-386eba6fa5d3"></a> | <a href="https://github.com/user-attachments/assets/674cc2bd-da4b-4a3e-bddf-29075b2a44f0"><img width="180" alt="menu-hotkeys" src="https://github.com/user-attachments/assets/674cc2bd-da4b-4a3e-bddf-29075b2a44f0"></a> |

---

## Feature Overview

<details>
<summary><b>All 11 menu sections</b></summary>

| Section | Features |
|---|---|
| **Player** | God Mode · Heal · Armor · Infinite Stamina & Infinite Focus · Fast Health Regen · Run Speed (up to 5×, ground-only) · Super Strength · No Ragdoll · Protections (bullets, fire, blasts, staggers, falls) · Movement (Noclip, `Fly Speed`, `Return to Noclip Start`, Fly / Jetpack) · Camera & HUD (first person, first person in vehicles, free camera, hide HUD, ghost mode, Ghost Observer, letterbox, vignette) |
| **Vehicles** | Fix Vehicle · Flip Upright · Spawn Vehicle + Recents · Bring Nearest Vehicle · Warp Into Last Spawn · Lock · Delete Last / Spawned Vehicles · Garage (summon personal vehicle, claim, call from garage, copy, remove, remove tracker, autopilot) · Tuning & Repair (max upgrades, boost, refuel, infinite fuel, invincible, auto-repair, nitrous) · Customization (auto-clean, max dirt, randomize, paint, finish, unique looks, variants, dirt colour) · Controls (engine, lights, doors, hazards, speedometer) |
| **Police** | Clear Wanted Level & Heat · Wanted Level +1 · Max Wanted Level · Never Wanted · Instant Escape · Heat · Wanted Difficulty · Random Cops · Frame Nearest · Police Ignore · Ignored by Everyone · Suspect Stars · Lock Suspect Stars |
| **Teleport** | Teleport to Waypoint · Teleport to Objective · Named Locations (by region; PgUp/PgDn jumps 10 places) · Nuke Waypoint · Forward 50m · Up 20m · 10 Named Saved Positions |
| **Weapons** | Give Weapons · Loadouts (presets + save what you carry; clear-then-give) · Infinite Ammo · No Reload · Special Ammo (`Incendiary Ammo`, `Explosive Ammo`) · Weapons Anywhere |
| **Money** | Give Cash (Fill Wallet) · Wallet & Bank · No Wallet Limit · Fill the Bank · Empty the Bank |
| **World** | ESP (`Mode`, `ESP Range`, `ESP Box Style`, `Loot Style`, `ESP Colours`, `Box Proportions`, `ESP Labels`) · Atmosphere (weather, time of day, date, time flow, season, rain, wind, sea state, lightning, freeze time, slow motion) · Population & Chaos (peds/traffic density, aggressive traffic, kill nearby NPCs, clear area, Reveal Map) · Props & Buildings · Riot · Killable Story NPCs · Story (skip checkpoint, auto-skip on fail, skip cutscenes) |
| **People** | Quick Pick · Spawn Person (`Count` 1 / 10 / 20) + Recents · Spawn Enemies · Delete Spawned People · Copy Nearest Person · 10 Saved People slots · Bodyguards (`Guards` 1 / 2 / 3 / 5, dismiss, bare outfits) · Nearby People · NPC Inspector (select ped; freeze / flee / attack / play as / clone / delete / clothes; Play As refuses mission & story cast) · Scenarios (shipped scenario anims on you or selected NPC; PgUp/PgDn jumps 10). The person list is read from the running game the first time and saved as `peds.cache.txt` next to the log. |
| **Character** | Switch Jason / Lucia · Play as Nearest Person · Switch Model (`Vicki`, `Mandy`, `Back to Yourself`) · Clothes (`Remove All Clothes`, `Restore All Clothes`, `Cycle Outfit`, `Character Look` with model name and look N/total, Clothes Catalog with Gender Any/Male/Female filter + PgUp/PgDn jumps of 10 on large lists, `Remove Next Piece`, `Restore Last Piece`) · Body (chest & butt physics, muscle, weight, body type, apply) · Condition (sweat, soak, mood, breath, clean up) · Relationship Status · Jason & Lucia Criminal Profiles. Jason and Lucia already have body detail under the clothes. Playing as someone else, such as Mandy, adds that detail when the clothes come off, and takes it away when they go back on. |
| **Settings** | Controller (on by default: R1/RB + D-pad left opens the menu; Cross/A runs, Circle/B goes back, Triangle/Y searches, R1/RB + D-pad down is first person) · Prompts (on by default) · Alt + Mouse (on by default: hold Alt in the open menu to move and click) · Streamer Mode · Clean Recording Mode (hides trainer drawings for OBS display capture; F11 still opens the menu) · Menu Position · Language · Hotkeys (`Menu Toggle`, `Prompt Action`, `First Person`, plus Off-by-default: Noclip, Heal, Repair Car, Teleport to Waypoint, Clear Wanted, Autopilot, God Mode, Never Wanted, Instant Escape, Give Weapons, Summon Personal Vehicle, ESP, Next / Previous Song) · Reset Everything · Unload MKTrainerVI |
| **Radio** | Station · Now Playing · Duration · Find Song · Playback (next / previous song, restart, back / forward 15s, repeat) · Stations (next / previous station, skip 30s, freeze station, nearest car radio) · Library (Saved Tracks, Capture Current Track) · Radio On / Off · Mission Score · Stop Score |

</details>

## 🌍 Localizations

MKTrainerVI ships with built-in translations, selectable in-game under **Settings > Language**. Missing or empty strings fall back to English, so partial translations are always welcome.

| | | | |
| :---: | :---: | :---: | :---: |
| 🇬🇧<br>**English**<br>`en` | 🇩🇪<br>**Deutsch**<br>`de` | 🇪🇸<br>**Español**<br>`es` | 🇫🇷<br>**Français**<br>`fr` |
| 🇵🇱<br>**Polski**<br>`pl` | 🇧🇷<br>**Português**<br>`pt-BR` | 🇸🇪<br>**Svenska**<br>`sv` | 🇨🇳<br>**简体中文**<br>`zh-CN` |

Want to add your language? See [Menu Translations](#menu-translations) under Contributing.

---

## Installation

Supports **Darner**, **Larp**, **VIctory** (including forks that keep VIctory's mods folder), and **Vodka**. Always back up your saves first, no matter what mod you're loading. Close the game before copying; a running game locks the DLL.

The packaged download is one file, `mktrainervi.dll`. The core is inside it. A `cargo build --release` build is two files; see [Development builds](#development-builds) below. `MKTrainer-Setup.cmd` only copies the loader.

### Option A: Automated (`MKTrainer-Setup.cmd`)

1. Put `mktrainervi.dll`, `MKTrainer-Setup.cmd`, and `MKTrainer-Remove.cmd` in the same folder.
2. Double-click `MKTrainer-Setup.cmd`. It looks for the launchers already installed on this PC and copies the DLL into each one it finds:
   - `%LOCALAPPDATA%\larp\mods\`
   - `%LOCALAPPDATA%\darner\mods\`, and it turns Darner's mods folder on (see below)
   - `%LOCALAPPDATA%\victory\mods\` and `revictory`-style forks
   - the folder Vodka's launcher names, when Vodka is installed

   A launcher that was never started is skipped: the script never creates a launcher folder. It does create the `mods` folder inside a launcher it found. For a portable copy that lives elsewhere, name its folder: `MKTrainer-Setup.cmd "E:\path\Larp"`.
3. Start the game and press **F11**.

Recent Darner (v2026-12-11 and newer) loads `mods\` by default; `DARNER_NO_MODS=1` disables it. Older builds (around v2026.12.08) only load `mods\` when `DARNER_MODS=1` is in `darner-settings.txt`. The setup script adds that line for the older builds (harmless on newer ones), keeps every other setting, and saves the file from before the change once as `darner-settings.txt.mktrainervi-backup`. Saves, data, caches and logs are left alone.

`MKTrainer-Remove.cmd` deletes `mktrainervi.dll` from those same folders. It leaves `mods\mktrainervi\` (your `settings.txt`, `mktrainervi.log`, and `vehicles.cache.txt`) and leaves `darner-settings.txt` alone, switch included, because other Darner mods rely on it. It also accepts one portable Larp folder: `MKTrainer-Remove.cmd "E:\path\Larp"`.

`MKTrainer-Setup.cmd` only copies `mktrainervi.dll` into a mods folder (and flips Darner's mods switch). If that copy does not happen — the game still has the file open, a folder is read-only, or the launcher lives somewhere the script did not look — copy the DLL yourself with the table below. A DLL in the right mods folder is a complete install. The launcher loads that file directly. Each folder gets an `[OK]` or `[!]` line, and the script exits non-zero if any copy failed or Darner's switch could not be set.

### Option B: Manual copy

One copy is enough. Larp loads a DLL from each folder it searches, so do not leave a second `mktrainervi.dll` in another of its folders.

| Launcher | Where the DLL goes |
|---|---|
| **Darner** | `%DARNER_HOME%\mods\mktrainervi.dll` when `DARNER_HOME` is set, otherwise the folder picked in its F1 menu or `%LOCALAPPDATA%\darner\mods\mktrainervi.dll`. Recent Darner loads mods by default; on older builds add `DARNER_MODS=1` to that home's `darner-settings.txt`. |
| **Larp** | `<Larp>\mods\mktrainervi.dll` (the `mods` folder beside the launcher, or beside `bin` when the exe is in `bin`). A portable Larp only reads its own `mods`; the default `%LOCALAPPDATA%\larp\mods\mktrainervi.dll` is used when that launcher home exists. |
| **VIctory** and forks that keep its folder | `%LOCALAPPDATA%\victory\mods\mktrainervi.dll` (or `%LOCALAPPDATA%\revictory\mods\`, and so on) |
| **Vodka** | `<folder named in %APPDATA%\app.skuza.vodka\launcher-config.json as paths.larpExe>\mods\mktrainervi.dll` |

### Development builds

`cargo build --release` writes `target\release\mktrainervi.dll` (loader) and `target\release\mktrainervi_core.dll` (core). Copy the loader as in the table above, then put the core at:

`mods\mktrainervi\mktrainervi_core.dll`

Once `mods\mktrainervi\` exists, that folder is the one the loader uses. `mktrainervi.log`, `settings.txt`, and any player-side caches (for example an updated `vehicles.cache.txt` or `songs.cache.txt`) go there, not next to `mktrainervi.dll`. Packaged builds already embed catalogs from `resources/shipped/`; files beside the log override or extend those embedded lists.

To load the core from somewhere else, put a text file named `mktrainervi.dev` next to `mktrainervi.dll`. Its contents are the full path to `mktrainervi_core.dll`, with no quotes. The loader reloads the core when that file changes.

---

## Default Controls

Binds are saved in `mods\mktrainervi\settings.txt` and restored on the next launch. Gameplay hotkeys run only while the menu is closed and the game window is focused. While the menu is open, the keys in the tables below are taken by the menu and are not passed through to the game.

### Gameplay hotkeys

Rebind these under **Settings > Hotkeys**. **Enter** starts capture: press a key, or hold **Ctrl**, **Shift**, or **Alt** with it. **Left** / **Right** step through **F1**–**F12**. **Esc** cancels capture. **Bksp** clears an optional bind. Menu Toggle and Prompt Action cannot be cleared.

> **On Vodka, Larp, and Darner** those layers keep **F5**–**F10** for their own hotkeys (on-foot mode, cursor lock, first person, auto-center, perf HUD, settings). So there the trainer starts **First Person on F3** and **Prompt Action on F4** instead of F5/F6, and a bind still on the old F5/F6 default moves over automatically. Menu Toggle stays **F11**. Any key you set yourself is always honored.

| Action | Default | What it does |
|---|---|---|
| **Menu Toggle** | **F11** | Opens or closes the menu. If a prompt is on screen, opening the menu lands on that action. |
| **Prompt Action** | **F6** (F4 on Vodka/Larp/Darner) | Does what the closed-menu prompt offers (flipped car, locked car, tracker, wanted level). |
| **First Person** | **F5** (F3 on Vodka/Larp/Darner) | Toggles the first-person camera. The **First Person in Vehicles** toggle can engage it automatically in cars. |
| **Noclip** | **Off** | Toggles noclip. No key until you bind one. |
| **Heal** | **Off** | Full health. No key until you bind one. |
| **Repair Car** | **Off** | Repairs the car you are in or next to. No key until you bind one. |
| **Teleport to Waypoint** | **Off** | Teleports to the map waypoint. No key until you bind one. |
| **Clear Wanted** | **Off** | Clears wanted level and heat. No key until you bind one. |
| **Autopilot** | **Off** | The car you are in drives to the map waypoint, or you take over again. No key until you bind one. |
| **God Mode** | **Off** | Toggles God Mode. No key until you bind one. |
| **Never Wanted** | **Off** | Toggles Never Wanted. No key until you bind one. |
| **Instant Escape** | **Off** | Ends the chase timer so law stands down (not Clear Wanted; if they can still see you they often come back). No key until you bind one. |
| **Give Weapons** | **Off** | Gives a full set of guns. No key until you bind one. |
| **Summon Personal Vehicle** | **Off** | Brings your personal vehicle. No key until you bind one. |
| **ESP** | **Off** | Cycles ESP mode. No key until you bind one. |
| **Next Song** | **Off** | Skips to the next radio song. No key until you bind one. |
| **Previous Song** | **Off** | Plays the previous radio song. No key until you bind one. |

### Controller

**Settings > Controller** is **on** by default. Turn it off there and the pad is left entirely to the game. The same buttons are used on an Xbox pad and on a DualShock 4 or DualSense: R1 is RB, Cross is A, Circle is B, Triangle is Y.

Any gamepad Windows recognizes works: Xbox pads and Steam's virtual ones read through XInput, everything the GameInput service translates reads through GameInput, and every other Gamepad or Joystick device Windows enumerates - Sony pads wired or Bluetooth, licensed pads like the Victrix Pro BFG, generic DirectInput pads, Nintendo pads with their B A Y X face order - is read through its own HID report descriptor. If two stacks see the same pad, they agree.

| Xbox | PlayStation | Action |
|---|---|---|
| **RB + D-pad left** | **R1 + D-pad left** | Open or close the menu. The pad drives it until it closes. |
| **D-pad up / down** | **D-pad up / down** | Move. Hold to scroll. |
| **LB + D-pad up / down** | **L1 + D-pad up / down** | Jump ten rows. |
| **D-pad right** | **D-pad right** | Open, run, or the next slider value. |
| **A** | **Cross** | Run the row. On a hotkey row, start capture. |
| **D-pad left** | **D-pad left** | Back, or the previous slider value. |
| **B** | **Circle** | Back. On the first page, close the menu. |
| **Y** | **Triangle** | Search. |
| **RB + D-pad down** | **R1 + D-pad down** | Toggle first person, while the pad is not driving the menu. |

### Menu

Arrow keys and the numpad share one layout. Numpad 8 / 2 / 4 / 6 / 5 match Up / Down / Left / Right / Enter.

| Key | Action |
|---|---|
| **Up**, **Numpad 8** | Previous row. Wraps. |
| **Down**, **Numpad 2** | Next row. Wraps. |
| **Left**, **Numpad 4** | Back one page. On a slider, the previous value. On a hotkey row, the previous F-key (does not leave the page). |
| **Right**, **Numpad 6** | Open a folder or run the row. On a slider, the next value. On a hotkey row, the next F-key. On a Saved Position, save over that slot. On a Saved Person, save the closest person over that slot. On Nearby People or Bodyguards, cycle the choice. |
| **Enter**, **Numpad 5** | Same as Right for ordinary rows. On a hotkey row, start capture instead of cycling F-keys. On a Saved Position, go there (an empty slot saves where you are). On a Saved Person, spawn them. |
| **Bksp** | Back one page. Does not change a slider or a hotkey. |
| **PgUp** / **PgDn** | Jump 10 rows. |
| **Home** / **End** | First row / last row. |
| **Tab** | Search. Inside Spawn Vehicle or a People catalog, search that list. On any other page, search every section. On an occupied Saved Position, rename it. |
| **Esc** | Leave search, cancel a rename, or cancel hotkey capture. |
| **Alt + Mouse** | Hold **Alt** to move over a row and left-click to run it (same as Enter). Left-click **Back**. Toggle under Settings (on by default). On Vodka/Larp/Darner the trainer briefly asks the layer to free the cursor (its own F6 cursor-lock toggle) while you hold Alt, then hands it back — so the mouse is not pinned to the center and the camera does not drift. |

### Search and rename

Search accepts letters, digits, and space, up to 40 characters. **Bksp** deletes one character, or leaves search when the box is empty. **Up** / **Down** move through results. **PgUp**, **PgDn**, **Home**, and **End** jump. **Enter** runs the highlighted result. **Right** runs it as well. **Esc** closes search.

Rename accepts letters, digits, and space, up to 24 characters. **Bksp** deletes one character. **Enter** or **Right** saves the name. **Esc** cancels and keeps the old name.

### Noclip, jetpack, and free camera

These use the direction the camera is facing. They do nothing while the menu is open. Noclip speed starts at **Normal** (Slow, Normal, Fast, Very fast). Jetpack and free camera use that same speed setting.

| Key | Action |
|---|---|
| **W** / **S** | Forward / back |
| **A** / **D** | Strafe left / right |
| **Space** | Up |
| **Ctrl** | Down |
| **Shift** | Three times faster |
| **PgUp**, or **RB** alone | Next noclip speed |
| **PgDn**, or **LB** alone | Previous noclip speed |

Jetpack does not run in a vehicle or while noclip is on. Free camera moves at about a third of the noclip speed, the mouse aims it, and the character stays frozen until you turn it off.

### Development builds

These exist only when a `mktrainervi.dev` file is present, and only when that F-key is not already used by a gameplay hotkey.

| Key | Action |
|---|---|
| **F11** | Copy the nearest prop. **Ctrl+F11** removes the last copy. |
| **F12** | Next prop in the list. **Shift+F12** goes to the previous one. |
| **F5** | Write a memory snapshot. |

---

## Building From Source

Requires Windows x64 and [Rust](https://rustup.rs) (stable):

```powershell
cargo test --release
cargo build --release
```

Outputs `target\release\mktrainervi.dll` (loader) and `target\release\mktrainervi_core.dll` (core).

From the repository root, build the single embedded release DLL. The shipped catalogs (vehicles, peds, locations, clothes, scenarios, radio songs) are embedded by default; vehicle model assets are not packaged. Extra prop/livery lists can be passed with `--data` and must not be committed:

```powershell
python tools\package.py
```

That writes `dist\MKTrainerV<version>.zip` and its folder. Use `python tools\package.py --data <lists_folder>` when you also have the external prop and livery lists.

---

## Troubleshooting

- **Menu does not appear:** The game executable has to be build `1.0.2.1`. The log is `mods\mktrainervi\mktrainervi.log` when that folder exists, otherwise `mods\mktrainervi.log`, and it records whether the core attached.
- **Controller opens/closes the menu by itself or does random inputs:** Fixed — the pad's last report is now held between reads instead of dropping to nothing on every poll, so a held combo no longer re-fires. This mostly affected pads read only through raw HID (for example a Victrix Pro BFG in PlayStation mode on Vodka, which has no generic-HID module of its own). If it still happens, turn **Settings > Controller** off and back on, and check the log's `pad: … gamepad interface(s) open` line.
- **Phone opens by itself while using a controller (Vodka):** That is the layer, not the trainer: Vodka turns DualSense/DS4 **touchpad swipes into D-pad-Up**, which opens the in-game phone. Set `LARP_DS_TOUCHPAD=0` (or `map`) in Vodka's environment to stop it, or avoid brushing the touchpad. The trainer cannot change this without patching the layer.
- **Alt + Mouse cursor or clicks (Vodka/Larp/Darner):** Those layers capture the mouse in mouse-and-keyboard mode. While you hold Alt in the open menu the trainer asks the layer to free the cursor (its own F6 cursor-lock toggle) and restores it on release, and it reads clicks directly so they run the row or Back even where the overlay does not receive mouse messages. Make sure **Settings > Alt + Mouse** is on. Vodka's `NativeAim=0` recenter mode is the one case not covered (the default `NativeAim=1` is); pressing the layer's own F6 also frees the cursor manually.
- **`MKTrainer-Setup.cmd` finds nothing:** It only installs into launchers that are already on the PC, and a launcher that was never started leaves no folder to find. Start your launcher once, close it, then run the script again. It looks at `%LOCALAPPDATA%\larp`, `%LOCALAPPDATA%\darner`, `%LOCALAPPDATA%\*victory`, Vodka's launcher config, and the folder the script sits in. For a portable Larp that lives elsewhere, pass its folder: `MKTrainer-Setup.cmd "E:\path\Larp"`. A copy that fails (game running, permissions) is shown as `[!]` and the script exits non-zero.
- **Spawn Vehicle is empty:** Packaged builds ship a vehicle catalog. If the list is still empty, the game may be rejecting models on this build, or you are on a two-DLL dev build without `shipped`. A player-side `mods\mktrainervi\vehicles.cache.txt` overrides the embedded list; delete it to fall back to what the DLL ships.
- **Two-DLL build shows an empty prop or building list:** Put the data lists in `mods\mktrainervi\` (the same folder as the log). A packaged DLL already contains the shipped catalogs; `tools\package.py --data <lists_folder>` adds the external prop and building lists.
- **Radio shows hashes instead of names:** Station and track ids are read live. Packaged builds ship `radio_songs.txt` / `songs.cache.txt` for cold titles and playable paths. The trainer also learns titles from the station schedule as you listen (cached in `settings.txt` as `radiolivetitleN`, up to 512 songs). Optional `radio_names.txt` (`<hash> <name>` per line) beside the log adds more labels.
- **Find Song says it could not start:** The row is a plain list entry that has not been learned yet — the trainer has not seen that song in the station's schedule. Drive with the station on (skipping counts, menu open or closed) and the song is picked up automatically; a song the station simply does not play will never be learned — capture it from the radio instead.

---

## Contributing

### Menu Translations

MKTrainerVI compiles community translation files from [`translations/`](translations) directly into the trainer binary, selectable in-game under **Settings > Language**.

1. Copy [`translations/en.toml`](translations/en.toml) to `<language-code>.toml` (for example `zh-CN.toml`, `ja.toml`, `de.toml`, `fr.toml`, `es.toml`, `pt-BR.toml`).
2. Set `language` at the top to the language's own name (e.g., `language = "简体中文"`, `language = "Deutsch"`).
3. For CJK or other scripts not covered by Segoe UI, set `font` to a standard Windows font (e.g., `"Microsoft YaHei UI"`, `"Yu Gothic UI"`, `"Malgun Gothic"`).
4. Under `[strings]`, translate only the **right-hand** values. Keep the **left-hand** keys unchanged so lookups match.
5. Open a pull request with your `.toml` file. Partial translations are supported — missing or empty values fall back to English automatically.

Guidelines:

- Keep labels concise so text fits inside the `420 px` command card without truncation.
- Preserve keybind names, units, and symbols (`F11`, `F6`, `F5`, `Tab`, `Enter`, `Bksp`, `Left / Right`, `WASD`, `m`, `km/h`, `$20,000`).
- Ensure valid TOML syntax (escape inner quotes as `\"`). `cargo test --release` validates every translation file during build.

### Building & Environment Variables

- `MK_DATA`: directory of local data lists when packaging a single-DLL build (`python tools/package.py --data <dir>`).
- `MK_TRANSLATIONS`: optional override directory for `en.toml` generation in `menu::tests::en_toml`.

Submissions are licensed under the project's [GPL-3.0-or-later](LICENSE) license.

---

## Architecture & Credits

- MKTrainerVI invokes game script natives and script-thread hooks rather than patching gameplay state blindly; inline hooks verify expected bytes before attaching and deactivate individually on mismatch.
- Built on several trainers and mod menus, including [WorldSmith](https://github.com/worldsmithh/WorldSmithTrainerVI) by worldsmithh, [Kerosene](https://github.com/ACDevkit/Kerosene) by ACDevkit, gtadb.org, and [openrage](https://github.com/ragetools/openrage) for its merged native table.
- Source: <https://github.com/mikakod/MKTrainerVI>.
- Licensed under [GPL-3.0-or-later](LICENSE). Third-party notices and license texts are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
- Copyright (C) 2026 mikakod and contributors.

## Support

If you'd like to support future updates and more mods like this, you can buy me a coffee on [Ko-fi](https://ko-fi.com/mikakod)

> **Using this code?** MKTrainerVI is created by **mikakod** and contributors and licensed under **GPL-3.0-or-later**. If you use or adapt it, keep the credits and notices — including **worldsmith by worldsmithh**, **Kerosene**, **openrage**, and **gtadb.org** — release your changes under the same license, and see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for details.

<p align="center"><sub>Single-player use only. Not affiliated with the game's publisher or any launcher project.</sub></p>
