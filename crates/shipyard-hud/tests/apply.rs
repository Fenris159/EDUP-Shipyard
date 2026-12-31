use serde_json::{Value, json};
use shipyard_hud::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

struct Folder {
    _dir: TempDir,
    settings: PathBuf,
    state: PathBuf,
    library: Library,
    hud: Hud,
}

impl Folder {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("指揮官 ✨");
        fs::create_dir_all(data.join("hud-presets")).unwrap();
        let state = dir.path().join("state");
        Self {
            settings: data.join("hud-custom.json"),
            hud: Hud::new(&data, &state),
            state,
            library: Library::new(&data),
            _dir: dir,
        }
    }
    fn preset(&self, name: &str, data: Value) {
        fs::write(
            self.settings
                .parent()
                .unwrap()
                .join(format!("hud-presets/{name}.json")),
            data.to_string(),
        )
        .unwrap();
    }
    fn set(&self, v: Value) {
        fs::write(&self.settings, v.to_string()).unwrap();
    }
    fn current(&self) -> Value {
        serde_json::from_slice(&fs::read(&self.settings).unwrap()).unwrap()
    }
    fn apply(&mut self, primary: &str, combat: &str, analysis: &str, running: bool) -> Applied {
        self.hud
            .apply(&slots(primary, combat, analysis), &self.library, running)
            .unwrap()
    }
}

fn slots(primary: &str, combat: &str, analysis: &str) -> Slots {
    let mode = |s: &str| {
        if s.is_empty() {
            Mode::Same
        } else {
            Mode::Theme(s.into())
        }
    };
    Slots {
        primary: if primary.is_empty() {
            Primary::Keep
        } else {
            Primary::Theme(primary.into())
        },
        combat: mode(combat),
        analysis: mode(analysis),
    }
}

#[test]
fn missing_file_keep_and_no_op() {
    let mut f = Folder::new();
    assert!(!f.apply("", "Ice Cyan", "missing", true).changed);
    assert!(!f.settings.exists());
    assert!(!f.state.exists());
    let applied = f.apply("Stock Orange", "", "", true);
    assert!(applied.changed);
    assert_eq!(applied.kept_edits, Vec::<String>::new());
    let v = f.current();
    assert_eq!(v["version"], 2);
    assert_eq!(v["params"], json!({}));
    assert_eq!(v["preset"]["name"], "Stock Orange");
    assert!(v.get("combat").is_none() && v.get("analysis").is_none());
    assert_eq!(
        f.hud.loaded().primary,
        Name {
            name: Some("Stock Orange".into()),
            edited: false
        }
    );
    let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1700000000);
    fs::File::options()
        .write(true)
        .open(&f.settings)
        .unwrap()
        .set_modified(then)
        .unwrap();
    assert!(!f.apply("Stock Orange", "", "", true).changed);
    assert_eq!(fs::metadata(&f.settings).unwrap().modified().unwrap(), then);
    assert!(!f.apply("", "Ice Cyan", "Ice Cyan", false).changed);
    assert_eq!(f.current(), v);
}

#[test]
fn each_ship_gets_its_own_cockpit_lights() {
    let mut f = Folder::new();
    f.preset(
        "Violet",
        json!({"version": 2, "theme": true, "params": {
            "seat_radar": {"h": 260},
            "light_left": {"h": 260},
            "footwell_left": {"h": 260, "flag": false, "colours_from": "seat_radar"},
        }}),
    );
    f.preset(
        "Without lights",
        json!({"version": 2, "theme": true, "params": {"radar_player_wing": {"h": 90}}}),
    );
    // The player has dimmed one light, and an edup-next newer than this program has a row more.
    let dimmed = json!({"stock": true, "brightness": 0.5, "alpha": 0.75});
    f.set(json!({"fss_details": "on", "params": {"seat_instruments": dimmed, "light_of_tomorrow": {"h": 7}}}));
    let kept = |v: &Value| {
        assert_eq!(v["fss_details"], "on");
        let row = &v["params"]["seat_instruments"];
        assert_eq!(row["stock"], true);
        assert_eq!(row["brightness"], 0.5);
        assert_eq!(row["alpha"], 0.75);
        assert_eq!(v["params"]["light_of_tomorrow"], json!({"h": 7}));
    };

    f.apply("Violet", "", "", true);
    let v = f.current();
    assert_eq!(v["params"]["seat_radar"]["h"], 260);
    assert_eq!(v["params"]["light_left"]["h"], 260);
    assert_eq!(v["params"]["footwell_left"]["colours_from"], "seat_radar");
    kept(&v);

    f.apply("Without lights", "", "", true);
    let v = f.current();
    let rows: Vec<_> = v["params"].as_object().unwrap().keys().collect();
    assert_eq!(
        rows,
        ["radar_player_wing", "seat_instruments", "light_of_tomorrow"]
    );
    kept(&v);
    assert!(!f.hud.loaded().primary.edited);
}

#[test]
fn an_older_edup_next_gets_only_the_settings_it_knows() {
    let mut f = Folder::new();
    f.preset(
        "Violet",
        json!({"version": 2, "theme": true, "params": {
            "seat_radar": {"h": 260},
            "light_center": {"h": 260, "flag": true, "colours_from": "seat_radar"},
            "radar_hostile": {"h": 300},
            "radar_player_wing": {"h": 90},
        }}),
    );
    let program = f.state.with_extension("dll");
    let install = |keys: &[&str]| fs::write(&program, format!("MZ\0{}\0", keys.join("\0\0")));
    f.hud.read_by(program.clone());
    // Other stores' copies of the game: one without edup-next, one with another program in its place.
    f.hud.read_by(f.state.join("no.dll"));
    let other = f.state.with_extension("other");
    fs::write(&other, "MZ").unwrap();
    f.hud.read_by(other);
    let known = [
        "sf_cockpit_hud",
        "light_center",
        "light_overhead",
        "radar_hostile",
    ];
    install(&known).unwrap();
    f.set(json!({"params": {"light_overhead": {"alpha": 0.5}}}));

    f.apply("Violet", "Violet", "", true);
    let v = f.current();
    for look in [&v["params"], &v["combat"]["params"]] {
        let rows: Vec<_> = look.as_object().unwrap().keys().collect();
        assert_eq!(rows, ["radar_hostile", "light_center", "light_overhead"]);
        assert_eq!(look["light_center"]["h"], 260);
        assert!(look["light_center"].get("colours_from").is_none());
        // Dimmed only: this edup-next has no other way to say it than with the light's usual colour.
        assert_eq!(look["light_overhead"]["alpha"], 0.5);
        assert!(look["light_overhead"].get("stock").is_none());
    }
    assert!(!f.apply("Violet", "Violet", "", true).changed);

    // Now one that names no settings, so nothing is known against it: all of the theme.
    fs::write(&program, "MZ").unwrap();
    assert!(f.apply("Violet", "", "", true).kept_edits.is_empty());
    let v = f.current();
    assert_eq!(v["params"]["seat_radar"]["h"], 260);
    assert_eq!(v["params"]["light_center"]["colours_from"], "seat_radar");
    assert_eq!(v["params"]["light_overhead"]["stock"], true);
    assert_eq!(v["params"]["light_overhead"]["alpha"], 0.5);
}

#[test]
fn a_hand_edit_with_the_same_size_and_time_is_still_saved() {
    let mut f = Folder::new();
    f.apply("Ice Cyan", "", "", false);
    let modified = fs::metadata(&f.settings).unwrap().modified().unwrap();
    assert!(!f.hud.loaded().primary.edited);
    let original = fs::read_to_string(&f.settings).unwrap();
    let edited = original.replacen("\"h\": 192", "\"h\": 190", 1);
    assert_ne!(original, edited);
    fs::write(&f.settings, edited).unwrap();
    fs::File::options()
        .write(true)
        .open(&f.settings)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert!(f.hud.loaded().primary.edited);
    let report = f.apply("Stock Orange", "", "", false);
    assert_eq!(report.kept_edits, ["Ice Cyan (edited)"]);
}

#[test]
fn invalid_settings_are_never_replaced() {
    let mut f = Folder::new();
    for bad in [
        "",
        "{",
        "[]",
        r#"{"params":null}"#,
        r#"{"enabled":1}"#,
        r#"{"overlay":{"x":"0"}}"#,
        r#"{"params":{"radar_friendly":{"h":"red"}}}"#,
        r#"{"combat":null}"#,
        r#"{"analysis":{"name":"one"}}"#,
        r#"{"params":{"a":{"x":1,"\u0078":2}}}"#,
        r#"{"params":{},"params":{}}"#,
        r#"{"version":3,"params":{}}"#,
        r#"{"params":{"a":{"x":1000000000000000000000000000000000000000000000000000000000000000}}}"#,
    ] {
        fs::write(&f.settings, bad).unwrap();
        assert!(
            f.hud
                .apply(&slots("Ice Cyan", "", ""), &f.library, true)
                .is_err(),
            "{bad}"
        );
        assert_eq!(fs::read_to_string(&f.settings).unwrap(), bad);
    }
    assert!(!f.state.exists());
}

#[test]
fn hand_edits_and_unknown_fields_survive_without_affecting_menu_hash() {
    let mut f = Folder::new();
    let raw = r#"{"version":2,"enabled":false,"protect_portraits":false,"force_identity_gui_matrix":false,"hotkey_vk":73,
        "overlay":{"x":0.101010101,"custom":7},"contact_sort":{"ship":"name_za","other":7},
        "next":{ "huge": 184467440737095516166, "small": 2.00e-13 },
        "params":{"experimental":{ "scale": 1.2300 }, "global_gui_brightness":{"scalar":2.5,"future": [ 7, 8 ]},
        "radar_bracket_match_radar":{"flag":true},"sf_cockpit_hud":{"alpha":0}}}"#;
    fs::write(&f.settings, format!("\u{feff}{raw}")).unwrap();
    assert!(f.hud.loaded().primary.edited);
    let report = f.apply("Ice Cyan", "", "", true);
    assert_eq!(report.kept_edits, ["My HUD (edited)"]);
    let saved = f.library.find("My HUD (edited)").unwrap();
    assert!(!saved.sparse);
    let output = fs::read_to_string(&f.settings).unwrap();
    for unchanged in [
        r#"{ "scale": 1.2300 }"#,
        r#"{ "huge": 184467440737095516166, "small": 2.00e-13 }"#,
        "[ 7, 8 ]",
    ] {
        assert!(output.contains(unchanged));
    }
    let before: Value = serde_json::from_str(raw).unwrap();
    let v = f.current();
    for k in [
        "enabled",
        "protect_portraits",
        "force_identity_gui_matrix",
        "hotkey_vk",
        "overlay",
        "contact_sort",
    ] {
        assert_eq!(v[k], before[k]);
    }
    assert_eq!(v["params"]["sf_cockpit_hud"]["alpha"], 0);
    assert_eq!(v["params"]["global_gui_brightness"]["scalar"], 2.5);
    assert!(v["params"].get("radar_selected_bracket").is_none());
    let mut known = v["params"].clone();
    known.as_object_mut().unwrap().remove("experimental");
    known["global_gui_brightness"]
        .as_object_mut()
        .unwrap()
        .remove("future");
    assert_eq!(
        Look::from_params(&known).unwrap().hash(),
        v["preset"]["hash"]
    );
    assert!(!f.hud.loaded().primary.edited);
    assert!(!f.apply("Ice Cyan", "", "", true).changed);
    assert_eq!(fs::read_to_string(&f.settings).unwrap(), output);
}

#[test]
fn whole_looks_do_not_become_the_players_settings_across_restarts() {
    let mut f = Folder::new();
    f.set(json!({"protect_portraits":false,"params":{"global_exposure":{"scalar":1.3},"sf_cockpit_hud":{"alpha":0.45}}}));
    f.preset(
        "All",
        json!({"params":{"global_gui_brightness":{"scalar":2},"sf_cockpit_hud":{"alpha":0.7}}}),
    );
    f.preset(
        "Two",
        json!({"theme":false,"params":{"global_gui_brightness":{"scalar":0.5}}}),
    );
    f.preset("Thin",json!({"theme":true,"params":{"global_gui_brightness":{"scalar":1.5},"global_exposure":{"scalar":1.1}}}));
    f.apply("All", "", "", false);
    let v = f.current();
    assert_eq!(v["protect_portraits"], false);
    assert_eq!(v["params"]["global_gui_brightness"]["scalar"], 2);
    assert!(v["params"].get("global_exposure").is_none());
    f.apply("Two", "", "", false);
    f.hud = Hud::new(f.settings.parent().unwrap(), &f.state);
    assert!(f.apply("Thin", "", "", false).kept_edits.is_empty());
    let v = f.current();
    assert_eq!(v["params"]["global_gui_brightness"]["scalar"], 1.5);
    assert_eq!(v["params"]["global_gui_brightness"]["from_theme"], true);
    assert_eq!(v["params"]["global_exposure"]["scalar"], 1.3);
    assert_eq!(v["params"]["sf_cockpit_hud"]["alpha"], 0.45);
    f.apply("Stock Orange", "", "", false);
    assert!(f.current()["params"].get("global_gui_brightness").is_none());
    f.apply("All", "", "", false);
    let mut edited = f.current();
    edited["params"]["global_gui_brightness"]["scalar"] = json!(2.25);
    f.set(edited);
    assert_eq!(f.apply("Thin", "", "", false).kept_edits, ["All (edited)"]);
    let mine = |f: &Folder| {
        let v = f.current();
        assert_eq!(v["params"]["global_gui_brightness"]["scalar"], 1.5);
        assert_eq!(v["params"]["global_exposure"]["scalar"], 1.3);
        assert_eq!(v["params"]["sf_cockpit_hud"]["alpha"], 0.45);
    };
    mine(&f);
    // Changed and saved over its preset in the game's menu: another hash under the same name.
    f.apply("All", "", "", false);
    let mut saved = f.current();
    saved["params"]["global_gui_brightness"]["scalar"] = json!(2.25);
    saved["preset"]["hash"] = json!(
        Look::from_params(&saved["params"])
            .map(|l| l.hash())
            .unwrap()
    );
    f.set(saved);
    assert!(f.apply("Thin", "", "", false).kept_edits.is_empty());
    mine(&f);
    // Another whole look, chosen in the game's menu, is the player's own choice.
    f.apply("All", "", "", false);
    let two = json!({"global_gui_brightness":{"scalar":0.5}});
    let hash = Look::from_params(&two).unwrap().hash();
    f.set(json!({"params":two,"preset":{"name":"Two","hash":hash}}));
    f.apply("Stock Orange", "", "", false);
    assert_eq!(
        f.current()["params"]["global_gui_brightness"]["scalar"],
        0.5
    );
}

#[test]
fn edited_banks_are_saved_once_and_existing_edits_go_to_bin() {
    let mut f = Folder::new();
    f.preset(
        "A (edited)",
        json!({"params":{"global_gui_brightness":{"scalar":0.75}}}),
    );
    let bad_hash = "0000000000000000";
    let before = json!({"version":2,"params":{"global_gui_brightness":{"scalar":2}},"preset":{"name":"A","hash":bad_hash},
        "combat":{"name":"B","hash":bad_hash,"params":{"global_gui_brightness":{"scalar":1.5}}},
        "analysis":{"name":"C","params":{"global_gui_brightness":{"scalar":0.5}}}});
    f.set(before.clone());
    let report = f.apply("Ice Cyan", "", "", false);
    assert_eq!(
        report.kept_edits,
        ["A (edited)", "B (edited)", "C (edited)"]
    );
    for (name, scalar) in report.kept_edits.iter().zip([2., 1.5, 0.5]) {
        let path = f
            .settings
            .parent()
            .unwrap()
            .join(format!("hud-presets/{name}.json"));
        let v: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(
            v["params"]["global_gui_brightness"]["scalar"].as_f64(),
            Some(scalar)
        );
        assert_eq!(v["protect_portraits"], true);
        for key in ["theme", "contact_sort", "preset", "combat", "analysis"] {
            assert!(v.get(key).is_none());
        }
    }
    let backup = fs::read_dir(f.state.join("bin"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let v: Value = serde_json::from_slice(&fs::read(backup).unwrap()).unwrap();
    assert_eq!(v["params"]["global_gui_brightness"]["scalar"], 0.75);
    f.set(before);
    assert!(f.apply("Ice Cyan", "", "", false).kept_edits.is_empty());
    let mut ours = f.current();
    ours.as_object_mut().unwrap().remove("preset");
    f.set(ours);
    assert!(f.apply("Stock Orange", "", "", false).kept_edits.is_empty());
}

#[test]
fn modes_start_from_new_main_and_same_clears_a_live_assignment() {
    let mut f = Folder::new();
    f.preset(
        "One",
        json!({"theme":true,"params":{"global_gui_brightness":{"scalar":2.25}}}),
    );
    f.preset(
        "Whole",
        json!({"params":{"global_gui_brightness":{"scalar":1.75},"sf_analysis_hud":{"h":99}}}),
    );
    f.preset("Tint",json!({"theme":true,"params":{"sf_analysis_hud":{"h":30},"sf_cockpit_hud":{"mode":"Colorize","h":175}}}));
    f.set(json!({"protect_portraits":false,"params":{"global_gui_brightness":{"scalar":0.5}}}));
    f.apply("Whole", "Tint", "One", true);
    let v = f.current();
    assert_eq!(
        v["combat"]["params"]["global_gui_brightness"]["scalar"],
        1.75
    );
    assert_eq!(v["combat"]["params"]["sf_cockpit_hud"]["h"], 175);
    assert_eq!(
        v["analysis"]["params"]["global_gui_brightness"]["scalar"],
        1.75
    );
    assert!(v["combat"]["params"].get("sf_analysis_hud").is_none());
    f.apply("One", "Whole", "Tint", true);
    let v = f.current();
    assert_eq!(v["params"]["global_gui_brightness"]["scalar"], 0.5);
    assert_eq!(
        v["combat"]["params"]["global_gui_brightness"]["scalar"],
        1.75
    );
    assert!(v["combat"]["params"].get("sf_analysis_hud").is_none());
    assert_eq!(
        f.hud.loaded().combat.unwrap().name.as_deref(),
        Some("Whole")
    );
    assert!(f.apply("Ice Cyan", "", "", true).changed);
    let v = f.current();
    for key in ["combat", "analysis"] {
        assert_eq!(v[key]["params"], v["params"]);
        assert_eq!(v[key]["name"], v["preset"]["name"]);
        assert_eq!(v[key]["hash"], v["preset"]["hash"]);
    }
    assert_eq!(f.hud.loaded().combat, None);
    assert_eq!(f.hud.loaded().analysis, None);
    assert!(!f.apply("Ice Cyan", "", "", true).changed);
    assert!(f.apply("Ice Cyan", "", "", false).changed);
    let v = f.current();
    assert!(v.get("combat").is_none() && v.get("analysis").is_none());
}

#[test]
fn missing_themes_leave_their_slots_untouched() {
    let mut f = Folder::new();
    assert_eq!(f.apply("missing", "", "", false).missing, ["missing"]);
    assert!(!f.settings.exists());
    f.apply("Ice Cyan", "Stock Orange", "Crimson Combat", true);
    let before = f.current();
    let report = f.apply("absent", "gone", "Ice Cyan", true);
    assert_eq!(report.missing, ["absent", "gone"]);
    let after = f.current();
    for key in ["params", "preset", "combat"] {
        assert_eq!(before[key], after[key]);
    }
    assert_eq!(after["analysis"]["name"], "Ice Cyan");
    let report = f.apply("Stock Orange", "still gone", "missing", true);
    assert_eq!(report.missing, ["still gone", "missing"]);
    for key in ["combat", "analysis"] {
        assert_eq!(after[key], f.current()[key]);
    }
}

#[test]
fn a_broken_edit_backup_blocks_the_swap() {
    let mut f = Folder::new();
    let path = f
        .settings
        .parent()
        .unwrap()
        .join("hud-presets/My HUD (edited).json");
    fs::write(&path, "not json").unwrap();
    f.set(json!({"params":{"hud_cap_sys":{"cap_mode":"bands"}}}));
    let original = fs::read(&f.settings).unwrap();
    assert!(
        f.hud
            .apply(&slots("Ice Cyan", "", ""), &f.library, false)
            .is_err()
    );
    assert_eq!(fs::read(&f.settings).unwrap(), original);
    assert_eq!(fs::read_to_string(path).unwrap(), "not json");
}

#[test]
fn local_files_when_provided() {
    let Some(dir) = std::env::var_os("SHIPYARD_TEST_THEMES") else {
        return;
    };
    let dir = Path::new(&dir);
    if dir.join("hud-custom.json").exists() {
        let temp = tempfile::tempdir().unwrap();
        assert!(Hud::new(dir, temp.path()).try_loaded().is_ok());
    }
    let themes = if dir.join("hud-presets").is_dir() {
        dir.join("hud-presets")
    } else {
        dir.into()
    };
    let mut count = 0;
    for entry in fs::read_dir(themes).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("json"))
        {
            let Ok(theme) = Theme::read(&path) else {
                panic!("The local theme with index {count} could not be read.");
            };
            theme.swatches();
            count += 1;
        }
    }
    assert_ne!(count, 0);
}

#[test]
#[ignore = "time a release build on a warm filesystem"]
fn time_apply() {
    use std::time::Instant;
    let mut f = Folder::new();
    for theme in &builtin()[1..=3] {
        fs::write(
            f.settings
                .parent()
                .unwrap()
                .join(format!("hud-presets/File {}.json", theme.name)),
            format!("{{\"theme\":true,{}}}", theme.look.params_text()),
        )
        .unwrap();
    }
    let choices = [
        slots(
            "File Ice Cyan",
            "File Emerald Tactical",
            "File Crimson Combat",
        ),
        slots(
            "File Crimson Combat",
            "File Ice Cyan",
            "File Emerald Tactical",
        ),
    ];
    let mut times = vec![];
    for i in 0..210 {
        let start = Instant::now();
        let report = f.hud.apply(&choices[i % 2], &f.library, true).unwrap();
        let elapsed = start.elapsed();
        assert!(report.changed);
        if i >= 10 {
            times.push(elapsed);
        }
    }
    times.sort();
    eprintln!(
        "200 three-slot swaps, median {:?}, p95 {:?}, max {:?}",
        times[100], times[189], times[199]
    );
    let mut warm = vec![];
    for i in 0..50 {
        // Vehicle changes are settled for 150 ms before applying a look.
        std::thread::sleep(Duration::from_millis(150));
        let start = Instant::now();
        let report = f.hud.apply(&choices[i % 2], &f.library, true).unwrap();
        warm.push(start.elapsed());
        assert!(report.changed);
    }
    warm.sort();
    eprintln!(
        "50 settled swaps, median {:?}, p95 {:?}, max {:?}",
        warm[25], warm[47], warm[49]
    );
}
