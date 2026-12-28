#!/bin/bash
# Makes the Linux downloads from a release build: packaging/build.sh PROGRAM NOTICES OUT tar|deb|appimage...
# PROGRAM is the built edup-shipyard, NOTICES the libraries' licences (packaging/about.toml), OUT the folder for the files.
# "deb" needs dpkg-dev; "appimage" needs patchelf, and APPIMAGETOOL and APPIMAGE_RUNTIME name the tool and the runtime.
# shellcheck disable=SC2016 # $ORIGIN is for the loader.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
program=$(realpath "$1") notices=$(realpath "$2") out=$(mkdir -p "$3" && realpath "$3")
shift 3
id=io.github.fenris159.EDUP-Shipyard
version=$(python3 -I "$here/../tools/release.py" version)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
umask 022

# The files as they lie below /usr. $2 is what the entry among the applications starts.
stage() {
    local usr=$1
    install -Dm755 "$program" "$usr/bin/edup-shipyard"
    install -d "$usr/share/applications"
    sed -E "s|^((Try)?Exec=)edup-shipyard|\1$2|" "$here/$id.desktop" >"$usr/share/applications/$id.desktop"
    install -Dm644 "$here/$id.metainfo.xml" -t "$usr/share/metainfo"
    for size in 48 64 128 256 512; do
        install -Dm644 "$here/icons/$size.png" "$usr/share/icons/hicolor/${size}x$size/apps/$id.png"
    done
    install -Dm644 "$here/../app/assets/icon/shipyard.svg" "$usr/share/icons/hicolor/scalable/apps/$id.svg"
    install -Dm644 "$notices" "$usr/share/doc/edup-shipyard/third-party-licences.txt"
    install -Dm644 "$here/../app/assets/fonts/OFL.txt" -t "$usr/share/doc/edup-shipyard"
}

make_tar() {
    local name=edup-shipyard-$version-linux-x86_64
    stage "$work/$name/usr" /usr/bin/edup-shipyard
    install -m755 "$here/install.sh" "$work/$name/install.sh"
    install -m644 "$here/../LICENSE" "$here/../docs/install.md" "$work/$name"
    tar -C "$work" --sort=name --owner=0 --group=0 --numeric-owner -czf "$out/$name.tar.gz" "$name"
}

make_deb() {
    local root=$work/deb doc needs
    doc=$root/usr/share/doc/edup-shipyard
    stage "$root/usr" /usr/bin/edup-shipyard
    install -m644 "$here/copyright" "$doc/copyright"
    python3 -I "$here/../tools/release.py" debian | gzip -9n >"$doc/changelog.gz"
    chmod 644 "$doc/changelog.gz"
    # What it is linked with, in the versions it needs. The rest it opens by itself when it runs.
    mkdir -p "$work/shlibs/debian" "$root/DEBIAN"
    printf 'Source: edup-shipyard\n\nPackage: edup-shipyard\nArchitecture: any\n' >"$work/shlibs/debian/control"
    needs=$(cd "$work/shlibs" && dpkg-shlibdeps -O "$root/usr/bin/edup-shipyard" | sed 's/^shlibs:Depends=//')
    cat >"$root/DEBIAN/control" <<END
Package: edup-shipyard
Version: $version
Architecture: amd64
Section: utils
Priority: optional
Maintainer: Fenris159 <Fenris159@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $needs, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, xdg-utils
Recommends: libsecret-tools, xdg-desktop-portal
Suggests: gnome-shell-extension-appindicator
Homepage: https://github.com/Fenris159/EDUP-Shipyard
Description: HUD theme for every ship in Elite Dangerous
 EDUP-Shipyard is a small program for Elite Dangerous players who use
 edup-next and its HUD Customizer. It sits in the tray and reads the game's
 journal. When you get into another ship or vehicle, or go on foot, it loads
 the theme you chose for it, without a restart.
 .
 It also manages the saved themes of several installs of the game, and turns
 EDHM themes into themes for edup-next.
END
    (cd "$root" && find usr -type f -print0 | sort -z | xargs -0 md5sum >DEBIAN/md5sums)
    dpkg-deb --root-owner-group -Zxz --build "$root" "$out/edup-shipyard_${version}_amd64.deb"
}

make_appimage() {
    local dir=$work/EDUP-Shipyard.AppDir lib
    stage "$dir/usr" edup-shipyard
    ln -s usr/bin/edup-shipyard "$dir/AppRun"
    ln -s "usr/share/applications/$id.desktop" "$dir/$id.desktop"
    cp "$here/icons/256.png" "$dir/$id.png"
    ln -s "$id.png" "$dir/.DirIcon"
    # The tool and older app managers look for this name.
    ln -s "$id.metainfo.xml" "$dir/usr/share/metainfo/$id.appdata.xml"
    # What it opens by itself and not every system has. The rest is on every desktop, and has to be the system's own.
    mkdir "$dir/usr/lib"
    for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1 libXcursor.so.1 libXi.so.6 libXrender.so.1 libXfixes.so.3 libXext.so.6; do
        cp -L "$(ldconfig -p | awk -v lib="$lib" '$1 == lib && /x86-64/ { print $NF; exit }')" "$dir/usr/lib/$lib"
        patchelf --set-rpath '$ORIGIN' "$dir/usr/lib/$lib"
    done
    # An old-style path, as it also holds for what the libraries open in turn. Unlike LD_LIBRARY_PATH it does not reach the browser.
    patchelf --force-rpath --set-rpath '$ORIGIN/../lib' "$dir/usr/bin/edup-shipyard"
    (cd "$out" && ARCH=x86_64 VERSION=$version "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream --runtime-file "$APPIMAGE_RUNTIME" \
        -u 'gh-releases-zsync|Fenris159|EDUP-Shipyard|latest|EDUP-Shipyard-*-x86_64.AppImage.zsync' \
        "$dir" "EDUP-Shipyard-$version-x86_64.AppImage")
}

for kind; do "make_$kind"; done
