#!/usr/bin/env bash
# Build .deb, .rpm and .apk packages with nfpm.
#
# Usage: build-packages.sh <binary> <amd64|arm64> <version> [outdir]
# Requires nfpm on PATH: https://nfpm.goreleaser.com/
set -euo pipefail

BIN="${1:?usage: build-packages.sh <binary> <amd64|arm64> <version> [outdir]}"
ARCH="${2:?architecture required (amd64/arm64)}"
VERSION="${3:?version required}"
OUT="${4:-dist}"

case "$ARCH" in
    amd64|arm64) ;;
    *) echo "unsupported architecture: $ARCH" >&2; exit 1 ;;
esac
if ! command -v nfpm >/dev/null 2>&1; then
    echo "nfpm is required: https://nfpm.goreleaser.com/install/" >&2
    exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
test -f "$BIN" || { echo "binary not found: $BIN" >&2; exit 1; }
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

cat > "$TMP/nfpm.yaml" <<YAML
name: dialogue
arch: ${ARCH}
platform: linux
version: ${VERSION}
release: "1"
section: utils
priority: optional
maintainer: "NAS油条 (nasyt) <sfsyt233@outlook.com>"
description: |-
  Modern, mouse-friendly TUI dialog for shell scripts.
  Rich ANSI pipe rendering, mouse and wheel support, live progress consoles,
  run-command dialog, date/time/file/folder pickers and a Rust library API.
vendor: nasyt
homepage: https://github.com/nasyt233/dialogue
license: MIT
provides:
  - dialogue
contents:
  - src: ${BIN}
    dst: /usr/bin/dialogue
    file_info:
      mode: 0755
  - src: ${ROOT}/README.md
    dst: /usr/share/doc/dialogue/README.md
    file_info:
      mode: 0644
  - src: ${ROOT}/README.en.md
    dst: /usr/share/doc/dialogue/README.en.md
    file_info:
      mode: 0644
  - src: ${ROOT}/LICENSE
    dst: /usr/share/doc/dialogue/LICENSE
    file_info:
      mode: 0644
YAML

for packager in deb rpm apk; do
    echo "==> building $packager"
    nfpm package --config "$TMP/nfpm.yaml" --packager "$packager" --target "$OUT/"
done
echo "==> wrote packages to $OUT"
