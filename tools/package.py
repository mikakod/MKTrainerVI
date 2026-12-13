"""Package a single-DLL MKTrainerVI release (embedded core + catalogs).

Default: builds a publishable Public release from this repository, embedding
resources/shipped (vehicles, peds, locations, clothes, scenarios, songs.cache /
radio_songs). Optional --data still embeds the full external prop/livery lists.
--vehicles overrides the shipped vehicle cache with a specific file.

Usage:
  python tools/package.py
  python tools/package.py --channel private --no-install
  python tools/package.py --channel private --workdir MKTrainer-Private
  python tools/package.py --channel public --workdir MKTrainer-Public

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
            "This build includes vehicle, ped, place, clothes, scenario, and radio song\n"
            "catalogs. Spawn Vehicle, People, Locations, and Find Song open with those\n"
            "lists; you do not have to discover everything in-game first.\n\n"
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
    Off   37 optional quick-binds grouped into 6 submenus (Player & Movement,
          Camera & World, Vehicles, Teleport, Police & Combat, Radio):
          God Mode, Heal, Armor, Noclip, Fly (Jetpack), Switch Jason / Lucia,
          Free Camera, Hide HUD, Ghost Observer, ESP, Slow Motion, Skip
          Checkpoint, Repair Car, Flip Upright, Boost Forward, Summon Personal
          Vehicle, Bring Nearest Vehicle, Warp Into Last Spawn, Autopilot,
          Teleport to Waypoint / Objective, Forward 50m, Nuke Waypoint,
          Clear / Never Wanted, Instant Escape, Give Weapons, Infinite Ammo,
          No Reload, Kill Nearby NPCs, Clear Area, Next / Previous Song,
          Next / Previous Station, Radio On / Off, Capture Current Track.
          Press Enter to capture any key or Ctrl/Shift/Alt combo; Left/Right
          cycles F1-F12; Bksp clears an optional bind.

  Controller (on by default; toggle in Settings > Controller):
    Works with Xbox, PlayStation (DualSense/DS4 USB & BT), Switch Pro /
    8BitDo, licensed & generic HID pads via GameInput, XInput & Direct HID.
    Menu navigation buttons are masked from the game while the pad drives
    the menu; use Settings > Engage Controller to hand an open menu to pad.
    R1/RB + D-pad Left   Open / close menu
    D-pad Up / Down      Navigate (hold to scroll); L1/LB + Up/Down jumps 10
    D-pad Right / A / X  Open, run, or increment slider
    D-pad Left / B / O   Back, or decrement slider
    Y / Triangle         Search
    R1/RB + D-pad Down   Toggle First Person (menu closed)

  Menu navigation (arrows, or Numpad 8/2/4/6/5 for Up/Down/Left/Right/Enter):
    Up / Down    Previous / next row (wraps)
    Left         Back · previous slider value · previous F-key on hotkeys
    Right        Open / run · next slider value · next F-key · save slot
    Enter        Run · start hotkey capture · teleport/spawn saved slot
    Bksp         Back one page (never edits sliders or hotkeys)
    PgUp / PgDn  Jump 10 rows   |   Home / End: first / last row
    Tab          Search current catalog or all sections; rename Saved Position
    Esc          Close search, cancel rename, or cancel hotkey capture
    Alt + Mouse  Hold Alt in the open menu to hover and left-click a row or
                 Back (automatically unlocks cursor on Vodka/Larp/Darner)

  Noclip, Jetpack & Free Camera (menu closed; speed starts at Normal):
    W/S/A/D move, Space up, Ctrl down, Shift 3x boost.
    PgUp (or RB alone): faster. PgDn (or LB alone): slower.
    Jetpack is inactive in vehicles and while Noclip is on. Free Camera moves
    slower, aims with the mouse, and freezes your character until turned off.

------------------------------------------------------------------------
MENU SECTIONS (11)
------------------------------------------------------------------------
  - Player       God Mode, Heal, Armor, Stamina, Focus, Regen, Run Speed (5x),
                 Super Strength, No Ragdoll, Protections, Movement (Noclip,
                 Fly Speed, Return to Start, Jetpack), Camera & HUD (First
                 Person, First Person in Vehicles, Free Cam, Hide HUD, Ghost)
  - Vehicles     Fix, Flip, Spawn Vehicle + Recents, Bring, Warp, Lock, Delete,
                 Garage (Summon, Claim, Remove Tracker), Tuning & Repair,
                 Customization, Controls (Autopilot, Engine, Lights, Doors,
                 Hazards, Speedometer)
  - Police       Clear / +1 / Max / Never Wanted, Instant Escape, Heat,
                 Wanted Difficulty, Random Cops, Frame Nearest, Police/All
                 Ignore, Suspect Stars & Lock
  - Teleport     Waypoint, Objective, Locations (Find Location + Recents +
                 browse by region), Nuke Waypoint, Forward 50m, Up 20m,
                 10 Named Saved Positions
  - Weapons      Give Weapons, Loadouts (presets + save carried), Infinite
                 Ammo, No Reload, Incendiary & Explosive Ammo, Weapons Anywhere
  - Money        Give Cash (Fill Wallet), Wallet & Bank, No Wallet Limit,
                 Fill / Empty Bank
  - World        Customizable ESP (modes, range, box/loot styles, themes,
                 labels), Atmosphere (weather, time, date, time flow, rain,
                 sea state, lightning, slow-mo), Population & Chaos, Props &
                 Buildings (auto-harvested, searchable), Riot, Killable Story
                 NPCs, Story skips
  - People       Quick Pick, Spawn Person (x1/10/20) + Recents, Enemies, Copy
                 Nearest, 10 Saved People, Bodyguards, Nearby People,
                 NPC Inspector, Scenarios
  - Character    Switch Jason/Lucia, Play as Nearest, Back to Yourself, Switch
                 Model (Vicki, Mandy), Clothes & Clothes Catalog (gender
                 filter), Body physics & shape, Condition, Relationship &
                 Criminal Profiles
  - Radio        Station, Now Playing, Duration, Custom Radio (Experimental),
                 Find Song, Playback (skip, restart, +/-15s, repeat), Stations
                 (step, skip 30s, freeze, nearest car radio), Library (Saved
                 Tracks, Capture), Radio On/Off, Mission Score & Stop Score
  - Settings     Controller, Engage Controller, Prompts, Alt + Mouse, Streamer
                 Mode, Clean Recording Mode, Menu Position, Theme (7 palettes),
                 Language (17 built-in, auto-detected), Hotkeys (40 across 6
                 submenus), About, Reset Everything, Unload MKTrainerVI

Note: Back up your saves before experimenting. MKTrainerVI verifies the host
executable before attaching and stays inactive on unsupported builds. Logs
are written to mods\\mktrainervi\\mktrainervi.log.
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
