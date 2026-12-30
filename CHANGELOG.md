# Release notes

One section per version, the newest first. The release on GitHub and the app managers show it as it is here ([docs/releasing.md](docs/releasing.md)).

## 1.2.1 (2026-12-30)

- **SRVs, the Nomad, fighters and your suit are in the list from the start.** You can choose their themes before you have been in one. Until you do, they leave the HUD as it is. A row that you do not need can be removed; it comes back when you board that vehicle.
- **Fixed: the Nomad.** The game now writes the launch of the Nomad into its journal in a new way, which Shipyard did not know. The theme of the ship stayed, and after getting out and back in you could get the theme of the SRV Scarab. Now the Nomad's theme loads when you launch and when you get back in.
- **Fixed: a parked SRV or Nomad.** If you quit the game on foot and later got into the SRV or Nomad you had left outside, you could get the theme of the SRV Scarab. Now you get the right one.
- An SRV or vessel that is newer than this version of Shipyard also keeps its own row and theme when you get out and back in.

## 1.2 (2026-12-29)

Ready for the next edup-next, whose HUD menu has new choices. It works with 0.1.0-alpha.10 as before.

- **"Stock" for single colours.** The next edup-next can set a colour that follows another one back to the game's own. Version 1.1 does not know this choice: such a panel would stay orange under every theme, and the game would call each theme edited. If you use the new choice, you need this version.
- **New settings:** limpets and missiles on the radar, and the light around a rock that the pulse wave analyser finds. Your own setting of that light stays under a theme.
- **Theme Conversion:** in a few EDHM themes the hologram of a neutral ship became red, like an enemy's. It now has the colour of a neutral ship on the radar.

## 1.1 (2026-12-28)

- **Tells you about new versions.** A bell appears beside the settings gear and swings now and then until you have looked at it. It opens a panel with a button to the release page. When the window is closed, the tray icon gets a light dot, and its menu a line with the new version.
- For this the program asks GitHub at the start and every six hours. It downloads and installs nothing by itself. You can switch it off in the settings.
- **Fixed on Windows:** now and then a theme did not change with the ship, because the game or a virus scanner was reading the settings file at that moment. The program now waits until the file is free.

## 1.0 (2026-12-28)

The first release. It needs edup-next 0.1.0-alpha.10 or newer. Themes can also have colours for single parts of the HUD, which alpha.10 does not know yet: it leaves those out and shows the rest.

- **Shipyard**: every ship, SRV, Nomad and fighter, and your commander on foot, has a primary, a combat mode and an analysis mode theme. The theme changes as soon as the journal says that you are in another one.
- **Theme Manager**: the saved themes of the Steam, Epic and Frontier installs. Rename, import, export and delete them, or sync all installs so that each has the newest version of every theme.
- **Theme Conversion**: turns EDHM and EDHM-UI themes, zipped or in a folder, into themes for edup-next, with the colour matrix of the theme's graphics override file. Red and orange still mean danger, and green and blue mean that all is well.
- **Link Frontier Fleet**: log in at Frontier and have your whole fleet in the list at once. Without it, ships appear as you fly them.
- **Your own settings stay.** Switches, opacities and numbers that you set in the game stay under a theme, and changes you made to a look are saved under a name of their own before another one is loaded.
- The program stays in the tray and can start with the computer. It finds the game by itself on Windows and Linux.
