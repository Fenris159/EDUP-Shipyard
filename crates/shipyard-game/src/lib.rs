mod detect;
mod fleet;
pub mod frontier;
mod http;
mod journal;
#[cfg(windows)]
mod registry;
pub mod release;

pub use detect::{Install, Store, check_game_folder, find_installs};
pub use fleet::{Entry, Fleet};
pub use journal::{Event, Journal, Waker};

use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    fs,
    io::{self, Write},
    path::Path,
};

/// The program's name among a Linux system's applications: its entry, its icon, its Flatpak.
pub const APP_ID: &str = "io.github.fenris159.EDUP-Shipyard";

/// Whether this runs from a Flatpak, which has folders of its own and sees only the user's folders it was given.
pub fn in_flatpak() -> bool {
    cfg!(target_os = "linux") && Path::new("/.flatpak-info").exists()
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Vehicle {
    Ship { id: u64, model: String },
    Kind(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Journal,
    Frontier,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Ship {
    pub fid: String,
    pub id: u64,
    pub model: String,
    pub name: String,
    pub ident: String,
    pub source: Source,
}

impl Ship {
    pub fn vehicle(&self) -> Vehicle {
        Vehicle::Ship {
            id: self.id,
            model: self.model.clone(),
        }
    }
}

pub const KINDS: [&str; 6] = [
    "on-foot",
    "lander01",
    "testbuggy",
    "combat_multicrew_srv_01",
    "mev_rhino",
    "fighters",
];

const MODELS: &[(&str, &str)] = &[
    ("adder", "Adder"),
    ("cobramkiii", "Cobra Mk III"),
    ("cobramkiv", "Cobra Mk IV"),
    ("cobramkv", "Cobra Mk V"),
    ("diamondbackxl", "Diamondback Explorer"),
    ("diamondback", "Diamondback Scout"),
    ("dolphin", "Dolphin"),
    ("eagle", "Eagle"),
    ("hauler", "Hauler"),
    ("empire_courier", "Imperial Courier"),
    ("empire_eagle", "Imperial Eagle"),
    ("smallcombat01_nx", "Kestrel Mk II"),
    ("sidewinder", "Sidewinder"),
    ("viper", "Viper Mk III"),
    ("viper_mkiv", "Viper Mk IV"),
    ("vulture", "Vulture"),
    ("typex_3", "Alliance Challenger"),
    ("typex", "Alliance Chieftain"),
    ("typex_2", "Alliance Crusader"),
    ("asp", "Asp Explorer"),
    ("asp_scout", "Asp Scout"),
    ("corsair", "Corsair"),
    ("federation_dropship_mkii", "Federal Assault Ship"),
    ("federation_dropship", "Federal Dropship"),
    ("federation_gunship", "Federal Gunship"),
    ("ferdelance", "Fer-de-Lance"),
    ("independant_trader", "Keelback"),
    ("krait_mkii", "Krait Mk II"),
    ("krait_light", "Krait Phantom"),
    ("mediumtransport01", "Lynx Highliner"),
    ("mamba", "Mamba"),
    ("mandalay", "Mandalay"),
    ("python", "Python"),
    ("python_nx", "Python Mk II"),
    ("lakonminer", "Type-11 Prospector"),
    ("type6", "Type-6 Transporter"),
    ("type8", "Type-8 Transporter"),
    ("anaconda", "Anaconda"),
    ("anacondamkii", "Anaconda Mk II"),
    ("mediumsmuggler01", "Copperhead"),
    ("belugaliner", "Beluga Liner"),
    ("explorer_nx", "Caspian Explorer"),
    ("federation_corvette", "Federal Corvette"),
    ("empire_trader", "Imperial Clipper"),
    ("cutter", "Imperial Cutter"),
    ("orca", "Orca"),
    ("panthermkii", "Panther Clipper Mk II"),
    ("type9_military", "Type-10 Defender"),
    ("type7", "Type-7 Transporter"),
    ("type9", "Type-9 Heavy"),
    ("on-foot", "On foot"),
    ("lander01", "Nomad"),
    ("testbuggy", "SRV Scarab"),
    ("combat_multicrew_srv_01", "SRV Scorpion"),
    ("mev_rhino", "SRV Rhino"),
    ("fighters", "Fighters"),
];

pub fn model_name(symbol: &str) -> Cow<'_, str> {
    if let Some((_, name)) = MODELS
        .iter()
        .find(|(id, _)| symbol.eq_ignore_ascii_case(id))
    {
        return Cow::Borrowed(name);
    }
    Cow::Owned(
        symbol
            .split(['_', '-', ' '])
            .filter_map(|part| {
                let mut chars = part.chars();
                Some(format!(
                    "{}{}",
                    chars.next()?.to_uppercase(),
                    chars.as_str()
                ))
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

fn symbol(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    let id = lower
        .trim_start_matches("$shipname_")
        .trim_end_matches(';')
        .trim_end_matches("_name");
    if let Some((key, _)) = MODELS.iter().find(|(key, _)| *key == id) {
        return key.to_string();
    }
    let simple = |s: &str| {
        s.bytes()
            .filter(u8::is_ascii_alphanumeric)
            .map(|b| b.to_ascii_lowercase())
            .collect::<Vec<_>>()
    };
    let want = simple(id);
    MODELS
        .iter()
        .find(|(key, name)| simple(key) == want || simple(name) == want)
        .map_or(id, |(key, _)| *key)
        .to_string()
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!(
        "{}.tmp",
        getrandom::u64().map_err(io::Error::other)?
    ));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        shipyard_files::patiently(|| fs::rename(&tmp, path))
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
