<div align="center">

<img src="resources/LogoBanner.png" alt="MKTrainerVI" width="280">

<h3>A sleek, single-DLL in-game trainer &amp; mod menu for Larp, VIctory, Vodka, and Darner.</h3>

<p>
  Modern glassmorphic UI · 7 live themes · 17 built-in languages · Full controller &amp; Alt + Mouse support · Built-in spawn &amp; radio catalogs · Custom hotkeys
</p>

<p>
  <img src="https://img.shields.io/badge/LAUNCHERS-LARP%20%C2%B7%20VICTORY%20%C2%B7%20VODKA%20%C2%B7%20DARNER-17a398?style=for-the-badge&labelColor=0e1117" alt="Larp, VIctory, Vodka, and Darner">
  <img src="https://img.shields.io/badge/MENU-F11-3ce8b5?style=for-the-badge&labelColor=0e1117" alt="Menu Key F11">
  <img src="https://img.shields.io/badge/THEMES-7%20PALETTES-17a398?style=for-the-badge&labelColor=0e1117" alt="7 UI Themes">
  <img src="https://img.shields.io/badge/LANGUAGES-17%20BUILT--IN-17a398?style=for-the-badge&labelColor=0e1117" alt="17 Built-in Languages">
  <a href="LICENSE"><img src="https://img.shields.io/badge/LICENSE-GPL--3.0-0e1117?style=for-the-badge&labelColor=131822" alt="GPL-3.0-or-later"></a>
</p>

<p>
  <a href="https://fluxer.gg/Qcu0Tp9d">
    <img src="https://img.shields.io/badge/FLUXER-JOIN%20COMMUNITY-4641d9?style=for-the-badge&labelColor=0e1117" alt="Join MKTrainerVI on Fluxer" height="32">
  </a>
  &nbsp;
  <a href="https://ko-fi.com/mikakod">
    <img src="https://ko-fi.com/img/githubbutton_sm.svg" alt="Support MKTrainerVI on Ko-fi" height="32">
  </a>
</p>

<p>
  <a href="#highlights">Highlights</a> ·
  <a href="#ui-themes">Themes</a> ·
  <a href="#interface-gallery">Gallery</a> ·
  <a href="#feature-overview">Features</a> ·
  <a href="#localizations">Languages</a> ·
  <a href="#installation">Install</a> ·
  <a href="#controls--input">Controls</a> ·
  <a href="#building-from-source">Build</a> ·
  <a href="#troubleshooting">Troubleshooting</a> ·
  <a href="#contributing">Contributing</a> ·
  <a href="#architecture--credits">Architecture</a>
</p>

</div>

---

## Highlights

| Capability | Details |
| :--- | :--- |
| **Glassmorphic Command UI & 7 Themes** | Two-zone floating command card (`420 px` width) with anti-aliased rounded borders, soft drop shadows, capsule switches, inline sliders, custom `140×46` header emblem (`resources/MenuLogo280x92.png`), and **7 live color palettes** under **Settings > Theme**. |
| **Cold-Start Shipped Catalogs** | Release DLLs intentionally embed catalogs from `resources/shipped/` — vehicles, peds, weapon loadouts, named locations, scenario animations, clothes catalog, and a playable radio song cache — so **Spawn**, **People**, **Locations**, and **Find Song** open ready without farming caches first. Player-side files beside the log override or extend embedded lists; runtime validation hides models rejected by the game. |
| **Tri-Stack Gamepad Engine** | Cooperating **GameInput**, **XInput**, and **read-only Direct HID** input layers with native raw-report parsers for Sony DualSense / DualSense Edge (`0x01` & enhanced `0x31` BT), DualShock 4 (`0x01` & `0x11` BT), and Nintendo Switch Pro / 8BitDo Switch mode (`0x30` / `0x21` / `0x31` / `0x3F`), plus generic HID descriptor decoding and Linux/Wine/Proton support — masks menu navigation buttons via GameInput while the pad drives the menu (so D-pad Up never opens the in-game phone) and never interferes with rumble, light bar, or adaptive triggers. |
| **Customizable Tactical ESP** | **`World > ESP`** supports target filters (`People`, `Vehicles`, `People & vehicles`, `Loot`, `Everything`), range (`50 m`–`400 m`), box styles (`Corners`, `Glow corners`, `Full box`, `Minimal`), loot styles (`Gold emission` through walls, `Category glow`, `Beacon`, `Minimal`), palettes (`Tactical`, `Soft pastel`, `High contrast`), proportions (`Tall`, `Slim`, `Natural`), and labels (`Full`, `Compact`, `Off`). |
| **Loadouts, Director & Wardrobe** | Clear-then-give weapon presets (no Give All) plus custom saved loadouts; **NPC Inspector** director tools on any selected ped (**Play As** safely refuses mission/story cast); scenario animations; `gtadb.org` named teleports by region; and **Character Look** / **Clothes Catalog** with gender filtering on NPCs. |
| **Full Radio & Score Control** | Root live telemetry (**Station**, **Now Playing**, **Duration**), **Find Song** backed by embedded `songs.cache.txt` + `radio_songs.txt` and live schedule learning, **Playback** (skip, restart, ±15s seek, repeat), **Stations** (station step, skip 30s, freeze station, nearest car radio), **Library** (Saved Tracks, Capture Current Track), and **Mission Score** controls. |
| **Contextual Prompts & Global Search** | Closed-menu prompts surface one-key actions when relevant (flipped car, locked car, active tracker, wanted level) — press **`F6`** (`F4` on Vodka/Larp/Darner) to act immediately or **`F11`** to jump straight to that row. Press **`Tab`** on any menu page for instant global search, or on an occupied **Saved Positions** slot to assign a custom label. |
| **40 Flexible Hotkeys & Alt + Mouse** | Rebind **Menu Toggle**, **Prompt Action**, **First Person**, and 37 optional quick-binds organized into 6 category submenus under **Settings > Hotkeys** using full modifier combos (`Ctrl+`, `Shift+`, `Alt+`) or `F1`–`F12` stepping. Hold **`Alt`** in the open menu to hover and click rows with automatic cursor-lock cooperation on Vodka, Larp, and Darner. |
| **Flight, Camera & Clean Unload** | `WASD` + `Space`/`Ctrl` noclip (`Shift` 3× boost, live speed stepping via `PgUp`/`PgDn` or `LB`/`RB`, **Return to Noclip Start**); **First Person in Vehicles** with automatic third-person restoration; **Clean Recording Mode** (excludes overlay from OBS display capture); and safe **Unload MKTrainerVI** that returns borrowed characters before restoring toggles and removing hooks. |

---

## UI Themes

Switch palettes live in-game under **Settings > Theme** (saved automatically to `settings.txt` as `menu_theme`):

| Theme | Accent | Style |
| :--- | :---: | :--- |
| **Obsidian & Mint** *(Default)* | ![#3ce8b5](https://img.shields.io/badge/%20-%233CE8B5-3ce8b5?style=flat-square&labelColor=0e1117) | Deep obsidian card with signature electric mint highlights |
| **Abyssal Teal** | ![#38d9f5](https://img.shields.io/badge/%20-%2338D9F5-38d9f5?style=flat-square&labelColor=0a121c) | Deep ocean navy with electric aqua-cyan accents |
| **Emerald Carbon** | ![#4ade80](https://img.shields.io/badge/%20-%234ADE80-4ade80?style=flat-square&labelColor=0f1110) | Matte neutral carbon with lush emerald green highlights |
| **Arctic Slate** | ![#67f0d8](https://img.shields.io/badge/%20-%2367F0D8-67f0d8?style=flat-square&labelColor=1b232e) | Cool frosted steel-slate with glacial ice-mint accents |
| **Vice Neon** | ![#ff5ca8](https://img.shields.io/badge/%20-%23FF5CA8-ff5ca8?style=flat-square&labelColor=110d1c) | Deep twilight indigo paired with hot Vice magenta |
| **Gilded Noir** | ![#f5b942](https://img.shields.io/badge/%20-%23F5B942-f5b942?style=flat-square&labelColor=12100e) | Smoked espresso-charcoal with warm champagne gold |
| **Crimson Steel** | ![#ff4d5e](https://img.shields.io/badge/%20-%23FF4D5E-ff4d5e?style=flat-square&labelColor=110e10) | Stealth gunmetal graphite with sharp crimson red |

---

## Interface Gallery

<div align="center">

| | | | |
| :---: | :---: | :---: | :---: |
| <a href="https://github.com/user-attachments/assets/852d5ae2-199a-4533-990e-c04a2939dd16"><img width="180" alt="Main Menu" src="https://github.com/user-attachments/assets/852d5ae2-199a-4533-990e-c04a2939dd16"></a><br><sub><b>Main Menu</b></sub> | <a href="https://github.com/user-attachments/assets/6f00bc70-195d-4c25-9aea-25549c71ccc8"><img width="180" alt="Player" src="https://github.com/user-attachments/assets/6f00bc70-195d-4c25-9aea-25549c71ccc8"></a><br><sub><b>Player</b></sub> | <a href="https://github.com/user-attachments/assets/0dcbb616-e841-40ce-9469-3d197151d8f2"><img width="180" alt="People" src="https://github.com/user-attachments/assets/0dcbb616-e841-40ce-9469-3d197151d8f2"></a><br><sub><b>People</b></sub> | <a href="https://github.com/user-attachments/assets/f1695632-3190-4884-a067-f0097204d071"><img width="180" alt="Character" src="https://github.com/user-attachments/assets/f1695632-3190-4884-a067-f0097204d071"></a><br><sub><b>Character</b></sub> |
| <a href="https://github.com/user-attachments/assets/9530a880-e88f-4844-aca8-786eeed18b47"><img width="180" alt="Vehicles" src="https://github.com/user-attachments/assets/9530a880-e88f-4844-aca8-786eeed18b47"></a><br><sub><b>Vehicles</b></sub> | <a href="https://github.com/user-attachments/assets/992c9eca-16d4-4243-8803-633fad299e46"><img width="180" alt="Garage" src="https://github.com/user-attachments/assets/992c9eca-16d4-4243-8803-633fad299e46"></a><br><sub><b>Garage</b></sub> | <a href="https://github.com/user-attachments/assets/38ef7438-aa59-4dd8-a96e-9b044c980602"><img width="180" alt="Weapons" src="https://github.com/user-attachments/assets/38ef7438-aa59-4dd8-a96e-9b044c980602"></a><br><sub><b>Weapons</b></sub> | <a href="https://github.com/user-attachments/assets/b37c3b7c-1541-4cb4-bbb6-2924ef38568b"><img width="180" alt="Police" src="https://github.com/user-attachments/assets/b37c3b7c-1541-4cb4-bbb6-2924ef38568b"></a><br><sub><b>Police</b></sub> |
| <a href="https://github.com/user-attachments/assets/d88be466-b2f6-4c9c-aa66-8f2ea1cd449a"><img width="180" alt="World" src="https://github.com/user-attachments/assets/d88be466-b2f6-4c9c-aa66-8f2ea1cd449a"></a><br><sub><b>World</b></sub> | <a href="https://github.com/user-attachments/assets/aa9d1805-bf04-475f-ab97-0a015aa86b45"><img width="180" alt="Atmosphere" src="https://github.com/user-attachments/assets/aa9d1805-bf04-475f-ab97-0a015aa86b45"></a><br><sub><b>Atmosphere</b></sub> | <a href="https://github.com/user-attachments/assets/c4f17076-e7f5-43a2-9b50-a1dea9954c59"><img width="180" alt="ESP" src="https://github.com/user-attachments/assets/c4f17076-e7f5-43a2-9b50-a1dea9954c59"></a><br><sub><b>ESP</b></sub> | <a href="https://github.com/user-attachments/assets/daefa5f2-d30b-4947-af74-017fdf4b10ca"><img width="180" alt="Teleport" src="https://github.com/user-attachments/assets/daefa5f2-d30b-4947-af74-017fdf4b10ca"></a><br><sub><b>Teleport</b></sub> |
| <a href="https://github.com/user-attachments/assets/e957afdf-ce68-4c1d-a61c-d5a1fae78a52"><img width="180" alt="Radio" src="https://github.com/user-attachments/assets/e957afdf-ce68-4c1d-a61c-d5a1fae78a52"></a><br><sub><b>Radio</b></sub> | <a href="https://github.com/user-attachments/assets/b412a20d-ef7e-4897-8910-610d81880300"><img width="180" alt="Global Search" src="https://github.com/user-attachments/assets/b412a20d-ef7e-4897-8910-610d81880300"></a><br><sub><b>Search</b></sub> | <a href="https://github.com/user-attachments/assets/829c7da3-660d-4fd4-bc90-386eba6fa5d3"><img width="180" alt="Settings" src="https://github.com/user-attachments/assets/829c7da3-660d-4fd4-bc90-386eba6fa5d3"></a><br><sub><b>Settings</b></sub> | <a href="https://github.com/user-attachments/assets/674cc2bd-da4b-4a3e-bddf-29075b2a44f0"><img width="180" alt="Hotkeys" src="https://github.com/user-attachments/assets/674cc2bd-da4b-4a3e-bddf-29075b2a44f0"></a><br><sub><b>Hotkeys</b></sub> |

</div>

---

## Feature Overview

<details>
<summary><b>Expand all 11 menu sections</b></summary>

| Section | Included Controls & Submenus |
| :--- | :--- |
| **Player** | God Mode · Heal · Armor · Infinite Stamina & Infinite Focus · Fast Health Regen · Run Speed (up to 5×, ground-only) · Super Strength · No Ragdoll · **Protections** (Bulletproof, Fireproof, Explosion-Proof, No Knockdown, No Fall Damage) · **Movement** (Noclip, `Fly Speed`, `Return to Noclip Start`, Fly / Jetpack) · **Camera & HUD** (First Person, First Person in Vehicles, Free Camera, Hide HUD, Ghost Mode, Ghost Observer, Remove Letterbox, Vignette) |
| **Vehicles** | Fix Vehicle · Flip Upright · Spawn Vehicle + Recents · Bring Nearest Vehicle · Warp Into Last Spawn · Lock · Delete Last / Spawned Vehicles · **Garage** (Summon Personal Vehicle, Claim, Call from Garage, Copy Owned Car to Free Garage, Remove Owned Car, Remove Tracker) · **Tuning & Repair** (Max Out Upgrades, Boost Forward, Refuel, Infinite Fuel, Invincible, Auto-Repair, Unlimited Nitrous) · **Customization** (Auto-Clean, Max Dirt, Randomize Looks, Paint & Finish, Unique Look, Variants & Upgrades, Dirt Colour) · **Controls** (Autopilot to Waypoint, Toggle Engine, Lights, Toggle All Doors, Hazard Lights, Speedometer) |
| **Police** | Clear Wanted Level & Heat · Wanted Level +1 · Max Wanted Level · Never Wanted · Instant Escape · Heat · Wanted Difficulty · Random Cops · Frame Nearest Ped · Police Ignore · Ignored by Everyone · Suspect Stars · Lock Suspect Stars |
| **Teleport** | Teleport to Waypoint · Teleport to Objective · **Locations** (`Find Location` search + `Recent` + named places by region; `Tab` opens search, `PgUp`/`PgDn` jumps 10 places) · Nuke Waypoint · Forward 50m · Up 20m · 10 Named Saved Positions |
| **Weapons** | Give Weapons · **Loadouts** (built-in presets + Save What I Carry; clear-then-give) · Infinite Ammo · No Reload · Incendiary Ammo · Explosive Ammo · Weapons Anywhere |
| **Money** | Give Cash (Fill Wallet) · Wallet & Bank · No Wallet Limit · Fill the Bank · Empty the Bank |
| **World** | **ESP** (`Mode`, `ESP Range`, `ESP Box Style`, `Loot Style`, `ESP Colours`, `Box Proportions`, `ESP Labels`) · **Atmosphere** (Weather, Time of Day, Date, Time Flow, Season, Rain, Wind, Sea State, Lightning, Freeze Time, Slow Motion) · **Population & Chaos** (People & Traffic density, Aggressive Traffic, Kill Nearby NPCs, Clear Area, Reveal Map) · Props & Buildings (auto-harvested, searchable, with Recents) · Riot · Killable Story NPCs · **Story** (Skip Checkpoint, Auto-Skip Checkpoint on Fail, Skip Cutscenes) |
| **People** | Quick Pick · Spawn Person (`Count` 1 / 10 / 20) + Recents · Spawn Enemies · Copy Nearest Person · Delete Spawned People · 10 Saved People slots · **Bodyguards** (`Guards` 1 / 2 / 3 / 5, Spawn, Dismiss, Bare Outfits) · Nearby People · **NPC Inspector** (select nearby ped; freeze / flee / attack / play as / clone / delete / redress — Play As refuses mission & story cast) · **Scenarios** (shipped scenario anims on you or selected NPC; `PgUp`/`PgDn` jumps 10). Release builds ship embedded ped catalogs; a player-side `peds.cache.txt` beside the log overrides or extends them. |
| **Character** | Switch Jason / Lucia · Play as Nearest Person · Back to Yourself · **Switch Model** (`Vicki`, `Mandy`) · **Clothes** (`Remove All Clothes`, `Restore All Clothes`, `Cycle Outfit`, `Character Look` with model name and look N/total, **Clothes Catalog** with Gender `Any`/`Male`/`Female` filter + `PgUp`/`PgDn` 10-row jumps, `Remove Next Piece`, `Restore Last Piece`) · **Body** (Chest & Butt Physics, Muscle, Weight, Body Type, Apply Body Shape) · **Condition** (Sweat, Soak, Facial Mood, Infinite Breath, Clean Up) · Relationship Status · Jason & Lucia Criminal Profiles. *(Jason and Lucia already have body detail under clothes; playing as another character such as Mandy adds that detail when clothes come off and removes it when restored.)* |
| **Radio** | Station · Now Playing · Duration · Find Song · **Playback** (Next / Previous Song, Restart Track, Back / Forward 15s, Repeat) · **Stations** (Next / Previous Station, Skip Station 30s, Freeze Station, Nearest Car Radio) · **Library** (Saved Tracks, Capture Current Track) · Radio On / Off · Mission Score · Stop Score |
| **Settings** | Controller (on by default: `R1`/`RB` + D-pad Left opens the menu; Cross/A runs, Circle/B goes back, Triangle/Y searches, `R1`/`RB` + D-pad Down toggles First Person) · Engage Controller (hands an already-open menu straight to the gamepad) · Prompts (on by default) · Alt + Mouse (on by default: hold `Alt` in the open menu to hover and click) · Streamer Mode · Clean Recording Mode (hides trainer overlay from OBS display capture; `F11` still opens the menu) · Menu Position · **Theme** (7 palettes) · Language (17 built-in, auto-detected from game/Windows) · Hotkeys (`Menu Toggle`, `Prompt Action`, `First Person`, plus 37 optional quick-binds across 6 submenus) · **About** (Version, Author, License, Launcher, Build, Credits, interactive GitHub & Ko-fi links) · Reset Everything · Unload MKTrainerVI |

</details>

---

## Localizations

MKTrainerVI ships with **17 built-in languages** (including full right-to-left layout support for Arabic), auto-detected from the game's active language on startup (falling back to Windows display languages) and selectable live under **Settings > Language**. Missing or empty strings automatically fall back to English.

| | | | |
| :---: | :---: | :---: | :---: |
| 🇬🇧<br>**English**<br>`en` | 🇸🇦<br>**العربية**<br>`ar` | 🇩🇪<br>**Deutsch**<br>`de` | 🇪🇸<br>**Español**<br>`es` |
| 🇫🇷<br>**Français**<br>`fr` | 🇮🇩<br>**Bahasa Indonesia**<br>`id` | 🇮🇹<br>**Italiano**<br>`it` | 🇯🇵<br>**日本語**<br>`ja` |
| 🇰🇷<br>**한국어**<br>`ko` | 🇵🇱<br>**Polski**<br>`pl` | 🇧🇷<br>**Português**<br>`pt-BR` | 🇷🇺<br>**Русский**<br>`ru` |
| 🇸🇪<br>**Svenska**<br>`sv` | 🇹🇭<br>**ไทย**<br>`th` | 🇹🇷<br>**Türkçe**<br>`tr` | 🇨🇳<br>**简体中文**<br>`zh-CN` |
| 🇹🇼<br>**繁體中文**<br>`zh-TW` | 🌐<br>**Add yours**<br>[Contributing](#menu-translations) | | |

---

## Installation

Supports **Darner**, **Larp**, **VIctory** (including forks that keep VIctory's mods folder), and **Vodka**.

> [!WARNING]
> Always back up your saves before loading any mod, and close the game before copying files — a running game locks `mktrainervi.dll`.

The packaged release is a single file, `mktrainervi.dll`, with the core and shipped catalogs embedded inside. Two-DLL source builds are covered under [Development builds](#development-builds).

### Option A: Automated (`MKTrainer-Setup.cmd`)

1. Place `mktrainervi.dll`, `MKTrainer-Setup.cmd`, and `MKTrainer-Remove.cmd` in the same folder.
2. Double-click **`MKTrainer-Setup.cmd`**. It detects launchers already installed on your PC and stages/verifies `mktrainervi.dll` into each `mods\` folder it finds:
   - `%LOCALAPPDATA%\larp\mods\`
   - `%LOCALAPPDATA%\darner\mods\` (and enables Darner's mods flag for older builds; see below)
   - `%LOCALAPPDATA%\victory\mods\` and `revictory`-style forks
   - Vodka's configured launcher folder (from `launcher-config.json`)
3. Launch the game and press **`F11`**.

> [!NOTE]
> - A launcher that has never been started is skipped — the script never creates a launcher home folder, only `mods\` inside an existing one. For a portable copy elsewhere, pass its folder: `MKTrainer-Setup.cmd "E:\path\Larp"`.
> - **Darner builds:** Recent Darner (`v2026-12-11` and newer) loads `mods\` by default (`DARNER_NO_MODS=1` disables it). Older builds (`~v2026.12.08`) require `DARNER_MODS=1` in `darner-settings.txt`. Setup adds that line safely (harmless on newer builds) and saves a one-time backup at `darner-settings.txt.mktrainervi-backup`. Saves, caches, and logs are untouched.
> - **Uninstalling:** **`MKTrainer-Remove.cmd`** removes `mktrainervi.dll` from those same locations (accepting an optional portable path) while keeping `mods\mktrainervi\` (`settings.txt`, logs, caches) and `darner-settings.txt` intact.
> - Each target prints `[OK]` or `[!]`; the script exits non-zero if a copy fails (game open, read-only folder) or Darner's switch cannot be written. If automated setup fails, copy `mktrainervi.dll` manually using the table below.

### Option B: Manual Copy

One copy per launcher is enough. Larp loads a DLL from every folder it searches, so do not leave duplicate `mktrainervi.dll` copies in another of its folders.

| Launcher | Destination Path |
| :--- | :--- |
| **Darner** | `%DARNER_HOME%\mods\mktrainervi.dll` when `DARNER_HOME` is set; otherwise the folder chosen in Darner's F1 menu or `%LOCALAPPDATA%\darner\mods\mktrainervi.dll`. *(On older builds around `v2026.12.08`, add `DARNER_MODS=1` to `darner-settings.txt`.)* |
| **Larp** | `<Larp>\mods\mktrainervi.dll` (beside the launcher, or beside `bin\` when the exe lives in `bin\`). Portable Larp reads only its own `mods\`; `%LOCALAPPDATA%\larp\mods\mktrainervi.dll` is used when that home exists. |
| **VIctory & Forks** | `%LOCALAPPDATA%\victory\mods\mktrainervi.dll` (or `%LOCALAPPDATA%\revictory\mods\`, etc.) |
| **Vodka** | `<paths.larpExe folder from %APPDATA%\app.skuza.vodka\launcher-config.json>\mods\mktrainervi.dll` |

### Development Builds

<details>
<summary><b>Two-DLL layout &amp; hot-reload setup</b></summary>

`cargo build --release` outputs `target\release\mktrainervi.dll` (loader) and `target\release\mktrainervi_core.dll` (core). Place the loader in your launcher's `mods\` folder as above, then copy the core to:

```text
mods\mktrainervi\mktrainervi_core.dll
```

Once `mods\mktrainervi\` exists, the loader stores `mktrainervi.log`, `settings.txt`, and any player-side caches (`vehicles.cache.txt`, `songs.cache.txt`, `peds.cache.txt`, etc.) there instead of directly in `mods\`. Packaged builds already embed `resources/shipped/`; files beside the log override or extend embedded lists.

For rapid iteration, create a plain text file named `mktrainervi.dev` next to `mktrainervi.dll` containing the full unquoted path to `mktrainervi_core.dll`. The loader automatically reloads the core whenever that DLL changes on disk.

</details>

---

## Controls & Input

Keybinds are saved in `mods\mktrainervi\settings.txt` and restored on launch. Gameplay hotkeys trigger only while the menu is closed and the game window is focused. While the menu is open, navigation keys are consumed by the menu and blocked from passing through to the game.

### Gameplay Hotkeys

Rebind under **Settings > Hotkeys**: press **`Enter`** to capture any key or modifier combo (`Ctrl+Y`, `Shift+1`, `Alt+F1`, etc.), **`Left` / `Right`** to step through `F1`–`F12`, **`Esc`** to cancel capture, and **`Bksp`** to clear an optional bind (**Menu Toggle** and **Prompt Action** cannot be cleared).

> [!IMPORTANT]
> **Vodka, Larp, and Darner key defaults:** Those layers reserve **`F5`–`F10`** for their own hotkeys (on-foot mode, cursor lock, first person, auto-center, perf HUD, settings). On those hosts, MKTrainerVI automatically starts **First Person** on **`F3`** and **Prompt Action** on **`F4`** instead of `F5`/`F6`, migrating untouched old defaults over while always honoring your custom binds. **Menu Toggle** remains **`F11`**.

| Action | Default | Behavior |
| :--- | :--- | :--- |
| **Menu Toggle** | `F11` | Opens or closes the menu. If a contextual prompt is visible, opens directly on that action. |
| **Prompt Action** | `F6` *(or `F4` on Vodka/Larp/Darner)* | Executes the active closed-menu prompt (flipped car, locked car, tracker, wanted level). |
| **First Person** | `F5` *(or `F3` on Vodka/Larp/Darner)* | Toggles the first-person camera. **First Person in Vehicles** (`Player > Camera & HUD`) can engage it automatically in vehicles and restore third person on exit. |
| **Optional Quick-Binds (37)** | `Off` | Organized into 6 submenus: **Player & Movement** (`God Mode`, `Heal`, `Armor`, `Noclip`, `Fly (Jetpack)`, `Switch Jason / Lucia`), **Camera & World** (`Free Camera`, `Hide HUD`, `Ghost Observer`, `ESP`, `Slow Motion`, `Skip Checkpoint`), **Vehicles** (`Repair Car`, `Flip Upright`, `Boost Forward`, `Summon Personal Vehicle`, `Bring Nearest Vehicle`, `Warp Into Last Spawn`, `Autopilot`), **Teleport** (`Teleport to Waypoint`, `Teleport to Objective`, `Forward 50m`, `Nuke Waypoint`), **Police & Combat** (`Clear Wanted`, `Never Wanted`, `Instant Escape`, `Give Weapons`, `Infinite Ammo`, `No Reload`, `Kill Nearby NPCs`, `Clear Area`), and **Radio** (`Next Song`, `Previous Song`, `Next Station`, `Previous Station`, `Radio On / Off`, `Capture Current Track`). |

### Controller

**Settings > Controller** is **on** by default (turning it off hands the pad back to the game completely). While the controller drives the menu, navigation buttons (`D-pad`, `A`/`Cross`, `B`/`Circle`, `Y`/`Triangle`) are masked from the game via GameInput so D-pad Up never opens the in-game phone or leaks inputs into gameplay; use **Settings > Engage Controller** to hand an already-open menu straight to the gamepad. Face buttons are mapped by physical position across Xbox, PlayStation, and Nintendo layouts.

Any gamepad recognized by Windows (or Wine/Proton) works out of the box via three cooperating layers: **GameInput**, **XInput** (Xbox, Steam Input, virtual pads), and a **read-only Direct HID reader** with native raw-report parsers for **Sony DualSense / DualSense Edge** (`0x01` USB/BT & enhanced `0x31` BT), **DualShock 4** (`0x01` & `0x11` BT), and **Nintendo Switch Pro / 8BitDo Switch mode** (`0x30` / `0x21` / `0x31` / `0x3F`), plus generic HID descriptor decoding for licensed pads (Victrix Pro BFG, Brook, Nacon, Astro C40) and DirectInput pads. See [docs/controller-support.md](docs/controller-support.md) for the full input architecture, report protocols, and Linux/Proton details.

| Xbox | PlayStation | Action |
| :--- | :--- | :--- |
| **`RB + D-pad Left`** | **`R1 + D-pad Left`** | Open or close the menu (pad drives the menu while open) |
| **`D-pad Up / Down`** | **`D-pad Up / Down`** | Navigate rows (hold to scroll) |
| **`LB + D-pad Up / Down`** | **`L1 + D-pad Up / Down`** | Jump 10 rows |
| **`D-pad Right`** | **`D-pad Right`** | Open submenu, run row, or increment slider |
| **`A`** | **`Cross`** | Run row (starts hotkey capture on a hotkey row) |
| **`D-pad Left`** | **`D-pad Left`** | Go back, or decrement slider |
| **`B`** | **`Circle`** | Back (closes menu from the root page) |
| **`Y`** | **`Triangle`** | Open Search |
| **`RB + D-pad Down`** | **`R1 + D-pad Down`** | Toggle First Person (while menu is closed) |

### Menu Navigation & Alt + Mouse

Arrow keys and the Numpad share one layout (`Numpad 8 / 2 / 4 / 6 / 5` mirror `Up / Down / Left / Right / Enter`).

| Input | Action |
| :--- | :--- |
| **`Up` / `Down`** (`Num 8` / `Num 2`) | Previous / next row (wraps) |
| **`Left`** (`Num 4`) | Back one page · previous slider step · previous F-key on a hotkey row · cycle pickers backwards |
| **`Right`** (`Num 6`) | Open submenu or run row · next slider step · next F-key on a hotkey row · overwrite Saved Position / Saved Person · cycle pickers (Location Region, Clothes Category, NPC Inspector, Nearby People, Bodyguards) |
| **`Enter`** (`Num 5`) | Run row · start hotkey capture · teleport to Saved Position (saves if empty) · spawn Saved Person |
| **`Bksp`** | Back one page (never alters sliders or hotkeys) |
| **`PgUp` / `PgDn`** | Jump 10 rows |
| **`Home` / `End`** | Jump to first / last row |
| **`Tab`** | Search current catalog (Spawn Vehicle / People / Locations / Props / Buildings / Radio) or global search across all sections; rename an occupied Saved Position |
| **`Esc`** | Close search, cancel rename, or cancel hotkey capture |
| **`Alt + Mouse`** | Hold **`Alt`** in the open menu to hover rows and left-click to run or click **Back** (on by default in **Settings**). On Vodka, Larp, and Darner, MKTrainerVI temporarily asks the layer to free its `F6` cursor lock while `Alt` is held, then restores it on release. |

> [!TIP]
> **Search & Rename:** Search accepts up to 40 letters, digits, and spaces (`Bksp` deletes or exits when empty; `Up`/`Down`/`PgUp`/`PgDn`/`Home`/`End` navigate; `Enter` or `Right` runs; `Esc` exits). Saved Position renaming accepts up to 24 characters (`Enter` or `Right` saves; `Esc` cancels).

### Noclip, Jetpack & Free Camera

Movement follows camera look direction and pauses while the menu is open. Speed starts at **Normal** (`Slow`, `Normal`, `Fast`, `Very fast`) and is shared across Noclip, Jetpack, and Free Camera.

| Key | Action |
| :--- | :--- |
| **`W` / `S` / `A` / `D`** | Move forward / back / strafe |
| **`Space` / `Ctrl`** | Ascend / descend |
| **`Shift`** | 3× speed boost |
| **`PgUp` / `PgDn`** *(or **`RB` / `LB`**)* | Step flight speed up / down live |

*Jetpack is inactive in vehicles and while Noclip is enabled. Free Camera moves at roughly one-third of Noclip speed, aims with the mouse, and freezes your character until toggled off.*

<details>
<summary><b>Developer-build hotkeys (<code>mktrainervi.dev</code> active)</b></summary>

Available only when `mktrainervi.dev` is present and the F-key is not bound to a gameplay hotkey:

| Key | Action |
| :--- | :--- |
| **`F11`** / **`Ctrl+F11`** | Copy nearest prop / remove last copy |
| **`F12`** / **`Shift+F12`** | Next / previous prop in list |
| **`F5`** | Write a memory snapshot |

</details>

---

## Building From Source

Requires **Windows x64** and stable **[Rust](https://rustup.rs)** (Rust 2024 edition).

```powershell
cargo test --release
cargo build --release
```

Outputs `target\release\mktrainervi.dll` (loader) and `target\release\mktrainervi_core.dll` (core).

To build a single self-contained release DLL with the core and `resources/shipped/` catalogs embedded (vehicles, peds, locations, clothes, scenarios, radio songs — raw game assets are never packaged):

```powershell
python tools\package.py
```

This writes `dist\MKTrainerV<version>.zip` and its unpacked release folder. Pass `--data <lists_folder>` if you also maintain external prop/livery lists locally (do not commit external lists):

```powershell
python tools\package.py --data <lists_folder>
```

---

## Troubleshooting

<details open>
<summary><b>Common issues & quick fixes</b></summary>

- **Menu does not appear:** Inspect `mods\mktrainervi\mktrainervi.log` (or `mods\mktrainervi.log` if that folder does not exist) to verify whether the core attached and check for any startup warnings.
- **First Person stays stuck after turning it off (Vodka / Larp):** Turning First Person off restores your prior third-person camera automatically. If it remains in first person, check whether the launcher's own **`F7` / `F10`** first-person toggle is enabled — the trainer logs a note when the host layer appears to be holding the camera.
- **Controller opens/closes menu or triggers stray inputs:** Fixed via report latching and high-rate HID ring-buffer draining (especially noticeable on raw-HID pads such as a Victrix Pro BFG on Vodka). If anything still acts up, toggle **Settings > Controller** off and back on and check the `pad:` lines in `mktrainervi.log`.
- **In-game phone opens on DualSense / DS4 (Vodka):** Vodka maps DualSense/DS4 touchpad swipes to D-pad Up. Set `LARP_DS_TOUCHPAD=0` (or `map`) in Vodka's environment to disable touchpad swipes.
- **Alt + Mouse cursor pinned (Vodka / Larp / Darner):** Ensure **Settings > Alt + Mouse** is enabled. MKTrainerVI automatically requests the layer's `F6` cursor unlock while `Alt` is held (`NativeAim=1` supported; Vodka's `NativeAim=0` recenter mode requires toggling the layer's `F6` manually).
- **`MKTrainer-Setup.cmd` finds no launcher:** Launchers that have never been opened leave no folder to detect. Start your launcher once, close it, and rerun setup — or pass a portable directory explicitly: `MKTrainer-Setup.cmd "E:\path\Larp"`. Failed copies appear as `[!]` and exit non-zero.
- **Empty Spawn Vehicle / Props / Buildings lists:** Packaged single-DLL releases embed shipped catalogs by default, and **Props** / **Buildings** also automatically harvest streamed world models into `mods\mktrainervi\props.cache.txt` and `buildings.cache.txt` as you play. On a two-DLL build without `--features shipped`, place data lists inside `mods\mktrainervi\`. If a stale player-side `mods\mktrainervi\vehicles.cache.txt` overrides the embedded vehicle list, delete it to fall back to the shipped catalog.
- **Radio shows hashes or Find Song cannot start a track:** Packaged builds ship `radio_songs.txt` and `songs.cache.txt` for cold-start titles and playable paths, and the trainer learns live titles automatically as you listen (cached up to 512 entries in `settings.txt` as `radiolivetitleN`). Optional `radio_names.txt` (`<hash> <name>` per line) beside the log adds extra labels. Plain list entries that haven't appeared on a station's schedule yet become playable once heard (skipping counts), or can be captured directly from the radio.

</details>

---

## Contributing

### Menu Translations

Community translation tables in [`translations/`](translations) compile directly into the binary and appear under **Settings > Language**.

1. Copy [`translations/en.toml`](translations/en.toml) to `<language-code>.toml` (e.g., `nl.toml`, `uk.toml`, `vi.toml`).
2. Set `language` at the top to the native display name (e.g., `language = "日本語"`).
3. For scripts not covered by Segoe UI, set `font` to a standard Windows font (e.g., `"Yu Gothic UI"`, `"Malgun Gothic"`, `"Microsoft YaHei UI"`, `"Leelawadee UI"`). For right-to-left scripts (Arabic, Hebrew, Persian), add `rtl = true`.
4. Under `[strings]`, translate **only the right-hand values** — keep all left-hand keys unchanged.
5. Open a pull request. Partial translations are welcome; missing or empty strings fall back to English automatically.

**Translation guidelines:**
- Keep strings concise so rows fit cleanly inside the `420 px` command card without truncation.
- Preserve keybind names, units, and symbols (`F11`, `F6`, `F5`, `Tab`, `Enter`, `Bksp`, `Left / Right`, `WASD`, `m`, `km/h`, `$20,000`).
- Ensure valid TOML (escape inner quotes as `\"`). `cargo test --release` validates every `.toml` file automatically.
- Pull requests with new languages, corrections, or improvements to existing translations are always welcome.

### Environment Variables

| Variable | Purpose |
| :--- | :--- |
| `MK_DATA` | Local directory of external data lists for `python tools/package.py --data <dir>` (never commit external lists) |
| `MK_TRANSLATIONS` | Optional override directory for `en.toml` generation in `menu::tests::en_toml` |

All submissions are licensed under [GPL-3.0-or-later](LICENSE).

---

## Architecture & Credits

MKTrainerVI invokes game script natives and script-thread hooks rather than patching gameplay memory blindly. Inline hooks verify expected bytes before attaching and deactivate individually on mismatch, and runtime threads isolate panics so the host game keeps running.

```mermaid
flowchart LR
    L["mktrainervi.dll (Loader & Hot-Reload)"] --> C["mktrainervi_core.dll (Embedded Core)"]
    S["resources/shipped/ (Catalogs & 17 Locales)"] --> C
    I["Input Engine (GameInput · XInput · Direct HID · KB/Mouse)"] --> C
    C --> H["Verified Script-Thread Hooks & Native Invoker"]
    C --> UI["Glassmorphic Overlay (7 Themes · ESP · Prompts)"]
    H --> G["Game Process (Darner · Larp · VIctory · Vodka)"]
```

- **Credits & References:** Research and select features inspired by or adapted from **[WorldSmith](https://github.com/worldsmithh/WorldSmithTrainerVI)** (*worldsmith by worldsmithh*), **[Kerosene](https://github.com/ACDevkit/Kerosene)** by ACDevkit, **[gtadb.org](https://map.gtadb.org)** (GTA VI Landmarks Data, CC BY 4.0), and **[openrage](https://github.com/ragetools/openrage)** (merged native table).
- **Source:** <https://github.com/mikakod/MKTrainerVI>
- **License:** [GPL-3.0-or-later](LICENSE) · See [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full third-party notices and license texts.
- **Copyright (C) 2026 mikakod and contributors.**

## Community & Support

- Join the **MKTrainerVI** community on **[Fluxer](https://fluxer.gg/Qcu0Tp9d)** for updates, questions, and feedback.
- If you'd like to support future updates and more mods like this, you can buy me a coffee on **[Ko-fi](https://ko-fi.com/mikakod)**.

> [!NOTE]
> **Using or adapting this code?** MKTrainerVI is created by **mikakod** and contributors under **GPL-3.0-or-later**. Keep all author credits and notices — including **worldsmith by worldsmithh**, **Kerosene**, **openrage**, and **gtadb.org** — release your changes under the same license, and see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full terms.

<p align="center"><sub>Single-player use only. Not affiliated with the game's publisher or any launcher project.</sub></p>



<img width="444" height="525" alt="16-hotkeys" src="https://github.com/user-attachments/assets/dc89e65e-138c-47c1-a361-b197c696ae82" />
<img width="444" height="639" alt="15-settings" src="https://github.com/user-attachments/assets/d82a0382-f628-4297-b5ff-80c3341dd2b7" />
<img width="444" height="335" alt="14-search" src="https://github.com/user-attachments/assets/b15600f3-7ae0-4852-95c0-056ced0b3586" />
<img width="444" height="563" alt="13-radio-vice-neon" src="https://github.com/user-attachments/assets/9d4a421d-7f08-4e14-97d8-98d5c13e2cf8" />
<img width="444" height="373" alt="12-money-gilded-noir" src="https://github.com/user-attachments/assets/b1cc9a55-4afe-43f7-a794-8ba23297670c" />
<img width="444" height="449" alt="11-teleport" src="https://github.com/user-attachments/assets/88744ed2-dcff-4b84-b763-14672f79ec68" />
<img width="444" height="449" alt="10-esp-emerald-carbon" src="https://github.com/user-attachments/assets/e174eba4-cdee-4d2b-bf8f-5e9809cf4477" />
<img width="444" height="601" alt="09-atmosphere-abyssal-teal" src="https://github.com/user-attachments/assets/f7dfe609-58b6-421d-89f9-35e1779aa197" />
<img width="444" height="639" alt="08-police-crimson-steel" src="https://github.com/user-attachments/assets/c8b98821-8e1d-4a09-b670-f71f83c0450c" />
<img width="444" height="449" alt="07-weapons" src="https://github.com/user-attachments/assets/edf62920-36cc-4bdd-a3e7-72efcb82413b" />
<img width="444" height="411" alt="06-controls-arctic-slate" src="https://github.com/user-attachments/assets/ec932d5a-9001-4fd0-9e01-cb6dfb621d14" />
<img width="444" height="639" alt="05-vehicles" src="https://github.com/user-attachments/assets/28f511fd-6b30-4dd7-a390-7faa4b95d394" />
<img width="444" height="525" alt="04-character" src="https://github.com/user-attachments/assets/2f0a0a8d-2d39-4893-b7af-08280afab9bc" />
<img width="444" height="601" alt="03-people" src="https://github.com/user-attachments/assets/fe4da484-aba6-4c44-ad11-7cb0d82996c8" />
<img width="444" height="639" alt="02-player" src="https://github.com/user-attachments/assets/73f9806a-8375-4da6-bf01-c5d413eb9091" />
<img width="444" height="639" alt="01-main-menu" src="https://github.com/user-attachments/assets/6bb07d24-8dc3-4560-a6a2-7f2e2cd13914" />
<img width="444" height="487" alt="20-about" src="https://github.com/user-attachments/assets/1b1b94e2-d388-4d89-b211-9aee0689dbb6" />
<img width="444" height="487" alt="19-camera-hud" src="https://github.com/user-attachments/assets/765a572c-68fa-418d-ba54-aa0b3df5171a" />
<img width="444" height="639" alt="18-locations-search" src="https://github.com/user-attachments/assets/328ed910-f61a-41ec-a6be-60b25730e7bd" />
<img width="444" height="639" alt="17-vehicles-catalog" src="https://github.com/user-attachments/assets/d8e4b703-a492-4cb3-a093-2ca443dea876" />
