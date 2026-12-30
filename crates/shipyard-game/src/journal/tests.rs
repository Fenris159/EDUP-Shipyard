use super::*;
use crate::{KINDS, Store};
use serde_json::{Value, json};
use std::{io::Write, thread};

fn install(dir: &Path) -> Install {
    Install {
        store: Store::Steam,
        game_folder: None,
        data_folder: dir.join("data"),
        journal_folder: dir.to_owned(),
        detected: true,
        has_dll: false,
    }
}

const START: &str = "{\"event\":\"Commander\",\"FID\":\"a\",\"Name\":\"Pilot\"}\n{\"event\":\"LoadGame\",\"FID\":\"a\",\"Commander\":\"Pilot\",\"Ship\":\"Krait_Light\",\"ShipID\":7}\n";

fn start() -> State {
    let mut s = State::default();
    for line in START.lines() {
        s.apply(&parse(line.as_bytes()).unwrap(), &mut Vec::new());
    }
    s
}
fn kind(name: &str) -> Option<Vehicle> {
    Some(Vehicle::Kind(name.into()))
}
fn ship() -> Option<Vehicle> {
    Some(Vehicle::Ship {
        id: 7,
        model: "krait_light".into(),
    })
}

fn check(s: &mut State, v: Value, vehicle: Option<Vehicle>) {
    s.apply(&parse(v.to_string().as_bytes()).unwrap(), &mut Vec::new());
    assert_eq!(s.vehicle, vehicle);
}

#[test]
fn srv_ids_survive_suit_reload_and_are_forgotten_when_destroyed() {
    let mut s = start();
    for k in &KINDS[1..5] {
        check(
            &mut s,
            json!({"event":"LaunchSRV","ID":1,"SRVType":k}),
            kind(k),
        );
        check(
            &mut s,
            json!({"event":"Disembark","SRV":true,"ID":1}),
            kind("on-foot"),
        );
        check(
            &mut s,
            json!({"event":"LoadGame","FID":"a","Ship":"utilitysuit_class3"}),
            kind("on-foot"),
        );
        check(&mut s, json!({"event":"Embark","SRV":true,"ID":1}), kind(k));
        check(
            &mut s,
            json!({"event":"DockSRV","SRVType":k,"ID":1}),
            ship(),
        );
        check(
            &mut s,
            json!({"event":"LoadGame","FID":"a","Ship":k,"ShipID":1}),
            kind(k),
        );
        check(&mut s, json!({"event":"SRVDestroyed","ID":1}), ship());
        assert!(!s.parked.contains_key(&1));
    }
}

#[test]
fn a_launched_vessel_is_known_from_its_first_launch() {
    // The last type is one that no version of Shipyard knows.
    for (raw, k) in [
        ("lander01", "lander01"),
        ("Lander01", "lander01"),
        ("Lander09", "lander09"),
    ] {
        let mut s = start();
        let launch = json!({"event":"LaunchVessel","VesselType":raw,"Loadout":"base","ID":44,"PlayerControlled":true});
        check(&mut s, launch, kind(k));
        // Status.json still tells of the ship, or of an SRV.
        for flags in [0x01000000, 0x04000000] {
            s.reconcile(&json!({"Flags":flags}));
            assert_eq!(s.vehicle, kind(k));
        }
        check(
            &mut s,
            json!({"event":"Disembark","SRV":true,"ID":44}),
            kind("on-foot"),
        );
        check(
            &mut s,
            json!({"event":"Embark","SRV":true,"ID":44}),
            kind(k),
        );
        check(
            &mut s,
            json!({"event":"DockSRV","SRVType":raw,"ID":44}),
            ship(),
        );
    }
}

#[test]
fn a_vessel_someone_else_flies_leaves_the_player_aboard() {
    let mut s = start();
    let launch =
        json!({"event":"LaunchVessel","VesselType":"lander01","ID":44,"PlayerControlled":false});
    check(&mut s, launch, ship());
    check(
        &mut s,
        json!({"event":"LaunchVessel","VesselType":"lander01","ID":44}),
        kind("lander01"),
    );
    check(
        &mut s,
        json!({"event":"SRVDestroyed","SRVType":"lander01","ID":44}),
        ship(),
    );
}

#[test]
fn fighters_nomad_status_crew_and_death() {
    let mut s = start();
    check(
        &mut s,
        json!({"event":"LaunchFighter","PlayerControlled":false}),
        ship(),
    );
    check(
        &mut s,
        json!({"event":"LaunchFighter","ID":70,"PlayerControlled":true}),
        kind("fighters"),
    );
    s.reconcile(&json!({"Flags":0x01000000}));
    s.reconcile(&json!({"Flags":0x04000000}));
    assert_eq!(s.vehicle, kind("lander01"));
    check(
        &mut s,
        json!({"event":"DockSRV","ID":70,"SRVType":"lander01"}),
        ship(),
    );
    check(
        &mut s,
        json!({"event":"LaunchFighter","ID":70,"PlayerControlled":true}),
        kind("lander01"),
    );
    check(
        &mut s,
        json!({"event":"DockSRV","ID":70,"SRVType":"lander01"}),
        ship(),
    );
    check(
        &mut s,
        json!({"event":"LaunchFighter","ID":3,"PlayerControlled":true}),
        kind("fighters"),
    );
    s.reconcile(&json!({"Flags":0x02000000}));
    check(
        &mut s,
        json!({"event":"FighterDestroyed","ID":4}),
        kind("fighters"),
    );
    check(&mut s, json!({"event":"FighterDestroyed","ID":3}), ship());
    check(
        &mut s,
        json!({"event":"LaunchFighter","PlayerControlled":true}),
        kind("fighters"),
    );
    check(&mut s, json!({"event":"DockFighter"}), ship());
    check(&mut s, json!({"event":"Disembark"}), kind("on-foot"));
    for field in ["Taxi", "Multicrew"] {
        check(
            &mut s,
            json!({"event":"Embark",field:true}),
            kind("on-foot"),
        );
        check(
            &mut s,
            json!({"event":"Loadout","Ship":"viper","ShipID":123}),
            kind("on-foot"),
        );
        check(
            &mut s,
            json!({"event":"Disembark",field:true}),
            kind("on-foot"),
        );
    }
    check(&mut s, json!({"event":"Embark","ID":7}), ship());
    check(&mut s, json!({"event":"Died"}), None);
    check(&mut s, json!({"event":"Resurrect"}), ship());
    check(
        &mut s,
        json!({"event":"Commander","FID":"b","Name":"New"}),
        None,
    );
    assert!(s.ships.is_empty());
    assert!(s.parked.is_empty());
}

#[test]
fn new_swap_rename_sell_and_rebuy() {
    let mut s = start();
    let mut out = Vec::new();
    for v in [
        json!({"event":"StoredShips","ShipsHere":[{"ShipID":8,"ShipType":"Viper","Name":"Amber"}],"ShipsRemote":[{"ShipID":9,"ShipType":"mamba"}]}),
        json!({"event":"ShipyardSwap","ShipID":8,"ShipType":"viper"}),
        json!({"event":"SetUserShipName","ShipID":8,"Ship":"viper","UserShipName":"Green","UserShipId":"QQ"}),
        json!({"event":"ShipyardSell","SellShipID":9}),
        json!({"event":"SellShipOnRebuy","ShipID":7}),
    ] {
        s.apply(&v, &mut out);
    }
    assert_eq!(out.len(), 5);
    assert_eq!(s.ships[&8].name, "Green");
    assert_eq!(s.ships[&8].ident, "QQ");
    assert_eq!(s.vehicle, Some(s.ships[&8].vehicle()));
    assert_eq!(
        out[3],
        Event::ShipGone {
            fid: "a".into(),
            id: 9
        }
    );
    assert_eq!(
        out[4],
        Event::ShipGone {
            fid: "a".into(),
            id: 7
        }
    );
    check(
        &mut s,
        json!({"event":"ShipyardNew","NewShipID":7,"ShipType":"Adder"}),
        Some(Vehicle::Ship {
            id: 7,
            model: "adder".into(),
        }),
    );
}

fn append(file: &Path, bytes: &[u8]) {
    File::options()
        .append(true)
        .open(file)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

fn vehicles(out: &[Event]) -> Vec<Vehicle> {
    out.iter()
        .filter_map(|e| {
            if let Event::Vehicle { vehicle, .. } = e {
                Some(vehicle.clone())
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn split_burst_settings_and_earlier_dated_new_session() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let file = dir.join("Journal.3000.log");
    fs::create_dir_all(dir.join("data/hud-presets")).unwrap();
    fs::write(&file, START).unwrap();
    let mut j = Journal::new(&[install(dir)]);
    assert_eq!(vehicles(&j.catch_up()), vec![ship().unwrap()]);
    let wake = Waker::new();
    append(&file, br#"{"event":"Disem"#);
    assert!(j.wait(Duration::from_millis(30), &wake).is_empty());
    let start = Instant::now();
    append(&file,b"bark\"}\n{\"event\":\"Embark\",\"ID\":7}\n{\"event\":\"LaunchFighter\",\"ID\":2,\"PlayerControlled\":true}\n");
    fs::write(dir.join("Status.json"), br#"{"Flags":67108864}"#).unwrap();
    let events = j.wait(Duration::from_secs(2), &wake);
    eprintln!("append to Vehicle {:?}", start.elapsed());
    assert_eq!(vehicles(&events), vec![kind("lander01").unwrap()]);
    for (name, text) in [
        ("data/hud-custom.json", "{}"),
        ("data/hud-presets/Amber.json", "{}"),
        ("data/hud-presets/Amber.json", r#"{"changed":true}"#),
    ] {
        fs::write(dir.join(name), text).unwrap();
        assert!(
            j.wait(Duration::from_secs(1), &wake)
                .contains(&Event::Settings { install: 0 })
        );
    }
    let next = dir.join("Journal.2000.log");
    fs::write(&next,"{\"event\":\"LoadGame\",\"Commander\":\"Next\",\"FID\":\"b\",\"Ship\":\"AdDer\",\"ShipID\":2}\n").unwrap();
    File::options()
        .write(true)
        .open(&next)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000))
        .unwrap();
    let out = j.wait(Duration::from_secs(2), &wake);
    assert_eq!(
        vehicles(&out),
        vec![Vehicle::Ship {
            id: 2,
            model: "adder".into()
        }]
    );
    append(&next, b"{\"event\":\"Shutdown\"}\n");
    assert!(
        j.wait(Duration::from_secs(1), &wake)
            .contains(&Event::Game {
                install: 0,
                running: false
            })
    );
}

#[test]
fn idle_wait_and_explicit_wake() {
    let tmp = tempfile::tempdir().unwrap();
    for running in [false, true] {
        if running {
            fs::write(tmp.path().join("Journal.1.log"), START).unwrap();
        }
        let mut j = Journal::new(&[install(tmp.path())]);
        j.catch_up();
        let wake = Waker::new();
        let signal = wake.clone();
        let worker = thread::spawn(move || {
            thread::sleep(Duration::from_millis(500));
            signal.wake();
        });
        let now = Instant::now();
        assert!(j.wait(Duration::MAX, &wake).is_empty());
        assert!(now.elapsed() < Duration::from_secs(3));
        worker.join().unwrap();
    }
}

#[test]
fn catchup_backfills_newest_snapshot_and_preserves_sales_across_installs() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    fs::write(
        a.path().join("Journal.1.log"),
        format!("{START}{{\"event\":\"Loadout\",\"Ship\":\"mamba\",\"ShipID\":999}}\n"),
    )
    .unwrap();
    fs::write(a.path().join("Journal.2.log"),format!("{START}{{\"event\":\"StoredShips\",\"ShipsHere\":[{{\"ShipID\":4,\"ShipType\":\"viper\"}},{{\"ShipID\":3,\"ShipType\":\"adder\"}}]}}\n")).unwrap();
    fs::write(
        a.path().join("Journal.3.log"),
        format!("{START}{{\"event\":\"ShipyardSell\",\"SellShipID\":4}}\n"),
    )
    .unwrap();
    fs::write(
        b.path().join("Journal.1.log"),
        format!("{START}{{\"event\":\"Disembark\"}}\n").replace("\"a\"", "\"b\""),
    )
    .unwrap();
    let mut j = Journal::new(&[install(a.path()), install(b.path())]);
    let events = j.catch_up();
    assert_eq!(
        vehicles(&events),
        vec![ship().unwrap(), kind("on-foot").unwrap()]
    );
    assert_eq!(
        events
            .iter()
            .filter_map(|e| if let Event::ShipSeen(s) = e {
                Some(s.id)
            } else {
                None
            })
            .collect::<Vec<_>>(),
        [3, 7, 7]
    );
    append(
        &a.path().join("Journal.3.log"),
        b"{\"event\":\"Disembark\"}\n",
    );
    let out = j.wait(Duration::from_secs(1), &Waker::new());
    assert!(
        matches!(out.as_slice(), [Event::Commander{fid,..},Event::Vehicle{install:0,vehicle:Vehicle::Kind(k)}] if fid=="a" && k=="on-foot")
    );
}

#[test]
fn startup_in_srv_recovers_the_carrier_without_importing_old_sales() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("Journal.1.log"),format!("{START}{{\"event\":\"StoredShips\",\"ShipsHere\":[{{\"ShipID\":99,\"ShipType\":\"old\"}}]}}\n")).unwrap();
    let file = tmp.path().join("Journal.2.log");
    fs::write(&file,concat!(
        "{\"event\":\"LoadGame\",\"Commander\":\"Pilot\",\"FID\":\"a\",\"Ship\":\"testbuggy\",\"ShipID\":1}\n",
        "{\"event\":\"StoredShips\",\"ShipsHere\":[],\"ShipsRemote\":[]}\n"
    )).unwrap();
    let mut j = Journal::new(&[install(tmp.path())]);
    let events = j.catch_up();
    assert_eq!(vehicles(&events), vec![kind("testbuggy").unwrap()]);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e,Event::ShipSeen(s) if s.id==99))
    );
    append(&file, b"{\"event\":\"DockSRV\",\"ID\":1}\n");
    assert_eq!(
        vehicles(&j.wait(Duration::from_secs(1), &Waker::new())),
        vec![ship().unwrap()]
    );
}

#[test]
fn a_nomad_left_out_in_an_earlier_session_is_found_again() {
    let login = |fid: &str| {
        format!(
            "{{\"event\":\"LoadGame\",\"FID\":\"{fid}\",\"Commander\":\"{fid}\",\"Ship\":\"utilitysuit_class3\"}}\n"
        )
    };
    let embark = |id: u64| format!("{{\"event\":\"Embark\",\"SRV\":true,\"ID\":{id}}}\n");
    let left = |id: u64| format!("{{\"event\":\"Disembark\",\"SRV\":true,\"ID\":{id}}}\n");
    let tmp = tempfile::tempdir().unwrap();
    let write = |n: u64, text: String| {
        let path = tmp.path().join(format!("Journal.{n}.log"));
        fs::write(&path, text).unwrap();
        let time = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000 + n);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(time)
            .unwrap();
        path
    };
    let launch = "{\"event\":\"LaunchVessel\",\"VesselType\":\"lander01\",\"ID\":44}\n";
    write(1, format!("{START}{launch}{}", left(44)));
    // This session does not say what it is, and what is guessed there is no answer.
    write(2, login("a") + &embark(44) + &left(44));
    // The same ID of another commander is something else.
    let other = "{\"event\":\"LaunchSRV\",\"SRVType\":\"mev_rhino\",\"ID\":44}\n";
    write(3, login("b") + other);

    // Shipyard starts after the player got in, or is running when it happens.
    let file = write(4, login("a") + &embark(44));
    let mut j = Journal::new(&[install(tmp.path())]);
    assert_eq!(vehicles(&j.catch_up()), vec![kind("lander01").unwrap()]);
    fs::write(&file, login("a")).unwrap();
    let mut j = Journal::new(&[install(tmp.path())]);
    assert_eq!(vehicles(&j.catch_up()), vec![kind("on-foot").unwrap()]);
    for (id, k) in [(44, "lander01"), (45, "testbuggy")] {
        append(&file, embark(id).as_bytes());
        let events = j.wait(Duration::from_secs(2), &Waker::new());
        assert_eq!(vehicles(&events), vec![kind(k).unwrap()]);
    }
}

#[test]
fn replay() {
    let Some(path) = std::env::var_os("SHIPYARD_TEST_JOURNALS").map(PathBuf::from) else {
        return;
    };
    let start = Instant::now();
    let mut journal = Journal::new(&[install(&path)]);
    let events = journal.catch_up();
    eprintln!(
        "startup {:?}, {} ships",
        start.elapsed(),
        events
            .iter()
            .filter(|e| matches!(e, Event::ShipSeen(_)))
            .count()
    );
    let files = journals(&path);
    let mut counts = [0; 6];
    let mut swaps = 0;
    let mut changes = 0;
    let mut flickers = 0;
    let mut bytes = 0;
    for file in files.iter().rev() {
        let mut s = State::default();
        let mut out = Vec::new();
        let mut sent = None;
        let mut prev = None;
        let mut ts = String::new();
        let mut last_change = None;
        let mut swapped = None;
        let mut line = Vec::new();
        let mut f = BufReader::new(File::open(file).unwrap());
        loop {
            line.clear();
            let n = f.read_until(b'\n', &mut line).unwrap();
            bytes += n;
            if n == 0 {
                break;
            }
            let Some(v) = parse(&line) else { continue };
            let at = v["timestamp"].as_str().unwrap_or("");
            if at != ts && s.vehicle != sent {
                changes += 1;
                if let Some(Vehicle::Kind(k)) = &s.vehicle
                    && let Some(i) = KINDS.iter().position(|v| v == k)
                {
                    counts[i] += 1;
                }
                let second = ts.get(11..19).and_then(|t| {
                    t.split(':')
                        .try_fold(0u32, |n, s| Some(n * 60 + s.parse::<u32>().ok()?))
                });
                if s.vehicle.is_some()
                    && s.vehicle == prev
                    && second
                        .zip(last_change)
                        .is_some_and(|(a, b)| a.abs_diff(b) <= 1)
                {
                    flickers += 1;
                }
                last_change = second;
                prev = sent.take();
                sent = s.vehicle.clone();
            }
            ts = at.to_owned();
            s.apply(&v, &mut out);
            if v["event"] == "ShipyardSwap" {
                assert!(
                    matches!(&s.vehicle,Some(Vehicle::Ship{id,model}) if Some(*id)==v["ShipID"].as_u64() && model.eq_ignore_ascii_case(v["ShipType"].as_str().unwrap_or("")))
                );
                swaps += 1;
                swapped = v["ShipID"].as_u64();
            } else if v["event"] == "Loadout"
                && let Some(id) = swapped.take()
            {
                assert!(matches!(s.vehicle, Some(Vehicle::Ship{id:n,..}) if n==id));
            }
        }
    }
    eprintln!(
        "{} files, {bytes} bytes, {changes} changes, {counts:?} by kind, {swaps} swaps, {flickers} flickers",
        files.len()
    );
    assert!(counts[0] > 0 && counts[1] > 0 && counts[2..5].iter().all(|n| *n > 0));
    assert!(swaps > 0);
    assert_eq!(flickers, 0);
}

/// The game's journal does not name the ship when a session starts outside it.
#[test]
fn a_session_that_starts_outside_the_ship_still_knows_the_ship() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("Journal.1000.log"), START).unwrap();
    let mut j = Journal::new(&[install(dir)]);
    assert_eq!(vehicles(&j.catch_up()), vec![ship().unwrap()]);
    let wake = Waker::new();
    let next = dir.join("Journal.2000.log");
    fs::write(&next, "{\"event\":\"LoadGame\",\"FID\":\"a\",\"Commander\":\"Pilot\",\"Ship\":\"TestBuggy\",\"ShipID\":3}\n").unwrap();
    let out = j.wait(Duration::from_secs(2), &wake);
    assert_eq!(vehicles(&out), vec![kind("testbuggy").unwrap()]);
    append(&next, b"{\"event\":\"DockSRV\",\"ID\":3}\n");
    let out = j.wait(Duration::from_secs(2), &wake);
    assert_eq!(vehicles(&out), vec![ship().unwrap()]);

    // Another commander's ship is not this one's.
    let next = dir.join("Journal.3000.log");
    fs::write(&next, "{\"event\":\"LoadGame\",\"FID\":\"b\",\"Commander\":\"Next\",\"Ship\":\"TestBuggy\",\"ShipID\":3}\n").unwrap();
    j.wait(Duration::from_secs(2), &wake);
    append(&next, b"{\"event\":\"DockSRV\",\"ID\":3}\n");
    let out = j.wait(Duration::from_millis(300), &wake);
    assert!(!vehicles(&out).contains(&ship().unwrap()));
}
