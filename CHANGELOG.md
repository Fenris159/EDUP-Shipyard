# Release notes

One section per version, the newest first. The release on GitHub and the app managers show it as it is here ([docs/releasing.md](docs/releasing.md)).

## 1.4 (2027-01-01)

Much closer EDHM theme conversions, Theme Manager tooltips, and ready for the next edup-next. It works with 0.1.0-alpha.10 and alpha.11 as before.

- **Theme Conversion: unprotected elements follow their panel.** Converted themes no longer pre-paint panels, menus, holograms and gauges with synthetic accent colours. Elements that EDHM leaves on Elite Default stay Stock or inherit cleanly from their parent panel, and the cockpit HUD no longer picks up side-panel line colours. Convert your EDHM themes again to get the cleaner result.
- **Theme Conversion: planetary landing map and 3D radar.** Fixed over-brightened white planetary landing terrain by keeping EDHM's actual linear luminance, dark HDR colours and terrain opacity (`w253`). Radar disc, ring and orbit-line brightness sliders now carry into brightness above 1, and the radar sensor cone follows the radar disc.
- **Theme Conversion: throttle bar and direct EDHM controls.** Removed the inverted wanted-speed marker override so the throttle marker follows the speed gauge and shifts to your best turning speed colour when inside the turning zone (with the next edup-next). Also wired landable/settlement icons, large reticle arcs, analysis/scan arcs, hologram radial/stalk elements, shaded hull mode, and XML-mode target-holo radar sync.
- **Ready for the next edup-next:** added the twelve galaxy map lighting and fog controls, updated Enhanced Holos to default on, and kept per-contact reticle colours out of themes when "Reticles = Radar" is enabled.
- **Theme Manager tooltips:** hovering over the Rename, Export and Delete icon buttons now shows a tooltip naming each action.

## 1.3.1 (2026-12-31)

- **Fixed in Theme Conversion: the signs for the law keep the game's colours.** Version 1.3 gave them one colour of the theme. The game shows with grey, orange and red how badly you are wanted, and that could no longer be seen. You need edup-next alpha.11 or newer for this; in alpha.10 the signs follow the colour of the cockpit panel. The numbered markers on the system scanner's strip have the game's colours again too, because each body and ring has its own. Convert your themes again to correct them.
- **Theme Conversion:** the lines of exclusion zones were too dark in many themes, because EDHM's own basic setting was taken for a wish of the author. The turret's direction mark of the SRV keeps the game's colour where the theme says nothing about it.

## 1.3 (2026-12-31)

Better theme conversion, and ready for the next edup-next. It works with 0.1.0-alpha.10 and alpha.11 as before.

- **Shipyard fits themes to your edup-next.** It looks up which settings the version in your game folder has, and leaves the others out of your HUD settings. Your themes keep them all: once you update edup-next, the next change of ship brings them too.
- **Every ship has its own cockpit lights.** The next edup-next can colour the lights around your seat, at your feet and in the rest of the cockpit, in ships, SRVs and the Nomad. Shipyard now changes them with the theme. Version 1.2.1 does not know them: it leaves out the light colours of a theme, and lights that you coloured in the game stay that way in every ship.
- **A light that you only dimmed stays dimmed.** If a theme has no colour for a light, the light is on the game's colour and keeps the brightness and opacity you gave it there. A light that you gave a colour of your own keeps only its opacity.
- **"Same as" between lights:** a light that takes its colour from another one does so in themes too.
- **Theme Conversion: colours as EDHM shows them.** Side panels, menus, station screens and maps now have the colour that EDHM gives them. Until now they had that of its thin panel lines and looked clearly different in more than half of the themes. Colours are also as deep or as pale as in EDHM. Convert a theme again to get the better version.
- **Theme Conversion: red and orange go through.** A converted theme keeps the colours its author chose, also where Shipyard used to change them because red and orange mean danger in the game: shields, hull, fuel, oxygen, contacts, scanner finds, orbit lines and more.
- **Theme Conversion: fewer settings stay on "Stock".** One colour in EDHM often stands for several settings here. A converted theme now also sets the cockpit lights of ships and the Nomad, the marks around targets, the rings under the holograms, the mist on the panels, the battery bar and its sign, the marks of the best turning speed, the signs for the law, exclusion zones, and the markers, the wave and the mission sign of the system scanner. What stays on "Stock" is what EDHM does not colour, or what has a meaning by its colour.
- **Other new settings:** colours for the ships of other players on the radar, and for the crosshair and the signal wave of the system scanner. "Enhanced Holos" is your own choice and stays as you set it under every theme.
- **Fixed for alpha.11:** with your own setting of Rock overglow, a theme that colours limpets or missiles was shown as edited in the game's menu, though nobody had changed it.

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
