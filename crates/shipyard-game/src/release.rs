//! Whether GitHub has a newer release of this program.

use crate::http;
use std::time::Duration;

/// Leads to the newest release, whichever that is. Drafts and previews do not count there.
pub const PAGE: &str = "https://github.com/Fenris159/EDUP-Shipyard/releases/latest";

/// The newest release's version, such as `1.1`, where this program is older.
pub fn newer() -> Result<Option<String>, String> {
    newer_at(PAGE, env!("CARGO_PKG_VERSION"))
}

/// This program's version as the releases have it: `1.0` for 1.0.0.
pub fn own() -> &'static str {
    let full = env!("CARGO_PKG_VERSION");
    full.strip_suffix(".0").unwrap_or(full)
}

/// GitHub answers with the address of the release, which has its version, so there is no page to load.
fn newer_at(page: &str, own: &str) -> Result<Option<String>, String> {
    let answer = http::agent(Duration::from_secs(30), !cfg!(test))
        .head(page)
        .call()
        .map_err(|e| format!("GitHub does not answer: {e}"))?;
    let address = answer.headers().get("location");
    let address = address.and_then(|a| a.to_str().ok()).unwrap_or_default();
    let version = address.rsplit_once("/releases/tag/v").map(|(_, v)| v);
    let (version, newest) = version
        .and_then(|v| Some((v, numbers(v)?)))
        .ok_or("GitHub names no release")?;
    Ok((Some(newest) > numbers(own)).then(|| version.to_owned()))
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut numbers = [0; 3];
    let mut parts = version.split('.');
    for (number, part) in numbers.iter_mut().zip(parts.by_ref()) {
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    /// Asks a GitHub that gives this answer, as version 1.9.0 of the program, and also returns what it was asked.
    fn ask(answer: &str) -> (Result<Option<String>, String>, String) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let page = format!("http://{}/releases/latest", server.local_addr().unwrap());
        let answer = answer.to_owned();
        let asked = thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let (mut asked, mut part) = (Vec::new(), [0; 1024]);
            while !asked.ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut part).unwrap();
                assert!(n > 0);
                asked.extend_from_slice(&part[..n]);
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(asked).unwrap()
        });
        (newer_at(&page, "1.9.0"), asked.join().unwrap())
    }

    fn leads_to(tag: &str) -> Result<Option<String>, String> {
        ask(&format!(
            "HTTP/1.1 302 Found\r\nlocation: https://github.com/a/b/releases/tag/{tag}\r\ncontent-length: 0\r\n\r\n"
        ))
        .0
    }

    #[test]
    fn only_a_newer_release_is_news() {
        assert_eq!(leads_to("v1.10"), Ok(Some("1.10".into())));
        assert_eq!(leads_to("v1.9.1"), Ok(Some("1.9.1".into())));
        assert_eq!(leads_to("v2.0"), Ok(Some("2.0".into())));
        for old in ["v1.9", "v1.9.0", "v1.8.7", "v0.10"] {
            assert_eq!(leads_to(old), Ok(None), "{old}");
        }
    }

    #[test]
    fn what_is_no_release_is_an_error() {
        for tag in [
            "v",
            "vnext",
            "v1.10-beta",
            "v1.10.1.1",
            "v1.",
            "v99999999999",
        ] {
            assert!(leads_to(tag).is_err(), "{tag}");
        }
        assert!(
            ask("HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n")
                .0
                .is_err()
        );
        assert!(
            ask("HTTP/1.1 429 Too Many Requests\r\ncontent-length: 0\r\n\r\n")
                .0
                .is_err()
        );
        // A repository without a release leads to the list.
        assert!(ask("HTTP/1.1 302 Found\r\nlocation: https://github.com/a/b/releases\r\ncontent-length: 0\r\n\r\n").0.is_err());
    }

    #[test]
    fn the_question_says_only_which_program_asks() {
        let (_, asked) = ask("HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n");
        assert!(asked.starts_with("HEAD /releases/latest "), "{asked}");
        let mut names: Vec<_> = asked
            .lines()
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .map(|(n, _)| n.to_lowercase())
            .collect();
        names
            .retain(|n| !["host", "user-agent", "accept", "accept-encoding"].contains(&n.as_str()));
        assert!(names.is_empty(), "{names:?}");
    }
}
