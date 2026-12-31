#!/usr/bin/env python3
"""Build and publish FileLane workers independently; no dependency on the host project."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import struct
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
EXTENSIONS = ROOT / "extensions"
TARGET = "x86_64-pc-windows-msvc"
PLATFORM = "windows-x86_64"
ID = re.compile(r"[a-z0-9]+(?:[.-][a-z0-9]+)+")
SLUG = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")
VERSION = re.compile(r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)")


def run(*args: str, capture=False, **kwargs):
    return subprocess.run(args, cwd=ROOT, check=True, text=True, encoding="utf-8",
                          stdout=subprocess.PIPE if capture else None, **kwargs)


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path: Path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    tmp.replace(path)


def version_number(version):
    if not isinstance(version, str) or not VERSION.fullmatch(version):
        raise ValueError("Invalid independent three-number version: " + repr(version))
    return tuple(map(int, version.split(".")))


def extension_dir(slug: str):
    if not SLUG.fullmatch(slug):
        raise ValueError("Invalid extension directory name")
    directory = EXTENSIONS / slug
    if not (directory / "manifest.json").is_file():
        raise ValueError("Unknown extension: " + slug)
    return directory


def list_slugs():
    return [p.name for p in sorted(EXTENSIONS.iterdir()) if p.is_dir() and (p / "manifest.json").is_file()]


def manifest(slug):
    directory = extension_dir(slug)
    data = read_json(directory / "manifest.json")
    if data.get("schemaVersion") != 1 or not ID.fullmatch(str(data.get("id", ""))):
        raise ValueError("Invalid manifest schema/id: " + slug)
    version_number(data.get("version"))
    if not isinstance(data.get("name"), str) or not data["name"].strip():
        raise ValueError("Missing name: " + slug)
    worker = data.get("worker", {})
    if worker.get("entry") != "bin/worker.exe" or set(worker) - {"entry", "protocolVersion"} or worker.get("protocolVersion", 1) not in (1, 2, 3, 4):
        raise ValueError("Worker entry must be bin/worker.exe; protocolVersion must be 1, 2, 3 or 4")
    seen = set()
    for capability in data.get("capabilities", []):
        kind = capability.get("kind")
        cap_id = capability.get("id", kind)
        if kind not in {"thumbnail", "preview", "tool", "inspector", "background"}:
            raise ValueError("Unknown capability kind")
        if set(capability) - {"kind", "id", "label", "extensions", "previewMode"}:
            raise ValueError("Unknown capability fields")
        if "previewMode" in capability and (kind != "preview" or capability["previewMode"] != "mesh" or worker.get("protocolVersion") not in (3,4)):
            raise ValueError("previewMode mesh requires V3/V4 preview capability")
        if not isinstance(cap_id, str) or not re.fullmatch(r"[a-z0-9][a-z0-9._-]{0,95}", cap_id):
            raise ValueError("Invalid capability ID")
        identity = (kind, cap_id)
        if identity in seen:
            raise ValueError("Duplicate capability: " + repr(identity))
        label = capability.get("label")
        if label is not None and (not isinstance(label, str) or not label.strip() or len(label.encode()) > 256):
            raise ValueError("Invalid capability label")
        seen.add(identity)
        exts = capability.get("extensions", [])
        if not isinstance(exts, list) or (kind in ("thumbnail", "preview") and not exts) or any(not isinstance(ext, str) or not re.fullmatch(r"[a-z0-9]{1,24}", ext) for ext in exts):
            raise ValueError("Extensions must be lowercase without a dot; media needs at least one")
    if not seen:
        raise ValueError("No declared capabilities")
    cargo = tomllib.loads((directory / "Cargo.toml").read_text(encoding="utf-8"))
    if cargo["package"]["version"] != data["version"]:
        raise ValueError("Cargo and manifest versions differ")
    return data, cargo["package"]["name"]


def verify_pe(path: Path):
    with path.open("rb") as file:
        if file.read(2) != b"MZ":
            raise ValueError("Worker is not a PE executable")
        file.seek(0x3c)
        offset = struct.unpack("<I", file.read(4))[0]
        if offset > 2 * 1024 * 1024:
            raise ValueError("Invalid PE offset")
        file.seek(offset)
        if file.read(6) != b"PE\0\0\x64\x86":
            raise ValueError("Expected Windows x86_64 machine architecture")


def digest(path: Path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def archive_member(zf, name, content):
    entry = zipfile.ZipInfo(name, (2020, 1, 1, 0, 0, 0))
    entry.compress_type = zipfile.ZIP_DEFLATED
    entry.create_system = 3
    entry.external_attr = (0o100644 << 16)
    zf.writestr(entry, content, compresslevel=9)


def licenses(directory: Path, offline: bool):
    args = ["cargo", "metadata", "--format-version", "1", "--manifest-path",
            str(directory / "Cargo.toml"), "--locked", "--filter-platform", TARGET]
    if offline:
        args.append("--offline")
    metadata = json.loads(run(*args, capture=True).stdout)
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    root = metadata["resolve"]["root"]
    active = set()
    pending = [root]
    while pending:
        entry = pending.pop()
        if entry not in active:
            active.add(entry)
            pending.extend(nodes[entry]["dependencies"])
    notices = {}
    native_file = directory / "native-notices.json"
    native_roots = read_json(native_file) if native_file.is_file() else {}
    if not isinstance(native_roots, dict):
        raise ValueError("Invalid native dependency notice configuration")
    listing = ["Third-party Rust crates (source, version and declared license):"]
    for package in sorted((packages[p] for p in active), key=lambda p: (p["name"], p["version"])):
        if not package["source"]:
            continue
        key = package["name"] + "-" + package["version"]
        listing.append(f'{key}: {package["license"] or package["license_file"] or "See source"} | {package["repository"] or package["source"]}')
        crate_dir = Path(package["manifest_path"]).parent
        paths = [p for p in crate_dir.iterdir() if p.is_file() and re.match(r"^(LICENSE|LICENCE|COPYING|NOTICE)(?:[._ -].*|$)", p.name, re.I)]
        if package["license_file"]:
            declared = crate_dir / package["license_file"]
            if declared.is_file() and declared not in paths:
                paths.append(declared)
        for root in native_roots.get(package["name"], []):
            target = (crate_dir / root).resolve()
            if not target.is_relative_to(crate_dir.resolve()) or not target.is_dir():
                raise ValueError("Missing or invalid vendored native dependency notice root")
            native = [p for p in target.rglob("*") if p.is_file() and re.match(r"^(LICENSE|LICENCE|COPYING|NOTICE)(?:[._ -].*|$)", p.name, re.I)]
            if not native:
                raise ValueError("Vendored native dependency has no license notices")
            listing.append(f"  Vendored native code notices: {root}")
            paths.extend(native)
        for p in sorted(set(paths)):
            rel = p.resolve().relative_to(crate_dir.resolve()).as_posix() if p.resolve().is_relative_to(crate_dir.resolve()) else p.name
            notices[f"licenses/{key}/{rel}"] = p.read_bytes()
    local_notices = directory / "notices"
    if local_notices.is_dir():
        for notice in sorted(local_notices.rglob("*")):
            if notice.is_file():
                if not notice.resolve().is_relative_to(local_notices.resolve()):
                    raise ValueError("Native notice path escaped")
                rel = notice.relative_to(local_notices).as_posix()
                notices[f"licenses/vendor/{rel}"] = notice.read_bytes()
                listing.append("Vendored license notice: " + rel)
    notices["THIRD_PARTY.txt"] = ("\n".join(listing) + "\n").encode()
    return notices


def merge_entries(path, fragments):
    catalog = read_json(path) if path.exists() else {"schemaVersion": 1, "extensions": []}
    if catalog["schemaVersion"] != 1:
        raise ValueError("Unknown catalog schema")
    entries = {entry["id"]: entry for entry in catalog["extensions"]}
    for entry in fragments:
        if entry["platform"] != PLATFORM or not re.fullmatch(r"[a-f0-9]{64}", entry["sha256"]):
            raise ValueError("Invalid package fragment")
        old = entries.get(entry["id"])
        if old and old["version"] == entry["version"] and old["url"].startswith("https://"):
            if not entry["url"].startswith("https://"):
                continue  # A local rebuild cannot turn a published URL back into a draft path.
            if old["sha256"] != entry["sha256"]:
                raise ValueError("Published catalog version cannot change digest: " + entry["id"])
        if not old or version_number(old["version"]) <= version_number(entry["version"]):
            entries[entry["id"]] = entry
    write_json(path, {"schemaVersion": 1, "extensions": [entries[k] for k in sorted(entries)]})


def build(slug, offline=False, use_catalog=False, repository=None):
    directory = extension_dir(slug)
    data, crate = manifest(slug)
    # Native CMake/MSBuild and compiler tooling still have short-path limits
    # on Windows. CI may provide a short parent while keeping each slug isolated.
    target_root = os.environ.get("FILELANE_EXTENSION_TARGET_ROOT")
    target_dir = (Path(target_root).resolve() / slug) if target_root else (directory / "target")
    args = ["cargo", "build", "--release", "--locked", "--manifest-path", str(directory / "Cargo.toml"),
            "--target", TARGET, "--target-dir", str(target_dir)]
    if offline:
        args.append("--offline")
    run(*args)
    binary = target_dir / TARGET / "release" / (crate + ".exe")
    verify_pe(binary)
    notices = licenses(directory, offline)
    package_dir = DIST / slug
    package_dir.mkdir(parents=True, exist_ok=True)
    asset = f'{data["id"]}-{data["version"]}-{PLATFORM}.zip'
    package = package_dir / asset
    staged = package.with_suffix(".zip.tmp")
    with zipfile.ZipFile(staged, "w", compression=zipfile.ZIP_DEFLATED, allowZip64=False) as zf:
        archive_member(zf, "manifest.json", (directory / "manifest.json").read_bytes())
        archive_member(zf, data["worker"]["entry"], binary.read_bytes())
        for relpath, content in sorted(notices.items()):
            archive_member(zf, relpath, content)
    staged.replace(package)
    sha = digest(package)
    package.with_suffix(".zip.sha256").write_text(f"{sha}  {asset}\n", encoding="utf-8")
    tag = f'{slug}-v{data["version"]}'
    fragment = {
        "id": data["id"], "name": data["name"], "version": data["version"],
        "platform": PLATFORM, "sha256": sha, "sizeBytes": package.stat().st_size,
        "url": f"https://github.com/{repository}/releases/download/{tag}/{asset}" if repository
        else package.relative_to(ROOT).as_posix(),
        "tag": tag, "asset": asset,
    }
    write_json(package_dir / f'{data["version"]}.entry.json', fragment)
    if use_catalog:
        merge_entries(DIST / "catalog.json", [fragment])  # Developer builds never advertise unpublished packages.
    print(json.dumps(fragment, ensure_ascii=True))
    return package


def get_git_json(revision, slug):
    try:
        return json.loads(run("git", "show", f"{revision}:extensions/{slug}/manifest.json", capture=True, stderr=subprocess.DEVNULL).stdout)
    except subprocess.CalledProcessError:
        return None


def plan(base, head, manual=False, chosen=None, reconcile=False, verify_only=False):
    slugs = list_slugs()
    ids = [manifest(slug)[0]["id"] for slug in slugs]
    if len(set(ids)) != len(ids):
        raise ValueError("Duplicate plugin IDs")
    if chosen:
        extension_dir(chosen)
        slugs = [chosen]
    empty_base = not base or set(base) == {"0"}
    unknown_base = False
    if not empty_base:
        try:
            run("git", "cat-file", "-e", base + "^{commit}", capture=True, stderr=subprocess.DEVNULL)
        except subprocess.CalledProcessError:
            # Force-push/shallow clone: rebuild all, never guess that an existing version changed.
            unknown_base = True
    if empty_base or unknown_base or manual:
        changed = slugs
    else:
        diff = run("git", "diff", "--name-only", "-z", base, head, capture=True).stdout.split("\0")
        shared = any(item.startswith(("sdk/", "scripts/", ".github/workflows/")) or item == "rust-toolchain.toml" for item in diff)
        changed = [slug for slug in slugs if shared or any(item.startswith(f"extensions/{slug}/") for item in diff)]
    # GitHub concurrency may skip a pending run. Reconcile against the *published*
    # index, not only the triggering commit, so a skipped new extension/version
    # is picked up on the next main push. Never rewrite existing release bytes.
    unpublished = set()
    if reconcile:
        catalog = read_json(ROOT / "catalog.json")
        if catalog.get("schemaVersion") != 1:
            raise ValueError("Unsupported published catalog schema")
        published = {entry["id"]: entry for entry in catalog["extensions"]}
        for slug in slugs:
            data, _ = manifest(slug)
            entry = published.get(data["id"])
            if not entry or version_number(entry["version"]) < version_number(data["version"]):
                unpublished.add(slug)
    result = []
    for slug in sorted(set(changed) | unpublished):
        data, _ = manifest(slug)
        prior = None if empty_base or unknown_base else get_git_json(base, slug)
        if prior and prior["id"] != data["id"]:
            raise ValueError("An existing extension ID cannot be changed in-place: " + slug)
        if prior and version_number(prior["version"]) > version_number(data["version"]):
            raise ValueError("Independent release version cannot decrease: " + slug)
        result.append({
            "slug": slug, "version": data["version"],
            "publish": not verify_only and bool(manual or slug in unpublished or (not unknown_base and (not prior or data["version"] != prior["version"]))),
        })
    return {"include": result}


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("list")
    for command in ("build", "build-all"):
        cmd = sub.add_parser(command)
        if command == "build":
            cmd.add_argument("slug")
        cmd.add_argument("--offline", action="store_true")
        cmd.add_argument("--catalog", action="store_true", help="Update local catalog with generated package digest")
        cmd.add_argument("--github-repository", help="Produce release URLs in package fragments (owner/repo)")
    cmd = sub.add_parser("plan")
    cmd.add_argument("--base", default="")
    cmd.add_argument("--head", default="HEAD")
    cmd.add_argument("--manual", action="store_true")
    cmd.add_argument("--slug")
    cmd.add_argument("--reconcile", action="store_true")
    cmd.add_argument("--verify-only", action="store_true")
    cmd = sub.add_parser("merge-catalog")
    cmd.add_argument("fragments", type=Path, nargs="+")
    args = parser.parse_args()
    if args.command == "list":
        for slug in list_slugs():
            data, _ = manifest(slug)
            print(f'{slug}: {data["version"]} ({data["id"]})')
    elif args.command in ("build", "build-all"):
        slugs = [args.slug] if args.command == "build" else list_slugs()
        ids = [manifest(slug)[0]["id"] for slug in list_slugs()]
        if len(set(ids)) != len(ids):
            raise ValueError("Duplicate plugin IDs")
        for slug in slugs:
            build(slug, args.offline, args.catalog, args.github_repository)
    elif args.command == "plan":
        print(json.dumps(plan(args.base, args.head, args.manual, args.slug, args.reconcile, args.verify_only), separators=(",", ":")))
    else:
        entries = [read_json(p) for pattern in args.fragments for p in ([pattern] if pattern.is_file() else sorted(pattern.rglob("*.entry.json")))]
        if not entries:
            raise ValueError("No published package fragments")
        merge_entries(ROOT / "catalog.json", entries)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
        print(f"extensions: {error}", file=sys.stderr)
        sys.exit(1)
