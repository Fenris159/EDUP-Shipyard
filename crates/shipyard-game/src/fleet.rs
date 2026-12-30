use super::{KINDS, Ship, Source, Vehicle, atomic_write, model_name};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry<S> {
    pub vehicle: Vehicle,
    pub ship: Option<Ship>,
    pub slots: S,
    pub removed: bool,
}

pub struct Fleet<S> {
    path: PathBuf,
    commanders: BTreeMap<String, Vec<Entry<S>>>,
}

impl<S: Clone + PartialEq + Serialize + DeserializeOwned> Fleet<S> {
    pub fn open(config_folder: &Path) -> Result<Self, String> {
        let path = config_folder.join("fleet.json");
        let commanders = match fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).map_err(
                |_| "Cannot read fleet.json. Check the file or restore it from a backup.",
            )?,
            Err(e) if e.kind() == ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => {
                return Err(format!(
                    "Cannot open fleet.json. Check the config folder. {e}"
                ));
            }
        };
        Ok(Self { path, commanders })
    }

    pub fn save(&self) -> Result<(), String> {
        let data = serde_json::to_vec_pretty(&self.commanders)
            .map_err(|_| "Cannot encode fleet settings.")?;
        atomic_write(&self.path, &data)
            .map_err(|e| format!("Cannot save fleet.json. Check space and permissions. {e}"))
    }

    pub fn commanders(&self) -> impl Iterator<Item = &str> {
        self.commanders.keys().map(String::as_str)
    }

    pub fn see(&mut self, mut ship: Ship, loaded: &S) -> bool {
        ship.model = super::symbol(&ship.model);
        let vehicle = ship.vehicle();
        let entries = self.commanders.entry(ship.fid.clone()).or_default();
        if let Some(e) = entries.iter_mut().find(|e| e.vehicle == vehicle) {
            if e.ship
                .as_ref()
                .is_some_and(|s| s.source == Source::Frontier)
            {
                ship.source = Source::Frontier;
            }
            // Every ship has an ident, so this event did not say what the ship is called.
            if let Some(known) = &e.ship
                && ship.name.is_empty()
                && ship.ident.is_empty()
            {
                ship.name = known.name.clone();
                ship.ident = known.ident.clone();
            }
            if e.ship.as_ref() == Some(&ship) {
                return false;
            }
            e.ship = Some(ship);
        } else {
            entries.retain(|e| !matches!(e.vehicle, Vehicle::Ship{id,..} if id == ship.id));
            entries.push(Entry {
                vehicle,
                ship: Some(ship),
                slots: loaded.clone(),
                removed: false,
            });
        }
        true
    }

    pub fn gone(&mut self, fid: &str, id: u64) -> bool {
        let Some(entries) = self.commanders.get_mut(fid) else {
            return false;
        };
        let len = entries.len();
        entries.retain(|e| !matches!(e.vehicle, Vehicle::Ship{id: n,..} if n == id));
        entries.len() != len
    }

    pub fn merge_frontier(&mut self, fid: &str, ships: &[Ship], loaded: &S) -> bool {
        let entries = self.commanders.entry(fid.into()).or_default();
        let len = entries.len();
        entries.retain(|e| {
            e.removed
                || e.ship.as_ref().is_none_or(|s| {
                    s.source != Source::Frontier || ships.iter().any(|new| new.id == s.id)
                })
        });
        let mut changed = entries.len() != len;
        for ship in ships {
            let mut new = ship.clone();
            new.fid = fid.into();
            new.source = Source::Frontier;
            // Frontier leaves out the names of some ships, and of all while only its website answers.
            let known = self.commanders.get(fid).and_then(|entries| {
                entries
                    .iter()
                    .filter_map(|e| e.ship.as_ref())
                    .find(|s| s.id == new.id && s.model == super::symbol(&new.model))
            });
            if let Some(known) = known {
                if new.name.is_empty() {
                    new.name.clone_from(&known.name);
                }
                if new.ident.is_empty() {
                    new.ident.clone_from(&known.ident);
                }
            }
            changed |= self.see(new, loaded);
        }
        changed
    }

    pub fn ensure(&mut self, fid: &str, vehicle: &Vehicle, loaded: &S) -> bool {
        let entries = self.commanders.entry(fid.into()).or_default();
        if let Some(entry) = entries.iter_mut().find(|e| &e.vehicle == vehicle) {
            // A listing keeps a hidden row hidden. Boarding it brings its choices back.
            return std::mem::take(&mut entry.removed);
        }
        match vehicle {
            Vehicle::Ship { id, model } => self.see(
                Ship {
                    fid: fid.into(),
                    id: *id,
                    model: model.clone(),
                    name: String::new(),
                    ident: String::new(),
                    source: Source::Journal,
                },
                loaded,
            ),
            Vehicle::Kind(_) => {
                entries.push(Entry {
                    vehicle: vehicle.clone(),
                    ship: None,
                    slots: loaded.clone(),
                    removed: false,
                });
                true
            }
        }
    }

    /// Lists every kind that has no row yet. One that was taken off the list stays off.
    pub fn add_kinds(&mut self, fid: &str, slots: &S) -> bool {
        let entries = self.commanders.entry(fid.into()).or_default();
        let len = entries.len();
        for kind in KINDS {
            let vehicle = Vehicle::Kind(kind.into());
            if !entries.iter().any(|e| e.vehicle == vehicle) {
                entries.push(Entry {
                    vehicle,
                    ship: None,
                    slots: slots.clone(),
                    removed: false,
                });
            }
        }
        entries.len() != len
    }

    pub fn slots(&self, fid: &str, vehicle: &Vehicle) -> Option<&S> {
        self.commanders
            .get(fid)?
            .iter()
            .find(|e| !e.removed && &e.vehicle == vehicle)
            .map(|e| &e.slots)
    }

    pub fn set_slots(&mut self, fid: &str, vehicle: &Vehicle, slots: S) -> bool {
        let normalized;
        let vehicle = match vehicle {
            Vehicle::Ship { id, model } => {
                normalized = Vehicle::Ship {
                    id: *id,
                    model: super::symbol(model),
                };
                &normalized
            }
            _ => vehicle,
        };
        let Some(e) = self
            .commanders
            .get_mut(fid)
            .and_then(|entries| entries.iter_mut().find(|e| &e.vehicle == vehicle))
        else {
            return self.ensure(fid, vehicle, &slots);
        };
        let changed = e.removed || e.slots != slots;
        e.removed = false;
        e.slots = slots;
        changed
    }

    pub fn remove(&mut self, fid: &str, vehicle: &Vehicle) -> bool {
        let Some(e) = self
            .commanders
            .get_mut(fid)
            .and_then(|v| v.iter_mut().find(|e| &e.vehicle == vehicle))
        else {
            return false;
        };
        !std::mem::replace(&mut e.removed, true)
    }

    pub fn list(&self, fid: &str) -> Vec<&Entry<S>> {
        let mut entries: Vec<_> = self
            .commanders
            .get(fid)
            .into_iter()
            .flatten()
            .filter(|e| !e.removed)
            .collect();
        entries.sort_by_cached_key(|e| match &e.vehicle {
            Vehicle::Ship { model, id } => (
                0,
                model_name(model).to_lowercase(),
                e.ship.as_ref().map(|s| s.name.to_lowercase()),
                *id,
            ),
            Vehicle::Kind(k) => (
                1 + KINDS.iter().position(|s| s == k).unwrap_or(KINDS.len()),
                String::new(),
                None,
                0,
            ),
        });
        entries
    }

    pub fn removed(&self, fid: &str) -> impl Iterator<Item = &Entry<S>> {
        self.commanders
            .get(fid)
            .into_iter()
            .flatten()
            .filter(|e| e.removed)
    }
}
