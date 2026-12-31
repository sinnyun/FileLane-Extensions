#!/usr/bin/env python3
"""Discover each plugin's own acceptance test; no format or slug special cases."""
from __future__ import annotations

import argparse
import importlib.util
import tempfile
from pathlib import Path

import extensions as ext
from package_testkit import test_protocol, unpack


def acceptance(slug):
    directory = ext.extension_dir(slug)
    spec = importlib.util.spec_from_file_location(f"acceptance_{slug}", directory / "acceptance.py")
    if not spec or not spec.loader:
        raise ValueError(f"{slug}: no extension-local acceptance.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    sample = Path(module.SAMPLE)
    if sample.is_absolute() or ".." in sample.parts or not (directory / sample).is_file():
        raise ValueError(f"{slug}: sample must be a file inside the extension directory")
    return module, directory / sample


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("slug", nargs="?", choices=ext.list_slugs())
    parser.add_argument("--update", action="store_true", help="Also compare real prior and new version if the plugin defines an update proof")
    args = parser.parse_args()
    count = 0
    for slug in [args.slug] if args.slug else ext.list_slugs():
        module, sample = acceptance(slug)
        with tempfile.TemporaryDirectory(prefix="FileLane-worker-acceptance-") as directory:
            work = Path(directory)
            worker = unpack(slug, work / "installed")
            count += module.test_worker(worker, work)
            count += test_protocol(worker, slug, sample, work)
        update = getattr(module, "test_update", None)
        if args.update and update:
            with tempfile.TemporaryDirectory(prefix="FileLane-worker-update-") as directory:
                count += update(Path(directory))
    print(f"PASS {count} checks; packages unpacked into isolated temporary directories. FileLane host was not compiled.")


if __name__ == "__main__":
    main()
