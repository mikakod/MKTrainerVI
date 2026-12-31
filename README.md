<div align="center">

<img src="resources/LogoBanner.png" alt="MKTrainerVI" width="280">

<h3>A free, open-source single-player trainer for GTA 6</h3>

<p>
  Customize vehicles, save outfits, build scenes and play your own music with Custom Radio.<br>
  One DLL · Controller support · Alt + Mouse · 42 customizable hotkeys
</p>

<p>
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
  &nbsp;
  <a href="https://ko-fi.com/mikakod">
    <img src="https://ko-fi.com/img/githubbutton_sm.svg" alt="Ko-fi" height="32">
  </a>
</p>

<p>
  <a href="#highlights">Highlights</a> ·
  <a href="#ui-themes">Themes</a> ·
  <a href="#first-use">First use</a> ·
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

**Offline story mode only.** This free community project is independent of Rockstar Games and Take-Two Interactive. Use it only with a lawfully obtained copy on a platform where the game has officially been released and modding is permitted. Remove the trainer before online play. It cannot verify that a session is offline.

## Highlights

**New in 0.3.2** — The vehicle spawner checks for more models when you enter the world. Keep your existing list and custom names. The trainer also looks up vehicle and weapon names, including individual weapon variants. All 16 non-English menu translations now cover the latest options and messages. See [what to expect on first use](docs/local-data.md) and the [changelog](changelog.txt).

| Capability | Details |
| :--- | :--- |
| **Favourites & Active Effects** | Pin up to 32 actions, pages or saved slots (bind Quick Menu for direct access), and use **Active Effects** on the main menu to inspect every active toggle or override, turn them off individually, or clear all cheats at once with **Turn Off All Cheats**. |
| **Scene Editor (Experimental)** | Place props and buildings with the camera, undo edits and save up to ten scenes. Reload them in place or at the crosshair. |
| **Vehicle Customization (Experimental)** | Browse illustrated previews, preview parts, colours and finishes live on your vehicle as you scroll (**Live Preview**), restore original paint in one click, and save Paint Studio builds (with compact clipboard share codes) in ten vehicle slots. Mixed paint, extras and some parts may still differ when reloaded. |
| **Glassmorphic Command UI & 7 Themes** | Two-zone floating command card (`420 px` width) with anti-aliased rounded borders, subtle bottom-bar **Row Descriptions** (toggleable), soft drop shadows, capsule switches, inline sliders, a theme-matched header emblem, live **Menu Scale** (`80%`–`140%`) and **Menu Opacity** (`60%`–`100%`), **7 live color palettes**, and clipboard theme share codes under **Settings > Appearance**. |
| **Local catalogs** | The trainer discovers vehicles and NPCs in the background. Props and buildings appear as you explore. **Find Song** learns from the radio. [How local lists work](#vehicles-and-radio) explains the first scan, optional labels and what stays on your computer. |
| **Tri-Stack Gamepad Engine** | Cooperating **GameInput**, **XInput**, and **read-only Direct HID** input layers with native raw-report parsers for Sony DualSense / DualSense Edge (`0x01` & enhanced `0x31` BT), DualShock 4 (`0x01` & `0x11` BT), and Nintendo Switch Pro / 8BitDo Switch mode (`0x30` / `0x21` / `0x31` / `0x3F`), plus generic HID descriptor decoding and Linux/Wine/Proton support — masks menu navigation buttons (`D-pad`, `A`/`B`/`X`/`Y`, `LB`/`RB`) via GameInput while the pad drives the menu, supports D-pad hold-to-repeat and an on-screen controller text picker, and never interferes with rumble, light bar, or adaptive triggers. |
| **Customizable Tactical ESP** | **`World > ESP`** supports target filters (`People`, `Vehicles`, `People & vehicles`, `Loot`, `Everything`), range (`50 m`–`400 m`), box styles (`Corners`, `Glow corners`, `Full box`, `Minimal`), loot styles (`Gold emission` through walls, `Category glow`, `Beacon`, `Minimal`), palettes (`Tactical`, `Soft pastel`, `High contrast`), proportions (`Tall`, `Slim`, `Natural`), and labels (`Full`, `Compact`, `Off`). |
| **Loadouts, Director & Wardrobe** | Clear-then-give weapon presets (no Give All) plus custom saved loadouts; **NPC Inspector** director tools on any selected ped (**Play As** safely refuses mission/story cast); scenario animations; `gtadb.org` named teleports by region; and **Character Look** / **NPCs > NPC Inspector > NPC Clothes Catalog** with gender filtering. |
| **Full Radio Control** | Root live telemetry (**Station**, **Now Playing**, **Duration**), **Custom Radio (Experimental)** (Local Folder & Spotify Desktop on WKTT, **Headphones Mode** for direct stereo on foot and across vehicles, **10-band Equalizer** with presets, **Spotify Alt-Tab Pause**, and 3D positional audio), **Find Song** with local playback history and live schedule learning, **Playback** (skip, restart, ±15s seek, repeat), **Stations** (station step, skip 30s, freeze station, nearest car radio), and **Music Library** (Saved Tracks, Save Current Track). |
| **Contextual Prompts & Global Search** | When a prompt appears, press the [Prompt Action key](#gameplay-hotkeys) to act immediately or **`F11`** to open the matching menu item. Press **`Tab`** to search or rename a saved slot with the keyboard or controller. |
| **42 Hotkeys & Alt + Mouse** | Rebind **Menu Toggle**, **Prompt Action**, **First Person**, **Quick Menu** and 38 optional shortcuts under **Settings > Hotkeys**. Combine keys with `Ctrl`, `Shift` or `Alt`. Hold **`Alt`** in the menu to click items, adjust sliders, scroll or right-click to go back. |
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

## First use

On a fresh install, some menus start empty. Allow the background scan to finish before searching for a vehicle or NPC. Explore to add props and buildings. Listen to a station to add tracks to **Find Song**.

**Save Guard While Morphed** tries to return you to your character on foot when an autosave queues. It cannot delay a save or switch characters once writing starts. Return manually before saving. If the trainer cannot read save status, the guard blocks new morphs.

**Mission-Safe Weather** waits for free roam to apply changes you make during a detected mission or cutscene. **Unlock Nearby Doors** reports confirmed unlocks and requests to open doors separately. Scripted locks can stay in place.

Use **Undo Last Loadout** on the character who changed loadouts. If the trainer cannot confirm the restore, you can retry it.

**Upgrading from an earlier version?** Keep your local files. The trainer checks for additional vehicles and refreshes vehicle and weapon names in the background after you enter the world. You can use the menu while it works. See [Managing your lists](docs/local-data.md#managing-your-lists) for details.

---


## Feature Overview

<details>
<summary><b>Explore Favourites, Active Effects and all 11 menu sections</b></summary>

| Section | Included Controls & Submenus |
| :--- | :--- |
| **Favourites** | Pin up to 32 actions, pages and saved slots with **Q** or **X / Square**. Bind **Quick Menu** to open them directly. |
| **Active Effects** | Live list of every active toggle or override with one-click disable, plus **Turn Off All Cheats** (keeps themes, hotkeys, preferences and saved items). |
| **Player** | God Mode (you and your partner) · Heal (you and your partner) · Armor · Fast Health Regen · Infinite Stamina · Infinite Focus · Infinite Breath · Super Strength · No Ragdoll · **Protections** (Bulletproof, Fireproof, Explosion-Proof, No Knockdown, No Fall Damage) · **Movement** (Run Speed up to 5× on the ground, Noclip, `Fly Speed`, `Return to Noclip Start`, Fly / Jetpack [Experimental]) · **Camera & HUD** (First Person, First Person in Vehicles, Free Camera, Hide HUD, Ghost Mode, Ghost Observer, Remove Letterbox, Vignette) |
| **Character** | Switch Jason / Lucia · Play as Nearest NPC · Restore Original Character · **Save Guard While Morphed** (blocks morphing during active saves and tries to return you on foot when an autosave queues) · **Character Models** (`Vicki`, `Mandy`) · **Wardrobe** (Saved Outfits + clipboard share codes, Character Look, Remove All Clothes, Restore All Clothes) · **Body** (Chest & Butt Physics, Muscle, Weight, Body Type, Apply Body Shape) · **Fitness & Stats** (Training, Physical Attributes, Snapshots, Compare Characters) · **Condition** (Sweat, Soak, Facial Mood, Clean Up) · **Identity & Profiles** (Relationship Status, Jason and Lucia criminal profiles). *(Jason and Lucia already have body detail under clothes; playing as another character such as Mandy adds that detail when clothes come off and removes it when restored.)* |
| **Vehicles** | Repair Vehicle · Flip Upright · Spawn Vehicle + Recents + Police + illustrated previews · Saved Vehicles (+ clipboard share codes) · Bring Nearest Vehicle · Warp Into Last Spawn · Lock · No Key Needed · **Garage** (Summon Personal Vehicle, Call from Garage, Copy Owned Car to Free Garage, Remove Owned Car, Remove Tracker) · **Performance & Repair** (Max Out Upgrades, Refuel, Infinite Fuel, Invincible, Auto-Repair, Unlimited Nitrous) · **Speed Controls** (Set Forward Speed, Instant Brake, Boost Forward) · **Customization** (Parts & Liveries, Paint Studio with Restore Original Paint, Live Preview, Auto-Clean, Max Dirt, Randomize Looks, Paint & Finish, Unique Look, Variants & Upgrades, Dirt Colour) · **Vehicle Controls** (Autopilot to Waypoint, Toggle Engine, Lights, Toggle All Doors, Hazard Lights, Speedometer) · **Spawned Vehicles** (delete last or all) |
| **Teleport** | Teleport to Waypoint · Teleport to Objective · **Known Locations** (`Find Location` search + `Recent` + named places by region; `Tab` opens search, `PgUp`/`PgDn` jumps 10 places) · 10 Saved Positions · Teleport History · Undo Last Teleport · **Pause-Safe Teleport** · Teleport Forward · Forward Distance · Teleport Up 20m · Nuke Waypoint |
| **Weapons** | **Weapon List** (searchable; Enter keeps other weapons, Right twice replaces one if full; 130 experimental unique variants) · Give Weapons · **Loadouts** (built-in presets + Save What I Carry, base weapons you carry only, + Undo Last Loadout) · Infinite Ammo · No Reload · Incendiary Ammo · Explosive Ammo · Weapons Anywhere |
| **Police** | Clear Wanted Level & Heat · Wanted Level +1 · Max Wanted Level · Never Wanted · Instant Escape · Heat · **Police Behaviour** (Wanted Difficulty, Random Cops, Police Ignore, Ignored by Everyone) · **Suspect Settings** (Suspect Stars, Lock Suspect Stars, Frame Nearest NPC) |
| **Money** | Wallet & Bank · Fill Wallet · No Wallet Limit · Add to Bank / Add Exact Amount to Bank (Experimental) · Fill Bank · Empty Bank |
| **World** | **ESP** (`Mode`, `ESP Range`, `ESP Box Style`, `Loot Style`, `ESP Colours`, `Box Proportions`, `ESP Labels`, [Chams (Experimental)](#can-i-use-chams-with-esp-boxes) with target filters and optional glow) · **Weather & Time** (Weather, Mission-Safe Weather, Time of Day, Hour, Minute, Sync to PC Clock, Date, Time Flow, Freeze Time, Slow Motion, Rain, Visual Mood & Mood Strength, Distant Lights Blackout, Sea State, Lightning) · **Population** (People & Traffic density, Aggressive Traffic) · **Chaos** (Riot, Killable Story NPCs, Kill Nearby NPCs, Ignite Nearby NPCs, Ignition Range, Clear Area) · Unlock Nearby Doors · **Scene Editor (Experimental)** (camera placement, transforms, undo/redo, saved scenes and clipboard share codes) · Props & Buildings (discovered as you explore, searchable, with Recents) · **Story & Missions** (Skip Checkpoint, Complete Mission (Experimental, save first, confirm twice), Auto-Skip Checkpoint on Fail, Skip Cutscenes) · Reveal Map (permanent, confirm twice) |
| **NPCs** | Quick Pick · NPC Model · Spawn NPC (`Spawn Count` 1 / 10 / 20) + Recents · Spawn Enemies · 10 Saved NPC slots · Copy Nearest NPC · **Nearby Outfits** (cycle outfits or remove and restore items) · **Crowd Outfits** (change clothing for nearby adult NPCs in a chosen range; remove all, remove next piece or restore) · **Bodyguards** (Bodyguard Count 1 / 2 / 3 / 5, Spawn, Dismiss, Bare Outfits) · Nearby NPCs · **NPC Inspector** (select a nearby NPC; freeze / flee / attack / play as / clone / delete / redress — Play As refuses mission & story cast) · **NPC Clothes Catalog** inside NPC Inspector (Gender Filter, Category, Clothing Item) · **Scenarios** (choose an action for yourself or a selected NPC, `PgUp`/`PgDn` jumps 10) · Delete Spawned NPCs. The Public build discovers NPC models locally. |
| **Radio** | Station · Now Playing · Duration · **Custom Radio (Experimental)** (Local Folder, Spotify Desktop, Status, Headphones Mode, 10-Band Equalizer, Spotify Alt-Tab Pause, Open Music Folder, Choose Music Folder, 3D Exterior Audio, Jam Style) · Radio with Engine Off · Find Song · **Playback** (Next / Previous Song, Restart Track, Back / Forward 15s, Repeat) · **Stations** (Next / Previous Station, Skip Station 30s, Freeze Station, Nearest Car Radio) · **Music Library** (Saved Tracks, Save Current Track) · Radio On / Off |
| **Settings** | Language (17 built-in, auto-detected) · **Appearance** (Theme, Menu Position, Menu Scale, Menu Opacity, Button Icons, Row Descriptions, Copy/Import Theme Code) · **Input & Controls** (Controller, Use Controller Now, Alt + Mouse, Gameplay Prompts, First-Time Help) · **Hotkeys** (42 bindings in total) · **Recording & Privacy** (Streamer Mode, Clean Recording Mode) · **About** (Version, Author, License, Default Hotkeys, Build, Credits, interactive GitHub link) · Turn Off All Cheats · Reset Everything · Unload MKTrainerVI *(plus an **Update** row when a newer GitHub release is detected on launch)* |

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

**For offline single-player use only.** This is a Windows DLL. Check the [official platforms](https://www.rockstargames.com/VI) and [mod guidelines](https://www.rockstargames.com/community-resources/mod-guidelines) before installing. Use it only where permitted with a lawfully obtained copy and an existing setup that loads DLLs from a `mods\` folder. The download includes neither the game nor a launcher.

> [!WARNING]
> Always back up your saves before loading any mod, and close the game before copying files — a running game locks `mktrainervi.dll`.

The packaged trainer uses one DLL, `mktrainervi.dll`. For two-DLL source builds, see [Development Builds](#development-builds).

### Option A: Automated (`MKTrainer-Setup.cmd`)

1. Place `mktrainervi.dll`, `MKTrainer-Setup.cmd`, and `MKTrainer-Remove.cmd` in the same folder.
2. Double-click **`MKTrainer-Setup.cmd`**. Setup copies and verifies the DLL for **every compatible installation it finds**. To install in just one folder, use [manual copy](#option-b-manual-copy).
3. Start the game and press **`F11`** or **`RB/R1 + D-pad Left`** to open the menu.

> [!NOTE]
> - Setup can create `mods\` inside an existing installation. To include a portable installation as well, run `MKTrainer-Setup.cmd "E:\Games\Portable"` with its folder path.
> - If your installation needs a setting to load mods, setup enables it and backs up the existing settings file once. It leaves saves and caches alone.
> - Check the path next to `[OK]` or `[==]`. If you see `[!]`, close the game, check folder permissions and try again.
> - **Uninstalling** — Run `MKTrainer-Remove.cmd` with the same optional folder path. It removes the DLL and keeps your trainer settings, caches and launcher settings.

### Option B: Manual Copy

1. Open the active `mods\` folder for your installation. Check your launcher's settings for the folder it uses. For portable installations, look beside the executable or next to its `bin\` folder.
2. Copy `mktrainervi.dll` into that folder. Keep only one copy across all folders the same installation loads.
3. Make sure mod loading is enabled. Start the game and press **`F11`** or **`RB/R1 + D-pad Left`**.

### Development Builds

<details>
<summary><b>Two-DLL layout &amp; hot-reload setup</b></summary>

`cargo build --release` outputs `target\release\mktrainervi.dll` (loader) and `target\release\mktrainervi_core.dll` (core). Place the loader in your launcher's `mods\` folder as above, then copy the core to:

```text
mods\mktrainervi\mktrainervi_core.dll
```

Once `mods\mktrainervi\` exists, the loader stores `settings.txt`, and any player-side caches (`vehicles.cache.txt`, `songs.cache.txt`, `peds.cache.txt`, etc.) there instead of directly in `mods\`. The [data inventory](resources/shipped/README.txt) lists the controls and community locations included with Public.


</details>

---

## Custom Radio Setup

Custom Radio (Experimental) plays Spotify or your own music on **WKTT**. Press **F11** and open **Radio > Custom Radio** to choose a source.

### Spotify Desktop

Route Spotify to a separate output so you only hear the in-game audio through your usual speakers or headphones.

1. Open the **Spotify desktop app** and play a song on this PC so Spotify appears in the Windows volume mixer.
2. In Windows 11, open **Settings > System > Sound > Volume mixer**. Under **Apps**, expand **Spotify** and change its **Output device** to an unused monitor audio output or a virtual audio cable. You can also use **EarTrumpet**. Leave your usual speakers or headphones as the Windows default.
3. If you hear music from the monitor, mute the monitor or set its volume to **0%**. Keep Spotify unmuted and set its **in-app volume to roughly 80-100%**.
4. In **Radio > Custom Radio**, set **Source** to **Spotify** and tune the in-game radio to **WKTT** or enable **Headphones Mode**.

**Spotify Alt-Tab Pause** pauses Spotify when you switch away from the game and resumes it on return. If the trainer cannot tell whether Spotify is playing, including when Spotify is in the tray, it mutes Spotify while checking again. The track may keep advancing.

When you switch away from Spotify or close the game normally, the trainer tries to unmute Spotify and reset its **Windows volume mixer** level to **100%**. If the game crashes or you force it to close, you may need to reset Spotify in the mixer yourself.

Spotify's in-app volume and output device stay unchanged. To listen through your usual speakers or headphones again, switch Spotify's **Output device** back to **Default**.

### Local music files

1. Open **Radio > Custom Radio**, set **Source** to **Local Folder**, and use **Open Music Folder** to open `mods\mktrainervi\music\` in File Explorer (created automatically if needed). Drop in your **MP3, FLAC, WAV, M4A, AAC or WMA** files.
2. To point at an existing music library instead, select **Choose Music Folder** to pick a folder from the Windows dialog — it saves automatically and rescans immediately. Turn on **Subfolders** if your tracks are in artist or album folders.
3. Check the **Status** row to confirm how many tracks are loaded (or whether Spotify Desktop is detected in Spotify mode), then tune the in-game radio to **WKTT**. Use **Rescan Folder** after adding or removing files while the game is running.

You can also set `custom_radio_folder=D:\My Music` manually in `mods\mktrainervi\settings.txt`.

---

## Controls & Input

### Vehicle previews and customization (Experimental)

Highlight a vehicle in **Spawn Vehicle** to see a stylized illustration. The trainer draws a variation for each model based on its vehicle type. These are visual guides. Exact bodywork, paint, parts and liveries can differ when you spawn the vehicle.

**Spawn Vehicle > Police** lists police, sheriff and coast-guard versions of civilian models. Search `police` or `cop`. The Public menu uses descriptions. Search can also match a locally identified base vehicle. If more than one look is available, choose one to apply its lights, sirens and livery.

In **Vehicles > Customization**, open **Parts & Liveries** or **Paint Studio** while seated in a vehicle — the current vehicle loads automatically and refreshes if you switch cars (use **Load Current Vehicle** to reload manually). With **Live Preview** on (default), scrolling with Left / Right previews parts, colours, and finishes immediately on your vehicle — press **Enter** to keep or **Back** / close the menu to revert cleanly. Use **Restore Original Paint** in Paint Studio to return to the paint captured when loaded. Available choices depend on the vehicle. Paint Studio starts on the fitted paint colour, keeps unknown colours selectable and reports how many colours and finishes are available. Some slots and parts still have generic or incomplete names.

Saved vehicles, including those imported from clipboard codes, use the parts available for the model on your PC. The trainer reports how many parts it skipped.

### Radio and parked cars

**Radio > Radio with Engine Off** is on by default. Switch it off to stop playback with the engine, or turn the radio off manually. This applies to regular stations and **Custom Radio**. Experimental WKTT playback also extends to supported world stereos and boomboxes.

**Custom Radio > Jam Style** pauses your character's animation while you use the in-game phone.

### Chaos

**World > Chaos > Ignite Nearby NPCs** uses the saved **Ignition Range** (5, 10, 25, 50 or 100 m, default 50 m). The optional hotkey uses the same range. Fire can spread beyond it.

### Fitness & Stats (Experimental)

**Keep a separate save before editing.** Changes to training and body shape can carry into autosaves. A session snapshot covers only fitness values. It cannot replace a save backup.

Open **Character > Fitness & Stats** in free roam. Each character's three numbers are Strength, Cardio and Focus, in that order. **Compare Characters** shows Jason on the left and Lucia on the right.

From the main menu, press **Tab** and search for `Lucia lock level` or `Jason snapshots` to open that character's editor.

#### Change a level

1. Select a character. Use **Left / Right** on Strength, Cardio or Focus. An arrow shows the current value and your preview. Each regular level adds 10 to maximum health, stamina or focus respectively. Changing a level resets that skill's points and workouts. Strength also affects muscle and body type.
2. To change all three together, try **Quick Preset** or **Preview Max Levels**. Both replace the preview. Max sets regular levels to 4 and preserves Lucia's special Strength level 5 if she already has it.
3. Select **Apply Changes** on the same page, then select it again within five seconds. **Review Changes** is optional and shows just the affected values. Back returns to the row you were editing. **Discard Preview** clears pending edits. Leaving the character's editor or closing the menu also clears them.

**Physical Attributes** shows current and maximum values. **Use Training Values** estimates capacities from the starting values for this session. Changing weight alone keeps training progress. In **Character > Body**, select **Apply Body Shape** twice. Appearance can take until the next sleep to update. Check the phone, both characters and a separate save after reloading with the trainer disabled. If an edit is reported as partial, avoid saving and reload a known good save.

#### Points, Workouts & Locks

Open a skill to edit points and, for Strength and Cardio, workouts. **Workouts** changes the count only. **Add One Workout** advances one regular level on the third credit. These edits don't run an in-game workout.

| Mode | What changes during play |
| --- | --- |
| Natural | The game manages this skill. |
| Prevent Decay | Gains count and losses are blocked. Workouts still spend points. |
| Lock Level | The level stays fixed. Points and workouts can change. |
| Freeze Progress | Level, points and workouts all stay fixed. |

Select a lock twice to enable it. **Natural** releases one skill. **Resume Natural Training** releases all three for that character. Applying a preview ends tracking and releases locks on edited skills.

To measure a workout, use the active character with all skills set to Natural and no pending preview. Open **Strength Tracking** or **Cardio Tracking**, choose **Effort Multiplier** and select **Track New Points** twice. Only one skill is tracked at a time.

- **New Points** counts gains before any bonus. **1×** only observes. **Last Workout** shows time since an observed credit or promotion.
- **2×, 5× and 10×** let you preview a bonus. Choose **Review Bonus** before completing the workout. Check that you earned the points yourself because the trainer cannot identify other sources. The total stops one point below the next workout threshold. No bonus applies automatically.
- Select **Track New Points** again to stop. A counter reset, level change, manual edit or conflicting progress can also end tracking.

#### Saved levels and session tools

**Saved Level Presets** keeps five slots per character in trainer settings. Select **Save Levels** twice to store just the preview's three levels. **Preview Levels** calculates changes against current progress. Loading the trainer never applies a preset.

Open **Snapshots, History & Checks** for these tools.

- **Snapshots & Restore** keeps three temporary slots per character. Select **Capture Live Values** twice to store current game values. Saving a snapshot or preset keeps your preview. Press Tab on a filled slot to rename it.
- **Edit History** lists up to five verified manual edits per character. Choose an edit and scope, then **Preview Undo**. New progress can make an undo unavailable.
- **Consistency Check** shows the records used for each character. Wait for the character to load and any pending updates to settle before editing.

Switching characters, loading, entering restricted game states, Reset Everything or unloading can clear snapshots and controls. Reset Everything leaves applied fitness changes in place.

### Criminal Profile (Experimental)

Open **Character > Identity & Profiles** and choose **Jason's Profile** or **Lucia's Profile**. The first two rows show the current rating and the score underneath it. Irredeemable can override any score.

- Use Left / Right on **Target profile** or **Target score** to preview a change. Higher scores move toward Professional. Select **Apply Profile** twice to set the score, clear any overriding condition and end a tier hold.
- **Clear Irredeemable** removes the lock and keeps the exact score. A low score can still leave you at Psycho.
- **Block Irredeemable** clears future locks while allowing the score to change. **Hold current tier** keeps your current rating. Choose **Natural** to stop either control and keep the current values. Controls can stop during a transition or player change. Previous saved profile overrides are ignored.

Back up your save first. The editor checks the live result. Save manually in a separate slot and reload with the trainer disabled to check persistence. Recovery of Focus bonuses is unverified.

### Add to Bank (Experimental)

Choose a preset under **Money > Add to Bank** with Left / Right or type a value under **Add Exact Amount to Bank**. Deposits can fail or disappear after reloading. Check the in-game balance before retrying, even if a notification shows the requested amount.

### Scene Editor (Experimental)

The trainer remembers props and buildings as you explore. Objects without a known name show their dimensions and a short ID. **Freeze Object** holds the selected object in place.

Open **World > Scene Editor**. Use **Add Prop** or **Add Building** and press Tab to search the existing catalogs. New objects start frozen at the mint camera target. The gold marker identifies the selected object. Adjust **Placement Distance** to reach farther. The ordinary Props and Buildings menus still spawn independently.

- **Select at Crosshair** picks the nearest intersecting editor object. Use **Selected Object** to cycle through overlapping pieces or select one behind you.
- **Object Transform > Carry with Camera** closes the menu and moves a frozen object with your aim. Reopen the menu to place it, or press Esc to cancel. For an aerial view, turn on Free Camera first and reopen the editor. Turn Free Camera off when finished.
- **Object Transform** supports world or local movement, three rotation axes, camera alignment and ground snapping. Left and Right adjust values. Move Step ranges from 1 cm to 5 m and Rotation Step from 1 to 90 degrees. Duplicate places a copy beside the selection with a gap of one Move Step.
- **Undo Edit** and **Redo Edit** cover the last 32 edits. A carry or scene import counts as one edit. **Clear Scene** affects editor objects only.
- **Scene Library** has ten slots. Select one with Left or Right, save, then press Tab on Scene Slot to rename it. Load at Original Location adds the saved objects at their recorded coordinates. Load at Crosshair moves the group so its first object lands at the target. Each working scene holds up to 64 objects. Use Cancel Operation to interrupt a load.
- Saved files are named <code>scene-01.mkscene</code> through <code>scene-10.mkscene</code> beside <code>settings.txt</code>. To share a scene, copy its file to a free numbered slot with the trainer closed. The receiving player needs the same models available in their catalogs. Save before unloading the trainer.

### NPC clothing

The Public menu refers to a selection of clothing and actions available in the game. The game supplies the clothing and animations. Some wardrobe actions are unavailable for unidentified NPCs. Use **NPCs > NPC Inspector > NPC Clothes Catalog** to dress the selected NPC. With no selection, it tries a nearby NPC. Press PgUp or PgDn to jump ten items.

**NPCs > Nearby Outfits** uses a separate target. It tries the last spawned NPC within 10 m, then the closest NPC within 3 m. For your own saved outfits, go to **Character > Wardrobe**.

**NPCs > Crowd Outfits** changes clothing on nearby adult NPCs inside the chosen **Clothing Range** (5–100 m, default 20 m). **Remove All Clothes** strips each one, **Remove Next Piece** removes one more item at a time, and **Restore All Clothes** puts removed items back even if the NPC is now outside the range, as long as they are still loaded. The player and mission or story characters are excluded.

### Favourites and saved slots

Saved Vehicles and Saved Outfits are experimental. Check the result before overwriting a slot.

- **Favourites** holds up to 32 actions, pages and saved slots. Press Q or controller X / Square to pin or unpin. In Favourites, use PgUp / PgDn to move an entry. Bind **Quick Menu** under Settings > Hotkeys to open it directly.
- **Turn Off All Cheats** and **Reveal Map** require two separate presses on the same row. Moving away or closing the menu cancels the prompt. Revealing the map is permanent.
- **Vehicles > Garage > Call Vehicle from Garage** delivers a temporary copy. Your active car and the stored record stay in place. Automatic parking is disabled. Keep a separate save before using **Remove Owned Car**. Check the car and row number before you confirm, especially if you own two of the same model. Removal is permanent and can stop partway through.
- **Vehicles > Saved Vehicles** stores ten builds independently of the garage. Sit in the vehicle to save it. Saved builds also record uniform Paint Studio colour and finish. Spawning a copy reports how many recorded parts matched (and whether saved paint matched). Mixed/two-tone paint, extras and other details outside the parts list may still differ.
- **Character > Wardrobe > Saved Outfits** stores ten clothing sets. Apply them to the same player model. Restore Original Outfit returns to the clothing captured before the first application. Changing models and applying another set replaces that backup.
- In either collection, press Enter to save an empty slot or use an occupied one. Tab renames it. Press Right twice to overwrite or Delete twice to remove it within three seconds.
- **Teleport to Waypoint**, **Teleport to Objective** and **Known Locations** wait for stable ground before moving you or your vehicle. Distant trips can take a few seconds. Stay in the same vehicle or on foot while the destination loads. If the trainer can't find stable ground, you stay where you are.
- **Teleport > Undo Last Teleport** returns to the previous departure point with your current vehicle if seated. **Teleport History** keeps ten departures for this session. Choosing an older point consumes that entry and all newer ones.

Keybinds are saved in `mods\mktrainervi\settings.txt` and restored on launch. Gameplay hotkeys trigger only while the menu is closed and the game window is focused. While the menu is open, navigation keys are consumed by the menu and blocked from passing through to the game.

**Teleport > Forward Distance** saves your choice from 1 to 100 m (default 50 m). Teleport Forward and its existing shortcut use the same distance.

### Gameplay Hotkeys

**Settings > Hotkeys > Pause Gameplay Hotkeys** suspends First Person, Prompt Action and all 38 quick-binds until you switch it off or restart the trainer. Menu Toggle and Favourites still work. Active effects stay on.

For **World > Story & Missions > Skip Checkpoint** or its hotkey, wait for the current objective to settle. If it changes or the input expires, press again for the new objective. **Auto-Skip Checkpoint on Fail** stops sending input when play resumes.

Rebind under **Settings > Hotkeys**: press **`Enter`** to capture any key or modifier combo (`Ctrl+Y`, `Shift+1`, `Alt+F1`, etc.), **`Left` / `Right`** to step through `F1`–`F12`, **`Esc`** to cancel capture, and **`Bksp`** to clear an optional bind (**Menu Toggle** and **Prompt Action** cannot be cleared).

> [!IMPORTANT]
> **Settings > About > Default Hotkeys** shows the default keys for **First Person** and **Prompt Action**, in that order. The trainer uses `F3` and `F4` on setups known to reserve `F5` and `F6`. Check **Settings > Hotkeys** for your current bindings.

| Action | Default | Behavior |
| :--- | :--- | :--- |
| **Menu Toggle** | `F11` | Opens or closes the menu. If a contextual prompt is visible, opens directly on that action. |
| **Prompt Action** | `F6` or `F4` | Executes the active closed-menu prompt (flipped car, locked car, tracker, wanted level). |
| **First Person** | `F5` or `F3` | Toggles the first-person camera. **First Person in Vehicles** (`Player > Camera & HUD`) can engage it automatically in vehicles and restore third person on exit. |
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

The keyboard hints at the bottom of the menu change with the selected row. Check there for the keys to adjust a value, run an action, search or rename a slot.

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
| **`Alt + Mouse`** | Hold **`Alt`** in the open menu to hover rows, scroll lists with the mouse wheel, left-click to run (or click the left/right half of a slider bar to step backward/forward), and right-click anywhere on the card (or click **Back**) to go back (on by default in **Settings**). On supported setups, the trainer releases the cursor lock while you hold `Alt` and restores it when you let go. |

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

To build a self-contained Public DLL from this checkout, verify the resource inventory and run the packager.

```powershell
python tools\release_check.py
python tools\package.py
```

This writes `dist\MKTrainerV<version>.zip` and its unpacked release folder. Public packaging rejects external data overrides and checks the contents of the final ZIP.

---

<a id="troubleshooting"></a>

## FAQ

### Potential fixes awaiting confirmation

If a problem returns, reply on the matching issue.

- For [passengers left behind after teleporting (#4)](https://github.com/mikakod/MKTrainerVI/issues/4) or [Skip Checkpoint and Complete Mission problems (#20)](https://github.com/mikakod/MKTrainerVI/issues/20), include the mission, objective and action you tried.
- For [in-car jitter (#21)](https://github.com/mikakod/MKTrainerVI/issues/21), mention the vehicle, whether it was moving and whether the phone was out.
- [Crashes while driving spawned cars (#22)](https://github.com/mikakod/MKTrainerVI/issues/22) are still under investigation. Include the car, features in use and how long you drove before the crash.

**Keep a separate save before trying Skip Checkpoint or Complete Mission.** Complete Mission is experimental and a mission pass is permanent.

### Camera

**Hide HUD** lasts for the current session. Restarting the trainer restores the HUD.

**Why does first person return after I switch it off or close the phone?**

Opening the phone with `D-pad Up` can temporarily show your character in third person. When you put the phone away, the previous view may return. If you see third person briefly after switching off First Person and then the camera switches back, check the [launcher setting](https://github.com/mikakod/MKTrainerVI/issues/7). Some launchers have separate first-person controls.

1. With the phone closed, open **Player > Camera & HUD** and turn off **First Person** and **First Person in Vehicles**.
2. Check your compatibility layer's camera settings and turn off its first-person mode too. Check the layer's key bindings before pressing `F7` or `F10`, since the shortcut varies.
3. Open and close the phone again on foot. If the view stays in third person, enable first person in just one place and repeat the test.

If it still happens with both off, include your launcher, camera settings and the steps that trigger it when [reporting the issue](#community).

**Why do I stay in first person after getting out of a car?**

**First Person in Vehicles** switches back on exit only when it turned first person on for you. If you were already in first person on foot, it keeps that view. For first person only while driving, leave **First Person** off and **First Person in Vehicles** on before getting in.

### Installation and updates

**Why can't setup find my launcher?**

Start the launcher once, close it and run `MKTrainer-Setup.cmd` again. For a portable installation, include its folder as shown in [Installation](#installation). Check the destination path beside `[OK]` or `[==]`. A `[!]` marks a failed step.

**Why doesn't F11 open the menu?**

If you changed **Menu Toggle**, use your assigned key or try `RB/R1 + D-pad Left` with controller support enabled. If neither works, check the [active mods folder](#option-b-manual-copy) for a missing or duplicate DLL.

- **Menu does not appear:** Verify the DLL is in the active mods folder and restart the game.

**Will uninstalling erase my settings?**

`MKTrainer-Remove.cmd` removes the trainer DLL and keeps the `mods\mktrainervi\` folder, including `settings.txt` and caches. It also keeps your launcher settings.

### Controls

**Why do the menu and Favourites work but my gameplay shortcuts don't?**

Check **Settings > Hotkeys > Pause Gameplay Hotkeys**. It pauses First Person, Prompt Action and quick-binds until you turn it off or restart the trainer. See [Gameplay Hotkeys](#gameplay-hotkeys) for the default keys for your installation.

**Why does the phone open when I swipe the touchpad?**

Some controller profiles map DualSense or DualShock 4 touchpad swipes to `D-pad Up`. Disable swipe input or remove that mapping in your controller settings.

**What if the controller opens or closes the menu unexpectedly?**

Turn **Settings > Input & Controls > Controller** off and back on. If it happens again, note the controller model and which button you pressed.

**Why is my cursor stuck in the middle of the screen?**

Enable **Settings > Input & Controls > Alt + Mouse**, open the menu and hold `Alt`. If the cursor still snaps back to the middle, check your cursor lock shortcut. Some setups use `F6` to toggle it.

### Menu and display

**Can I open my favourite actions without going through the main menu?**

Highlight an action, page or saved slot and press `Q` or `X / Square` to pin it. Assign a key under **Settings > Hotkeys > Quick Menu**. Press that key to open **Favourites** directly, then press it again to close the list.

<a id="can-i-use-chams-with-esp-boxes"></a>

**Can I use Chams with ESP boxes?**

Yes. In story mode, enable **World > ESP > Chams**. Set **Mode** to **People** for boxes or **Off** for silhouettes alone.

Chams highlights up to six people within **ESP Range** and leaves your own character unmarked. **Chams Targets** remembers your choice.

- **Partner & Enemies** (default) prioritises your partner and shows hostiles, including hostile police.
- **Partner Only** shows Lucia when you play as Jason, or Jason when you play as Lucia. If your partner is out of range, no silhouette appears.
- **All NPCs** includes bystanders and gives your partner priority. **Enemies & Police** includes neutral officers. **Enemies** shows only hostiles.

Lucia appears magenta in view and violet behind cover. Jason appears teal and blue. **Visible** and **Behind Wall** colours apply to everyone else. Brightness affects everyone. Set either brightness to 0% to hide that part.

Turn on **Chams Emission** for a soft glow. **Emission Strength** starts at 60%. At 0%, only the glow disappears.

Chams shares ESP’s scan and adjusts its refresh rate to the cost of drawing each frame. Silhouettes follow movement between pose and cover checks. Cover is approximate, so a visible highlight doesn’t guarantee a clear shot.

**Why do prompts and ESP disappear when I close the menu?**

Open the menu with `F11` (or your assigned key) and turn off **Settings > Recording & Privacy > Clean Recording Mode**. It hides trainer overlays while the menu is closed. If only prompts are missing, check **Settings > Input & Controls > Gameplay Prompts** too.

**Why are some menu items still in English after I change the language?**

MKTrainerVI uses English for any label that hasn't been translated yet. Vehicle search examples keep English terms like `plane` and `bike` because those are the words the search recognizes. You can change the menu language under **Settings > Language** without restarting the game.

### Vehicles and radio

**Why are the vehicle, NPC, prop or building lists empty?**

Allow time for the background vehicle and NPC scans. The trainer saves discoveries in `vehicles.cache.txt` and `peds.cache.txt` beside `settings.txt`. Older vehicle lists update automatically. The trainer saves vehicle and weapon names it finds in loaded text tables to `catalog-names.cache.txt`. Missing names appear as a vehicle class and ID or a short weapon description.

You don't need to encounter each vehicle first. If your list still looks short after the scan, report the count in [issue #24](https://github.com/mikakod/MKTrainerVI/issues/24). Keep your cache files local.

Props and buildings appear as you explore. The trainer saves them in `props.cache.txt` and `buildings.cache.txt` beside `settings.txt`. Existing labels are kept. You can still spawn objects shown by size and ID.

**How do I get more searchable object names?**

For optional labels, use only names you have permission to use. Put one lowercase name per line in `world-names.txt` beside `settings.txt` and restart. The trainer indexes local names in `world-names.idx`. It can match them to vehicles, NPCs and objects without downloading a name list. For details, see [Local data and contributions](docs/local-data.md).

**Why does the radio show a code instead of a title, or Find Song fail to play a track?**

**Find Song** starts with your local history. Listen to a station to learn titles and playable tracks. A station may show a number until you supply a label. If a saved track does not start, let it play on its station and save it again. The trainer saves track identifiers and titles in `songs.cache.txt`. It does not save the audio.

---

## Contributing

Please read [Local data and contributions](docs/local-data.md) before posting. Include the origin and license of contributed code or data. Keep game files, screenshots of game content, copied text, extracted lists and personal caches out of issues and pull requests. Write translations yourself. We do not accept multiplayer features, access-control workarounds, or instructions for obtaining unofficial copies.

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
| `MK_TRANSLATIONS` | Optional override directory for `en.toml` generation in `menu::tests::en_toml` |

Submit original code under [GPL-3.0-or-later](LICENSE).

---

## Architecture & Credits

MKTrainerVI uses script-thread hooks and game functions. The trainer checks for compatibility before attaching hooks. These checks cannot guarantee stability or detect every online session.

```mermaid
flowchart LR
    L["mktrainervi.dll (Loader & Hot-Reload)"] --> C["mktrainervi_core.dll (Embedded Core)"]
    S["Menu controls and community locations"] --> C
    T["17 menu translations"] --> C
    I["Input Engine (GameInput · XInput · Direct HID · KB/Mouse)"] --> C
    C --> H["Verified Script-Thread Hooks & Native Invoker"]
    C --> UI["Glassmorphic Overlay (7 Themes · ESP · Prompts)"]
    H --> G["Game Process"]
```

- **Credits & References:** Research and select features inspired by or adapted from **[WorldSmith](https://github.com/worldsmithh/WorldSmithTrainerVI)** (*worldsmith by worldsmithh*), **[Kerosene](https://github.com/ACDevkit/Kerosene)** by ACDevkit, **[gtadb.org](https://map.gtadb.org)** (GTA VI Landmarks Data, CC BY 4.0), and **[openrage](https://github.com/ragetools/openrage)** (merged native table).
- **Source:** <https://github.com/mikakod/MKTrainerVI>
- **License:** [GPL-3.0-or-later](LICENSE) · See [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full third-party notices and license texts.
- **Copyright (C) 2026 mikakod and contributors.**

## Community

For a rights concern, [open an issue](https://github.com/mikakod/MKTrainerVI/issues/new) with the affected file or release URL, the work involved and the change requested. Issues are public. Keep personal information, private correspondence and copyrighted files out of the report.

- Join the **MKTrainerVI** community on **[Fluxer](https://fluxer.gg/9HgAOUcb)** for updates, questions, and feedback.

> [!NOTE]
> **Using or adapting this code?** MKTrainerVI is created by **mikakod** and contributors under **GPL-3.0-or-later**. Keep all author credits and notices — including **worldsmith by worldsmithh**, **Kerosene**, **openrage**, and **gtadb.org** — release your changes under the same license, and see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full terms.

<p align="center"><sub>MKTrainerVI is an independent project with no affiliation to the game's publisher or any launcher developer.</sub></p>
