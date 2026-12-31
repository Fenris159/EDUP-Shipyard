# EDUP-Shipyard

Gives every ship its own HUD theme in Elite Dangerous.

EDUP-Shipyard is a small program for players who use [edup-next](https://github.com/characterecho-sean/edup-next) and its HUD Customizer.
It sits in the tray and reads the game's journal. When you get into another ship, SRV, Nomad or fighter, or go on foot, it loads the theme
you chose for it. The game takes it over at once; no restart.

![The Shipyard tab](docs/shipyard.png)

## Shipyard

One row per ship and vehicle, each with three choices:

- **Primary**: the theme of the whole HUD, or *Keep HUD*, which leaves it as it is.
- **Combat mode** and **Analysis mode**: another theme for that mode, or *Same*.

**Save** applies your changes, **Reset** takes them back.

Your suit, the Nomad, the SRVs and the fighters are in the list from the start, with *Keep HUD* until you choose a theme.
A ship appears in the list the first time you fly it, with the theme that is loaded at that moment. To have your whole fleet at once, use
**Link Frontier Fleet**: you log in with your browser at Frontier, and the program reads your ships. It does so only when you ask for it
(**Refresh fleet**), and you can unlink at any time. The login is kept in your system's credential store.

## Theme Manager

All saved themes, by install (Frontier, Steam, Epic). You can rename, export and delete themes, and import others.
**Sync installs** copies every theme to every install; where two differ, the newer one wins and the older one is kept as a backup.

On Windows all stores share one theme folder, so there is one list.

## Theme Conversion

Turns EDHM and EDHM-UI themes into themes for edup-next. Drop a zip or a folder on the page or browse for one, choose where it should go,
and start the conversion. The colour matrix in the theme's graphics override file is taken into account. A list afterwards says what was
carried over, what was adjusted and what has no counterpart.

## Install

You need [edup-next](https://github.com/characterecho-sean/edup-next) 0.1.0-alpha.10 or newer in the game. Newer versions can
colour more. Shipyard puts on what the installed version knows; after an update of edup-next, your themes bring the rest.

Downloads are on the [releases page](https://github.com/Fenris159/EDUP-Shipyard/releases):

- **Windows**: the `.exe`. Put it in a folder of your choice and start it.
- **Debian, Ubuntu, Mint**: the `.deb`, with `sudo apt install ./edup-shipyard_VERSION_amd64.deb`.
- **Arch, CachyOS, Manjaro**: the `.pkg.tar.zst`, with `sudo pacman -U`.
- **Any Linux**: the `.AppImage` or the `.flatpak`.

Some systems need a step more, such as GNOME for the tray icon and Windows for a program that is not signed. [docs/install.md](docs/install.md)
has the details for each.

Installs of the game are found by themselves. If one is not, choose its folder in the settings (the gear at the top right).

## What it touches

- It writes `hud-custom.json` and the themes in `hud-presets`, both in edup-next's own folder. Your other HUD settings stay as they are.
- It reads the game's journal. It writes nothing into the game's folder and does not touch the running game.
- It asks GitHub for the number of the newest release, at the start and every six hours, and tells you when there is a new one. It sends nothing
  about you or your game and installs nothing. You can switch it off in the settings. Only **Link Frontier Fleet** uses the network otherwise.
- Its own files are in `%APPDATA%\EDUP-Shipyard` or `~/.config/edup-shipyard`.

## Build

Rust 1.95 or newer:

```
cargo build --release -p edup-shipyard
cargo test --workspace
```

On Linux you also need `libfontconfig` with its development files. The client ID of EDUP-Shipyard's
registration at Frontier is built in. A fork registers its own, with the redirect address `edupshipyard://frontier-auth`, and sets
`SHIPYARD_FRONTIER_CLIENT_ID` when it builds. [docs/spec.md](docs/spec.md) says how it works,
[docs/releasing.md](docs/releasing.md) how a release is made, and [CHANGELOG.md](CHANGELOG.md) what changed.

## Licence and credits

GPL-3.0-or-later. The idea of the Shipyard, the ship pictures (redrawn here) and the knowledge of EDHM's theme files come from
[EDHM-UI](https://github.com/BlueMystical/EDHM_UI) by Blue Mystic. Finding the game follows ED-UP's launcher and SrvSurvey-XP.
The typeface is B612 (SIL Open Font License).

Elite Dangerous, its ships and their likeness are property of Frontier Developments plc. This program is not made or endorsed by Frontier.
