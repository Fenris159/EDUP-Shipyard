use super::*;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread::{self, JoinHandle},
};

const TOKEN: &str =
    r#"{"access_token":"first-token","refresh_token":"refresh-only","expires_in":3600}"#;
const RENEWED: &str = r#"{"access_token":"new-token","expires_in":3600}"#;
const FLEET: &str = r#"{"commander":{"fid":"fake","name":"Pilot","currentShipId":6},"ships":{"4":{"name":"$ShipName_Krait_Light_Name;","shipName":"Amber","shipID":"BB"},"5":{"name":"Krait Phantom"}},"ship":{"name":"Viper"}}"#;

fn mock(responses: Vec<(u16, &'static str)>) -> (Client, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let endpoints = Endpoints {
        authorize: format!("{base}/auth"),
        token: format!("{base}/token"),
        profile: format!("{base}/profile?language=en"),
        website: format!("{base}/website"),
    };
    let worker = thread::spawn(move || {
        let mut requests = Vec::new();
        for (status, body) in responses {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut request = String::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                request.push_str(&line);
                if line == "\r\n" {
                    break;
                }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
            }
            let mut data = vec![0; length];
            reader.read_exact(&mut data).unwrap();
            request.push_str(&String::from_utf8(data).unwrap());
            requests.push(request);
            if status == 0 {
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            write!(stream,"HTTP/1.1 {status} test\r\nConnection: close\r\nLocation: /unexpected\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        }
        requests
    });
    (
        Client::with_endpoints(
            endpoints,
            "unit",
            Vault::Memory(Default::default()),
            Duration::from_secs(3),
        ),
        worker,
    )
}

fn login(client: &Client) -> Result<Status, String> {
    let p = client.begin()?;
    let url = format!("{REDIRECT}?code=abc%2Bdef&state={}", p.state);
    client.finish(p, &url)
}

#[test]
fn pkce_profile_rate_limit_unlink() {
    let (client, requests) = mock(vec![(200, TOKEN), (200, FLEET)]);
    let p = client.begin().unwrap();
    let params: HashMap<_, _> =
        form_urlencoded::parse(p.url().split_once('?').unwrap().1.as_bytes())
            .into_owned()
            .collect();
    assert_eq!(params["scope"], "auth capi");
    assert_eq!(params["audience"], "frontier,steam,epic");
    assert_eq!(params["code_challenge_method"], "S256");
    assert_eq!(params["redirect_uri"], REDIRECT);
    assert_eq!(params["state"].len(), 43);
    let url = format!("{REDIRECT}/?code=c%2Bd&state={}", params["state"]);
    assert!(client.finish(p, &url).unwrap().linked);
    let profile = client.refresh().unwrap();
    assert_eq!(profile.current, Some(6));
    assert_eq!(profile.fid.as_deref(), Some("fake"));
    assert_eq!(
        profile
            .ships
            .iter()
            .map(|s| (s.id, s.model.as_str()))
            .collect::<Vec<_>>(),
        [(4, "krait_light"), (5, "krait_light"), (6, "viper")]
    );
    assert_eq!(profile.ships[0].ident, "BB");
    let status = client.status().unwrap();
    assert_eq!(status.commander, "Pilot");
    assert_eq!(status.ship_count, 3);
    assert!(status.last_refresh.is_some());
    assert!(client.refresh().unwrap_err().contains("minute"));
    client.unlink().unwrap();
    assert!(!client.status().unwrap().linked);
    let calls = requests.join().unwrap();
    assert!(calls[0].starts_with("POST /token "));
    assert!(calls[0].contains("EDCD-EDUPShipyard-"));
    let form: HashMap<_, _> =
        form_urlencoded::parse(calls[0].split_once("\r\n\r\n").unwrap().1.as_bytes())
            .into_owned()
            .collect();
    assert_eq!(form["code"], "c+d");
    assert_eq!(form["redirect_uri"], REDIRECT);
    assert_eq!(form["grant_type"], "authorization_code");
    assert_eq!(form["code_verifier"].len(), 43);
    assert_eq!(
        B64.encode(Sha256::digest(form["code_verifier"].as_bytes())),
        params["code_challenge"]
    );
    assert!(calls[1].starts_with("GET /profile?language=en "));
    assert!(calls[1].contains("Bearer first-token"));
}

#[test]
fn callbacks_are_strict_and_cancel_or_expire_without_contacting_server() {
    let (mut client, server) = mock(vec![]);
    for bad in [
        "http://frontier-auth",
        "edupshipyard://frontier-auth:443",
        "edupshipyard://frontier-auth.extra",
        "edupshipyard://x@frontier-auth",
        "edupshipyard://frontier-auth/a",
    ] {
        let p = client.begin().unwrap();
        let url = format!("{bad}?state={}&code=secret", p.state);
        assert_eq!(client.finish(p, &url).unwrap_err(), CALLBACK);
    }
    for tail in [
        "&code=secret#x",
        "&code=abc%xx",
        "&code=a&code=b",
        "&state=x&code=a",
        "&error=declined&error_description=secret",
        "&code=",
    ] {
        let p = client.begin().unwrap();
        let url = format!("{REDIRECT}?state={}{tail}", p.state);
        assert!(!client.finish(p, &url).unwrap_err().contains("secret"));
    }
    let p = client.begin().unwrap();
    let old = p.state.clone();
    p.cancel();
    let p = client.begin().unwrap();
    assert!(
        client
            .finish(p, &format!("{REDIRECT}?state={old}&code=x"))
            .unwrap_err()
            .contains("state")
    );
    let mut p = client.begin().unwrap();
    p.start -= Duration::from_secs(301);
    assert!(client.finish(p, "").unwrap_err().contains("timed out"));
    client.id = "";
    assert!(client.begin().err().unwrap().contains("not set up"));
    assert!(server.join().unwrap().is_empty());
}

#[test]
fn refreshes_expired_access_and_retries_a_401_once() {
    for expired in [false, true] {
        let mut replies = if expired {
            vec![(
                200,
                r#"{"access_token":"expired","refresh_token":"refresh-only","expires_in":0}"#,
            )]
        } else {
            vec![(200, TOKEN), (401, "private")]
        };
        replies.extend([(200, RENEWED), (200, FLEET)]);
        let (client, server) = mock(replies);
        login(&client).unwrap();
        assert_eq!(client.refresh().unwrap().ships.len(), 3);
        let calls = server.join().unwrap();
        let renew = &calls[calls.len() - 2];
        assert!(renew.contains("grant_type=refresh_token"));
        assert!(renew.contains("refresh_token=refresh-only"));
        assert!(calls.last().unwrap().contains("Bearer new-token"));
    }
}

#[test]
fn bad_responses_are_private_and_do_not_use_the_minute() {
    let (client, server) = mock(vec![
        (200, TOKEN),
        (429, "first-token"),
        (302, "first-token"),
        (200, "bad refresh-only"),
        (200, "{}"),
        (200, FLEET),
    ]);
    login(&client).unwrap();
    for reason in ["429", "302", "unreadable", "unreadable"] {
        let err = client.refresh().unwrap_err();
        assert!(err.contains(reason));
        assert!(!err.contains("token") && !err.contains("refresh-only"));
    }
    client.refresh().unwrap();
    assert_eq!(server.join().unwrap().len(), 6);
}

#[test]
fn rejected_refresh_clears_authorization_and_request_timeout_is_bounded() {
    let (client, server) = mock(vec![(200, TOKEN), (401, ""), (400, "refresh-only")]);
    login(&client).unwrap();
    assert_eq!(client.refresh().unwrap_err(), RELINK);
    assert!(!client.status().unwrap().linked);
    server.join().unwrap();
    let (mut client, server) = mock(vec![(0, "")]);
    client.http = ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_millis(50)))
        .build()
        .into();
    assert!(login(&client).is_err());
    server.join().unwrap();
}

#[test]
fn array_profile_includes_current_once() {
    let p=profile(serde_json::json!({"commander":{"name":"Pilot"},"ships":[null,{"id":"9","shipType":"Mystery_Ship"}],"ship":{"id":9,"name":"Mystery_Ship"}})).unwrap();
    assert_eq!(p.fid, None);
    assert_eq!(p.ships.len(), 1);
    assert_eq!(p.ships[0].model, "mystery_ship");
}

#[test]
fn the_website_answers_while_the_profile_is_down() {
    for down in [418, 503] {
        let (client, server) = mock(vec![(200, TOKEN), (down, "private"), (200, FLEET)]);
        login(&client).unwrap();
        assert_eq!(client.refresh().unwrap().ships.len(), 3);
        let calls = server.join().unwrap();
        assert!(calls[2].starts_with("GET /website "));
        assert!(calls[2].contains("Bearer first-token"));
    }
    let (client, server) = mock(vec![(200, TOKEN), (418, ""), (418, "")]);
    login(&client).unwrap();
    assert!(client.refresh().unwrap_err().contains("maintenance"));
    assert!(client.status().unwrap().linked);
    server.join().unwrap();
}

#[test]
fn an_empty_entry_in_the_keyring_is_no_link() {
    let (client, server) = mock(vec![]);
    let Vault::Memory(cell) = &client.vault else {
        unreachable!()
    };
    cell.replace(Some(b"\n".to_vec()));
    assert!(!client.status().unwrap().linked);
    client.begin().unwrap();
    server.join().unwrap();
}

#[test]
fn only_the_link_with_its_state_answers_a_login() {
    let (client, server) = mock(vec![]);
    let p = client.begin().unwrap();
    assert!(p.answers(&format!("{REDIRECT}?code=a&state={}", p.state)));
    assert!(p.answers(&format!("{REDIRECT}?state={}&error=declined", p.state)));
    for other in ["", "?code=a", "?code=a&state=", "?code=a&state=x"] {
        assert!(!p.answers(&format!("{REDIRECT}{other}")));
    }
    server.join().unwrap();
}

#[test]
fn a_saved_login_that_cannot_be_read_does_not_stop_a_new_one() {
    let (client, server) = mock(vec![]);
    let Vault::Memory(cell) = &client.vault else {
        unreachable!()
    };
    cell.replace(Some(b"{broken".to_vec()));
    assert!(client.status().is_err());
    client.begin().unwrap();
    assert!(!client.status().unwrap().linked);
    server.join().unwrap();
}
