//! What differs between Windows and Linux: one running program, starting with the computer, opening the browser.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
};

/// What a second start hands to the first: show the window, or a link the browser opened.
#[derive(Debug, PartialEq)]
pub enum Message {
    Show,
    Link(String),
}

impl Message {
    fn read(from: impl Read) -> Option<Self> {
        let mut line = String::new();
        BufReader::new(from.take(16 * 1024)).read_line(&mut line).ok()?;
        match line.trim_end() {
            "show" => Some(Self::Show),
            link if is_link(link) => Some(Self::Link(link.into())),
            _ => None,
        }
    }
    fn write(&self, mut to: impl Write) -> io::Result<()> {
        match self {
            Self::Show => writeln!(to, "show"),
            Self::Link(link) => writeln!(to, "{link}"),
        }
    }
}

pub fn is_link(text: &str) -> bool {
    text.strip_prefix(shipyard_game::frontier::SCHEME).is_some_and(|rest| rest.starts_with("://")) && !text.contains(['\n', '\r'])
}

fn program() -> io::Result<PathBuf> {
    // An AppImage runs from a mount that is gone after it ends.
    std::env::var_os("APPIMAGE").map_or_else(std::env::current_exe, |path| Ok(path.into()))
}

#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
mod unix {
    use super::*;
    use shipyard_game::{APP_ID, in_flatpak};
    use std::{
        fs,
        os::unix::net::{UnixListener, UnixStream},
        process::{Command, Stdio},
        time::Duration,
    };

    fn socket() -> PathBuf {
        match std::env::var_os("XDG_RUNTIME_DIR") {
            // The one folder there that two starts of the same Flatpak share.
            Some(folder) if in_flatpak() => PathBuf::from(folder).join("app").join(APP_ID).join("edup-shipyard.sock"),
            Some(folder) => PathBuf::from(folder).join("edup-shipyard.sock"),
            None => crate::config::folder().join("edup-shipyard.sock"),
        }
    }

    /// Hands the message to the program that runs already, and is false then. Otherwise this one is the first and `heard` gets later messages.
    pub fn first(message: &Message, heard: impl Fn(Message) + Send + 'static) -> io::Result<bool> {
        first_at(&socket(), message, heard)
    }

    pub(super) fn first_at(path: &std::path::Path, message: &Message, heard: impl Fn(Message) + Send + 'static) -> io::Result<bool> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // The lock says who is first and ends with the program. The socket's file does not, and two starts at once would both miss it.
        let lock = fs::File::create(path.with_extension("lock"))?;
        if matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)) {
            for _ in 0..20 {
                if let Ok(stream) = UnixStream::connect(path) {
                    message.write(stream)?;
                    return Ok(false);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            return Err(io::Error::other("EDUP-Shipyard runs already and does not answer"));
        }
        let _ = fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        std::thread::Builder::new().name("messages".into()).spawn(move || {
            let _lock = lock;
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                if let Some(message) = Message::read(stream) {
                    heard(message);
                }
            }
        })?;
        Ok(true)
    }

    fn autostart_file() -> Option<PathBuf> {
        let own = if in_flatpak() { "HOST_XDG_CONFIG_HOME" } else { "XDG_CONFIG_HOME" };
        let base = std::env::var_os(own).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
        Some(base.join(format!("autostart/{APP_ID}.desktop")))
    }

    pub fn autostart() -> bool {
        autostart_file().is_some_and(|f| f.is_file())
    }

    pub fn set_autostart(on: bool) -> io::Result<()> {
        let file = autostart_file().ok_or(io::ErrorKind::NotFound)?;
        if !on {
            return fs::remove_file(file).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) });
        }
        fs::create_dir_all(file.parent().unwrap_or(&file))?;
        // Quoting as the Desktop Entry Specification has it.
        let start = if in_flatpak() {
            format!("flatpak run {APP_ID}")
        } else {
            format!(
                "\"{}\"",
                program()?.to_string_lossy().replace('\\', "\\\\\\\\").replace('"', "\\\\\"").replace('$', "\\\\$").replace('`', "\\\\`").replace('%', "%%")
            )
        };
        fs::write(
            file,
            format!(
                "[Desktop Entry]\nType=Application\nName=EDUP-Shipyard\nComment=Changes the HUD theme with the ship\nExec={start} --autostart\nIcon={APP_ID}\nX-GNOME-Autostart-enabled=true\n"
            ),
        )
    }

    pub fn browse(url: &str) -> io::Result<()> {
        // Not the libraries of an AppImage: the browser has its own.
        let mut child =
            Command::new("xdg-open").arg(url).env_remove("LD_LIBRARY_PATH").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        ffi::{OsStr, OsString},
        fs::{File, OpenOptions},
        os::windows::{ffi::OsStrExt, io::FromRawHandle},
        ptr::{null, null_mut},
        time::Duration,
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_PIPE_CONNECTED, ERROR_SUCCESS, GetLastError, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND},
        System::{
            Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT},
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };

    fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    fn pipe_name() -> OsString {
        let mut name = OsString::from(r"\\.\pipe\EDUP-Shipyard-");
        name.push(std::env::var_os("USERNAME").unwrap_or_default());
        name
    }

    fn pipe(first: bool) -> Option<File> {
        let mode = PIPE_ACCESS_INBOUND | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
        let kind = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // SAFETY: the name ends with a zero, and the handle is owned by the file from here on.
        unsafe {
            let handle = CreateNamedPipeW(wide(pipe_name()).as_ptr(), mode, kind, PIPE_UNLIMITED_INSTANCES, 0, 16 * 1024, 0, null());
            (handle != INVALID_HANDLE_VALUE).then(|| File::from_raw_handle(handle))
        }
    }

    /// Hands the message to the program that runs already, and is false then. Otherwise this one is the first and `heard` gets later messages.
    pub fn first(message: &Message, heard: impl Fn(Message) + Clone + Send + 'static) -> io::Result<bool> {
        let Some(mut current) = pipe(true) else {
            for _ in 0..20 {
                if let Ok(to) = OpenOptions::new().write(true).open(pipe_name()) {
                    message.write(to)?;
                    return Ok(false);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            return Err(io::Error::other("EDUP-Shipyard runs already and does not answer"));
        };
        std::thread::Builder::new().name("messages".into()).spawn(move || {
            loop {
                use std::os::windows::io::AsRawHandle;
                // SAFETY: the pipe is open, and there is no overlapped request.
                let connected = unsafe { ConnectNamedPipe(current.as_raw_handle(), null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED };
                // The next instance exists before this one is read, so that the name is never free.
                let Some(next) = pipe(false) else { return };
                let taken = std::mem::replace(&mut current, next);
                if connected {
                    // On its own thread: one that connects and says nothing must not keep the others waiting.
                    let heard = heard.clone();
                    let _ = std::thread::Builder::new().spawn(move || Message::read(taken).into_iter().for_each(heard));
                }
            }
        })?;
        Ok(true)
    }

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "EDUP-Shipyard";

    pub fn autostart() -> bool {
        // SAFETY: only whether the value exists is asked for.
        unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(NAME).as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == ERROR_SUCCESS }
    }

    pub fn set_autostart(on: bool) -> io::Result<()> {
        // SAFETY: all strings end with a zero, and the size counts it.
        let error = unsafe {
            if on {
                let mut command = OsString::from("\"");
                command.push(program()?);
                command.push("\" --autostart");
                let command = wide(command);
                RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(NAME).as_ptr(), REG_SZ, command.as_ptr().cast(), command.len() as u32 * 2)
            } else if autostart() {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(NAME).as_ptr())
            } else {
                ERROR_SUCCESS
            }
        };
        if error == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(error as i32)) }
    }

    pub fn browse(url: &str) -> io::Result<()> {
        // SAFETY: all strings end with a zero.
        let done = unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL) };
        if done as usize > 32 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_only_what_is_expected() {
        assert_eq!(Message::read(&b"show\n"[..]), Some(Message::Show));
        let link = "edupshipyard://frontier-auth?code=a&state=b";
        let mut sent = Vec::new();
        Message::Link(link.into()).write(&mut sent).unwrap();
        assert_eq!(Message::read(&sent[..]), Some(Message::Link(link.into())));
        assert_eq!(Message::read(&b"https://example.org\n"[..]), None);
        assert_eq!(Message::read(&b"edupshipyardx://a\n"[..]), None);
        assert_eq!(Message::read(&[b'a'; 40_000][..]), None);
        assert!(!is_link("edupshipyard://a\nshow"));
    }

    #[cfg(unix)]
    #[test]
    fn of_two_starts_at_once_one_is_first() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.sock");
        let (send, heard) = std::sync::mpsc::channel();
        let firsts: Vec<bool> = std::thread::scope(|s| {
            let starts: Vec<_> = (0..8)
                .map(|_| {
                    let (path, send) = (&path, send.clone());
                    s.spawn(move || unix::first_at(path, &Message::Show, move |m| drop(send.send(m))).unwrap())
                })
                .collect();
            starts.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert_eq!(firsts.iter().filter(|f| **f).count(), 1);
        for _ in 0..7 {
            assert_eq!(heard.recv_timeout(std::time::Duration::from_secs(5)), Ok(Message::Show));
        }
    }
}
