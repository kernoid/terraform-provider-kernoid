#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Fetches the OpenTofu the tests run with into a directory, checked against the hashes here, and prints the program's
# path: `export TOFU=$(scripts/tofu.sh <dir>)`. For CI.
set -euo pipefail
version=1.13.1
dir=${1:?where to}
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) platform=darwin_arm64 hash=81aebe6453223bcb3ce3c28424b36d009ebfddd3ad65ad1ec3eed0d0d574a77b ;;
  Linux-x86_64) platform=linux_amd64 hash=8ccbc6f8ee21d2827715f3c6e08a9b3e0209b1e62057c05067ef117e047c1a80 ;;
  Linux-aarch64) platform=linux_arm64 hash=b9614df40575cc3fc10a8a25025b7245d961da279f715ea3efff4ddae8e6938a ;;
  MINGW*-x86_64 | MSYS*-x86_64) platform=windows_amd64 hash=5b653d1d95719eeec4ccf55f0e2102081b6f589d788197f1cabeb89cbd4078a7 ;;
  *) echo "no hash for this platform" >&2; exit 1 ;;
esac
mkdir -p "$dir"
zip="$dir/tofu.zip"
curl -fsSL --retry 3 -o "$zip" "https://github.com/opentofu/opentofu/releases/download/v$version/tofu_${version}_$platform.zip"
if command -v sha256sum >/dev/null; then have=$(sha256sum <"$zip"); else have=$(shasum -a 256 <"$zip"); fi
[ "${have%% *}" = "$hash" ] || { echo "tofu $version: the hash is ${have%% *}, not $hash" >&2; exit 1; }
case "$platform" in
  # Git's bash has no unzip; Windows's own tar reads ZIP archives, Git's does not.
  windows*) "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -xf "$(cygpath -w "$zip")" -C "$(cygpath -w "$dir")" ;;
  *) unzip -oq "$zip" -d "$dir" ;;
esac
rm "$zip"
case "$platform" in windows*) cygpath -m "$dir/tofu.exe" ;; *) echo "$(cd "$dir" && pwd)/tofu" ;; esac
