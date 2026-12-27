"""Verify the reviewed files in a Public checkout and its final ZIP."""
from __future__ import annotations

import hashlib
from pathlib import Path
import sys
import zipfile


# Paths relative to resources/. Only edit after reviewing the source, rights
# and actual diff of the replacement. Normalize text for Git CRLF checkouts.
RESOURCES = {
    "LogoBanner.png": "88cebf4321bbca8197e432d53347e7c8f0d109ce792f8d0d17eefac8365827d0",
    "MenuLogo280x92.png": "2887a0c4890255966d65f532e3a8cd68568d26ae29ea3c6eeac3083a978f1f1d",
    "shipped/README.txt": "ddb289a54c32daaa27758fb92c435151afcc50d78555bcae364dbb50172a0fd4",
    "shipped/clothes.catalog.txt": "e1f1e0396682bad4e659849a59f72d0fa693da3d6754cd18a79fe19a2192140c",
    "shipped/locations.txt": "e522c91b1dcfad41f8a5bf358ed011f378d6dfc12cf9811d56bb9da9d7138eb0",
    "shipped/police.vehicles.txt": "59826ac9f9dfe4660a55b7646aced9b7b86d45d4234af9ba0e886c88871c9bec",
    "shipped/scenarios.txt": "df2ec480dc6872a96bfc15d7fac9c31c601ee081987191ddae5d4522cc6c9951",
    "shipped/weapons.tsv": "428187fd14fbcc256c69fa876d487306312ec3338edf3b80bb1610d9719a6760",
    "shipped/workshop.tsv": "d91d8113b72e00b7497db585af891987430b58a2dba8c9d9160f94425303a352",
}
NOTICES = ("LICENSE", "NOTICE", "THIRD_PARTY_NOTICES.md")
PACKAGE = frozenset((*NOTICES, "mktrainervi.dll", "CHANNEL.txt", "README.txt",
                     "changelog.txt", "MKTrainer-Setup.cmd", "MKTrainer-Remove.cmd"))
SOURCE_FILES = {
    *NOTICES, "README.md", "Cargo.toml", "Cargo.lock", "changelog.txt",
    ".cargo/config.toml", ".github/workflows/issue-comment-guard.yml", ".gitignore",
    "loader/Cargo.toml", "core/Cargo.toml", "core/build.rs",
    "tools/MKTrainer-Setup.cmd", "tools/MKTrainer-Remove.cmd",
    "tools/package.py", "tools/release_check.py",
}


def source_path(path: str) -> bool:
    if path in SOURCE_FILES:
        return True
    if path.startswith("resources/"):
        return path[10:] in RESOURCES
    if path.startswith(("core/src/", "loader/src/")):
        return path.endswith(".rs")
    return ((path.startswith("translations/") and path.count("/") == 1 and path.endswith(".toml"))
            or (path.startswith("docs/") and path.endswith(".md")))


def resource_digest(path: Path) -> str:
    data = path.read_bytes()
    if path.suffix != ".png":
        data = data.replace(b"\r\n", b"\n")
        data.decode("utf-8")
        if b"\0" in data:
            raise ValueError(f"{path.name}: binary content in text resource")
    return hashlib.sha256(data).hexdigest()


def check_resources(root: Path) -> None:
    for name, digest in RESOURCES.items():
        path = root / name
        if not path.is_file() or path.is_symlink() or path.resolve() != root.resolve() / name:
            raise ValueError(f"missing or redirected resource: {name}")
        if resource_digest(path) != digest:
            raise ValueError(f"resource changed, review before distribution: {name}")
    for path in root.rglob("*"):
        if not path.is_dir() and path.relative_to(root).as_posix() not in RESOURCES:
            raise ValueError(f"unexpected resource: {path.relative_to(root)}")


def check_tree(repo: Path, *, mirror: bool = False) -> None:
    check_resources(repo / "resources")
    for name in NOTICES:
        path = repo / name
        if not path.is_file() or path.is_symlink() or not path.read_bytes().strip():
            raise ValueError(f"missing or empty notice: {name}")
        text = " ".join(path.read_text(encoding="utf-8").lower().split())
        required = (("gnu general public license", "version 3") if name == "LICENSE" else
                    ("worldsmith by worldsmithh", "kerosene", "openrage", "gtadb.org"))
        for credit in required:
            if credit not in text:
                raise ValueError(f"missing credit or license in {name}: {credit}")
    # A generated source mirror must contain only known source types. A
    # standalone checkout may also have unrelated local editor files.
    if mirror:
        for folder in repo.iterdir():
            if folder.name in {".git", ".githooks", "target"}:
                continue
            for path in (folder.rglob("*") if folder.is_dir() else [folder]):
                rel = path.relative_to(repo)
                if "__pycache__" in rel.parts:
                    continue
                if path.is_symlink() or (path.is_file() and not source_path(rel.as_posix())):
                    raise ValueError(f"unexpected Public source file: {rel}")


def check_binary(dll: bytes, core: bytes) -> None:
    if not dll.startswith(b"MZ") or not core.startswith(b"MZ") or core not in dll:
        raise ValueError("the Public loader must contain the complete core just built")


def check_zip(path: Path, folder: Path) -> None:
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
        if len(names) != len(PACKAGE) or set(names) != PACKAGE:
            raise ValueError("unexpected, duplicate or missing Public ZIP entry")
        if archive.read("CHANNEL.txt").strip() != b"public":
            raise ValueError("wrong release channel")
        for name in names:
            content = archive.read(name)
            if not content or content != (folder / name).read_bytes():
                raise ValueError(f"empty or mismatched ZIP entry: {name}")


if __name__ == "__main__":
    try:
        check_tree(Path(__file__).resolve().parents[1])
    except (OSError, ValueError) as error:
        sys.exit(f"Public resource check failed: {error}")
    print(f"ok: {len(RESOURCES)} reviewed resources and all notices present")
