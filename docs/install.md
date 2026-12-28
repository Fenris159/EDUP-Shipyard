# Installing EDUP-Shipyard

Every release has the files below: <https://github.com/Fenris159/EDUP-Shipyard/releases>. `VERSION` stands for the release's number.
EDUP-Shipyard needs Elite Dangerous with [edup-next](https://github.com/characterecho-sean/edup-next) 0.1.0-alpha.10 or newer, whose HUD Customizer makes the themes.

| System | File |
| --- | --- |
| Windows 10 and 11 | `EDUP-Shipyard-VERSION-windows-x64.exe` |
| Debian 12, Ubuntu 22.04, Mint 21 and newer | `edup-shipyard_VERSION_amd64.deb` |
| Arch, CachyOS, Manjaro, EndeavourOS | `edup-shipyard-bin-VERSION-1-x86_64.pkg.tar.zst` |
| Fedora, openSUSE, SteamOS, Bazzite and any other | `EDUP-Shipyard-VERSION-x86_64.AppImage` or `EDUP-Shipyard-VERSION-x86_64.flatpak` |
| Without a package manager | `edup-shipyard-VERSION-linux-x86_64.tar.gz` |

All are for 64-bit x86 computers. On Linux, choose one of them: two installed at once would both offer to open the link that Frontier's
login ends with.

The program tells you when there is a new version: with a bell beside the settings gear, and with a dot on the tray icon. To update, get the new
file from the release page and install it the same way.

## Windows

There is no installer. Put the file in a folder where it can stay, for example `%LOCALAPPDATA%\Programs\EDUP-Shipyard`, and start it.

- The file is not signed, so Windows may say **Windows protected your PC**. Choose **More info**, then **Run anyway**.
- *Start with the computer* and the link that brings you back from Frontier's login remember where the file is. After you moved it, switch
  the option off and on, and link again.
- New icons are often hidden behind the arrow in the task bar. Drag it out if you want to see it.

**Update**: quit it from the tray icon's menu and replace the file. **Remove**: switch *Start with the computer* off, unlink Frontier, then
delete the file and `%APPDATA%\EDUP-Shipyard`.

## Debian, Ubuntu, Mint, Pop!_OS

```
sudo apt install ./edup-shipyard_VERSION_amd64.deb
```

Keep the `./`: without it apt looks for a package of that name. App Center, GNOME Software, Discover and Mint's installer open the file with
a double click, too. **Remove**: `sudo apt remove edup-shipyard`.

## Arch, CachyOS, Manjaro

```
sudo pacman -U edup-shipyard-bin-VERSION-1-x86_64.pkg.tar.zst
```

`edup-shipyard-bin-VERSION-aur.tar.gz` has the `PKGBUILD` and `.SRCINFO` for the AUR. To build the package from them, unpack the file and run
`makepkg -si` in its folder. **Remove**: `sudo pacman -R edup-shipyard-bin`.

## AppImage

```
chmod +x EDUP-Shipyard-VERSION-x86_64.AppImage
./EDUP-Shipyard-VERSION-x86_64.AppImage
```

- Put it where it can stay, for example `~/Applications`. *Start with the computer* and the Frontier login remember the place.
- It is not among your applications by itself. [Gear Lever](https://flathub.org/apps/it.mijorus.gearlever) and AppImageLauncher put it there,
  and update it: the file says where new versions are.
- It needs FUSE 3 (`fusermount3`), which nearly every system has. Without it, start it with `--appimage-extract-and-run`.

**Remove**: switch *Start with the computer* off, unlink Frontier and delete the file.

## Flatpak

```
flatpak install --user EDUP-Shipyard-VERSION-x86_64.flatpak
flatpak run io.github.fenris159.EDUP-Shipyard
```

The first time it also fetches the Freedesktop runtime from Flathub. GNOME Software, Discover and Bazaar can open the file as well.

A Flatpak sees only the folders it was given. These are the places where Steam, Heroic, Legendary, Lutris, Bottles and Wine keep games by
default, `~/Games`, and drives below `/mnt`, `/media` and `/run/media`. If your game or its Wine folder is somewhere else, allow that folder and
start the program again:

```
flatpak override --user --filesystem=/path/to/SteamLibrary io.github.fenris159.EDUP-Shipyard
```

EDHM themes can be dropped on the window from your downloads folder; from elsewhere, use **Choose a zip** or **Choose a folder**.

**Remove**: `flatpak uninstall --user --delete-data io.github.fenris159.EDUP-Shipyard`.

## Archive

Unpack it and run `./install.sh`. It needs no root: the program goes to `~/.local/bin`, its entry and icon to `~/.local/share`.
**Update**: do the same with the new archive. **Remove**: `./install.sh --remove`.

## On every Linux

- **Tray icon on GNOME**: GNOME shows tray icons only with the extension
  [AppIndicator and KStatusNotifierItem Support](https://extensions.gnome.org/extension/615/appindicator-support/). Ubuntu has it already.
  Fedora: `sudo dnf install gnome-shell-extension-appindicator`, Debian: `sudo apt install gnome-shell-extension-appindicator`,
  Arch: `sudo pacman -S gnome-shell-extension-appindicator`; then log in again and switch it on in the Extensions app. Without a tray icon the program goes on
  changing themes after you close its window; start it once more to get the window back. KDE Plasma, Cinnamon, Xfce and others need nothing.
- **Linking Frontier** keeps the login in your keyring. The Flatpak has what it needs. The others need `secret-tool`: `libsecret-tools` on Debian and
  Ubuntu, `libsecret` on Arch, Fedora and openSUSE. On KDE Plasma, switch on *Use KWallet for the Secret Service interface* in
  System Settings, KDE Wallet.
- **Choosing files** uses the desktop's own dialog through `xdg-desktop-portal`, with the backend for your desktop (`xdg-desktop-portal-gnome`,
  `-kde`, `-gtk`).
- **Settings** are in `~/.config/edup-shipyard`, for the Flatpak in `~/.var/app/io.github.fenris159.EDUP-Shipyard/config/edup-shipyard`. Removing the
  program leaves them.
