#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# The files of a release as the OpenTofu registry requires them (docs/releasing.md):
#   scripts/package.py zip <version> <os>_<arch> <binary> <dir>   the archive of one platform (darwin_arm64, …)
#   scripts/package.py sums <version> <dir>                       the manifest and SHA256SUMS of what is in <dir>
#   scripts/package.py check <version> <os>_<arch> <dir> <tofu>   installs the archive with `tofu init` and starts it
# The archives hold no dates and no names of who made them: the same binary gives the same archive.
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAME = "terraform-provider-kernoid"
ADDRESS = "registry.opentofu.org/kernoid/kernoid"


def write(archive, source, name, mode):
    entry = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
    entry.create_system = 3  # Unix: the mode counts
    entry.external_attr = (0o100000 | mode) << 16
    entry.compress_type = zipfile.ZIP_DEFLATED
    archive.writestr(entry, Path(source).read_bytes())


def pack(version, platform, binary, directory):
    Path(directory).mkdir(parents=True, exist_ok=True)
    path = Path(directory) / f"{NAME}_{version}_{platform}.zip"
    suffix = ".exe" if platform.startswith("windows_") else ""
    with zipfile.ZipFile(path, "w") as archive:
        write(archive, binary, f"{NAME}_v{version}{suffix}", 0o755)
        for name in ("LICENSE", "README.md", "licenses.txt"):
            write(archive, ROOT / name, name, 0o644)
    print(path)


def sums(version, directory):
    directory = Path(directory)
    manifest = {"version": 1, "metadata": {"protocol_versions": ["6.0"]}}
    (directory / f"{NAME}_{version}_manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    files = [*directory.glob(f"{NAME}_{version}_*.zip"), *directory.glob(f"{NAME}_{version}_manifest.json")]
    if len(files) < 2:
        sys.exit("no archives")
    lines = [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in sorted(files)]
    # Bytes, not text: Windows would end the lines otherwise, and the registry reads them.
    (directory / f"{NAME}_{version}_SHA256SUMS").write_bytes("".join(lines).encode())
    print("".join(lines), end="")


def check(version, platform, directory, tofu):
    with tempfile.TemporaryDirectory() as work:
        work = Path(work).resolve()
        mirror = work / "mirror" / ADDRESS
        mirror.mkdir(parents=True)
        archive = f"{NAME}_{version}_{platform}.zip"
        (mirror / archive).write_bytes((Path(directory) / archive).read_bytes())
        config = f'provider_installation {{\n  filesystem_mirror {{ path = "{(work / "mirror").as_posix()}" }}\n}}\n'
        (work / "tofurc").write_text(config)
        source = f'source = "kernoid/kernoid", version = "{version}"'
        (work / "main.tf").write_text(f"terraform {{\n  required_providers {{\n    kernoid = {{ {source} }}\n  }}\n}}\n")
        env = {**os.environ, "TF_CLI_CONFIG_FILE": str(work / "tofurc")}
        subprocess.run([tofu, "init", "-no-color"], cwd=work, env=env, check=True)
        shown = subprocess.run(
            [tofu, "providers", "schema", "-json"], cwd=work, env=env, check=True, capture_output=True
        ).stdout
        if "url" not in json.loads(shown)["provider_schemas"][ADDRESS]["provider"]["block"]["attributes"]:
            sys.exit("the provider does not show its schema")
    print(f"{archive}: installed and started")


def main():
    commands = {"zip": (pack, 4), "sums": (sums, 2), "check": (check, 4)}
    command, count = commands.get(sys.argv[1] if len(sys.argv) > 1 else "", (None, 0))
    if command is None or len(sys.argv) != count + 2:
        sys.exit("usage: package.py zip|sums|check … – see the head of this file")
    if not re.fullmatch(r"\d+\.\d+\.\d+(-[0-9a-z.]+)?", sys.argv[2]):
        sys.exit(f"{sys.argv[2]} is not a version")
    command(*sys.argv[2:])


main()
