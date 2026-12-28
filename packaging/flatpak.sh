#!/bin/bash
# Makes the Flatpak from the release's archive: packaging/flatpak.sh ARCHIVE OUT. Needs flatpak-builder and the flathub remote.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
archive=$(realpath "$1") out=$(mkdir -p "$2" && realpath "$2")
id=io.github.fenris159.EDUP-Shipyard
version=$(basename "$archive" | sed -E 's/^edup-shipyard-(.*)-linux-x86_64\.tar\.gz$/\1/')
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/flatpak-files"
tar -C "$work/flatpak-files" --strip-components=2 -xzf "$archive" "edup-shipyard-$version-linux-x86_64/usr"
cp "$here/$id.yml" "$work"
cd "$work"
flatpak-builder --user --install-deps-from=flathub --default-branch=stable --repo=repo --state-dir=state build "$id.yml"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo repo "$out/EDUP-Shipyard-$version-x86_64.flatpak" "$id" stable
