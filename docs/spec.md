# EDUP-Shipyard: specification

A small background program for Elite Dangerous players who use **edup-next** (a renderer DLL with a HUD Customizer). It reads the game's
journal, sees which ship or vehicle the player is in, and gives the HUD the theme the player chose for it. Windows and Linux, one binary,
one process, no web view.

Order of importance: (1) never lose or damage a player's settings or theme; (2) the right theme, within half a second of the journal
line; (3) next to no CPU and little memory while the game runs; (4) small code. Rust stable, few dependencies, no async runtime.

## 1. Facts about edup-next

Per install the DLL keeps its files in `%LOCALAPPDATA%\edup-next` (the **data folder**):

- `hud-custom.json`: the settings in use. The DLL looks at it every 250 ms while the game runs and takes a changed file at once.
- `hud-presets\*.json`: the themes the player can choose. The file name without `.json` is the theme's name.

On Windows every store's copy of the game shares one data folder and one journal folder. On Linux each Wine/Proton prefix has its own.

`hud-custom.json` (version 2): `params` is the main look, an object of rows by key. `preset: {name, hash}` names it. Optional `combat`
and `analysis` objects `{name, hash, params}` are looks for the two HUD modes. Other members (`enabled`, `overlay`, `contact_sort`,
`hotkey_vk`, ...) are the player's settings and must come through unchanged, members and rows this program does not know included.

**A mode the file leaves out keeps what the running game has.** So to go back to "same as the main look" while the game runs, the mode
must be written out with the main look's params, name and hash. When the game does not run, or the file has no such member (then the game
has none either), it is left out. A `null` there makes the DLL refuse the file.

`hash`: FNV-1a 64 of the bytes of the look's `"params"` member exactly as the DLL writes it (two leading spaces, `"params": {`, one row
per overridden setting in table order, `%.6g` numbers), as 16 lower-case hex digits. With the right hash the game's menu shows the
theme's name; with a wrong one it says the look was edited.

A **theme** file has `"theme": true`: colours and some numbers, sparse. It goes *over* the player's settings: switches, opacities the
player chose and numbers the player set stay. A preset **without** it is a whole look saved by the player: it replaces all rows and turns
`protect_portraits` on. Seven looks are built into the DLL (`Stock Orange` is the game's own colours); they behave like themes.

**"Stock" on a row that follows another one** is a choice of its own: the game's colour, whatever that other row is set to. The file has
`"mode": "stock"` and `"stock": true` for it, since a DLL that does not know the field skips it and one that does not know a mode refuses the
file. Nothing of a colour stands beside it, only a part's opacity. `game` in the table names the rows that may have it; on any other the row is
unset. A theme replaces it as it replaces a colour.

**An older DLL** skips rows it does not know, leaves them out when it saves, and works out the hash without them: a look with such a row
counts as edited there. So a theme is put on without them. The DLL has the keys of its rows as plain text between zero bytes. If not even
`sf_cockpit_hud` is found, or there is no DLL, everything is written. One that lacks any of the lights a row could follow also knows neither
links nor `"stock": true` on that row, so there a light that is only dimmed has its usual colour written out. If several stores' copies share
the data folder, the newest DLL counts. The whole file is read only when its first 1024 bytes, its size or its date changed. The date alone
says nothing: it is the same for all releases.

**Lights in the cockpit** (`lights` in the table names the ones a light can follow):

- `colours_from` takes only the colour of the other light. Brightness (0 to 3) and opacity (0 to 1) stay the row's own.
- `"stock": true` is the game's colour at a brightness or opacity of the player's. With both at 1 the row is unset.
- An unset part of a group goes by the group's row (`whole`).
- A link that cannot be, or that closes a circle, is taken off: the light has its own colour if it had one (`flag`), else the game's.
- A theme without a colour for a light gives it the game's, at the opacity the player chose. A light that was on the game's colour or followed
  another one keeps its brightness too.

## 2. Words

- **Install**: one copy of the game: store (Frontier, Steam, Epic), game folder, data folder, journal folder.
- **Vehicle**: a ship (by its `ShipID`), or a kind: `on-foot`, `testbuggy` (SRV Scarab), `combat_multicrew_srv_01` (SRV Scorpion),
  `mev_rhino` (SRV Rhino), `lander01` (Nomad), `fighters`.
- **Slots**: the three choices of a vehicle. Primary: a theme, or *Keep* (leave the HUD as it is). Combat and Analysis: a theme, or *Same*.

## 3. Crates

| Crate | Does |
|---|---|
| `crates/shipyard-files` | waits while Windows refuses a file that another program has open |
| `crates/shipyard-hud` | reads and writes looks and themes, the theme library of a data folder, sync |
| `crates/shipyard-edhm` | turns EDHM / EDHM-UI themes into theme files |
| `crates/shipyard-game` | finds installs, follows the journal, keeps the fleet and its slots, Frontier login and fleet |
| `app` | the program: worker thread, window, tray |

The libraries are plain blocking Rust without a user interface, without global state and without printing; errors are typed or
`Result<_, String>` with a sentence a player can act on. Every file is written to a temporary file beside it and renamed. Windows refuses that while
anyone has the file open, if only to read it, as the game and virus scanners do: it is tried again for up to a second, and before every try
the settings are compared again, so that what the game saved meanwhile stays. Paths may hold
any Unicode. Nothing here writes into the game folder.

### 3.1 `shipyard-hud`

`data/schema.json` lists every row of the settings: key, kind, defaults, range, and the rows it follows or can follow. `data/presets.json`
holds the built-in looks. `tests/data/themes.jsonl.gz` holds expected results, `{base, theme, look, hash, base_hash}`, each a text as it
stands in the settings file. **`apply_theme` must reproduce every one byte for byte.**

```rust
pub struct Look { /* all known rows as values, unknown rows verbatim */ }
impl Look {
    pub fn stock() -> Look;
    pub fn from_params(params: &serde_json::Value) -> Result<Look, String>;   // tolerant as the DLL is: aliases, missing fields, ranges
    pub fn params_text(&self) -> String;                                      // the "params" member as the DLL writes it
    pub fn hash(&self) -> String;                                             // 16 hex digits
    pub fn apply_theme(&mut self, theme: &Look);                              // over the player's settings, section 1
}
#[derive(Clone)] pub struct Theme { pub name: String, pub sparse: bool /* "theme": true, or built in */, pub author: Option<String>, pub look: Look }
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Swatches { pub cockpit: [u8;3], pub panel: [u8;3], pub text: [u8;3], pub info: [u8;3], pub arc: [u8;3], pub ammo: [u8;3], pub analysis: [u8;3], pub shield: [u8;3], pub hostile: [u8;3], pub friendly: [u8;3] }
impl Theme { pub fn read(path) -> Result<Theme, String>; pub fn swatches(&self) -> Swatches }   // what the player sees; an unset row shows what it follows, stock is the game's orange, cyan, ...
pub fn builtin() -> &'static [Theme];          // in the DLL's order, "Stock Orange" first
pub fn valid_name(name: &str) -> bool;         // the DLL's rule, and not a built-in's name, not a Windows device name

pub struct Entry { pub name: String, pub path: PathBuf, pub modified: SystemTime, pub theme: Result<Theme, String> }
pub struct Library { /* a data folder's hud-presets */ }
impl Library {
    pub fn new(data_folder: &Path) -> Library;
    pub fn list(&self) -> Vec<Entry>;                                          // by name, case ignored; a broken file is listed with its error
    pub fn find(&self, name: &str) -> Option<Theme>;                           // built-in or file
    pub fn import(&self, files: &[PathBuf], replace: bool) -> ImportReport;    // .json files, folders of them, .zip of them; checked before anything is written; reports added, replaced, already there (same bytes), refused with reason
    pub fn rename(&self, from: &str, to: &str) -> Result<(), String>;          // never over another theme; a change of case alone works; also corrects credits.theme? no: credits stay
    pub fn export(&self, name: &str, to: &Path) -> Result<(), String>;
    pub fn delete(&self, name: &str, bin: &Bin) -> Result<BinItem, String>;    // moved to the bin, so that it can be undone
}
pub struct Bin { /* a folder of this program: replaced and deleted files, newest 200 kept */ }
impl Bin { pub fn new(folder: &Path) -> Bin; pub fn restore(&self, item: &BinItem) -> Result<(), String>; }
/// Every theme in every library, the newest copy winning (by modified time; a tie with other content: say so and leave both). Older copies go to the bin first. Modified times are kept, so a second sync does nothing.
pub fn plan_sync(libs: &[&Library]) -> SyncPlan;   // { copies: Vec<{name, from: usize, to: usize, replaces: bool}>, conflicts: Vec<String> }
pub fn run_sync(plan: &SyncPlan, libs: &[&Library], bin: &Bin) -> SyncReport;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)] pub enum Primary { Keep, Theme(String) }
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)] pub enum Mode { Same, Theme(String) }
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)] pub struct Slots { pub primary: Primary, pub combat: Mode, pub analysis: Mode }

pub struct Hud { /* one data folder: its settings file and Shipyard's own notes about it, kept in `state_folder` */ }
impl Hud {
    pub fn new(data_folder: &Path, state_folder: &Path) -> Hud;
    pub fn read_by(&mut self, program: PathBuf);   // an edup-next that reads this file: section 1, "An older DLL"
    pub fn loaded(&self) -> Loaded;   // what hud-custom.json holds: { primary: Name, combat: Option<Name>, analysis: Option<Name>, swatches }, Name { name: Option<String>, edited: bool }. A mode with the main look's name and params reads as none.
    pub fn apply(&mut self, slots: &Slots, library: &Library, game_running: bool) -> Result<Applied, String>;
}
pub struct Applied { pub changed: bool, pub kept_edits: Vec<String> /* names of presets the player's edits were saved as */, pub missing: Vec<String> /* themes not in this library */ }
```

`apply`:
1. Read the settings file; none: start from an empty one. A file that cannot be parsed is left alone and is an error.
2. `Keep`: do nothing at all (combat and analysis too).
3. **The player's own settings.** A theme goes over what the player set. A whole look replaces it, and the next theme must not inherit from
   that whole look: when `apply` loads a whole look over a main look that is not one it loaded itself, it first notes the main params in
   the state folder; when it puts a theme over the whole look it wrote last (by the hash in the file, or by its name after the player
   saved it over its preset), it starts from that note. What the player changed in the whole look stays with that look (step 4).
   The portraits' protection is one setting for every look and stays as the player has it.
4. **The player's edits.** A look (any of the three) that differs from its recorded hash, or a main look with settings and no name, was
   edited by the player. Unless this program wrote those very params or saved them before, it is first saved to the library as a whole look
   named `<name> (edited)` (`My HUD (edited)` without a name), in the DLL's preset file format. An older file of that name goes to the bin.
5. Main look: theme over the player's settings, or the whole look. Then each mode: a theme goes over the *new main look*; a whole look
   replaces. In a mode's look the row `sf_analysis_hud` is always unset (as the DLL does).
6. *Same*: section 1. Unchanged slots with unchanged results: nothing is written and the file's time stays.
7. A theme that is missing: the slot is left as the file has it, and named in `missing`.
8. Write in the DLL's own format and member order. Before the rename, look whether the file changed since it was read; if so, start over
   (three times at most).
A swap must take under 5 ms on a desktop CPU with a warm cache; parse a theme once and keep it while its file's stamp is the same.

### 3.2 `shipyard-edhm`

```rust
pub struct Found { pub name: String, pub author: Option<String>, pub files: FoundFiles /* what was found, in memory */, pub matrix: Matrix /* which file gave it */ }
pub fn open(path: &Path) -> Result<Vec<Found>, String>;     // a theme folder, a folder of theme folders, a .zip of either, or one file (ThemeSettings.json, an .ini, a GraphicsConfigurationOverride.xml beside its theme)
pub fn convert(found: &Found) -> Result<Converted, String>;
pub struct Converted { pub name: String /* valid for the DLL */, pub json: String, pub report: Report }
pub struct Report { pub carried: Vec<Line>, pub adjusted: Vec<Line>, pub left: Vec<Line>, pub read: usize }  // Line { what: String, note: String }: in a player's words
```

A theme with a `ThemeSettings.json` is converted as the themes of edup-next's theme pack are, and carries over more where it can:

- **Every variable.** `data/elements.json` lists every key of EDHM-UI's templates (all versions there are, ship, on foot and XML) with what
  becomes of it: the rows or numbers it sets and how, or why it has no counterpart. A test fails for a key of a template that is not in the
  list. Go through all of them and add the counterparts that exist among edup-next's rows.
- **Themes without `ThemeSettings.json`**: `Startup-Profile.ini`, `Advanced.ini`, `SuitHud.ini`, `XML-Profile.ini` (`key = value`,
  `;` comments, any case, sections, old and new versions; their colours are in another gamma than the JSON's integers: EDHM-UI's own
  conversion code says how). With both, the INI files are what EDHM shows: where they differ, the INI wins and the report says so.
- **The colour matrix**: from `xml_profile`, from `XML-Profile.ini`, or from a `GraphicsConfigurationOverride.xml` / `GraphicsConfiguration.xml`
  (`GUIColour` / `Default` / `MatrixRed|Green|Blue`, comma-separated, any culture's decimals, comments, a BOM). It is what every element in
  mode 199 ("XML") is seen with, and everything on a panel or in a menu that has no colour of its own in EDHM: side panels, menus, station
  screens, maps. What EDHM leaves to the game (mode 200) has it only when it comes from one of the two graphics files, as the game reads
  those and not EDHM's. Which one wins when several are there and differ: the override file.
- **What a colour looks like.** Rules and distances work on the colour as seen on screen (`colour.rs`). EDHM writes most colours as a linear number
  into a panel's picture, which the game raises to the power of 1.6; others go into the finished light as they are (`palette.rs`, `in_light`). The matrix works
  on that number or that light, and each channel ends at 1. edup-next's rows differ in the same way (`Surface`): a panel's number, a colour
  of light, or the light itself. A row gets the pick that looks the same. For a whole panel, hue, saturation and brightness are solved so that
  the panel's hue turn makes the wanted number of the game's orange.
- **One EDHM colour, several rows.** A row that EDHM colours together with something else gets that colour (`rows.rs`, `lights` and `shared`). A row stays
  on "Stock" when EDHM leaves it alone or when its colour has a meaning.
- **Hostile input**: a zip with paths that leave the folder, bombs (64 MB unpacked and 4,000 entries at most; pictures are not unpacked),
  broken JSON, huge numbers, NaN. An error, never a panic.
- **A theme's colours go through as they are.** That red and orange mean bad is a rule for themes made for edup-next, not for converted ones: red shields or
  green enemies are what the author chose. Only rows that EDHM has no colour for, and that lie side by side, are kept apart (`tell_apart`).

### 3.3 `shipyard-game`

```rust
#[derive(Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd, Debug, Serialize, Deserialize)] pub enum Store { Frontier, Steam, Epic }
#[derive(Clone, PartialEq, Debug)] pub struct Install { pub store: Store, pub game_folder: Option<PathBuf>, pub data_folder: PathBuf, pub journal_folder: PathBuf, pub detected: bool, pub has_dll: bool /* edup-next is in the game folder */ }
/// `manual`: the player's own choice of a store's game folder; it replaces what is detected for that store.
pub fn find_installs(manual: &BTreeMap<Store, PathBuf>) -> Vec<Install>;
pub fn check_game_folder(path: &Path) -> Result<PathBuf, String>;   // the product folder with EliteDangerous64.exe, also from the folder above it

pub struct Journal { /* follows the journal folders of all installs */ }
impl Journal {
    pub fn new(installs: &[Install]) -> Journal;
    pub fn catch_up(&mut self) -> Vec<Event>;                       // at start: the newest session replayed for the vehicle and commander, and older files read back until the fleet is known (newest StoredShips and Loadouts), 60 files at most
    pub fn wait(&mut self, up_to: Duration, wake: &Waker) -> Vec<Event>;  // blocks; returns early for new lines, for a changed hud-custom.json, or when woken
}
pub enum Event {
    Commander { fid: String, name: String },
    Vehicle { install: usize, vehicle: Vehicle },                   // the player is now in it
    ShipSeen(Ship),                                                 // new, renamed or newly known
    ShipGone { fid: String, id: u64 },                              // sold
    Game { install: usize, running: bool },                         // session began / Shutdown line, or the process is gone
    Settings { install: usize },                                    // hud-custom.json or hud-presets changed
}
pub enum Vehicle { Ship { id: u64, model: String }, Kind(String) }
pub struct Ship { pub fid: String, pub id: u64, pub model: String /* lower case symbol */, pub name: String, pub ident: String, pub source: Journal|Frontier }
pub fn model_name(symbol: &str) -> Cow<str>;                        // "Krait Phantom"; an unknown model from its _Localised name or its symbol made readable

pub struct Fleet { /* fleets by commander, with slots; one JSON file in the config folder */ }
pub mod frontier { /* login and fleet */ }
```

**Vehicles** (the state machine is in SrvSurvey-XP, `src/SrvSurvey.Core/Journal/JournalSessionState.cs`
and `src/SrvSurvey.Desktop/Configuration/OverlayVehicleCatalog.cs`): `Loadout`, `LoadGame` (its `Ship` may be a ship, an SRV, the Nomad or a
suit), `ShipyardSwap`, `ShipyardNew`, `LaunchSRV`/`LaunchVessel`/`DockSRV`/`SRVDestroyed`, `LaunchFighter`/`DockFighter`/`FighterDestroyed`,
`Embark`/`Disembark` (own ship, SRV by `ID`, taxi and multicrew are not the player's ship: keep what is), `SetUserShipName`, `StoredShips`,
`ShipyardSell`/`SellShipOnRebuy`, `Died`/`Resurrect`, `Shutdown`. The Nomad launches as a `LaunchVessel` with
`VesselType: lander01` (upper and lower case vary). It docks as a `DockSRV` and is lost as an `SRVDestroyed`, both with `SRVType: lander01`;
no docking or loss with "Vessel" in its name has been seen. Journals up to August 2026 have its launch as a `LaunchFighter` with
`PlayerControlled: true` and no type: there `Status.json` (flags InSRV, InFighter, InMainShip, OnFoot) says which it is; use it to settle
what the journal leaves open, not as the first source. An SRV or vessel of an unknown type is a kind of its own, named by its type, and is
kept by its `ID` like the known ones. Settle for 150 ms, so that a burst of lines makes one `Vehicle` event, not three.
When the player gets into an SRV or vessel whose `ID` this journal has not named (it was left out in an earlier session), the older journals
of the same commander are read back, up to 60, until one names it. If none does, it counts as a Scarab.

**Waiting.** Linux: inotify on the folders, blocked in `poll`, no timer while nothing happens. Windows: the game holds the journal open and
folder notifications do not come for appended lines, so read the open file every 250 ms while the game runs, and look for a new journal
every 2 s while it does not. Opening shares read, write and delete. Read only complete lines; a line may come in two parts. New sessions,
several game copies at once and a clock that goes back must work.

**Installs.** Windows: as ED-UP's launcher (`src/installer/detect.cpp` of ed-unofficial-patch: Steam registry and
`libraryfolders.vdf`, Epic manifests and `installations.jsonl`, Frontier's uninstall entries, `%LOCALAPPDATA%\Frontier_Developments` and the
usual folders). Linux: `tools/steam_library.py`, `tools/epic_library.py` there and SrvSurvey-XP's `JournalFolderLocator.cs`: Steam native,
Flatpak and Snap, Heroic and Legendary, Lutris, Bottles, plain Wine; the prefix gives the data and the journal folder
(`drive_c/users/<user>/AppData/Local/edup-next`, `.../Saved Games/Frontier Developments/Elite Dangerous`; `<user>` is `steamuser` under
Proton). Never walk a whole disk. Two stores in one prefix or on one Windows account share a data folder: both are listed.

**Fleet.** `fleet.json`: per commander (FID) the ships and the kinds with their `Slots`, plus the ones removed by hand. Matching as in EDHM-UI's
PR 94 (`source_v3/src/Helpers/FrontierFleet.mjs`): the
owned-ship ID and the model together are a ship; a renamed ship keeps its slots; an ID used again by another model starts anew; two ships
of one model stay two; a refresh from Frontier takes away sold ships that came from Frontier and keeps the others. A vehicle seen for the
first time gets the slots of what is loaded at that moment (the caller passes them). The kinds are listed as soon as the commander is known
(`add_kinds`), with *Keep* and *Same*; one that was taken off the list stays off until it is boarded. `slots(vehicle)`, `set_slots`, `remove`, `list` in the
order: ships by model name then nickname, then the kinds (On foot, Nomad, SRV Scarab, SRV Scorpion, SRV Rhino, Fighters).

**Frontier** (`git ... show origin/frontier-oAuth2-shipyard:source_v3/src/Helpers/FrontierApi.js` and `FRONTIER_OAUTH.md` are the reference;
SrvSurvey-XP's `Platform/Frontier/` has the protocol registration and credential store): OAuth 2 code flow with PKCE as a public client,
scopes `auth capi`, custom-scheme redirect, `state` compared in constant time, five minutes, cancel. `GET /profile` on the live host; one
successful refresh a minute, only when the player asks. Tokens in the system's credential store (Windows: DPAPI file or Credential Manager,
mind its 2,560-byte limit; Linux: Secret Service), no plain-text fallback, never in a log or an error text. `CLIENT_ID` and `SCHEME` are two
constants in one file (`edupshipyard`: Frontier's registration form takes no hyphen in a scheme; redirect `edupshipyard://frontier-auth`;
`SHIPYARD_FRONTIER_CLIENT_ID` at build time replaces the ID, and with an empty one `begin` says that linking is not set up). User agent
`EDCD-EDUPShipyard-<version>`. Endpoints are a parameter, so that tests run the whole flow against a local server. The protocol handler is
registered (HKCU; a `.desktop` file and `xdg-mime` on Linux) when the player links, and taken away on unlinking.

As SrvSurvey-XP learned: the login asks for `audience=frontier,steam,epic`, or Steam and Epic accounts have no way in; while the profile
is down (418 or 5xx) `api.orerve.net/2.0/website/user/commanders` has the fleet in the same shape, without the ships' names, so names
already known stay; an empty entry in the keyring is no link; a saved login is read back, since some keyrings keep the old entry beside the
new one; and on Linux the link goes to the program's own entry among the applications where there is one. What the window shows of the link
is in `config.json`: only the Frontier window's buttons ask the system for the login.

```rust
pub struct Client { /* endpoints, store */ }
impl Client {
    pub fn status(&self) -> Result<Status, String>;                  // linked?, commander, last refresh, number of ships
    pub fn begin(&self) -> Result<Pending, String>;                  // .url() to open in the browser
    pub fn finish(&self, pending: Pending, callback_url: &str) -> Result<Status, String>;
    pub fn refresh(&self) -> Result<Profile, String>;                // { fid?, commander, ships: Vec<Ship>, current }
    pub fn unlink(&self) -> Result<(), String>;
}
```

**New versions** (`release`): one `HEAD` request for `github.com/Fenris159/EDUP-Shipyard/releases/latest`, whose redirect names the newest
release's tag, `v1.1`. Nothing is loaded, no address from the answer is ever opened, and drafts and previews are left out by GitHub. Newer is
decided by the numbers. Anything else in the answer is an error, and an error is no news and is not shown.

### 3.4 `app`

One worker thread owns `Journal`, `Fleet` and the `Hud`s and does all file work; the window thread only shows. In the tray there is no
window object at all: it is made when opened and dropped when closed. A second start shows the first one's window and hands it a
`edupshipyard://` link. Software rendering that redraws only what changed: no graphics memory is taken from the game.
See docs/design.md.

The worker asks for a new version at the start, six hours after an answer and fifteen minutes after none, on a thread of its own, unless the
player has switched it off. `update_seen` in `config.json` is the version whose news was opened: it asks for no more attention, after a
restart either. There is no updater: packages belong to the system's package manager, and replacing a running program is the riskiest thing a
small one can do.

## 4. Quality

Unit tests for every rule above, in the crate. Tests that need a player's real files read a folder from the environment
(`SHIPYARD_TEST_JOURNALS`, `SHIPYARD_TEST_THEMES`) and are skipped without it; such files, names and IDs never go into the repository.
`cargo clippy --all-targets` without warnings, `cargo fmt`. Builds for `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-gnu` and
`x86_64-pc-windows-msvc`. A comment says why, in plain English; no comment repeats the code.
