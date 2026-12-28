# Release notes

One section per version, the newest first. The release on GitHub and the app managers show it as it is here ([docs/releasing.md](docs/releasing.md)).

## 1.0 (2026-12-28)

The first release. It needs edup-next 0.1.0-alpha.10 or newer. Themes can also have colours for single parts of the HUD, which alpha.10 does not know yet: it leaves those out and shows the rest.

- **Shipyard**: every ship, SRV, Nomad and fighter, and your commander on foot, has a primary, a combat mode and an analysis mode theme. The theme changes as soon as the journal says that you are in another one.
- **Theme Manager**: the saved themes of the Steam, Epic and Frontier installs. Rename, import, export and delete them, or sync all installs so that each has the newest version of every theme.
- **Theme Conversion**: turns EDHM and EDHM-UI themes, zipped or in a folder, into themes for edup-next, with the colour matrix of the theme's graphics override file. Red and orange still mean danger, and green and blue mean that all is well.
- **Link Frontier Fleet**: log in at Frontier and have your whole fleet in the list at once. Without it, ships appear as you fly them.
- **Your own settings stay.** Switches, opacities and numbers that you set in the game stay under a theme, and changes you made to a look are saved under a name of their own before another one is loaded.
- The program stays in the tray and can start with the computer. It finds the game by itself on Windows and Linux.
