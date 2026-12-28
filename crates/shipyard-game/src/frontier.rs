#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(windows)]
use windows as os;

use crate::{Ship, Source, symbol};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
use subtle::ConstantTimeEq;

/// EDUP-Shipyard's registration at Frontier. It names the program and is no secret; a fork can build with its own.
const CLIENT_ID: &str = match option_env!("SHIPYARD_FRONTIER_CLIENT_ID") {
    Some(id) => id,
    None => "ea17a4c7-ff74-4df7-80cc-39313e4d2139",
};
pub const SCHEME: &str = "edupshipyard";
const REDIRECT: &str = "edupshipyard://frontier-auth";
const INVALID: &str = "Frontier returned an unreadable response. Try again later.";
const RELINK: &str = "Frontier authorization expired. Link your account again.";
const CALLBACK: &str = "The Frontier callback is invalid. Start linking again.";
const STORAGE: &str =
    "Cannot read the saved Frontier authorization. Unlink the account and try again.";

struct Endpoints {
    authorize: String,
    token: String,
    profile: String,
    /// The commander as Frontier's website has it, for when the profile is down: the same members, fewer details.
    website: String,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Status {
    pub linked: bool,
    pub commander: String,
    pub last_refresh: Option<SystemTime>,
    pub ship_count: usize,
}

#[derive(Debug)]
pub struct Profile {
    pub fid: Option<String>,
    pub commander: String,
    pub ships: Vec<Ship>,
    pub current: Option<u64>,
}

pub struct Pending {
    url: String,
    state: String,
    verifier: String,
    start: Instant,
}

impl Pending {
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn expired(&self) -> bool {
        self.start.elapsed() >= Duration::from_secs(300)
    }
    pub fn cancel(self) {}
    /// Whether the link is an answer to this login: it has its state.
    pub fn answers(&self, url: &str) -> bool {
        let query = url.split_once('?').map_or("", |(_, query)| query);
        form_urlencoded::parse(query.as_bytes())
            .find(|(key, _)| key == "state")
            .is_some_and(|(_, state)| self.state.as_bytes().ct_eq(state.as_bytes()).into())
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: String,
    expires: Option<SystemTime>,
    status: Status,
}

enum Vault {
    System(PathBuf),
    #[cfg(test)]
    Memory(std::cell::RefCell<Option<Vec<u8>>>),
}

impl Vault {
    fn load(&self) -> Result<Option<Tokens>, String> {
        let bytes = match self {
            Self::System(folder) => os::load(folder)?,
            #[cfg(test)]
            Self::Memory(data) => data.borrow().clone(),
        };
        // Some keyrings give an empty entry back after it was cleared.
        bytes
            .filter(|v| !v.trim_ascii().is_empty())
            .map(|v| serde_json::from_slice(&v).map_err(|_| STORAGE.into()))
            .transpose()
    }

    fn save(&self, tokens: Option<&Tokens>) -> Result<(), String> {
        let data = tokens
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|_| STORAGE)?;
        match self {
            Self::System(folder) => os::save(folder, data.as_deref()),
            #[cfg(test)]
            Self::Memory(cell) => {
                cell.replace(data);
                Ok(())
            }
        }
    }

    fn protocol(&self, register: bool) -> Result<(), String> {
        match self {
            Self::System(_) => os::protocol(register),
            #[cfg(test)]
            Self::Memory(_) => Ok(()),
        }
    }
}

pub struct Client {
    endpoints: Endpoints,
    id: &'static str,
    vault: Vault,
    http: ureq::Agent,
}

fn random() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| "Cannot obtain secure randomness. Try linking again.")?;
    Ok(B64.encode(bytes))
}

fn callback<'a>(pending: &Pending, url: &'a str) -> Result<std::borrow::Cow<'a, str>, String> {
    if pending.expired() {
        return Err("Frontier linking timed out. Start again.".into());
    }
    if url.len() > 16384
        || url.contains('#')
        || url
            .split('%')
            .skip(1)
            .any(|s| s.len() < 2 || !s.as_bytes()[..2].iter().all(u8::is_ascii_hexdigit))
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CALLBACK.into());
    }
    let query = url
        .strip_prefix(REDIRECT)
        .and_then(|s| s.strip_prefix('?').or_else(|| s.strip_prefix("/?")))
        .ok_or(CALLBACK)?;
    let mut state = None;
    let mut code = None;
    let mut denied = false;
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "code" if code.is_none() => code = Some(value),
            "state" if state.is_none() => state = Some(value),
            "error" => denied = true,
            "state" | "code" => return Err(CALLBACK.into()),
            _ => {}
        }
    }
    if !bool::from(
        pending
            .state
            .as_bytes()
            .ct_eq(state.ok_or(CALLBACK)?.as_bytes()),
    ) {
        return Err("Frontier returned an invalid security state. Start linking again.".into());
    }
    if denied {
        return Err("Frontier linking was cancelled or declined.".into());
    }
    code.filter(|c| !c.is_empty() && c.is_ascii() && c.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or_else(|| CALLBACK.into())
}

fn response(mut r: ureq::http::Response<ureq::Body>, limit: u64) -> Result<Value, String> {
    match r.status().as_u16() {
        200 => {}
        401 | 422 => return Err(RELINK.into()),
        429 => {
            return Err(
                "Frontier is limiting requests (429). Wait a minute before refreshing.".into(),
            );
        }
        418 => return Err("Frontier's servers are in maintenance. Try again later.".into()),
        code => {
            return Err(format!(
                "Frontier request failed ({code}). Try again later."
            ));
        }
    }
    let bytes = r
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| INVALID)?;
    serde_json::from_slice(&bytes).map_err(|_| INVALID.into())
}

fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

fn profile(v: Value) -> Result<Profile, String> {
    let c = &v["commander"];
    let commander = c["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(INVALID)?
        .to_owned();
    let fid = c["fid"]
        .as_str()
        .or_else(|| v["fid"].as_str())
        .or_else(|| c["FID"].as_str())
        .filter(|s| !s.is_empty())
        .map(String::from);
    let current = number(&v["ship"]["id"]).or_else(|| number(&c["currentShipId"]));
    let mut ships = Vec::<Ship>::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut append = |item: &Value, key: Option<u64>| -> Result<(), String> {
        if item.is_null() {
            return Ok(());
        }
        let id = if item.get("id").is_some() {
            number(&item["id"])
        } else {
            key
        }
        .ok_or(INVALID)?;
        if !ids.insert(id) {
            return Ok(());
        }
        let raw = ["name", "shipType", "ship"]
            .into_iter()
            .find_map(|k| item[k].as_str().filter(|s| !s.trim().is_empty()))
            .ok_or(INVALID)?;
        ships.push(Ship {
            fid: fid.clone().unwrap_or_default(),
            id,
            model: symbol(raw),
            name: item["shipName"].as_str().unwrap_or_default().trim().into(),
            ident: item["shipID"].as_str().unwrap_or_default().trim().into(),
            source: Source::Frontier,
        });
        Ok(())
    };
    match &v["ships"] {
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                append(item, Some(i as u64))?;
            }
        }
        Value::Object(items) => {
            for (key, item) in items {
                append(item, key.parse().ok())?;
            }
        }
        _ => return Err(INVALID.into()),
    }
    append(&v["ship"], current)?;
    Ok(Profile {
        fid,
        commander,
        ships,
        current,
    })
}

impl Client {
    pub fn new(config_folder: &Path) -> Self {
        Self::with_endpoints(
            Endpoints {
                authorize: "https://auth.frontierstore.net/auth".into(),
                token: "https://auth.frontierstore.net/token".into(),
                profile: "https://companion.orerve.net/profile?language=en".into(),
                website: "https://api.orerve.net/2.0/website/user/commanders".into(),
            },
            CLIENT_ID.trim(),
            Vault::System(config_folder.to_owned()),
            Duration::from_secs(30),
        )
    }

    fn with_endpoints(
        endpoints: Endpoints,
        id: &'static str,
        vault: Vault,
        timeout: Duration,
    ) -> Self {
        #[expect(
            deprecated,
            reason = "ring keeps the MinGW build small without an external CMake toolchain."
        )]
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(rustls::crypto::ring::default_provider().into())
            .build();
        let http = ureq::Agent::config_builder()
            .tls_config(tls)
            .proxy(None)
            .user_agent(concat!("EDCD-EDUPShipyard-", env!("CARGO_PKG_VERSION")))
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .http_status_as_error(false)
            .https_only(
                !(cfg!(test)
                    && [
                        &endpoints.authorize,
                        &endpoints.token,
                        &endpoints.profile,
                        &endpoints.website,
                    ]
                    .iter()
                    .all(|url| url.starts_with("http://127.0.0.1:"))),
            )
            .build()
            .into();
        Self {
            endpoints,
            id,
            vault,
            http,
        }
    }

    pub fn status(&self) -> Result<Status, String> {
        Ok(self
            .vault
            .load()?
            .map(|tokens| tokens.status)
            .unwrap_or_default())
    }

    pub fn begin(&self) -> Result<Pending, String> {
        if self.id.is_empty() {
            return Err("Frontier linking is not set up in this build.".into());
        }
        match self.vault.load() {
            // From another computer or account, and of no use here: the new login takes its place.
            Err(error) if error == STORAGE => self.vault.save(None)?,
            other => drop(other?),
        }
        let verifier = random()?;
        let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
        let state = random()?;
        let query = form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                // Without the other two the login page has no way in for Steam and Epic accounts.
                ("audience", "frontier,steam,epic"),
                ("scope", "auth capi"),
                ("response_type", "code"),
                ("client_id", self.id),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("state", &state),
                ("redirect_uri", REDIRECT),
            ])
            .finish();
        self.vault.protocol(true)?;
        Ok(Pending {
            url: format!("{}?{query}", self.endpoints.authorize),
            state,
            verifier,
            start: Instant::now(),
        })
    }

    pub fn finish(&self, pending: Pending, callback_url: &str) -> Result<Status, String> {
        let code = callback(&pending, callback_url)?;
        let mut tokens = Tokens::default();
        self.exchange(
            &mut tokens,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("code_verifier", &pending.verifier),
                ("redirect_uri", REDIRECT),
            ],
        )?;
        Ok(tokens.status)
    }

    fn exchange(&self, tokens: &mut Tokens, form: &[(&str, &str)]) -> Result<(), String> {
        let r = self
            .http
            .post(&self.endpoints.token)
            .send_form(form.iter().copied().chain([("client_id", self.id)]))
            .map_err(
                |_| "Cannot reach Frontier for authorization. Check your connection and try again.",
            )?;
        if tokens.status.linked && matches!(r.status().as_u16(), 400 | 401) {
            self.vault.save(None)?;
            return Err(RELINK.into());
        }
        let v = response(r, 65536)?;
        tokens.access = v["access_token"]
            .as_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or(INVALID)?
            .into();
        if let Some(refresh) = v["refresh_token"].as_str().filter(|s| !s.is_empty()) {
            tokens.refresh = refresh.into();
        }
        tokens.expires = SystemTime::now().checked_add(Duration::from_secs(
            number(&v["expires_in"]).ok_or(INVALID)?,
        ));
        tokens.status.linked = true;
        self.vault.save(Some(tokens))
    }

    fn renew(&self, tokens: &mut Tokens) -> Result<(), String> {
        if tokens.refresh.is_empty() {
            self.vault.save(None)?;
            return Err(RELINK.into());
        }
        let refresh = tokens.refresh.clone();
        self.exchange(
            tokens,
            &[("grant_type", "refresh_token"), ("refresh_token", &refresh)],
        )
    }

    pub fn refresh(&self) -> Result<Profile, String> {
        let mut tokens = self
            .vault
            .load()?
            .ok_or("Link your Frontier account first.")?;
        if tokens
            .status
            .last_refresh
            .is_some_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(60))
        {
            return Err("Wait a minute between successful fleet refreshes.".into());
        }
        if tokens
            .expires
            .is_none_or(|t| t <= SystemTime::now() + Duration::from_secs(60))
        {
            self.renew(&mut tokens)?;
        }
        let request = |from: &str, access: &str| {
            self.http.get(from)
            .header("Authorization",format!("Bearer {access}")).header("Accept","application/json")
            .call().map_err(|_|"Cannot reach Frontier for fleet data. Check your connection and try again.")
        };
        let mut r = request(&self.endpoints.profile, &tokens.access)?;
        if matches!(r.status().as_u16(), 401 | 422) {
            self.renew(&mut tokens)?;
            r = request(&self.endpoints.profile, &tokens.access)?;
        }
        // 418 is Frontier's answer during maintenance.
        if matches!(r.status().as_u16(), 418 | 500..) {
            r = request(&self.endpoints.website, &tokens.access)?;
        }
        let result = profile(response(r, 8 * 1024 * 1024)?)?;
        tokens.status.commander = result.commander.clone();
        tokens.status.ship_count = result.ships.len();
        tokens.status.last_refresh = Some(SystemTime::now());
        self.vault.save(Some(&tokens))?;
        Ok(result)
    }

    pub fn unlink(&self) -> Result<(), String> {
        let cleared = self.vault.save(None);
        self.vault.protocol(false)?;
        cleared
    }
}

#[cfg(test)]
mod tests;
