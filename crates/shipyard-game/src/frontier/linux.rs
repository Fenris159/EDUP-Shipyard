use super::{Path, SCHEME};
use std::{
    env, fs,
    io::{ErrorKind, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

const NO_TOOL: &str = "Linking needs secret-tool to keep the login safe. Debian and Ubuntu: sudo apt install libsecret-tools. Arch, Manjaro and CachyOS: sudo pacman -S libsecret.";
const KEYRING: &str = "The keyring does not answer. Unlock it and try again. On KDE Plasma, turn on \"Use KWallet for the Secret Service interface\" in System Settings, KDE Wallet; on other desktops start GNOME Keyring.";
const HANDLER: &str = "The link that brings you back from the browser could not be set up. Install xdg-utils and check that ~/.local/share/applications can be written.";
const HIDDEN: &str = "edup-shipyard-frontier.desktop";

fn tool(name: &str) -> Option<Command> {
    [
        "/usr/bin",
        "/bin",
        "/usr/local/bin",
        "/home/linuxbrew/.linuxbrew/bin",
        "/run/current-system/sw/bin",
    ]
    .into_iter()
    .map(|d| Path::new(d).join(name))
    .find(|p| p.is_file())
    .map(Command::new)
}

fn secret(action: &str, bytes: Option<&[u8]>) -> Result<Option<Vec<u8>>, String> {
    let mut cmd = tool("secret-tool").ok_or(NO_TOOL)?;
    cmd.arg(action);
    if bytes.is_some() {
        cmd.arg("--label=EDUP-Shipyard Frontier login");
    }
    let mut child = cmd
        .args(["application", "edup-shipyard", "service", "frontier"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| KEYRING)?;
    let mut stdin = child.stdin.take().unwrap();
    let wrote = bytes.is_none_or(|data| stdin.write_all(data).is_ok());
    drop(stdin);
    let result = child.wait_with_output().map_err(|_| KEYRING)?;
    if !wrote || !result.status.success() {
        if bytes.is_none() && result.status.code() == Some(1) && result.stderr.is_empty() {
            return Ok(None);
        }
        return Err(KEYRING.into());
    }
    Ok(Some(result.stdout))
}

pub fn load(_: &Path) -> Result<Option<Vec<u8>>, String> {
    secret("lookup", None)
}

pub fn save(_: &Path, data: Option<&[u8]>) -> Result<(), String> {
    let Some(data) = data else {
        return secret("clear", None).map(|_| ());
    };
    if data.len() > 8192 {
        return Err("Frontier's login is too large for secret-tool. Try linking again.".into());
    }
    // Some keyrings add a second entry instead of replacing the first, and then give back either.
    for clear in [false, true] {
        if clear {
            secret("clear", None)?;
        }
        secret("store", Some(data))?;
        if secret("lookup", None)?.is_some_and(|saved| saved.trim_ascii() == data) {
            return Ok(());
        }
    }
    Err("The keyring did not keep the login. Unlock it and link again.".into())
}

/// The program's own entry among the applications takes the link where there is one: a second entry for the same program would have the
/// browser ask which to use.
pub fn protocol(register: bool) -> Result<(), String> {
    // A Flatpak's entry is the system's business: it names the link, and nothing in here could change it.
    if crate::in_flatpak() {
        return Ok(());
    }
    let own = format!("{}.desktop", crate::APP_ID);
    let folder = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .ok_or(HANDLER)?
        .join("applications");
    let hidden = folder.join(HIDDEN);
    let removed = match fs::remove_file(&hidden) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(HANDLER.into()),
        _ => Ok(()),
    };
    // Not on every system, and only a help to those that look the link up in the cache alone.
    let refresh = || {
        if let Some(mut update) = tool("update-desktop-database") {
            let _ = update.arg("-q").arg(&folder).output();
        }
    };
    if !register {
        refresh();
        return removed;
    }
    let exe = env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| env::current_exe().ok())
        .ok_or(HANDLER)?;
    let exe = exe
        .to_str()
        .filter(|s| !s.contains(['\n', '\r']))
        .ok_or(HANDLER)?;
    let mime = format!("x-scheme-handler/{SCHEME}");
    let shared = env::var_os("XDG_DATA_DIRS").filter(|dirs| !dirs.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let installed = env::split_paths(&shared)
        .map(|dir| dir.join("applications"))
        .chain([folder.clone()])
        .any(|dir| fs::read_to_string(dir.join(&own)).is_ok_and(|text| takes(&text, exe, &mime)));
    let name = if installed { &own } else { HIDDEN };
    if !installed {
        crate::atomic_write(&hidden, entry(exe, &mime).as_bytes()).map_err(|_| HANDLER)?;
    }
    refresh();
    let result = tool("xdg-mime")
        .ok_or(HANDLER)?
        .args(["default", name, &mime])
        .output()
        .map_err(|_| HANDLER)?;
    if result.status.success() {
        Ok(())
    } else {
        Err(HANDLER.into())
    }
}

/// Whether the entry starts this very program and hands it links.
fn takes(text: &str, exe: &str, mime: &str) -> bool {
    let value = |key: &str| {
        text.lines()
            .take_while(|l| !l.starts_with("[Desktop Action"))
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
    };
    value("TryExec") == Some(&exe.replace('\\', "\\\\"))
        && value("Exec").is_some_and(|e| e.ends_with(" %u"))
        && value("MimeType").is_some_and(|m| m.split(';').any(|m| m == mime))
}

fn entry(exe: &str, mime: &str) -> String {
    // The program's path is checked before "%%" is read as "%", so such a path has to be an argument.
    let env = if exe.contains('%') {
        "/usr/bin/env "
    } else {
        ""
    };
    let quoted = exe
        .replace('\\', "\\\\\\\\")
        .replace('"', "\\\\\"")
        .replace('$', "\\\\$")
        .replace('`', "\\\\`")
        .replace('%', "%%");
    format!(
        "[Desktop Entry]\nType=Application\nName=EDUP-Shipyard\nIcon={}\nNoDisplay=true\nTryExec={}\nExec={env}\"{quoted}\" %u\nMimeType={mime};\n",
        crate::APP_ID,
        exe.replace('\\', "\\\\")
    )
}

#[test]
fn links_go_to_the_installed_entry_of_this_program_only() {
    let mime = "x-scheme-handler/edupshipyard";
    let text = entry("/home/a b/edup-shipyard", mime);
    assert!(takes(&text, "/home/a b/edup-shipyard", mime));
    assert!(!takes(&text, "/opt/edup-shipyard", mime));
    assert!(!takes(
        &text.replace(" %u", ""),
        "/home/a b/edup-shipyard",
        mime
    ));
    assert!(!takes(
        &text.replace("MimeType", "X"),
        "/home/a b/edup-shipyard",
        mime
    ));
    assert!(entry("/home/100%/x", mime).contains("Exec=/usr/bin/env \"/home/100%%/x\" %u\n"));
}
