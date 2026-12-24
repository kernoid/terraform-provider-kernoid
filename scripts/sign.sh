#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Signs a file with the key in GPG_PRIVATE_KEY (armoured) and GPG_PASSPHRASE: <file>.sig, detached and binary, as the
# OpenTofu registry requires. The key is only in a keyring that is gone afterwards.
set -euo pipefail
file=${1:?what to sign}
[ -n "${GPG_PRIVATE_KEY:-}" ] || { echo "GPG_PRIVATE_KEY is not set (docs/releasing.md)" >&2; exit 1; }
GNUPGHOME=$(mktemp -d)
export GNUPGHOME
trap 'gpgconf --kill gpg-agent; rm -rf "$GNUPGHOME"' EXIT
gpg --batch --quiet --import <<<"$GPG_PRIVATE_KEY"
gpg --batch --yes --pinentry-mode loopback --passphrase-fd 0 --detach-sign --output "$file.sig" "$file" \
  <<<"${GPG_PASSPHRASE:-}"
gpg --batch --verify "$file.sig" "$file"
