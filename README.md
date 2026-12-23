<div align="center">

<img src="resources/LogoBanner.png" alt="MKTrainerVI" width="280">

<h3>A sleek, single-DLL in-game trainer &amp; mod menu for Larp, VIctory, Vodka, and Darner.</h3>

<p>
  Modern glassmorphic UI · 7 live themes · 17 built-in languages · Full controller &amp; Alt + Mouse support · Built-in spawn &amp; radio catalogs · Custom hotkeys
</p>

<p>
  <img src="https://img.shields.io/badge/LAUNCHERS-LARP%20%C2%B7%20VICTORY%20%C2%B7%20VODKA%20%C2%B7%20DARNER-08796f?style=for-the-badge&labelColor=0e1117" alt="Larp, VIctory, Vodka, and Darner">
  <img src="https://img.shields.io/badge/MENU-F11-54e8d2?style=for-the-badge&labelColor=0e1117" alt="Menu Key F11">
  <img src="https://img.shields.io/badge/THEMES-7%20PALETTES-08796f?style=for-the-badge&labelColor=0e1117" alt="7 UI Themes">
  <img src="https://img.shields.io/badge/LANGUAGES-17%20BUILT--IN-08796f?style=for-the-badge&labelColor=0e1117" alt="17 Built-in Languages">
  <a href="LICENSE"><img src="https://img.shields.io/badge/LICENSE-GPL--3.0-425975?style=for-the-badge&labelColor=0e1117" alt="GPL-3.0-or-later"></a>
</p>

<p>
  <a href="https://github.com/mikakod/MKTrainerVI/releases">
    <img src="https://img.shields.io/github/downloads/mikakod/MKTrainerVI/total?style=for-the-badge&label=Downloads&labelColor=0e1117&color=2563b8" alt="Total downloads across all GitHub releases" height="32">
  </a>
  &nbsp;
  <a href="https://fluxer.gg/9HgAOUcb">
    <img src="https://img.shields.io/badge/FLUXER-JOIN%20COMMUNITY-4641d9?style=for-the-badge&labelColor=0e1117" alt="Join MKTrainerVI on Fluxer" height="32">
  </a>
</p>

<p>
  <a href="#highlights">Highlights</a> ·
  <a href="#ui-themes">Themes</a> ·
  <a href="#interface-gallery">Gallery</a> ·
  <a href="#feature-overview">Features</a> ·
  <a href="#localizations">Languages</a> ·
  <a href="#installation">Install</a> ·
  <a href="#custom-radio-setup">Custom Radio</a> ·
  <a href="#controls--input">Controls</a> ·
  <a href="#building-from-source">Build</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="#contributing">Contributing</a> ·
  <a href="#architecture--credits">Architecture</a>
</p>

</div>

---

## Highlights

| Capability | Details |
| :--- | :--- |
| **Favourites & Active Effects** | Pin up to 32 actions, pages or saved slots (bind Quick Menu for direct access), and use **Active Effects** on the main menu to inspect every active toggle or override, turn them off individually, or clear all cheats at once with **Turn Off All Cheats**. |
| **Scene Editor (Experimental)** | Place props and buildings with the camera, undo edits and save up to ten scenes. Reload them in place or at the crosshair. |
| **Vehicle Customization (Experimental)** | Browse illustrated previews, fit parts and liveries, and save your Paint Studio builds (including uniform colour and finish) in ten vehicle slots. Mixed paint, extras and some parts may still differ when reloaded. |
| **Glassmorphic Command UI & 7 Themes** | Two-zone floating command card (`420 px` width) with anti-aliased rounded borders, soft drop shadows, capsule switches, inline sliders, a theme-matched header emblem, live **Menu Scale** (`80%`–`140%`) and **Menu Opacity** (`60%`–`100%`), and **7 live color palettes** under **Settings > Appearance**. |
| **Cold-Start Shipped Catalogs** | Release DLLs intentionally embed catalogs from `resources/shipped/` — vehicles, peds, weapons and loadouts, named locations, scenario animations, clothes catalog, and a playable radio song cache — so **Spawn Vehicle**, **NPC Model**, **Weapon List**, **Known Locations**, and **Find Song** open ready without farming caches first. Player-side files in the settings folder override or extend embedded lists; runtime validation hides models rejected by the game. |
| **Tri-Stack Gamepad Engine** | Cooperating **GameInput**, **XInput**, and **read-only Direct HID** input layers with native raw-report parsers for Sony DualSense / DualSense Edge (`0x01` & enhanced `0x31` BT), DualShock 4 (`0x01` & `0x11` BT), and Nintendo Switch Pro / 8BitDo Switch mode (`0x30` / `0x21` / `0x31` / `0x3F`), plus generic HID descriptor decoding and Linux/Wine/Proton support — masks menu navigation buttons (`D-pad`, `A`/`B`/`X`/`Y`, `LB`/`RB`) via GameInput while the pad drives the menu, supports D-pad hold-to-repeat and an on-screen controller text picker, and never interferes with rumble, light bar, or adaptive triggers. |
| **Customizable Tactical ESP** | **`World > ESP`** supports target filters (`People`, `Vehicles`, `People & vehicles`, `Loot`, `Everything`), range (`50 m`–`400 m`), box styles (`Corners`, `Glow corners`, `Full box`, `Minimal`), loot styles (`Gold emission` through walls, `Category glow`, `Beacon`, `Minimal`), palettes (`Tactical`, `Soft pastel`, `High contrast`), proportions (`Tall`, `Slim`, `Natural`), and labels (`Full`, `Compact`, `Off`). |
| **Loadouts, Director & Wardrobe** | Clear-then-give weapon presets (no Give All) plus custom saved loadouts; **NPC Inspector** director tools on any selected ped (**Play As** safely refuses mission/story cast); scenario animations; `gtadb.org` named teleports by region; and **Character Look** / **NPCs > NPC Inspector > NPC Clothes Catalog** with gender filtering. |
| **Full Radio Control** | Root live telemetry (**Station**, **Now Playing**, **Duration**), **Custom Radio (Experimental)** (Local Folder & Spotify Desktop on WKTT with 3D positional audio), **Find Song** backed by embedded `songs.cache.txt` + `radio_songs.txt` and live schedule learning, **Playback** (skip, restart, ±15s seek, repeat), **Stations** (station step, skip 30s, freeze station, nearest car radio), and **Music Library** (Saved Tracks, Save Current Track). |
| **Contextual Prompts & Global Search** | Closed-menu prompts surface one-key actions when relevant (flipped car, locked car, active tracker, wanted level) — press **`F6`** (`F4` on Vodka/Larp/Darner) to act immediately or **`F11`** to jump straight to that row. Press **`Tab`** to search or rename with full Unicode keyboard input or the controller character strip. |
| **42 Flexible Hotkeys & Alt + Mouse** | Rebind **Menu Toggle**, **Prompt Action**, **First Person**, **Quick Menu**, and 38 optional quick-binds organized into 6 category submenus under **Settings > Hotkeys** using full modifier combos (`Ctrl+`, `Shift+`, `Alt+`) or `F1`–`F12` stepping. Hold **`Alt`** in the open menu to hover, click rows (including left/right slider stepping), scroll with the mouse wheel, and right-click to go back with automatic cursor-lock cooperation on Vodka, Larp, and Darner. |
| **Flight, Camera & Clean Unload** | `WASD` + `Space`/`Ctrl` noclip (`Shift` 3× boost, live speed stepping via `PgUp`/`PgDn` or `LB`/`RB`, **Return to Noclip Start**); **First Person in Vehicles** with automatic third-person restoration; **Clean Recording Mode** (excludes overlay from OBS display capture); and safe **Unload MKTrainerVI** that returns borrowed characters before restoring toggles and removing hooks. |

---

## UI Themes

Switch palettes live in-game under **Settings > Appearance > Theme** (saved automatically to `settings.txt` as `menu_theme`):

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

<p align="center">Explore all seven themes. Select any preview to open it at full size.</p>

<table align="center">
  <tr>
    <td align="center" width="50%">
      <a href="https://github.com/user-attachments/assets/45789be6-89a2-4e42-9cec-213fd0f3e5b9"><img src="https://github.com/user-attachments/assets/45789be6-89a2-4e42-9cec-213fd0f3e5b9" width="420" alt="Main menu beside a list of pinned favourites"></a><br>
      <b>Main Menu &amp; Favourites</b><br>
      <sub>Obsidian &amp; Mint</sub>
    </td>
    <td align="center" width="50%">
      <a href="https://github.com/user-attachments/assets/492d790d-9474-4f3a-aeba-56c2f9fb420a"><img src="https://github.com/user-attachments/assets/492d790d-9474-4f3a-aeba-56c2f9fb420a" width="420" alt="Vehicle search results with pink and mint car previews"></a><br>
      <b>Vehicle Search</b><br>
      <sub>Vice Neon + Obsidian &amp; Mint</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <a href="https://github.com/user-attachments/assets/3e99275b-31b9-4530-bd82-c7f74d2a3086"><img src="https://github.com/user-attachments/assets/3e99275b-31b9-4530-bd82-c7f74d2a3086" width="420" alt="Scene Editor with position and rotation controls for a selected parasol"></a><br>
      <b>Scene Editor</b><br>
      <sub>Gilded Noir</sub>
    </td>
    <td align="center" width="50%">
      <a href="https://github.com/user-attachments/assets/1293f919-9918-4718-aa54-9a86a2b50360"><img src="https://github.com/user-attachments/assets/1293f919-9918-4718-aa54-9a86a2b50360" width="420" alt="Storm and time settings beside the free camera controls"></a><br>
      <b>Weather &amp; Free Camera</b><br>
      <sub>Abyssal Teal</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <a href="https://github.com/user-attachments/assets/e4fb1d80-8f18-4a27-9ecc-6e1befd97cb8"><img src="https://github.com/user-attachments/assets/e4fb1d80-8f18-4a27-9ecc-6e1befd97cb8" width="420" alt="Player abilities and vehicle customization menus"></a><br>
      <b>Player &amp; Vehicles</b><br>
      <sub>Arctic Slate</sub>
    </td>
    <td align="center" width="50%">
      <a href="https://github.com/user-attachments/assets/918c4cd9-8b24-4301-be82-b9dd62007e87"><img src="https://github.com/user-attachments/assets/918c4cd9-8b24-4301-be82-b9dd62007e87" width="420" alt="Radio playback and custom radio settings with Spotify selected"></a><br>
      <b>Radio &amp; Spotify</b><br>
      <sub>Vice Neon</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <a href="https://github.com/user-attachments/assets/ba6294dd-54d2-4195-ada2-13ed722238d9"><img src="https://github.com/user-attachments/assets/ba6294dd-54d2-4195-ada2-13ed722238d9" width="420" alt="World menu and ESP display options"></a><br>
      <b>World &amp; ESP</b><br>
      <sub>Emerald Carbon</sub>
    </td>
    <td align="center" width="50%">
      <a href="https://github.com/user-attachments/assets/83977c66-00df-4224-be7c-3aa0070a440b"><img src="https://github.com/user-attachments/assets/83977c66-00df-4224-be7c-3aa0070a440b" width="420" alt="Police menu and global search results for wanted levels"></a><br>
      <b>Police &amp; Global Search</b><br>
      <sub>Crimson Steel</sub>
    </td>
  </tr>
</table>

---

## Feature Overview

<details>
<summary><b>Explore Favourites, Active Effects and all 11 menu sections</b></summary>

| Section | Included Controls & Submenus |
| :--- | :--- |
| **Favourites** | Pin up to 32 actions, pages and saved slots with **Q** or **X / Square**. Bind **Quick Menu** to open them directly. |
| **Active Effects** | Live list of every active toggle or override with one-click disable, plus **Turn Off All Cheats** (keeps themes, hotkeys, preferences and saved items). |
| **Player** | God Mode (you and your partner) · Heal (you and your partner) · Armor · Fast Health Regen · Infinite Stamina · Infinite Focus · Infinite Breath · Super Strength · No Ragdoll · **Protections** (Bulletproof, Fireproof, Explosion-Proof, No Knockdown, No Fall Damage) · **Movement** (Run Speed up to 5× on the ground, Noclip, `Fly Speed`, `Return to Noclip Start`, Fly / Jetpack [Experimental]) · **Camera & HUD** (First Person, First Person in Vehicles, Free Camera, Hide HUD, Ghost Mode, Ghost Observer, Remove Letterbox, Vignette) |
| **Character** | Switch Jason / Lucia · Play as Nearest NPC · Restore Original Character · **Character Models** (`Vicki`, `Mandy`) · **Wardrobe** (Saved Outfits, Character Look, Remove All Clothes, Restore All Clothes) · **Body** (Chest & Butt Physics, Muscle, Weight, Body Type, Apply Body Shape) · **Fitness & Stats** (Training, Physical Attributes, Snapshots, Compare Characters) · **Condition** (Sweat, Soak, Facial Mood, Clean Up) · **Identity & Profiles** (Relationship Status, Jason and Lucia criminal profiles). *(Jason and Lucia already have body detail under clothes; playing as another character such as Mandy adds that detail when clothes come off and removes it when restored.)* |
| **Vehicles** | Repair Vehicle · Flip Upright · Spawn Vehicle + Recents + Police + illustrated previews · Saved Vehicles · Bring Nearest Vehicle · Warp Into Last Spawn · Lock · No Key Needed · **Garage** (Summon Personal Vehicle, Call from Garage, Copy Owned Car to Free Garage, Remove Owned Car, Remove Tracker) · **Performance & Repair** (Max Out Upgrades, Refuel, Infinite Fuel, Invincible, Auto-Repair, Unlimited Nitrous) · **Speed Controls** (Set Forward Speed, Instant Brake, Boost Forward) · **Customization** (Parts & Liveries, Paint Studio, Auto-Clean, Max Dirt, Randomize Looks, Paint & Finish, Unique Look, Variants & Upgrades, Dirt Colour) · **Vehicle Controls** (Autopilot to Waypoint, Toggle Engine, Lights, Toggle All Doors, Hazard Lights, Speedometer) · **Spawned Vehicles** (delete last or all) |
| **Teleport** | Teleport to Waypoint · Teleport to Objective · **Known Locations** (`Find Location` search + `Recent` + named places by region; `Tab` opens search, `PgUp`/`PgDn` jumps 10 places) · 10 Saved Positions · Teleport History · Undo Last Teleport · Teleport Forward · Forward Distance · Teleport Up 20m · Nuke Waypoint |
| **Weapons** | **Weapon List** (searchable; Enter keeps other weapons, Right twice replaces one if full; 130 experimental unique variants) · Give Weapons · **Loadouts** (built-in presets + Save What I Carry, base weapons you carry only) · Infinite Ammo · No Reload · Incendiary Ammo · Explosive Ammo · Weapons Anywhere |
| **Police** | Clear Wanted Level & Heat · Wanted Level +1 · Max Wanted Level · Never Wanted · Instant Escape · Heat · **Police Behaviour** (Wanted Difficulty, Random Cops, Police Ignore, Ignored by Everyone) · **Suspect Settings** (Suspect Stars, Lock Suspect Stars, Frame Nearest NPC) |
| **Money** | Wallet & Bank · Fill Wallet · No Wallet Limit · Add to Bank / Add Exact Amount to Bank (Experimental) · Fill Bank · Empty Bank |
| **World** | **ESP** (`Mode`, `ESP Range`, `ESP Box Style`, `Loot Style`, `ESP Colours`, `Box Proportions`, `ESP Labels`) · **Weather & Time** (Weather, Time of Day, Date, Time Flow, Rain, Sea State, Lightning, Freeze Time, Slow Motion) · **Population** (People & Traffic density, Aggressive Traffic) · **Chaos** (Riot, Killable Story NPCs, Kill Nearby NPCs, Ignite Nearby NPCs, Ignition Range, Clear Area) · **Scene Editor (Experimental)** (camera placement, transforms, undo/redo and saved scenes) · Props & Buildings (auto-harvested, searchable, with Recents) · **Story & Missions** (Skip Checkpoint, Complete Mission (Experimental, save first, confirm twice), Auto-Skip Checkpoint on Fail, Skip Cutscenes) · Reveal Map (permanent, confirm twice) |
| **NPCs** | Quick Pick · NPC Model · Spawn NPC (`Spawn Count` 1 / 10 / 20) + Recents · Spawn Enemies · 10 Saved NPC slots · Copy Nearest NPC · **Nearby Outfits** (cycle outfits or remove and restore items) · **Crowd Outfits** (change clothing for nearby adult NPCs in a chosen range; remove all, remove next piece or restore) · **Bodyguards** (Bodyguard Count 1 / 2 / 3 / 5, Spawn, Dismiss, Bare Outfits) · Nearby NPCs · **NPC Inspector** (select a nearby NPC; freeze / flee / attack / play as / clone / delete / redress — Play As refuses mission & story cast) · **NPC Clothes Catalog** inside NPC Inspector (Gender Filter, Category, Clothing Item) · **Scenarios** (shipped scenario anims on you or selected NPC; `PgUp`/`PgDn` jumps 10) · Delete Spawned NPCs. Release builds ship embedded ped catalogs; a player-side `peds.cache.txt` in the settings folder overrides or extends them. |
| **Radio** | Station · Now Playing · Duration · **Custom Radio (Experimental)** (Local Folder, Spotify Desktop, Status, Open Music Folder, Choose Music Folder, 3D Exterior Audio, Jam Style) · Radio with Engine Off · Find Song · **Playback** (Next / Previous Song, Restart Track, Back / Forward 15s, Repeat) · **Stations** (Next / Previous Station, Skip Station 30s, Freeze Station, Nearest Car Radio) · **Music Library** (Saved Tracks, Save Current Track) · Radio On / Off |
| **Settings** | Language (17 built-in, auto-detected) · **Appearance** (Theme, Menu Position, Menu Scale, Menu Opacity, Button Icons) · **Input & Controls** (Controller, Use Controller Now, Alt + Mouse, Gameplay Prompts, First-Time Help) · **Hotkeys** (42 bindings in total) · **Recording & Privacy** (Streamer Mode, Clean Recording Mode) · **About** (Version, Author, License, Launcher, Build, Credits, interactive GitHub link) · Turn Off All Cheats · Reset Everything · Unload MKTrainerVI *(plus an **Update** row when a newer GitHub release is detected on launch)* |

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

Supports **Larp**, **Darner**, **VIctory** (including forks that keep VIctory's mods folder), and **Vodka**.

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

Once `mods\mktrainervi\` exists, the loader stores `settings.txt`, and any player-side caches (`vehicles.cache.txt`, `songs.cache.txt`, `peds.cache.txt`, etc.) there instead of directly in `mods\`. Packaged builds already embed `resources/shipped/`; files in the settings folder override or extend embedded lists.


</details>

---

## Custom Radio Setup

Custom Radio (Experimental) plays Spotify or your own music on **WKTT**. Press **F11** and open **Radio > Custom Radio** to choose a source.

### Spotify Desktop

Route Spotify to a separate output so you only hear the in-game audio through your usual speakers or headphones.

1. Open the **Spotify desktop app** and play a song on this PC so Spotify appears in the Windows volume mixer.
2. In Windows 11, open **Settings > System > Sound > Volume mixer**. Under **Apps**, expand **Spotify** and change its **Output device** to an unused monitor audio output or a virtual audio cable. You can also use **EarTrumpet**. Leave your usual speakers or headphones as the Windows default.
3. If you hear music from the monitor, mute the monitor or set its volume to **0%**. Keep Spotify unmuted and set its **in-app volume to roughly 80-100%**.
4. In **Radio > Custom Radio**, set **Source** to **Spotify** and tune the in-game radio to **WKTT**.

To listen normally outside the game, switch Spotify's **Output device** back to **Default**.

### Local music files

1. Open **Radio > Custom Radio**, set **Source** to **Local Folder**, and use **Open Music Folder** to open `mods\mktrainervi\music\` in File Explorer (created automatically if needed). Drop in your **MP3, FLAC, WAV, M4A, AAC or WMA** files.
2. To point at an existing music library instead, select **Choose Music Folder** to pick a folder from the Windows dialog — it saves automatically and rescans immediately. Turn on **Subfolders** if your tracks are in artist or album folders.
3. Check the **Status** row to confirm how many tracks are loaded (or whether Spotify Desktop is detected in Spotify mode), then tune the in-game radio to **WKTT**. Use **Rescan Folder** after adding or removing files while the game is running.

You can also set `custom_radio_folder=D:\My Music` manually in `mods\mktrainervi\settings.txt`.

---

## Controls & Input

### Vehicle previews and customization (Experimental)

Highlight a vehicle in **Spawn Vehicle** to see a 2D illustration where available. It shows the base shape. Paint, liveries and optional parts are not reflected in the preview.

**Spawn Vehicle > Police** lists police, sheriff and coast-guard versions of civilian models. Search `police` or `cop`. A version with more than one look opens a look list; the spawned car gets the lightbar, sirens and livery for that look.

In **Vehicles > Customization**, open **Parts & Liveries** or **Paint Studio** while seated in a vehicle — the current vehicle loads automatically and refreshes if you switch cars (use **Load Current Vehicle** to reload manually). Use Left / Right to browse and Enter (or the Apply / Fit row) to apply. Available choices depend on the vehicle. Paint Studio starts on the fitted paint colour, keeps unknown colours selectable and reports how many colours and finishes are available. Some slots and parts still have generic or incomplete names.

### Radio and parked cars

**Radio > Radio with Engine Off** is on by default. Switch it off to stop playback with the engine, or turn the radio off manually. This applies to regular stations and **Custom Radio**. Experimental WKTT playback also extends to supported world stereos and boomboxes.

### Chaos

**World > Chaos > Ignite Nearby NPCs** uses the saved **Ignition Range** (5, 10, 25, 50 or 100 m, default 50 m). The optional hotkey uses the same range. Fire can spread beyond it.

### Fitness & Stats (Experimental)

**Keep a separate save before editing.** Changes to training and body shape can carry into autosaves. A session snapshot covers only fitness values. It cannot replace a save backup.

Open **Character > Fitness & Stats** in free roam. The numbers beside each name show Strength, Cardio and Focus in that order. **Compare Characters** shows levels, points, workout counts, controls and physical attributes for Jason on the left and Lucia on the right. **Consistency Check** lists the records used for each lead. Wait for pending updates to settle before editing. Wait for the game to load the character's record before editing.

1. Select a character. Use Left / Right to preview a level, points or completed workouts. **Add One Workout** previews a session credit and advances one regular level on the third credit. These controls edit progress directly. They do not run the game's workout activity.
2. **Training Preset** replaces the preview. **Max Regular Training** takes all three skills to level four and preserves Lucia's special fifth Strength tier. Changing a level resets progress in that skill. Each regular Strength or Cardio step adjusts maximum health or stamina by ten. Focus edits cover level and points only.
3. **Physical Attributes** shows current ranks, capacities and appearance. **Use Training Values** estimates capacities from the starting values in this session. Body shape and Strength share the same muscle grade. **Character > Body** also uses these rules. Changing weight alone leaves training progress intact.
4. Open **Review Changes**, check the values and select **Apply Changes** twice. In Body, select **Apply Body Shape** twice. Appearance can take until the next sleep to update. Check the phone, both characters and a separate save after reloading with the trainer disabled. If an edit is reported as partial, avoid saving and reload a known good save.

**Prevent Decay** allows gains, **Lock Level** allows progress within a tier, and **Freeze Progress** holds the exact values. Confirm the chosen control twice. **Natural** releases one skill and **Resume Natural Training** releases all three for that character. Manual edits release controls on changed skills.

**Level Presets** keeps five slots per character in trainer settings. Choose a slot, confirm **Save Levels** twice and press Tab on the slot to name it. Only Strength, Cardio and Focus levels from your preview are stored. **Preview Levels** calculates changes from your current character. Loading the trainer never applies a preset.

To measure a workout, select the active character in Natural mode. Open **Strength** or **Cardio**, choose **Effort Multiplier** and confirm **Track New Points** twice. Only one skill is tracked at a time.

- **1×** observes a workout without adding points. **Last Workout** shows real time since an observed credit or promotion. The game controls recovery and cooldowns.
- **2×, 5× and 10×** let you preview a bonus on new points. Train, then choose **Review Bonus** before completing the workout. Verify you earned the points yourself. The trainer cannot identify other sources. The total stops one point below the next workout threshold. Applying the bonus ends tracking.
- Select **Track New Points** again to stop. A counter reset, level change, manual edit or conflicting progress ends the measurement. No bonus applies automatically.

**Snapshots & Restore** has three temporary slots per character. Select a slot, confirm **Capture Live Values** twice and press Tab on the slot to name it. Preview all values, one skill or just weight. **Edit History** shows the last five verified manual edits. Select an edit and scope, then choose **Preview Undo**. Changed progress can make an undo unavailable. Switching characters, loading, entering restricted game states, Reset Everything or unloading can clear snapshots and controls. Reset Everything leaves applied fitness changes in place.

### Criminal Profile (Experimental)

Open **Character > Identity & Profiles** and choose **Jason's Profile** or **Lucia's Profile**. The first two rows show the current rating and the score underneath it. Irredeemable can override any score.

- Use Left / Right on **Target profile** or **Target score** to preview a change. Higher scores move toward Professional. Select **Apply once** twice to set the score, clear any overriding condition and end a tier hold.
- **Clear Irredeemable** removes the lock and keeps the exact score. A low score can still leave you at Psycho.
- **Block Irredeemable** clears future locks while allowing the score to change. **Hold current tier** keeps your current rating. Choose **Natural** to stop either control and keep the current values. Controls can stop during a transition or player change. Previous saved profile overrides are ignored.

Back up your save first. The editor checks the live result. Save manually in a separate slot and reload with the trainer disabled to check persistence. Recovery of Focus bonuses is unverified.

### Add to Bank (Experimental)

Choose a preset under **Money > Add to Bank** with Left / Right or type a value under **Add Exact Amount to Bank**. Deposits can fail or disappear after reloading. Check the in-game balance before retrying, even if a notification shows the requested amount.

### Scene Editor (Experimental)

Some props and buildings still have incomplete names. **Freeze Object** holds the selected object in place.

Open **World > Scene Editor**. Use **Add Prop** or **Add Building** and press Tab to search the existing catalogs. New objects start frozen at the mint camera target. The gold marker identifies the selected object. Adjust **Placement Distance** to reach farther. The ordinary Props and Buildings menus still spawn independently.

- **Select at Crosshair** picks the nearest intersecting editor object. Use **Selected Object** to cycle through overlapping pieces or select one behind you.
- **Object Transform > Carry with Camera** closes the menu and moves a frozen object with your aim. Reopen the menu to place it, or press Esc to cancel. For an aerial view, turn on Free Camera first and reopen the editor. Turn Free Camera off when finished.
- **Object Transform** supports world or local movement, three rotation axes, camera alignment and ground snapping. Left and Right adjust values. Move Step ranges from 1 cm to 5 m and Rotation Step from 1 to 90 degrees. Duplicate places a copy beside the selection with a gap of one Move Step.
- **Undo Edit** and **Redo Edit** cover the last 32 edits. A carry or scene import counts as one edit. **Clear Scene** affects editor objects only.
- **Scene Library** has ten slots. Select one with Left or Right, save, then press Tab on Scene Slot to rename it. Load at Original Location adds the saved objects at their recorded coordinates. Load at Crosshair moves the group so its first object lands at the target. Each working scene holds up to 64 objects. Use Cancel Operation to interrupt a load.
- Saved files are named <code>scene-01.mkscene</code> through <code>scene-10.mkscene</code> beside <code>settings.txt</code>. To share a scene, copy its file to a free numbered slot with the trainer closed. The receiving player needs the same models available in their catalogs. Save before unloading the trainer.

### NPC clothing

Use **NPCs > NPC Inspector > NPC Clothes Catalog** to dress the selected NPC. With no selection, it tries a nearby NPC. Press PgUp or PgDn to jump ten items.

**NPCs > Nearby Outfits** uses a separate target. It tries the last spawned NPC within 10 m, then the closest NPC within 3 m. For your own saved outfits, go to **Character > Wardrobe**.

**NPCs > Crowd Outfits** changes clothing on nearby adult NPCs inside the chosen **Clothing Range** (5–100 m, default 20 m). **Remove All Clothes** strips each one, **Remove Next Piece** removes one more item at a time, and **Restore All Clothes** puts removed items back even if the NPC is now outside the range, as long as they are still loaded. The player and mission or story characters are excluded.

### Favourites and saved slots

Saved Vehicles and Saved Outfits are experimental. Check the result before overwriting a slot.

- **Favourites** holds up to 32 actions, pages and saved slots. Press Q or controller X / Square to pin or unpin. In Favourites, use PgUp / PgDn to move an entry. Bind **Quick Menu** under Settings > Hotkeys to open it directly.
- **Turn Off All Cheats** and **Reveal Map** require two separate presses on the same row. Moving away or closing the menu cancels the prompt. Revealing the map is permanent.
- **Vehicles > Garage > Call Vehicle from Garage** delivers a temporary copy. Your active car and the stored record stay in place. Automatic parking is disabled. Keep a separate save before using **Remove Owned Car**. Removal is permanent and can stop partway through.
- **Vehicles > Saved Vehicles** stores ten builds independently of the garage. Sit in the vehicle to save it. Saved builds also record uniform Paint Studio colour and finish. Spawning a copy reports how many recorded parts matched (and whether saved paint matched). Mixed/two-tone paint, extras and other details outside the parts list may still differ.
- **Character > Wardrobe > Saved Outfits** stores ten clothing sets. Apply them to the same player model. Restore Original Outfit returns to the clothing captured before the first application. Changing models and applying another set replaces that backup.
- In either collection, press Enter to save an empty slot or use an occupied one. Tab renames it. Press Right twice to overwrite or Delete twice to remove it within three seconds.
- **Teleport > Undo Last Teleport** returns to the previous departure point with your current vehicle if seated. **Teleport History** keeps ten departures for this session. Choosing an older point consumes that entry and all newer ones.

Keybinds are saved in `mods\mktrainervi\settings.txt` and restored on launch. Gameplay hotkeys trigger only while the menu is closed and the game window is focused. While the menu is open, navigation keys are consumed by the menu and blocked from passing through to the game.

**Teleport > Forward Distance** saves your choice from 1 to 100 m (default 50 m). Teleport Forward and its existing shortcut use the same distance.

### Gameplay Hotkeys

**Settings > Hotkeys > Pause Gameplay Hotkeys** suspends First Person, Prompt Action and all 38 quick-binds until you switch it off or restart the trainer. Menu Toggle and Favourites still work. Active effects stay on.

Rebind under **Settings > Hotkeys**: press **`Enter`** to capture any key or modifier combo (`Ctrl+Y`, `Shift+1`, `Alt+F1`, etc.), **`Left` / `Right`** to step through `F1`–`F12`, **`Esc`** to cancel capture, and **`Bksp`** to clear an optional bind (**Menu Toggle** and **Prompt Action** cannot be cleared).

> [!IMPORTANT]
> **Vodka, Larp, and Darner key defaults:** Those layers reserve **`F5`–`F10`** for their own hotkeys (on-foot mode, cursor lock, first person, auto-center, perf HUD, settings). On those hosts, MKTrainerVI automatically starts **First Person** on **`F3`** and **Prompt Action** on **`F4`** instead of `F5`/`F6`, migrating untouched old defaults over while always honoring your custom binds. **Menu Toggle** remains **`F11`**.

| Action | Default | Behavior |
| :--- | :--- | :--- |
| **Menu Toggle** | `F11` | Opens or closes the menu. If a contextual prompt is visible, opens directly on that action. |
| **Prompt Action** | `F6` *(or `F4` on Vodka/Larp/Darner)* | Executes the active closed-menu prompt (flipped car, locked car, tracker, wanted level). |
| **First Person** | `F5` *(or `F3` on Vodka/Larp/Darner)* | Toggles the first-person camera. **First Person in Vehicles** (`Player > Camera & HUD`) can engage it automatically in vehicles and restore third person on exit. |
| **Optional Quick-Binds (38)** | `Off` | Organized into 6 submenus: **Player & Movement** (`God Mode`, `Heal`, `Armor`, `Noclip`, `Fly (Jetpack)`, `Switch Jason / Lucia`), **Camera & World** (`Free Camera`, `Hide HUD`, `Ghost Observer`, `ESP`, `Slow Motion`, `Skip Checkpoint`), **Vehicles** (`Repair Vehicle`, `Flip Upright`, `Boost Forward`, `Summon Personal Vehicle`, `Bring Nearest Vehicle`, `Warp Into Last Spawn`, `Autopilot`), **Teleport** (`Teleport to Waypoint`, `Teleport to Objective`, `Teleport Forward`, `Nuke Waypoint`), **Police & Combat** (`Clear Wanted`, `Never Wanted`, `Instant Escape`, `Give Weapons`, `Infinite Ammo`, `No Reload`, `Kill Nearby NPCs`, `Ignite Nearby NPCs`, `Clear Area`), and **Radio** (`Next Song`, `Previous Song`, `Next Station`, `Previous Station`, `Radio On / Off`, `Save Current Track`). |

### Controller

**Settings > Input & Controls > Controller** is **on** by default (turning it off hands the pad back to the game completely). While the controller drives the menu, navigation buttons (`D-pad`, `A`/`Cross`, `B`/`Circle`, `X`/`Square`, `Y`/`Triangle`, `LB`/`L1`, `RB`/`R1`) are masked from the game via GameInput so D-pad Up never opens the in-game phone and `LB`/`RB` page jumps never leak into gameplay; use **Settings > Input & Controls > Use Controller Now** to hand an already-open menu straight to the gamepad. Hold a D-pad direction to scroll smoothly through long lists, sliders, or the controller text picker, and tap `LB`/`L1` or `RB`/`R1` to jump 10 rows (or reorder Favourites). Face buttons are mapped by physical position across Xbox, PlayStation, and Nintendo layouts.

On Windows and Wine/Proton, the trainer combines input from **GameInput**, **XInput** (Xbox, Steam Input, virtual pads), and a **read-only Direct HID reader** with native raw-report parsers for **Sony DualSense / DualSense Edge** (`0x01` USB/BT & enhanced `0x31` BT), **DualShock 4** (`0x01` & `0x11` BT), and **Nintendo Switch Pro / 8BitDo Switch mode** (`0x30` / `0x21` / `0x31` / `0x3F`), plus generic HID descriptor decoding for licensed pads (Victrix Pro BFG Reloaded in PS4 or PS5 mode, Brook, Nacon, Astro C40) and DirectInput pads. See [docs/controller-support.md](docs/controller-support.md) for the full input architecture, report protocols, and Linux/Proton details.

**Settings > Appearance > Button Icons** defaults to **Auto** and follows the active pad. The footer shows available actions using Xbox letters, PlayStation symbols or Nintendo letters. Choose **PC** for keyboard hints, **PlayStation** for symbols or **Xbox** for letters. Your choice is saved and changes only the labels shown while a controller drives the menu. If a remapper presents your PlayStation pad as an Xbox controller, choose **PlayStation**.

| Xbox | PlayStation | Action |
| :--- | :--- | :--- |
| **`RB + D-pad Left`** | **`R1 + D-pad Left`** | Open or close the menu (pad drives the menu while open) |
| **`D-pad Up / Down`** | **`D-pad Up / Down`** | Move rows (hold to scroll) |
| **`D-pad Right`** | **`D-pad Right`** | Open submenu, run row, or increment slider |
| **`A`** | **`Cross`** | Run row (starts hotkey capture on a hotkey row) |
| **`D-pad Left`** | **`D-pad Left`** | Go back, or decrement slider |
| **`B`** | **`Circle`** | Back or cancel (closes menu from the root page; closes First-Time Help) |
| **`X`** | **`Square`** | Pin or unpin a favourite (Add in text picker) |
| **`Y`** | **`Triangle`** | Open Search or rename a supported saved slot (Delete in text picker) |
| **`LB` / `RB`** | **`L1` / `R1`** | Jump 10 rows or reorder Favourites |
| **`RB + D-pad Down`** | **`R1 + D-pad Down`** | Toggle First Person (while menu is closed) |

On Nintendo pads, use **B** to select, **A** to go back, **Y** to pin and **X** to search or rename. Hold a clean cardinal D-pad direction to repeat on lists, sliders, and the text picker; press **A / Cross** or **B / Circle** to close First-Time Help.

In **Weapon List** search, press **D-pad Up or Down** to focus the results. Press **Left** to edit the search again. If the weapon wheel is full, press **Right** twice on the same result to allow replacement.

### Menu Navigation & Alt + Mouse

Arrow keys and the Numpad share one layout (`Numpad 8 / 2 / 4 / 6 / 5` mirror `Up / Down / Left / Right / Enter`).

| Input | Action |
| :--- | :--- |
| **`Up` / `Down`** (`Num 8` / `Num 2`) | Previous / next row (wraps) |
| **`Left`** (`Num 4`) | Back one page · previous slider step · previous F-key on a hotkey row · cycle pickers backwards |
| **`Right`** (`Num 6`) | Open submenu or run row · next slider step · next F-key on a hotkey row · overwrite Saved Position / Saved NPC · cycle pickers (Location Region, Category, NPC Inspector, Nearby NPCs, Bodyguards) |
| **`Enter`** (`Num 5`) | Run row · start hotkey capture · teleport to Saved Position (saves if empty) · spawn Saved NPC |
| **`Bksp`** | Back one page (never alters sliders or hotkeys) |
| **`PgUp` / `PgDn`** | Reorder Favourites or jump 10 rows in other lists |
| **`Home` / `End`** | Jump to first / last row |
| **`Tab`** | Search current catalog (Spawn Vehicle / NPC Model / Known Locations / Props / Buildings / Radio) or global search across all sections; rename an occupied position, vehicle, outfit or scene slot |
| **`Esc`** | Close search, cancel rename, or cancel hotkey capture |
| **`Alt + Mouse`** | Hold **`Alt`** in the open menu to hover rows, scroll lists with the mouse wheel, left-click to run (or click the left/right half of a slider bar to step backward/forward), and right-click anywhere on the card (or click **Back**) to go back (on by default in **Settings**). On Vodka, Larp, and Darner, MKTrainerVI temporarily asks the layer to free its `F6` cursor lock while `Alt` is held, then restores it on release. |

> [!TIP]
> **Search & Rename:** Search accepts up to 40 Unicode characters, digits, spaces, and basic punctuation (`-`, `'`, `.`, `_`) via your active keyboard layout or the controller character strip (`Bksp` deletes or exits when empty; `Up`/`Down`/`PgUp`/`PgDn`/`Home`/`End` navigate; `Enter` or `Right` runs; `Esc` exits). Saved slot renaming accepts up to 24 characters (`Enter` or `Right` saves; `Esc` cancels).

### Noclip, Jetpack & Free Camera

Movement follows camera look direction and pauses while the menu is open. Speed starts at **Normal** (`Slow`, `Normal`, `Fast`, `Very fast`) and is shared across Noclip, Jetpack, and Free Camera.

| Key | Action |
| :--- | :--- |
| **`W` / `S` / `A` / `D`** | Move forward / back / strafe |
| **`Space` / `Ctrl`** | Ascend / descend |
| **`Shift`** | 3× speed boost |
| **`PgUp` / `PgDn`** *(or **`RB` / `LB`**)* | Step flight speed up / down live |

*Jetpack is experimental and movement can be choppy. It is inactive in vehicles and while Noclip is enabled. Free Camera moves at roughly one-third of Noclip speed, aims with the mouse, and freezes your character until toggled off.*


---

## Building From Source

Requires **Windows x64** and stable **[Rust](https://rustup.rs)** (Rust 2024 edition).

```powershell
cargo test --release
cargo build --release
```

Outputs `target\release\mktrainervi.dll` (loader) and `target\release\mktrainervi_core.dll` (core).

To build a single self-contained release DLL with the core and `resources/shipped/` catalogs embedded (vehicles, peds, weapons, locations, clothes, scenarios, radio songs — raw game assets are never packaged):

```powershell
python tools\package.py
```

This writes `dist\MKTrainerV<version>.zip` and its unpacked release folder. Pass `--data <lists_folder>` if you also maintain external prop/livery lists locally (do not commit external lists):

```powershell
python tools\package.py --data <lists_folder>
```

---

<a id="troubleshooting"></a>

## FAQ

### Camera

**Hide HUD** lasts for the current session. Restarting the trainer restores the HUD.

**Why am I back in first person after closing the phone, even on foot?**

Opening the phone with `D-pad Up` can temporarily show your character in third person. When you put the phone away, the previous view may return. Some compatibility layers, including Vodka, have their own first-person setting. If both are active, switching off First Person in MKTrainerVI alone may leave you in first person.

1. With the phone closed, open **Player > Camera & HUD** and turn off **First Person** and **First Person in Vehicles**.
2. Check your compatibility layer's camera settings and turn off its first-person mode too. Check the layer's key bindings before pressing `F7` or `F10`, since the shortcut varies.
3. Open and close the phone again on foot. If the view stays in third person, enable first person in just one place and repeat the test.

If it still happens with both off, include your launcher, camera settings and the steps that trigger it when [reporting the issue](#community).

**Why do I stay in first person after getting out of a car?**

**First Person in Vehicles** switches back on exit only when it turned first person on for you. If you were already in first person on foot, it keeps that view. For first person only while driving, leave **First Person** off and **First Person in Vehicles** on before getting in.

### Installation and updates

**Why can't setup find my launcher?**

Start the launcher once, close it and run `MKTrainer-Setup.cmd` again. For a portable installation, pass its folder directly, for example `MKTrainer-Setup.cmd "E:\path\Larp"`. Look for `[OK]` beside the launcher you use. A `[!]` means setup couldn't finish that step.

**Why doesn't F11 open the menu?**

If you changed **Menu Toggle**, use your assigned key or try `RB/R1 + D-pad Left` with controller support enabled. If neither works, check the [installation paths for your launcher](#option-b-manual-copy). On Larp, keep only one copy of `mktrainervi.dll` across the folders it searches.

- **Menu does not appear:** Verify the DLL is in the active mods folder and restart the game.

**Will uninstalling erase my settings?**

`MKTrainer-Remove.cmd` removes the trainer DLL and keeps the `mods\mktrainervi\` folder, including `settings.txt` and caches. It also leaves `darner-settings.txt` intact.

### Controls

**Why do the menu and Favourites work but my gameplay shortcuts don't?**

Check **Settings > Hotkeys > Pause Gameplay Hotkeys**. It pauses First Person, Prompt Action and quick-binds until you turn it off or restart the trainer. On Vodka, Larp and Darner, the default keys for First Person and Prompt Action are `F3` and `F4`. Check [Gameplay Hotkeys](#gameplay-hotkeys) for other defaults.

**Why does the phone open when I swipe the touchpad?**

Vodka can map DualSense and DualShock 4 touchpad swipes to `D-pad Up`. Set `LARP_DS_TOUCHPAD=0` or `LARP_DS_TOUCHPAD=map` in Vodka's environment to disable swipe input.

**What if the controller opens or closes the menu unexpectedly?**

Turn **Settings > Input & Controls > Controller** off and back on. If it happens again, note the controller model and which button you pressed.

**Why is my cursor stuck in the middle of the screen?**

Enable **Settings > Input & Controls > Alt + Mouse**, open the menu and hold `Alt`. On Vodka, Larp and Darner the trainer requests cursor unlock automatically. If you use Vodka's `NativeAim=0` recenter mode, toggle cursor unlock manually with `F6`.

### Menu and display

**Can I open my favourite actions without going through the main menu?**

Highlight an action, page or saved slot and press `Q` or `X / Square` to pin it. Assign a key under **Settings > Hotkeys > Quick Menu**. Press that key to open **Favourites** directly, then press it again to close the list.

**Why do prompts and ESP disappear when I close the menu?**

Open the menu with `F11` (or your assigned key) and turn off **Settings > Recording & Privacy > Clean Recording Mode**. It hides trainer overlays while the menu is closed. If only prompts are missing, check **Settings > Input & Controls > Gameplay Prompts** too.

**Why are some menu items still in English after I change the language?**

MKTrainerVI uses English for any label that hasn't been translated yet. You can change the menu language under **Settings > Language** without restarting the game.

### Vehicles and radio

**Why are the vehicle, prop or building lists empty?**

Release builds include these lists. If the vehicle list looks outdated, close the game and rename `mods\mktrainervi\vehicles.cache.txt` to `vehicles.cache.txt.bak` so the trainer uses the bundled list. Props and Buildings also learn models as you explore and save them in `props.cache.txt` and `buildings.cache.txt`. For a two-DLL build without `--features shipped`, put the data lists in `mods\mktrainervi\`.

**Why does the radio show a code instead of a title, or Find Song fail to play a track?**

The trainer learns titles as you listen. If a listed song won't start, let it play on a station, skip to it or capture it directly from the radio. Release builds include `radio_songs.txt` and `songs.cache.txt`. You can add missing labels in `radio_names.txt` in the settings folder, one `<hash> <name>` per line.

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

## Community

- Join the **MKTrainerVI** community on **[Fluxer](https://fluxer.gg/9HgAOUcb)** for updates, questions, and feedback.

> [!NOTE]
> **Using or adapting this code?** MKTrainerVI is created by **mikakod** and contributors under **GPL-3.0-or-later**. Keep all author credits and notices — including **worldsmith by worldsmithh**, **Kerosene**, **openrage**, and **gtadb.org** — release your changes under the same license, and see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full terms.

<p align="center"><sub>Single-player use only. Not affiliated with the game's publisher or any launcher project.</sub></p>
