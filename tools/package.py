"""Package a single-DLL MKTrainerVI release (embedded core + catalogs).

Default: builds a publishable Public release from this repository, embedding
resources/shipped (vehicles, peds, locations, clothes, scenarios, songs.cache /
radio_songs). Optional --data still embeds the full external prop/livery lists.
--vehicles overrides the shipped vehicle cache with a specific file.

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
import time

SOURCE_URL = "https://github.com/mikakod/MKTrainerVI"

LISTS = [
    "names.txt",
    "names2.txt",
    "props.txt",
    "property-names.tsv",
    "liveries.tsv",
    "unique-variants.tsv",
    "vehicle-presets.tsv",
    "ped-models.tsv",
    "weapon-models.txt",
]


def local_mods_folders() -> list[pathlib.Path]:
    """Mods folders of launchers that already exist; never creates a launcher home."""
    local = os.environ.get("LOCALAPPDATA")
    if not local:
        return []
    base = pathlib.Path(local)
    homes = [base / "darner", base / "larp", *sorted(base.glob("*victory"))]
    seen: set[pathlib.Path] = set()
    out: list[pathlib.Path] = []
    for home in homes:
        if not home.is_dir():
            continue
        mods = home / "mods"
        try:
            key = mods.resolve()
        except OSError:
            key = mods
        if key in seen:
            continue
        seen.add(key)
        out.append(mods)
    return out


_DARNER_MODS_LINE = re.compile(r"^\s*DARNER_(NO_)?MODS\s*=")
_DARNER_MODS_ON = re.compile(r"^\s*DARNER_MODS\s*=\s*1\s*$")
_DARNER_NO_MODS = re.compile(r"^\s*DARNER_NO_MODS\s*=")
_DARNER_V3 = re.compile(r"^DARNER_MENU_SETTINGS_VERSION=([3-9]|[1-9][0-9]+)\s*$")


def darner_mods_on(home: pathlib.Path) -> bool:
    """Turn an existing Darner home's mods folder on, the way Setup.cmd does.

    Only runs when that home already looks like Darner (settings or .darner-root).
    Keeps every other line and the file's line endings; backs the file up once.
    """
    settings = home / "darner-settings.txt"
    if not settings.is_file() and not (home / ".darner-root").is_file():
        return False
    try:
        text = (
            settings.read_bytes().decode("utf-8", "surrogateescape")
            if settings.is_file()
            else ""
        )
    except OSError:
        return False
    lines = text.replace("\r\n", "\n").split("\n")
    on = any(_DARNER_MODS_ON.match(line) for line in lines)
    bad = any(_DARNER_NO_MODS.match(line) for line in lines)
    if on and not bad:
        return True
    newline = "\r\n" if ("\r\n" in text or not text) else "\n"
    keep = [line for line in lines if not _DARNER_MODS_LINE.match(line)]
    while keep and not keep[-1].strip():
        keep.pop()
    if not text.strip():
        keep.insert(0, "DARNER_MENU_SETTINGS_VERSION=3")
    keep.append("DARNER_MODS=1")
    backup = home / "darner-settings.txt.mktrainervi-backup"
    try:
        if settings.is_file() and not backup.exists():
            shutil.copy2(settings, backup)
        settings.write_bytes(
            (newline.join(keep) + newline).encode("utf-8", "surrogateescape")
        )
    except OSError:
        return False
    return True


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
        if p.suffix.lower() not in {".rs", ".toml", ".md", ".txt", ".py", ".cmd"}:
            continue
        # Packaging/sync driver text may mention private features by name.
        if p.name in {
            "private_features.py",
            "sync_repos.py",
            "sync_public.py",
            "package_repos.py",
            "package.py",
        }:
            continue
        try:
            t = p.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        for n in needles:
            if n in t:
                bad.append(f"{p.relative_to(tree)}: {n}")
    for name in pf.private_source_basenames():
        hit = next(tree.rglob(name), None)
        if hit is not None and hit.is_file():
            bad.append(f"{hit.relative_to(tree)}: private source file present")
    return bad


def install_dll(src: pathlib.Path, dest: pathlib.Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    try:
        shutil.copy(src, dest)
        print(f"copied to {dest}")
        return
    except OSError as e:
        print(
            f"{dest} is in use ({e}); the running game keeps this copy until it restarts",
            file=sys.stderr,
        )
    old = dest.with_name("mktrainervi.dll.old")
    try:
        old.unlink(missing_ok=True)
    except OSError:
        pass
    try:
        dest.rename(old)
    except OSError as e:
        print(
            f"could not move {dest} aside ({e}). Waiting until it can be replaced. "
            "Close the game. Ctrl+C leaves the zip built.",
            file=sys.stderr,
        )
        while True:
            time.sleep(2)
            try:
                shutil.copy(src, dest)
                print(f"copied to {dest}")
                return
            except OSError:
                pass
    shutil.copy(src, dest)
    try:
        old.unlink(missing_ok=True)
    except OSError:
        pass
    print(f"copied to {dest}")


def readme_body(*, shipped: bool, vehicles: bool) -> str:
    note = ""
    spawn = (
        "  Start the game and press F11. The first time you open Spawn Vehicle, the\n"
        "  game is scanned and the result is saved in mods\\mktrainervi\\vehicles.cache.txt."
    )
    if shipped or vehicles:
        note = (
            "This build includes vehicle, ped, weapon, place, clothes, scenario, and radio song\n"
            "catalogs. Spawn Vehicle, NPC Model, Weapon List, Known Locations, and Find Song open\n"
            "with those lists; you do not have to discover everything in-game first.\n\n"
        )
        spawn = "  Start the game and press F11. Spawn / Find Song already include the shipped catalogs."
    return (
        "========================================================================\n"
        "  MKTrainerVI - In-Game Trainer & Script-Thread Mod Menu\n"
        "========================================================================\n"
        f"Source:  {SOURCE_URL}\n"
        "License: GPL-3.0-or-later (see LICENSE in this folder)\n"
        "Notices: NOTICE & THIRD_PARTY_NOTICES.md\n\n"
        + note
        + """See changelog.txt for what changed in this version.

------------------------------------------------------------------------
QUICK INSTALL (MKTrainer-Setup.cmd)
------------------------------------------------------------------------
  1. Back up your saves and close the game (a running game locks the DLL).
  2. Keep mktrainervi.dll, MKTrainer-Setup.cmd, and MKTrainer-Remove.cmd
     in the same folder, then double-click MKTrainer-Setup.cmd.
  3. Setup detects installed launchers and copies mktrainervi.dll into:
       - %LOCALAPPDATA%\\larp\\mods\\
       - %LOCALAPPDATA%\\darner\\mods\\      (also enables Darner's mods flag)
       - %LOCALAPPDATA%\\victory\\mods\\     (and revictory-style forks)
       - Vodka's configured launcher folder (from launcher-config.json)

  Notes:
  - A launcher that has never run is skipped (no launcher home is created).
  - For a portable launcher elsewhere, pass its folder:
      MKTrainer-Setup.cmd "E:\\path\\Larp"
  - Recent Darner (v2026-12-11+) loads mods\\ by default (DARNER_NO_MODS=1
    disables it). Older builds (~v2026.12.08) need DARNER_MODS=1 in
    darner-settings.txt; setup adds it safely and keeps a one-time backup
    at darner-settings.txt.mktrainervi-backup. Saves, caches, and logs are
    never touched.
  - MKTrainer-Remove.cmd removes mktrainervi.dll from those same folders
    (leaving mods\\mktrainervi\\ settings/logs/caches and darner-settings.txt
    intact). It also accepts a portable path:
      MKTrainer-Remove.cmd "E:\\path\\Larp"
"""
        + spawn
        + """

  If setup reports [!] or finds nothing (game open, read-only folder, or
  custom location), copy mktrainervi.dll manually using the table below.

------------------------------------------------------------------------
MANUAL INSTALL (one copy per launcher)
------------------------------------------------------------------------
  - Darner:  %DARNER_HOME%\\mods\\ when DARNER_HOME is set, otherwise the
             folder chosen in Darner's F1 menu or %LOCALAPPDATA%\\darner\\mods\\
  - Larp:    <Larp>\\mods\\ (beside the launcher, or beside bin\\) or
             %LOCALAPPDATA%\\larp\\mods\\
  - VIctory: %LOCALAPPDATA%\\victory\\mods\\ (or %LOCALAPPDATA%\\revictory\\mods\\)
  - Vodka:   <paths.larpExe folder in %APPDATA%\\app.skuza.vodka\\
             launcher-config.json>\\mods\\

------------------------------------------------------------------------
CONTROLS (saved in mods\\mktrainervi\\settings.txt)
------------------------------------------------------------------------
  Gameplay hotkeys (menu closed, game focused; rebind under Settings > Hotkeys):
    F11   Open / close menu (with a prompt visible, jumps straight to it)
    F6    Prompt Action (starts on F4 on Vodka, Larp, and Darner)
    F5    First Person  (starts on F3 on Vodka, Larp, and Darner)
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
    the active pad, including Nintendo layouts. PC keeps keyboard hints.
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
    Tab          Search current catalog or all sections; rename a position, vehicle, outfit or scene
    Esc          Close search, cancel rename, or cancel hotkey capture
    Alt + Mouse  Hold Alt in the open menu to hover, scroll with the mouse wheel,
                 left-click rows (or the left/right half of a slider bar to step),
                 and right-click anywhere on the card (or click Back) to go back
                 (automatically unlocks cursor on Vodka/Larp/Darner)

  Pause Gameplay Hotkeys leaves the menu and Favourites available.
  Favourites holds 32 entries. Saved Vehicles and Saved Outfits (experimental)
  have ten slots each. Saved Vehicles also record uniform Paint Studio colour
  and finish (mixed paint, extras and some parts may still differ). Use the same outfit model.

  World > Scene Editor (Experimental):
    Add Prop / Add Building places a frozen object at the camera target.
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
    4. Set Source to Spotify and tune the in-game radio to WKTT.

    To listen normally outside the game, switch Spotify's Output device
    back to Default.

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
                 Character, Character Models, Wardrobe (Saved Outfits and
                 Character Look), Body, Fitness & Stats, Condition,
                 Identity & Profiles. Fitness & Stats (experimental) includes
                 Strength, Cardio, Focus, physical attributes, named level
                 presets, session controls, snapshots and character comparison.
                 Edit History keeps five manual edits per lead this session.
                 Track New Points observes Strength or Cardio. Review Bonus
                 previews extra points for gains you confirm you earned.
                 Back up first. Training and Body edits can persist in saves.
                 Review changes and confirm twice. Reset Everything stops
                 controls without restoring old progress. If an edit may
                 be partial, do not save. Reload a known good save.
                 Criminal Profile (experimental) can change the score once,
                 clear Irredeemable, block future locks or hold a tier.
                 Natural stops controls and keeps current values. Back up
                 first and check a separate save with the trainer disabled.
  - Vehicles     Repair Vehicle, Flip Upright, Spawn Vehicle with Police looks and previews,
                 Saved Vehicles, Bring, Warp, Lock, No Key Needed, Garage, Customization
                 (experimental Parts & Liveries and Paint Studio; auto-loads the
                 current vehicle, Enter applies), Performance & Repair, Speed
                 Controls, Vehicle Controls (Autopilot, Engine, Lights, Doors,
                 Hazards, Speedometer), Spawned Vehicles (delete)
                 Call Vehicle from Garage delivers a temporary copy. Your active
                 car and stored record stay in place. Automatic parking is disabled.
                 Keep a separate save before using Remove Owned Car. Removal is
                 permanent and can stop partway through.
  - Teleport     Waypoint, Objective, Known Locations, 10 Saved Positions,
                 Teleport History, Undo Last Teleport, Teleport Forward,
                 Forward Distance, Teleport Up 20m, Nuke Waypoint
  - Weapons      Weapon List (130 experimental unique variants; Enter keeps
                 other weapons, Right twice replaces if full), Give Weapons,
                 Loadouts (presets + save carried base weapons), Infinite Ammo,
                 No Reload, Incendiary & Explosive Ammo, Weapons Anywhere
  - Police       Clear / +1 / Max / Never Wanted, Instant Escape, Heat,
                 Police Behaviour, Suspect Settings
  - Money        Wallet & Bank, Fill Wallet, No Wallet Limit, Add to Bank,
                 Add Exact Amount to Bank, Fill Bank, Empty Bank.
                 Experimental deposits may fail or disappear after reloading.
  - World        Weather & Time, Population, Chaos (Riot, Killable Story NPCs,
                 Ignite Nearby NPCs with 5-100 m range), ESP, Scene Editor,
                 Props, Buildings, Story & Missions (Complete Mission is
                 experimental: save first, confirm twice), Reveal Map
                 (permanent, confirm twice). Some object and part names
                 are incomplete.
  - NPCs         Quick Pick, NPC Model, Spawn Count, Spawn NPC, Spawn Enemies,
                 Saved NPCs, Copy Nearest NPC, NPC Inspector (NPC Clothes
                 Catalog), Nearby NPCs, Nearby Outfits, Crowd Outfits,
                 Bodyguards, Scenarios, Delete Spawned NPCs
  - Radio        Station, Now Playing, Duration, Find Song, Playback, Stations,
                 Music Library (Saved Tracks, Save Current Track), Custom Radio
                 (Experimental), Radio On / Off, Radio with Engine Off (on by
                 default), Jam Style and supported WKTT world stereos
  - Settings     Language (17 built-in), Appearance (Theme, Menu Position,
                 Menu Scale, Menu Opacity, Button Icons), Input & Controls (Controller, Use Controller
                 Now, Alt + Mouse, Gameplay Prompts, First-Time Help), Hotkeys (42 total),
                 Recording & Privacy (Streamer Mode, Clean Recording Mode),
                 About, Turn Off All Cheats, Reset Everything, Unload MKTrainerVI
                 (plus an Update row when a newer GitHub release is detected)

FAQ
  Why is my HUD visible again?
    Hide HUD lasts for the current session only.

  Why does first person return when I put the phone away?
    The phone can temporarily show third person. Vodka and other compatibility
    layers may also have their own first-person setting. With the phone closed,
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

  Why do prompts and ESP disappear when I close the menu?
    Reopen the menu and turn off Settings > Recording & Privacy > Clean Recording Mode. If only
    prompts are missing, check Settings > Input & Controls > Gameplay Prompts too.

  Why are some menu items still in English?
    Labels without a translation use English. You can change the language
    under Settings > Language without restarting the game.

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
    if channel not in {"private", "public"}:
        raise SystemExit(f"channel must be private or public, got {channel!r}")

    tools_dir = workspace_tools or (workdir / "tools")
    if not (workdir / "Cargo.toml").is_file():
        raise SystemExit(f"{workdir}: missing Cargo.toml")

    if channel == "public":
        # Prefer the workspace registry (mirrors omit private_features.py).
        ws_tools = pathlib.Path(__file__).resolve().parent
        scan_tools = ws_tools if (ws_tools / "private_features.py").is_file() else tools_dir
        bad = scan_private_leftovers(workdir, scan_tools)
        if bad:
            print("PUBLIC PACKAGE BLOCKED — private-feature leftovers:", file=sys.stderr)
            for b in bad:
                print(" ", b, file=sys.stderr)
            raise SystemExit(1)

    if data is None and vehicles is None and not shipped:
        raise SystemExit("pass --shipped (default), --data, or --vehicles")
    if data is not None:
        missing = [f for f in LISTS if not (data / f).is_file()]
        if missing:
            raise SystemExit(f"{data}: missing {', '.join(missing)}")
    names = vehicle_names or (workdir / "resources" / "shipped" / "vehicles.names.txt")
    if vehicles is not None:
        if not vehicles.is_file():
            raise SystemExit(f"{vehicles}: not a file")
        if not names.is_file():
            raise SystemExit(f"{names}: not a file (pass --vehicle-names)")

    if install is None:
        install = channel == "private"

    target = workdir / "target" / f"package-{channel}"
    if vehicles is not None and data is None:
        target = workdir / "target" / f"package-{channel}-vehicles"

    env = dict(os.environ)
    features: list[str] = []
    if shipped:
        features.append("shipped")
    if data is not None:
        env["MK_DATA"] = str(data.resolve())
        features.append("embed")
    if vehicles is not None:
        env["MK_VEHICLE_CACHE"] = str(vehicles.resolve())
        env["MK_VEHICLES"] = str(names.resolve())
        features.append("local_vehicles")

    def cargo(*args, **extra):
        subprocess.run(
            ["cargo", "build", "--release", "--target-dir", str(target), *args],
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
    # Shipped vehicle/ped catalogs are the normal release; no special folder suffix.
    if shipped or vehicles is not None:
        name = f"MKTrainerV{ver}"
    else:
        name = f"mktrainervi-{date}-{commit}" if commit else f"mktrainervi-{date}"

    out = out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    d = out / name
    shutil.rmtree(d, ignore_errors=True)
    d.mkdir(parents=True)
    shutil.copy(target / "release" / "mktrainervi.dll", d / "mktrainervi.dll")
    for extra in ("LICENSE", "THIRD_PARTY_NOTICES.md"):
        src = workdir / extra
        if not src.is_file():
            raise SystemExit(f"{src}: missing (the release must carry its license and notices)")
        shutil.copy2(src, d / extra)
    notice = workdir / "NOTICE"
    if notice.is_file():
        shutil.copy2(notice, d / "NOTICE")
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
    zip_path = shutil.make_archive(str(out / name), "zip", d)
    dll = d / "mktrainervi.dll"
    print(f"{dll} ({dll.stat().st_size // 1024} KB), {zip_path}")

    if install:
        if channel != "private":
            raise SystemExit("refusing to auto-install a non-private package into mods folders")
        for folder in mods if mods is not None else local_mods_folders():
            if not folder.as_posix().strip("/"):
                continue
            install_dll(dll, folder / "mktrainervi.dll")
            if darner_mods_on(folder.parent):
                print(f"darner: mods folder on ({folder.parent / 'darner-settings.txt'})")
    return dll


def main(argv: list[str] | None = None) -> int:
    repo = pathlib.Path(__file__).resolve().parents[1]
    ap = argparse.ArgumentParser(description="Package a single-DLL MKTrainerVI release.")
    ap.add_argument("--data", type=pathlib.Path, help="directory containing the external data lists")
    ap.add_argument("--vehicles", type=pathlib.Path, help="override: vehicles.cache.txt to embed")
    ap.add_argument("--vehicle-names", type=pathlib.Path, help="model<TAB>name table used with --vehicles")
    ap.add_argument("--shipped", action="store_true", default=True, help="embed resources/shipped (default)")
    ap.add_argument("--no-shipped", action="store_false", dest="shipped", help="do not embed shipped catalogs")
    ap.add_argument(
        "--channel",
        choices=("private", "public"),
        default="public",
        help="public (default, no private features, never installs) or private (full dev tree)",
    )
    ap.add_argument(
        "--workdir",
        type=pathlib.Path,
        default=None,
        help="trainer tree to build (default: this repository's root)",
    )
    ap.add_argument(
        "--install",
        action="store_true",
        default=None,
        help="copy DLL into local mods folders (default: on for private, off for public)",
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
