#!/bin/bash
# On Arch, not as root: makes the package and the files for the AUR from the release's archive. packaging/aur/build.sh ARCHIVE OUT
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
archive=$(realpath "$1") out=$(mkdir -p "$2" && realpath "$2")
version=$(basename "$archive" | sed -E 's/^edup-shipyard-(.*)-linux-x86_64\.tar\.gz$/\1/')
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/edup-shipyard-bin"
cd "$work/edup-shipyard-bin"
sed -e "s/@VERSION@/$version/" -e "s/@SHA256@/$(sha256sum "$archive" | cut -d' ' -f1)/" "$here/PKGBUILD" >PKGBUILD
makepkg --printsrcinfo >.SRCINFO
tar -C "$work" --sort=name --owner=0 --group=0 --numeric-owner -czf "$out/edup-shipyard-bin-$version-aur.tar.gz" edup-shipyard-bin
# makepkg takes the archive from here and does not ask the network for it.
cp "$archive" .
PKGDEST=$out makepkg --force
