# Design

A hangar list, not a dashboard. The player opens it for a minute, sets a ship, saves, and sends it back to the tray.

- **The program wears the theme.** Its one accent is the cockpit colour of the HUD theme that is loaded now (stock: the game's orange). It
  changes when the ship changes, in the window and in the tray icon. So the tray tells at a glance which theme is on.
- **Themes are shown, not described.** Beside every theme's name stands a strip of seven of its real colours, always in the same order:
  cockpit, text, panel, info, shield, analysis, hostile. A slot that follows the main theme shows that theme's strip, dimmed.
- **Ships on black.** The pictures stand edge to edge in one black column down the left, and the window is dark so that they belong to it.

| Name | Hex | Used for |
|---|---|---|
| Hull | `#13181a` | window |
| Deck | `#1b2225` | header, footer, the row under the pointer |
| Plate | `#273135` | buttons, fields, lists |
| Seam | `#3c494e` | edges of what can be used |
| Ink | `#e9edea` | text |
| Haze | `#a3b2b5` | second text |

Red `#e8604c` is only for what is bad (delete, a broken file), green `#7cc58a` only for good. Type is B612, the face Airbus had drawn for
cockpit displays: 13 px for reading, 15 px bold for names, 12 px for second lines. No capitals for labels, no shadows, 3 px corners on
what can be pressed and none on what cannot.

**News is a bell, not a popup.** When there is a new version, a bell in the accent colour appears beside the gear. It swings for a second when the
window opens and every eight seconds after that, until it was pressed; then it stands still and is grey. In the tray, the icon has a light dot
for as long. Nothing ever opens by itself: the player may be in a fight.

```
+----------------------------------------------------------------------------+
| [#] EDUP-Shipyard  Shipyard  Theme Manager Theme Conversion [Link] [!] [o] |
+----------------------------------------------------------------------------+
| Find a ship                       Primary       Combat        Analysis     |
|████████| Krait Phantom           [▮▮▮ Dark  v] [▮▮▮ Same  v] [▮▮▮ Same  v] |
|████████| Nihil  FN-04  aboard                                              |
|████████| Rhino                   ...                                       |
+----------------------------------------------------------------------------+
| Dark Wolf is loaded for Nihil.                2 changes    [Reset] [Save]  |
+----------------------------------------------------------------------------+
```
