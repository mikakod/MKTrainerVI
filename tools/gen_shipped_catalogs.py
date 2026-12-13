"""Convert Kerosene animation/wardrobe embeds into resources/shipped text catalogs.

Radio harvest: set MK_MODS_DIR to the game's mods\\mktrainervi folder before
running, e.g. `set MK_MODS_DIR=%LOCALAPPDATA%\\larp\\mods\\mktrainervi`.
"""
from __future__ import annotations

import os
import pathlib
import re
import shutil

ROOT = pathlib.Path(__file__).resolve().parents[1]
KER = ROOT / "research" / "Kerosene-0.10.2-alpha" / "src"
SHIP = ROOT / "resources" / "shipped"


def gen_scenarios() -> None:
    inc = (KER / "animations_data.inc").read_text(encoding="utf-8", errors="replace")
    gm = re.search(r"kGroups\[\] = \{(.*?)\};", inc, re.S)
    if not gm:
        raise SystemExit("animations_data.inc: no kGroups")
    groups = re.findall(r'"([^"]+)"', gm.group(1))
    anims = re.findall(r"\{(0x[0-9A-Fa-f]+)u,\s*(\d+),\s*\"([^\"]*)\"\}", inc)
    out = [
        "# MKTrainerVI scenarios: hash groupIdx name (from Kerosene animations_data, MIT)",
        "# Groups: " + " | ".join(f"{i}:{g}" for i, g in enumerate(groups)),
    ]
    for h, gi, name in anims:
        out.append(f"{h[2:].lower()} {gi} {name}")
    path = SHIP / "scenarios.txt"
    path.write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"scenarios: {len(anims)} anims, {len(groups)} groups -> {path.name} ({path.stat().st_size})")


def gen_clothes() -> None:
    winc = (KER / "wardrobe_catalog.inc").read_text(encoding="utf-8", errors="replace")
    names_m = re.search(r"static const char\* const kStr\[\] = \{(.*?)\};", winc, re.S)
    if not names_m:
        raise SystemExit("wardrobe_catalog.inc: no kStr")
    names = re.findall(r'"((?:\\.|[^"\\])*)"', names_m.group(1))
    cm = re.search(r"static const CatCategory kCats\[\] = \{(.*?)\};", winc, re.S)
    if not cm:
        raise SystemExit("wardrobe_catalog.inc: no kCats")
    cats = re.findall(r'\{\s*"([^"]+)"\s*,\s*(\d+)\s*\}', cm.group(1))
    items = re.findall(r"\{(0x[0-9A-Fa-f]+)u,\s*(\d+),\s*(\d+),\s*(\d+),\s*(\d+)\}", winc)
    out = [
        "# MKTrainerVI clothes catalog: id hex | cat | nameIdx | variantIdx | gender (0 any 1 male 2 female)",
        "# From Kerosene wardrobe_catalog (MIT).",
        "# CATS " + "|".join(c[0] for c in cats),
        f"# NAMES_COUNT {len(names)}",
    ]
    for n in names:
        out.append("N " + n.replace("\n", " ").replace("\r", " "))
    for h, cat, ni, vi, g in items:
        out.append(f"{h[2:].lower()} {cat} {ni} {vi} {g}")
    path = SHIP / "clothes.catalog.txt"
    path.write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"clothes: {len(items)} items, {len(cats)} cats, {len(names)} names -> {path.name} ({path.stat().st_size})")


def copy_radio() -> None:
    """Fold a live radio harvest into resources/shipped (Kerosene has none)."""
    mods_dir = os.environ.get("MK_MODS_DIR")
    if not mods_dir:
        print("skip radio harvest: set MK_MODS_DIR to the mods\\mktrainervi folder")
        return
    for name in ("songs.cache.txt", "radio_songs.txt"):
        src = pathlib.Path(mods_dir) / name
        if not src.is_file():
            print(f"skip {name}: not found at {src}")
            continue
        dst = SHIP / name
        shutil.copy2(src, dst)
        rows = sum(
            1
            for line in dst.read_text(encoding="utf-8", errors="replace").splitlines()
            if line.strip() and not line.lstrip().startswith("#")
        )
        print(f"copied {name}: {rows} rows ({dst.stat().st_size} bytes)")


def copy_world_models() -> None:
    """Fold a live props/buildings harvest into resources/shipped."""
    mods_dir = os.environ.get("MK_MODS_DIR")
    if not mods_dir:
        print("skip world-model harvest: set MK_MODS_DIR to the mods\\mktrainervi folder")
        return
    for name in ("props.cache.txt", "buildings.cache.txt"):
        src = pathlib.Path(mods_dir) / name
        if not src.is_file():
            print(f"skip {name}: not found at {src}")
            continue
        dst = SHIP / name
        shutil.copy2(src, dst)
        rows = sum(
            1
            for line in dst.read_text(encoding="utf-8", errors="replace").splitlines()
            if line.strip() and not line.lstrip().startswith("#")
        )
        print(f"copied {name}: {rows} rows ({dst.stat().st_size} bytes)")


def main() -> None:
    SHIP.mkdir(parents=True, exist_ok=True)
    gen_scenarios()
    gen_clothes()
    copy_radio()
    copy_world_models()


if __name__ == "__main__":
    main()
