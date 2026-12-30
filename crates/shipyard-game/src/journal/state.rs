use super::Event;
use crate::{KINDS, Ship, Source, Vehicle, symbol};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct State {
    pub install: usize,
    pub fid: String,
    pub name: String,
    pub running: bool,
    pub ships: BTreeMap<u64, Ship>,
    pub stored: bool,
    pub vehicle: Option<Vehicle>,
    pub(super) own: Option<Vehicle>,
    pub(super) parked: BTreeMap<u64, String>,
    pub(super) active: Option<u64>,
    /// The ID of what the player got into, when this journal does not say what it is. It counts as a Scarab until an older one does.
    pub(super) guessed: Option<u64>,
    pub(super) fighter_launch: bool,
    pub(super) passenger: bool,
    pub(super) dead: bool,
    /// The commander, ships and ship of the session before. A session that begins in an SRV or on foot does not name the ship.
    pub(super) before: Option<(String, BTreeMap<u64, Ship>, Option<Vehicle>)>,
}

fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

/// Whether the player can get out of it and back in: an SRV, the Nomad, or one too new for `KINDS`.
fn waits(kind: &str) -> bool {
    !matches!(kind, "on-foot" | "fighters")
}

pub(super) fn parse(line: &[u8]) -> Option<Value> {
    let line = std::str::from_utf8(line)
        .ok()?
        .trim_start_matches('\u{feff}');
    let (_, field) = line.split_once("\"event\"")?;
    let event = field
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?
        .split_once('"')?
        .0;
    match event {
        "Fileheader" | "Commander" | "LoadGame" | "Loadout" | "ShipyardSwap" | "ShipyardNew"
        | "ShipyardBuy" | "LaunchSRV" | "LaunchVessel" | "DockSRV" | "SRVDestroyed"
        | "LaunchFighter" | "DockFighter" | "FighterDestroyed" | "Embark" | "Disembark"
        | "SetUserShipName" | "StoredShips" | "ShipyardSell" | "SellShipOnRebuy" | "Died"
        | "Resurrect" | "Shutdown" => serde_json::from_str(line).ok(),
        _ => None,
    }
}

impl State {
    pub fn game(&mut self, running: bool, out: &mut Vec<Event>) {
        if self.running != running {
            self.running = running;
            out.push(Event::Game {
                install: self.install,
                running,
            });
        }
    }

    fn remember(&mut self, v: &Value, id: u64, model: String, out: &mut Vec<Event>) -> Vehicle {
        let old = self.ships.get(&id).filter(|s| s.model == model);
        let name = v
            .get("UserShipName")
            .or_else(|| v.get("ShipName"))
            .or_else(|| v.get("Name"))
            .and_then(Value::as_str);
        let ident = v
            .get("UserShipId")
            .or_else(|| v.get("ShipIdent"))
            .or_else(|| v.get("ShipIDent"))
            .and_then(Value::as_str);
        let ship = Ship {
            fid: self.fid.clone(),
            id,
            model,
            name: name
                .or_else(|| old.map(|s| s.name.as_str()))
                .unwrap_or_default()
                .into(),
            ident: ident
                .or_else(|| old.map(|s| s.ident.as_str()))
                .unwrap_or_default()
                .into(),
            source: Source::Journal,
        };
        let vehicle = ship.vehicle();
        if !self.fid.is_empty() && old != Some(&ship) {
            out.push(Event::ShipSeen(ship.clone()));
            self.ships.insert(id, ship);
        }
        vehicle
    }

    pub(super) fn board(&mut self, id: Option<u64>, kind: &str) {
        self.guessed = None;
        self.fighter_launch = false;
        self.passenger = false;
        self.active = id;
        if let Some(id) = id
            && waits(kind)
        {
            self.parked.insert(id, kind.into());
        }
        self.vehicle = Some(Vehicle::Kind(kind.into()));
    }

    fn main_ship(&mut self) {
        self.passenger = false;
        self.active = None;
        self.fighter_launch = false;
        self.vehicle = self.own.clone();
    }

    pub fn apply(&mut self, v: &Value, out: &mut Vec<Event>) {
        let event = string(v, "event");
        if matches!(event, "Fileheader" | "LoadGame" | "Commander") {
            self.game(true, out);
        }
        if matches!(event, "Commander" | "LoadGame") {
            let fid = string(v, "FID");
            let name = string(
                v,
                if event == "Commander" {
                    "Name"
                } else {
                    "Commander"
                },
            );
            if !fid.is_empty() && (fid != self.fid || (!name.is_empty() && name != self.name)) {
                if fid != self.fid {
                    let before = self.before.take().filter(|b| b.0 == fid);
                    let (_, ships, own) = before.unwrap_or_default();
                    *self = Self {
                        install: self.install,
                        running: true,
                        fid: fid.into(),
                        ships,
                        own,
                        ..Self::default()
                    };
                }
                self.name = name.into();
                out.push(Event::Commander {
                    fid: self.fid.clone(),
                    name: self.name.clone(),
                });
            }
        }
        let id = v["ID"].as_u64();
        let ship_id = v["NewShipID"].as_u64().or_else(|| v["ShipID"].as_u64());
        if matches!(
            event,
            "ShipyardSell" | "SellShipOnRebuy" | "ShipyardBuy" | "ShipyardSwap" | "ShipyardNew"
        ) && let Some(sold) = v["SellShipID"].as_u64().or_else(|| {
            matches!(event, "SellShipOnRebuy" | "ShipyardSell")
                .then_some(ship_id)
                .flatten()
        }) && !self.fid.is_empty()
        {
            self.ships.remove(&sold);
            if matches!(self.own, Some(Vehicle::Ship{id,..}) if id==sold) {
                self.own = None;
            }
            out.push(Event::ShipGone {
                fid: self.fid.clone(),
                id: sold,
            });
        }
        match event {
            "LoadGame" | "Loadout" | "ShipyardSwap" | "ShipyardNew" | "SetUserShipName" => {
                let raw = v["Ship"].as_str().unwrap_or_else(|| string(v, "ShipType"));
                let model = if raw.is_empty() {
                    ship_id
                        .and_then(|n| self.ships.get(&n))
                        .map(|s| s.model.clone())
                        .unwrap_or_default()
                } else {
                    symbol(raw)
                };
                if matches!(event, "LoadGame" | "ShipyardSwap" | "ShipyardNew") {
                    self.dead = false;
                    self.passenger = false;
                }
                if model.contains("suit") || model == "on-foot" {
                    self.board(None, "on-foot");
                } else if KINDS.contains(&model.as_str()) {
                    self.board(ship_id, &model);
                } else if let Some(n) = ship_id
                    && !model.is_empty()
                    && !self.passenger
                {
                    let ship = self.remember(v, n, model, out);
                    if event != "SetUserShipName" {
                        self.own = Some(ship);
                        if event != "Loadout"
                            || self.vehicle.is_none()
                            || matches!(self.vehicle, Some(Vehicle::Ship { .. }))
                        {
                            self.main_ship();
                        }
                    }
                }
            }
            "StoredShips" => {
                self.stored = true;
                for key in ["ShipsHere", "ShipsRemote"] {
                    for item in v[key].as_array().into_iter().flatten() {
                        if let (Some(id), Some(model)) =
                            (item["ShipID"].as_u64(), item["ShipType"].as_str())
                            && !model.is_empty()
                        {
                            self.remember(item, id, symbol(model), out);
                        }
                    }
                }
            }
            "LaunchSRV" | "LaunchVessel" if v["PlayerControlled"] != false => {
                let (key, usual) = if event == "LaunchSRV" {
                    ("SRVType", "testbuggy")
                } else {
                    ("VesselType", "lander01")
                };
                let kind = symbol(string(v, key));
                self.board(id, if kind.is_empty() { usual } else { &kind });
            }
            // How the game wrote the Nomad's launch before it had LaunchVessel.
            "LaunchFighter" if v["PlayerControlled"] == true => {
                let nomad = id
                    .and_then(|n| self.parked.get(&n))
                    .is_some_and(|k| k == "lander01")
                    || string(v, "").eq_ignore_ascii_case("lander01");
                self.board(id, if nomad { "lander01" } else { "fighters" });
                self.fighter_launch = true;
            }
            "DockSRV" | "DockFighter" | "SRVDestroyed" | "FighterDestroyed" => {
                if let Some(n) = id {
                    if event == "SRVDestroyed" {
                        self.parked.remove(&n);
                    }
                    if event == "DockSRV"
                        && let Some(kind) = v["SRVType"].as_str()
                    {
                        self.parked.insert(n, symbol(kind));
                    }
                    if self.active.is_some_and(|i| i != n) {
                        return;
                    }
                }
                if self.active.is_some()
                    || self.fighter_launch
                    || matches!(&self.vehicle,Some(Vehicle::Kind(k)) if k!="on-foot")
                {
                    self.main_ship();
                }
            }
            "Embark" | "Disembark" => {
                self.passenger = false;
                if v["Taxi"] == true || v["Multicrew"] == true {
                    self.passenger = event == "Embark";
                    return;
                }
                if event == "Disembark" {
                    if v["SRV"] == true
                        && let (Some(n), Some(Vehicle::Kind(k))) = (id, &self.vehicle)
                    {
                        if self.fighter_launch && k == "fighters" {
                            self.parked.insert(n, "lander01".into());
                        } else if waits(k) && self.guessed != Some(n) {
                            self.parked.insert(n, k.clone());
                        }
                    }
                    self.board(None, "on-foot");
                } else if v["SRV"] == true {
                    let known = id.and_then(|n| self.parked.get(&n)).cloned();
                    self.board(id, known.as_deref().unwrap_or("testbuggy"));
                    if known.is_none()
                        && let Some(n) = id
                    {
                        self.parked.remove(&n);
                        self.guessed = id;
                    }
                } else {
                    if let Some(s) = id.and_then(|n| self.ships.get(&n)) {
                        self.own = Some(s.vehicle());
                    }
                    self.main_ship();
                }
            }
            "Died" | "Resurrect" => {
                self.dead = event == "Died";
                self.main_ship();
                if self.dead {
                    self.vehicle = None;
                }
            }
            "Shutdown" => self.game(false, out),
            _ => {}
        }
    }

    pub fn reconcile(&mut self, status: &Value) {
        let flags = status["Flags"].as_u64().unwrap_or_default();
        let flags2 = status["Flags2"].as_u64().unwrap_or_default();
        if self.passenger || self.dead || flags2 & 0x60006 != 0 {
            return;
        }
        // During launch Status can still describe the ship we just left.
        if self.fighter_launch {
            if flags & 0x04000000 != 0 {
                self.board(self.active, "lander01");
            } else if flags & 0x02000000 != 0 {
                self.board(self.active, "fighters");
            }
        } else if self.vehicle.is_none() {
            if flags2 & 1 != 0 {
                self.board(None, "on-foot");
            } else if flags & 0x04000000 != 0 {
                self.board(None, "testbuggy");
            } else if flags & 0x02000000 != 0 {
                self.board(None, "fighters");
            } else if flags & 0x01000000 != 0 {
                self.main_ship();
            }
        }
    }
}
