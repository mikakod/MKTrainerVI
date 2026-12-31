"""Package a single-DLL MKTrainerVI release with the selected channel's data.

Public builds accept reviewed resources only. Personal data lists stay local.
The single DLL includes the loader and core.

Usage:
  python tools/package.py

The release folder and zip include LICENSE, NOTICE, THIRD_PARTY_NOTICES.md, and
a source link. Public packaging never installs into mods folders and refuses a
tree that still contains private-feature leftovers.
"""
from __future__ import annotations

import argparse
import datetime
import importlib.util
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time

if __package__:
    from . import release_check
else:
    import release_check

SOURCE_URL = "https://github.com/mikakod/MKTrainerVI"

def _load_private_features(tools_dir: pathlib.Path):
    path = tools_dir / "private_features.py"
    if not path.is_file():
        # A standalone Public tree has no private-feature registry.
        return None
    spec = importlib.util.spec_from_file_location("private_features", path)
    mod = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(mod)
    return mod


def scan_private_leftovers(tree: pathlib.Path, tools_dir: pathlib.Path) -> list[str]:
    pf = _load_private_features(tools_dir)
    if pf is None:
        return []
    needles = pf.all_leftover_needles()
    bad: list[str] = []
    for p in tree.rglob("*"):
        if not p.is_file():
            continue
        if any(part in {".git", "target", "__pycache__"} for part in p.parts):
            continue
        if p.suffix.lower() not in {".rs", ".toml", ".md", ".txt", ".tsv", ".py", ".cmd", ".yml", ".yaml", ""}:
            continue
        # Packaging/sync driver text may mention private features by name.
        if p.name in {
            "private_features.py",
            "sync_repos.py",
            "sync_public.py",
            "package_repos.py",
        }:
            continue
        try:
            t = p.read_text(encoding="utf-8", errors="ignore")
        except OSError as error:
            bad.append(f"{p.relative_to(tree)}: unreadable ({error})")
            continue
        for n in needles:
            if n in t:
                bad.append(f"{p.relative_to(tree)}: {n}")
    for name in pf.private_source_basenames():
        hit = next(tree.rglob(name), None)
        if hit is not None and hit.is_file():
            bad.append(f"{hit.relative_to(tree)}: private source file present")
    return bad


def readme_body(*, shipped: bool, vehicles: bool) -> str:
    note = ""
    spawn = (
        "  Start offline story mode and press F11. Let the first scan finish."
    )
    if shipped or vehicles:
        note = (
            "Keep your vehicle list and custom names. Public checks for more models\n"
            "when you enter the world. You don't need to encounter each vehicle first.\n"
            "It looks up vehicle and weapon names, including individual weapon variants.\n"
            "Some names may still appear as IDs or short labels. If your list still\n"
            "looks short after the scan, report the count in issue #24.\n"
            "Discoveries stay beside settings.txt. Find Song learns from local playback.\n"
            "Vehicle drawings illustrate the general type. Keep local lists and caches\n"
            "out of reports and releases.\n\n"
        )
    return (
        "========================================================================\n"
        "  MKTrainerVI - Free, open-source single-player trainer\n"
        "========================================================================\n"
        "Customize vehicles, save outfits, build scenes and play your own music\n"
        "with Custom Radio. Open the menu with F11 or RB/R1 + D-pad Left.\n\n"
        "For offline single-player use only. This is a Windows DLL. Use it only\n"
        "with a lawfully obtained copy on an officially supported platform where\n"
        "modding is permitted. Check the platform and mod guidelines first.\n"
        "  https://www.rockstargames.com/VI\n"
        "  https://www.rockstargames.com/community-resources/mod-guidelines\n"
        "Remove the trainer before online play. It cannot verify offline status.\n"
        "MKTrainerVI includes no game or launcher. Rockstar Games and Take-Two\n"
        "Interactive do not sponsor or endorse this independent project.\n\n"
        f"Source:  {SOURCE_URL}\n"
        "License: GPL-3.0-or-later (see LICENSE in this folder)\n"
        "Notices: NOTICE & THIRD_PARTY_NOTICES.md\n"
        "Credits: worldsmith by worldsmithh, Kerosene, openrage and gtadb.org.\n"
        "For a rights concern, identify the affected file or release at\n"
        f"{SOURCE_URL}/issues/new. Do not upload game files or private details.\n\n"
        + note
        + """See changelog.txt for what changed in this version.

------------------------------------------------------------------------
QUICK INSTALL (MKTrainer-Setup.cmd)
------------------------------------------------------------------------
  1. Back up your saves and close the game (a running game locks the DLL).
  2. Keep mktrainervi.dll, MKTrainer-Setup.cmd, and MKTrainer-Remove.cmd
     in the same folder, then double-click MKTrainer-Setup.cmd.
  3. Setup copies and verifies the DLL for every compatible installation
     it finds. To install in just one folder, use Manual Install below.

  Notes:
  - Setup can create mods\\ inside an existing installation. To include a
    portable installation as well, run this with its folder path.
      MKTrainer-Setup.cmd "E:\\Games\\Portable"
  - Where required, setup enables mod loading and backs up the existing
    settings file once. It leaves saves and caches alone.
  - Run MKTrainer-Remove.cmd to remove the DLL while keeping your settings
    and caches. Include the same optional path for a portable installation.
      MKTrainer-Remove.cmd "E:\\Games\\Portable"
"""
        + spawn
        + """

  If setup reports [!] or finds nothing (game open, read-only folder, or
  custom location), follow the manual steps below.

------------------------------------------------------------------------
MANUAL INSTALL (one copy per launcher)
------------------------------------------------------------------------
  1. Find the active mods\\ folder in the launcher settings. For portable
     installations, check beside the executable or next to its bin\\ folder.
  2. Copy mktrainervi.dll into that folder. Keep only one copy across
     all folders the same installation loads.
  3. Enable mod loading, start the game and press F11 or RB/R1 + D-pad Left.

------------------------------------------------------------------------
CONTROLS (saved in mods\\mktrainervi\\settings.txt)
------------------------------------------------------------------------
  Gameplay hotkeys (menu closed, game focused; rebind under Settings > Hotkeys):
    F11   Open / close menu (with a prompt visible, jumps straight to it)
    F6    Prompt Action (F4 when F6 is reserved)
    F5    First Person  (F3 when F5 is reserved)
    Off   Quick Menu opens Favourites directly (bind under Hotkeys)
    Off   38 optional quick-binds grouped into 6 submenus (Player & Movement,
          Camera & World, Vehicles, Teleport, Police & Combat, Radio):
          God Mode, Heal, Armor, Noclip, Fly (Jetpack), Switch Jason / Lucia,
          Free Camera, Hide HUD, Ghost Observer, ESP, Slow Motion, Skip
          Checkpoint, Repair Vehicle, Flip Upright, Boost Forward, Summon Personal
          Vehicle, Bring Nearest Vehicle, Warp Into Last Spawn, Autopilot,
          Teleport to Waypoint / Objective, Forward (adjustable), Nuke Waypoint,
          Clear / Never Wanted, Instant Escape, Give Weapons, Infinite Ammo,
          No Reload, Kill Nearby NPCs, Ignite Nearby NPCs, Clear Area, Next / Previous Song,
          Next / Previous Station, Radio On / Off, Save Current Track.
          Press Enter to capture any key or Ctrl/Shift/Alt combo; Left/Right
          cycles F1-F12; Bksp clears an optional bind.

  Settings > About > Default Hotkeys shows the default keys for First
  Person and Prompt Action, in that order. Check Settings > Hotkeys for
  your current bindings.

  Controller (on by default; toggle in Settings > Input & Controls > Controller):
    Works with Xbox, PlayStation (DualSense/DS4 USB & BT), Switch Pro /
    8BitDo, licensed & generic HID pads via GameInput, XInput & Direct HID.
    Menu navigation buttons (D-pad, A/B/X/Y, LB/RB) are masked from the game
    while the pad drives the menu; use Settings > Input & Controls > Use Controller Now
    to hand an open menu to pad. Hold a clean D-pad direction to repeat through
    lists, sliders, or the controller text picker.
    In Weapon List search, press Up or Down to focus results and Left to edit
    the search again. Press Right twice on a result to allow replacement if full.
    Settings > Appearance > Button Icons saves your label preference. Auto follows
    the active pad, including Nintendo layouts. PC shows keyboard hints
    that change with the selected row.
    PlayStation shows shapes and Xbox shows letters. Button assignments stay
    the same. Press A / Cross or B / Circle to close the First-Time Help card.
    Nintendo: B selects, A goes back, Y pins and X searches or renames.
    R1/RB + D-pad Left   Open / close menu
    D-pad Up / Down      Move rows (hold to scroll)
    D-pad Right          Open, run or increase a value
    A / Cross            Select
    D-pad Left           Go back or decrease a value
    B / Circle           Back or cancel
    X / Square           Pin or unpin a favourite (Add in text picker)
    Y / Triangle         Search or rename a saved slot (Delete in text picker)
    L1/LB / R1/RB        Jump 10 rows or reorder Favourites
    R1/RB + D-pad Down   Toggle First Person (menu closed)

  Menu navigation (arrows, or Numpad 8/2/4/6/5 for Up/Down/Left/Right/Enter):
    Up / Down    Previous / next row (wraps)
    Left         Back · previous slider value · previous F-key on hotkeys
    Right        Open / run · next slider value · next F-key · save slot
    Enter        Run · start hotkey capture · teleport/spawn saved slot
    Q or X/Square  Pin or unpin a favourite. PgUp/PgDn reorder in Favourites.
    Bksp         Back one page (never edits sliders or hotkeys)
    PgUp / PgDn  Reorder Favourites or jump 10 rows   |   Home / End: first / last row
    Tab          Search the current catalog or all sections, or rename a saved slot.
                 Try "Lucia lock level" or "Jason snapshots" from the main
                 menu to open that character's fitness editor.
    Esc          Close search, cancel rename, or cancel hotkey capture
    Alt + Mouse  Hold Alt in the open menu to hover, scroll with the mouse wheel,
                 left-click rows (or the left/right half of a slider bar to step),
                 and right-click anywhere on the card (or click Back) to go back
                 (temporarily releases the cursor lock on supported setups)

  Pause Gameplay Hotkeys leaves the menu and Favourites available.
  Favourites holds 32 entries. Saved Vehicles and Saved Outfits (experimental)
  have ten slots each. Saved Vehicles also record uniform Paint Studio colour
  and finish (mixed paint, extras and some parts may still differ). Use the same outfit model.

  World > Scene Editor (Experimental):
    Add Prop / Add Building places a frozen object at the camera target.
    Props and buildings appear as you explore. Unknown objects show dimensions
    and a short ID. Optional labels go in world-names.txt beside settings.txt.
    Use one lowercase model name per line, then restart. Use only names
    you have permission to use.
    You can use the menu without downloading lists or extracting game files.
    Object Transform > Carry with Camera moves it with your aim. Reopen the menu
    to place, or press Esc to cancel. Left / Right fine-tunes transforms.
    Scene Library saves ten slots beside settings.txt. Tab renames a slot.
    Save before unloading. Scene files contain models and transforms only.

  Noclip, Jetpack & Free Camera (menu closed; speed starts at Normal):
    W/S/A/D move, Space up, Ctrl down, Shift 3x boost.
    PgUp (or RB alone): faster. PgDn (or LB alone): slower.
    Jetpack is experimental and can be choppy. It is inactive in vehicles and while Noclip is on. Free Camera moves
    slower, aims with the mouse, and freezes your character until turned off.

------------------------------------------------------------------------
CUSTOM RADIO SETUP (EXPERIMENTAL)
------------------------------------------------------------------------
  Press F11 and open Radio > Custom Radio to choose a source.

  Spotify Desktop
    1. Play a song on this PC in the Spotify desktop app so it appears in
       the Windows volume mixer.
    2. In Windows 11, open Settings > System > Sound > Volume mixer.
       Under Apps, expand Spotify and change its Output device to an
       unused monitor audio output or a virtual audio cable. You can also
       use EarTrumpet. Keep your usual speakers or headphones as the
       Windows default so you only hear the in-game audio through them.
    3. If you hear music from the monitor, mute the monitor or set its
       volume to 0%. Keep Spotify unmuted and set its in-app volume to
       roughly 80-100%.
    4. Set Source to Spotify and tune the in-game radio to WKTT (or enable
       Headphones Mode to listen on foot and across vehicles in direct stereo).
       Optional Spotify Alt-Tab Pause pauses Spotify when you switch away from
       the game and resumes when you return. If playback status is unknown,
       including in the tray, the trainer mutes Spotify while checking again.
       The track may keep advancing.
    5. Open Radio > Custom Radio > Equalizer for a 10-band stereo equalizer
       with presets (Flat, Bass Boost, Club, Vocal, Night Drive, Treble, Custom).

    When you switch away from Spotify or close the game normally, the
    trainer tries to unmute Spotify and reset its Windows volume mixer
    level to 100%. If the game crashes or you force it to close, you
    may need to reset Spotify in the mixer yourself.

    Spotify's in-app volume and output device stay unchanged. To listen
    through your usual speakers or headphones again, switch Spotify's
    Output device back to Default.

  Local music files
    1. Open Radio > Custom Radio, set Source to Local Folder, and select
       Open Music Folder to open mods\\mktrainervi\\music\\ in File Explorer
       (created automatically if needed). Drop in MP3, FLAC, WAV, M4A, AAC or WMA files.
    2. To use an existing music library, select Choose Music Folder to pick a
       folder from the Windows dialog (saves and rescans automatically). Turn on
       Subfolders if your tracks are in artist or album folders.
    3. Check Status to confirm loaded tracks (or Spotify Desktop detection), then
       tune the in-game radio to WKTT. Use Rescan Folder after adding or
       removing files while the game is running.

    You can also set custom_radio_folder=D:\\My Music manually in
    mods\\mktrainervi\\settings.txt.

------------------------------------------------------------------------
FAVOURITES, ACTIVE EFFECTS AND 11 MENU SECTIONS
------------------------------------------------------------------------
  - Active Effects  View active toggles and overrides on the main menu and
                    turn them off individually. Turn Off All Cheats, Reveal Map
                    and Complete Mission require two separate presses on the
                    same row. Moving away or closing the menu cancels the prompt.
  - Player       God Mode and Heal (you and partner), Armor, Regen, Stamina, Focus, Breath, Strength,
                 No Ragdoll, Protections, Movement (Run Speed, Noclip, Jetpack),
                 Camera & HUD (First Person, Free Camera, Hide HUD, Ghost)
  - Character    Switch Jason/Lucia, Play as Nearest NPC, Restore Original
                 Character, Save Guard While Morphed (blocks morphing during
                 saves and tries to return on foot before a queued autosave
                 starts. It cannot delay saves. Return manually before saving),
                 Character Models,
                 Wardrobe (Saved Outfits with clipboard share codes and
                 Character Look), Body, Fitness & Stats, Condition,
                 Identity & Profiles. Back up first. Fitness & Stats and Body
                 edits are experimental and can persist in saves.
                 Pick a character and use Left / Right to preview Strength,
                 Cardio, Focus or a Quick Preset. Review Changes is optional.
                 Select Apply Changes twice on the same page to confirm.
                 Points, Workouts & Locks includes Strength Tracking and
                 Cardio Tracking. New Points shows actual gains. Review Bonus
                 previews extra points for gains you confirm you earned.
                 Saved Level Presets stores levels only. Snapshots, History
                 & Checks includes temporary snapshots, the last five manual
                 edits and Consistency Check. Reset Everything stops
                 controls without restoring old progress. If an edit may
                 be partial, do not save. Reload a known good save.
                 Criminal Profile (experimental) lets you preview a score
                 and select Apply Profile twice to set it. You can also
                 clear Irredeemable, block future locks or hold a tier.
                 Natural stops controls and keeps current values. Back up
                 first and check a separate save with the trainer disabled.
  - Vehicles     Repair Vehicle, Flip Upright, Spawn Vehicle with Police looks and previews,
                 Saved Vehicles (clipboard codes, skips unsupported parts),
                 Bring, Warp, Lock, No Key Needed,
                 Garage, Customization (experimental Parts & Liveries and Paint Studio with
                 Live Preview on scroll and Restore Original Paint; auto-loads the
                 current vehicle, Enter keeps or Back reverts), Performance & Repair, Speed
                 Controls, Vehicle Controls (Autopilot, Engine, Lights, Doors,
                 Hazards, Speedometer), Spawned Vehicles (delete)
                 Call Vehicle from Garage delivers a temporary copy. Your active
                 car and stored record stay in place. Automatic parking is disabled.
                 Keep a separate save before using Remove Owned Car. Check the
                 car and row number before confirming. Removal is permanent
                 and can stop partway through.
  - Teleport     Waypoint, Objective, Known Locations, 10 Saved Positions,
                 Teleport History, Undo Last Teleport, Pause-Safe Teleport
                 (defers teleports triggered while paused until gameplay resumes),
                 Teleport Forward, Forward Distance, Teleport Up 20m, Nuke Waypoint
                 Waypoint, Objective and Known Locations wait for stable ground.
                 Distant trips can take a few seconds. Stay in the same vehicle
                 or on foot while the destination loads. If no stable ground is
                 found, you stay where you are.
  - Weapons      Weapon List (130 experimental unique variants; Enter keeps
                 other weapons, Right twice replaces if full), Give Weapons,
                 Loadouts (presets + save carried base weapons + Undo Last Loadout
                 on the same character. Retry if the restore is unconfirmed),
                 Infinite Ammo, No Reload, Incendiary & Explosive Ammo, Weapons Anywhere
  - Police       Clear / +1 / Max / Never Wanted, Instant Escape, Heat,
                 Police Behaviour, Suspect Settings
  - Money        Wallet & Bank, Fill Wallet, No Wallet Limit, Add to Bank,
                 Add Exact Amount to Bank, Fill Bank, Empty Bank.
                 Experimental deposits may fail or disappear after reloading.
  - World        Weather & Time (Mission-Safe Weather defers changes during
                 detected missions and cutscenes, Time of Day,
                 Hour, Minute, Sync to PC Clock, Date, Time Flow, Freeze Time,
                 Slow Motion, Rain, Visual Mood & Mood Strength, Distant Lights
                 Blackout, Sea State, Lightning), Population, Chaos (Riot,
                 Killable Story NPCs, Ignite Nearby NPCs with 5-100 m range),
                 ESP with Chams (Experimental), Unlock Nearby Doors
                 (scripted locks may remain), Scene Editor
                 (with clipboard share codes), Props, Buildings, Story & Missions
                 (Complete Mission is experimental: save first, confirm twice),
                 Reveal Map (permanent, confirm twice). Some object and part names
                 are incomplete. Use Skip Checkpoint once the objective settles.
                 If it changes or the input expires, press again. Auto-Skip
                 Checkpoint on Fail stops sending input when play resumes.
  - NPCs         Quick Pick, NPC Model, Spawn Count, Spawn NPC, Spawn Enemies,
                 Saved NPCs, Copy Nearest NPC, NPC Inspector (NPC Clothes
                 Catalog), Nearby NPCs, Nearby Outfits, Crowd Outfits,
                 Bodyguards, Scenarios, Delete Spawned NPCs
  - Radio        Station, Now Playing, Duration, Find Song, Playback, Stations,
                 Music Library (Saved Tracks, Save Current Track), Custom Radio
                 (Experimental: Local Folder, Spotify Desktop, Headphones Mode,
                 10-Band Equalizer, Spotify Alt-Tab Pause), Radio On / Off,
                 Radio with Engine Off (on by default), Jam Style and supported
                 WKTT world stereos. Jam Style pauses the animation while you use
                 the in-game phone.
  - Settings     Language (17 built-in), Appearance (Theme, Menu Position,
                 Menu Scale, Menu Opacity, Button Icons, Row Descriptions,
                 Copy/Import Theme Code), Input & Controls (Controller, Use Controller
                 Now, Alt + Mouse, Gameplay Prompts, First-Time Help), Hotkeys (42 total),
                 Recording & Privacy (Streamer Mode, Clean Recording Mode),
                 About, Turn Off All Cheats, Reset Everything, Unload MKTrainerVI
                 (plus an Update row when a newer GitHub release is detected)

Share codes
  Vehicle, outfit and scene codes include saved names. Scene codes also include
  in-game object positions. Check names before sharing. Copying a code puts it
  on your clipboard. The trainer does not post it for you.

FAQ
  Which potential fixes still need in-game confirmation?
    If these problems recur, report them at https://github.com/mikakod/MKTrainerVI/issues
    using the issue numbers below.

    #4   A mission says you left a passenger behind after a waypoint teleport.
         Include the mission, current objective and whether the passenger
         stayed in your vehicle.
    #20  Skip Checkpoint stalls progress or Complete Mission does nothing
         after two presses. Include the option, mission, objective and any
         trainer message. Keep a separate save before trying either option.
         Complete Mission is experimental. A mission pass is permanent.
    #21  Your character jitters in a vehicle. Include the model, whether you
         were parked or driving and whether you had the phone out.

    Crashes while driving spawned cars (#22) are still under investigation.
    Please report the car, features in use and time spent driving before
    the crash.

  Why is my HUD visible again?
    Hide HUD lasts for the current session only.

  Why does first person return after I switch it off or close the phone?
    The phone can temporarily show third person. If the camera briefly switches
    to third person and back after you turn First Person off, check your
    launcher for separate camera settings. With the phone closed,
    turn off both First Person options under Player > Camera & HUD and disable
    first person in your layer. Open and close the phone again on foot. If the
    view stays in third person, enable first person in just one place.

  How do I use first person only in vehicles?
    Leave First Person off and First Person in Vehicles on before getting in.
    If you were already in first person, getting out keeps that view.

  Why does the menu work but gameplay shortcuts don't?
    Check Settings > Hotkeys > Pause Gameplay Hotkeys and your assigned keys.

  How do I open Favourites directly?
    Pin an action, page or saved slot with Q or X / Square. Assign a key under
    Settings > Hotkeys > Quick Menu to open and close Favourites.

  Can I use Chams with ESP boxes?
    In single-player story mode, turn on World > ESP > Chams. Choose People
    for boxes or set Mode to Off for silhouettes alone. Chams Targets
    defaults to Partner & Enemies and remembers your selection. Choose All
    NPCs to include pedestrians, Enemies & Police to include neutral
    officers alongside enemies or Enemies for hostiles only. Chams highlights
    up to six living human NPCs within ESP Range. Your own character stays
    unmarked.
    Partner Only highlights Lucia when you play as Jason and Jason when you
    play as Lucia. If your partner is unavailable or out of range, no
    silhouette appears. Set ESP Mode to Off to hide boxes and labels too.
    Partner & Enemies highlights your partner and hostile NPCs, including
    hostile police. Neutral pedestrians and officers stay unmarked. If your
    partner is away, you still see enemies.
    With All NPCs or Partner & Enemies, your partner gets priority. Lucia
    appears in Neon Magenta and Jason in Ocean Teal. Behind cover, Lucia
    shifts to violet and Jason to blue. Visible and Behind Wall colours
    apply to everyone else. Both brightness settings also apply to your
    partner. Use 0% to hide either part.
    Turn on Chams Emission for a soft glow. Emission Strength runs from 0%
    to 100% in 10% steps. Emission starts off, with strength set to 60%.
    At 0% the glow disappears and the silhouette stays visible.
    Chams shares the ESP scan and adjusts its refresh rate to the cost of
    drawing each frame. Silhouettes follow movement between pose and cover
    checks. Cover is approximate. A highlight doesn't guarantee a clear shot.

  Why do prompts and ESP disappear when I close the menu?
    Reopen the menu and turn off Settings > Recording & Privacy > Clean Recording Mode. If only
    prompts are missing, check Settings > Input & Controls > Gameplay Prompts too.

  Why are some menu items still in English?
    Labels without a translation use English. Vehicle search examples keep
    English terms like plane and bike because the search recognizes them.
    Change languages under Settings > Language without restarting the game.

Note: Back up your saves before experimenting. MKTrainerVI verifies the host
executable before attaching and stays inactive on unsupported builds.
"""
    )


def package(
    *,
    workdir: pathlib.Path,
    out: pathlib.Path,
    channel: str = "public",
    shipped: bool = True,
    data: pathlib.Path | None = None,
    vehicles: pathlib.Path | None = None,
    vehicle_names: pathlib.Path | None = None,
    install: bool | None = None,
    mods: list[pathlib.Path] | None = None,
    workspace_tools: pathlib.Path | None = None,
) -> pathlib.Path:
    """Build one release folder + zip. Returns path to mktrainervi.dll."""
    workdir = workdir.resolve()
    channel = channel.lower().strip()
    if channel != "public":
        raise SystemExit("This checkout only packages Public builds")

    tools_dir = workspace_tools or (workdir / "tools")
    if not (workdir / "Cargo.toml").is_file():
        raise SystemExit(f"{workdir}: missing Cargo.toml")

    if channel == "public":
        if not shipped or any(x is not None for x in (data, vehicles, vehicle_names)):
            raise SystemExit("Public packages accept only the reviewed resources/shipped files")
        if install:
            raise SystemExit("refusing to auto-install a Public package")
        try:
            release_check.check_tree(workdir)
        except (OSError, ValueError) as error:
            raise SystemExit(f"PUBLIC PACKAGE BLOCKED - {error}") from error
        # Prefer the workspace registry (mirrors omit private_features.py).
        ws_tools = pathlib.Path(__file__).resolve().parent
        scan_tools = ws_tools if (ws_tools / "private_features.py").is_file() else tools_dir
        bad = scan_private_leftovers(workdir, scan_tools)
        if bad:
            print("PUBLIC PACKAGE BLOCKED — private-feature leftovers:", file=sys.stderr)
            for b in bad:
                print(" ", b, file=sys.stderr)
            raise SystemExit(1)

    target = workdir / "target" / f"package-{channel}"
    env = dict(os.environ)
    if channel == "public":
        # build.rs also recognizes overrides independently of package options.
        for key in ("MK_DATA", "MK_VEHICLE_CACHE", "MK_VEHICLES", "MK_TRANSLATIONS", "MK_CORE"):
            env.pop(key, None)
    features = ["shipped"]

    def cargo(*args, **extra):
        subprocess.run(
            ["cargo", "build", "--release", "--locked", "--target-dir", str(target), *args],
            cwd=workdir,
            check=True,
            env=dict(env, **extra),
        )

    print(f"package [{channel}] from {workdir}")
    cargo("-p", "mktrainervi-core", "--no-default-features", "--features", ",".join(features))
    core = target / "release" / "mktrainervi_core.dll"
    cargo("-p", "mktrainervi", "--features", "embed", MK_CORE=str(core))

    ver = "0.0.0"
    for line in (workdir / "Cargo.toml").read_text(encoding="utf-8").splitlines():
        if line.startswith('version = "'):
            ver = line.split('"', 2)[1]
            break
    git = subprocess.run(
        ["git", "rev-parse", "--short", "HEAD"],
        cwd=workdir,
        capture_output=True,
        text=True,
    )
    commit = git.stdout.strip() if git.returncode == 0 else ""
    date = datetime.date.today().isoformat()
    # Release builds keep the standard folder name.
    if shipped or vehicles is not None:
        name = f"MKTrainerV{ver}"
    else:
        name = f"mktrainervi-{date}-{commit}" if commit else f"mktrainervi-{date}"

    # Reject the build before replacing any existing standalone download.
    binary = (target / "release" / "mktrainervi.dll").read_bytes()
    if channel == "public":
        release_check.check_tree(workdir)
        release_check.check_binary(binary, core.read_bytes())
        pf = _load_private_features(scan_tools)
        if pf:
            for marker in pf.all_leftover_needles():
                if any(marker.encode(enc) in binary for enc in ("utf-8", "utf-16-le")):
                    raise SystemExit(f"PUBLIC PACKAGE BLOCKED - private marker in DLL: {marker}")

    out = out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    d = out / name
    shutil.rmtree(d, ignore_errors=True)
    d.mkdir(parents=True)
    (d / "mktrainervi.dll").write_bytes(binary)
    for extra in release_check.NOTICES:
        src = workdir / extra
        if not src.is_file():
            raise SystemExit(f"{src}: missing (the release must carry its license and notices)")
        shutil.copy2(src, d / extra)
    (d / "README.txt").write_text(
        readme_body(shipped=shipped, vehicles=vehicles is not None),
        encoding="utf-8",
        newline="\n",
    )
    CRLF = "\r\n"
    for script in ("MKTrainer-Setup.cmd", "MKTrainer-Remove.cmd"):
        src = workdir / "tools" / script
        if not src.is_file():
            raise SystemExit(f"{src}: missing")
        lines = src.read_text(encoding="utf-8").splitlines()
        (d / script).write_bytes((CRLF.join(lines) + CRLF).encode("ascii"))
    changes = workdir / "changelog.txt"
    if not changes.is_file():
        raise SystemExit("changelog.txt is missing")
    (d / "changelog.txt").write_bytes(
        (CRLF.join(changes.read_text(encoding="utf-8").splitlines()) + CRLF).encode("utf-8")
    )
    # Channel marker for humans / automation.
    (d / "CHANNEL.txt").write_text(
        f"{channel}\n",
        encoding="utf-8",
        newline="\n",
    )
    dll = d / "mktrainervi.dll"
    # Avoid replacing a known ZIP with an incomplete or rejected archive.
    with tempfile.TemporaryDirectory(dir=out) as stage:
        built = pathlib.Path(shutil.make_archive(str(pathlib.Path(stage) / name), "zip", d))
        if channel == "public":
            release_check.check_zip(built, d)
        zip_path = built.replace(out / (name + ".zip"))
    print(f"{dll} ({dll.stat().st_size // 1024} KB), {zip_path}")

    return dll


def main(argv: list[str] | None = None) -> int:
    repo = pathlib.Path(__file__).resolve().parents[1]
    ap = argparse.ArgumentParser(description="Package a single-DLL MKTrainerVI release.")
    ap.set_defaults(data=None, vehicles=None, vehicle_names=None, install=False)
    ap.add_argument("--shipped", action="store_true", default=True, help="embed resources/shipped (default)")
    ap.add_argument("--channel", choices=("public",), default="public")
    ap.add_argument(
        "--workdir",
        type=pathlib.Path,
        default=None,
        help="trainer tree to build (default: this repository's root)",
    )
    ap.add_argument("--no-install", action="store_true", help="do not copy DLL into mods folders")
    ap.add_argument(
        "out",
        nargs="?",
        type=pathlib.Path,
        default=None,
        help="output directory (default: dist under this repository)",
    )
    a = ap.parse_args(argv)

    if a.workdir is None:
        a.workdir = repo
    if a.out is None:
        a.out = repo / "dist"
    install: bool | None
    if a.no_install:
        install = False
    elif a.install:
        install = True
    else:
        install = None

    package(
        workdir=a.workdir,
        out=a.out,
        channel=a.channel,
        shipped=a.shipped,
        data=a.data,
        vehicles=a.vehicles,
        vehicle_names=a.vehicle_names,
        install=install,
        workspace_tools=pathlib.Path(__file__).resolve().parent,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
