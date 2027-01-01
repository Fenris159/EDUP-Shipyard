use serde_json::{Value, json};
use shipyard_edhm::{Matrix, convert, open};
use std::{
    fs,
    io::{Cursor, Write},
    path::Path,
};
use tempfile::tempdir;
use zip::{ZipWriter, write::SimpleFileOptions};

fn settings(pairs: &[(&str, i64)]) -> String {
    let elements: Vec<_> = pairs
        .iter()
        .map(|(k, v)| json!({"Key":k,"Value":v}))
        .collect();
    json!({"ui_groups":[{"Elements":elements},{"Elements":null}],"credits":{"author":"<i>A &amp; B</i>"}}).to_string()
}

fn params(folder: &Path) -> Value {
    let found = open(folder).unwrap();
    let result = convert(&found[0]).unwrap();
    let theme: Value = serde_json::from_str(&result.json).unwrap();
    assert_eq!(theme["theme"], true);
    assert_eq!(theme["version"], 2);
    theme["params"].clone()
}

fn pack(path: &Path, items: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for (name, body) in items {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    fs::write(path, zip.finish().unwrap().into_inner()).unwrap();
}

#[test]
fn all_template_keys_have_a_destination_or_reason() {
    let entries: Vec<Value> = serde_json::from_str(include_str!("../data/elements.json")).unwrap();
    let schema: Vec<Value> =
        serde_json::from_str(include_str!("../../shipyard-hud/data/schema.json")).unwrap();
    let keys = include_str!("data/keys.txt");
    for line in keys.lines() {
        let (edition, key) = line.split_once(' ').unwrap();
        let entry = entries
            .iter()
            .find(|e| e["key"] == key && (e["horizons"] == true) == (edition == "HORIZ"))
            .unwrap_or_else(|| panic!("missing {line}"));
        assert!(!entry["note"].as_str().unwrap().is_empty());
        if entry["action"] != "left" {
            let rows = entry["rows"].as_array().unwrap();
            assert!(!rows.is_empty(), "{line}");
            for row in rows {
                assert!(
                    schema.iter().any(|r| r["key"] == *row),
                    "{line} has unknown row {row}"
                );
            }
        }
    }
}

#[test]
fn json_has_credits_sparse_rows_and_the_themes_own_signals() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("ThemeSettings.json");
    fs::write(
        &file,
        settings(&[
            ("z104", 100),
            ("x204|y204|z204|w204", -16776961),
            ("y139", 100),
            ("x247", 0x00ff00),
            ("x246", 0xff0000),
            ("z105", 101),
            ("x228", 0xff0000),
            ("x159", 0x00ff00),
            ("x141", 200),
            ("x55", 0x00ff00),
        ]),
    )
    .unwrap();
    let found = open(&file).unwrap().remove(0);
    fs::remove_file(file).unwrap();
    let cv = convert(&found).unwrap();
    let theme: Value = serde_json::from_str(&cv.json).unwrap();
    assert_eq!(theme["credits"]["author"], "A & B");
    let p = &theme["params"];
    assert_eq!(p["sf_cockpit_hud"]["h"], 240.7);
    // A theme may have green enemies and red shields: it is converted, not judged.
    assert_eq!(p["radar_hostile"]["h"], 120);
    assert_eq!(p["radar_friendly"]["h"], 0);
    assert_eq!(p["shield_dead"]["h"], 120);
    assert_eq!(p["hud_own_shield_outer"]["h"], 0);
    assert!(p.get("hud_weapon_arc_left").is_none());
    assert!(cv.report.adjusted.is_empty());
    assert_eq!(cv.report.read, 10);
    assert_eq!(
        cv.report.read,
        cv.report.adjusted.len() + cv.report.carried.len() + cv.report.left.len()
    );
}

#[test]
fn red_and_orange_go_through_and_neighbours_stay_apart() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("ThemeSettings.json");
    let red = 0xff2020;
    fs::write(
        &file,
        settings(&[
            ("z104", 100),
            ("x204", 0x3060ff),
            ("w93", 100),
            ("x42", red),
            ("z93", 100),
            ("x41", 0xffc020),
            ("y141", 100),
            ("x56", 0xffc020),
            ("w210", 100),
            ("x210", red),
            ("w249", 100),
            ("x126", 0xe00000),
            ("y101", 100),
            ("x72", 0xff4a00),
            ("y73", 1),
            ("y139", 100),
            ("x245", 0xff0955),
            ("z105", 100),
            ("x159", 0xc29467),
            ("x203", 0x20c040),
            ("x202", 0xff0000),
            ("x201", 0xffff80),
            ("x211", 0xff3300),
            ("y75", 100),
            ("x39", 0xff0000),
            ("x44", 0x0000ff),
        ]),
    )
    .unwrap();
    let cv = convert(&open(&file).unwrap()[0]).unwrap();
    let theme: Value = serde_json::from_str(&cv.json).unwrap();
    let p = &theme["params"];
    for (key, hue) in [
        ("pwa_pulse_wave", 0.),
        ("wave_scanner_upper", 0.),
        ("on_foot_oxygen_bar", 0.),
        ("target_holo_neutral", 17.4),
        ("radar_neutral", 341.5),
        ("reticle_neutral", 341.5),
        ("shield_dead", 27.1),
        ("hud_own_shield_mid", 0.),
        ("hud_wave_scanner", 2.),
        ("orbit_lines", 0.),
        ("exclusion_zones", 240.),
    ] {
        assert_eq!(p[key]["h"].as_f64(), Some(hue), "{key}");
    }
    // The deposits' ground mark and glow share a warm tone in this theme: the ones beside them get another.
    for (a, b) in [
        ("region_marks", "mining_deposits"),
        ("pwa_core_motherlode", "pwa_colour"),
        ("wave_scanner_lower", "wave_scanner_upper"),
        ("mining_deposits", "radar_dome"),
    ] {
        assert_ne!(p[a], p[b], "{a} and {b}");
    }
    // Unset ring/scan pairs keep their distinct stock colours instead of being overwritten.
    assert!(p.get("pwa_ring_hotspot").is_none());
    assert!(p.get("dss_ring_scan").is_none());
}

#[test]
fn the_srv_scanner_and_turret_have_their_own_colours() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("ThemeSettings.json");
    fs::write(
        &file,
        settings(&[
            ("z104", 100),
            ("x204", 0x3060ff),
            ("w210", 100),
            ("x210", 0xffc020),
            ("x211", 0x8060ff),
            ("w73", 100),
            ("x147", 0x40e0a0),
        ]),
    )
    .unwrap();
    let cv = convert(&open(&file).unwrap()[0]).unwrap();
    let theme: Value = serde_json::from_str(&cv.json).unwrap();
    let p = &theme["params"];
    assert_eq!(p["wave_scanner_upper"]["h"], 31.2);
    assert_eq!(p["hud_wave_scanner"]["h"], 246.7);
    assert_eq!(p["sf_srv_hud"]["h"], 146.2);
    assert_ne!(p["wave_scanner_lower"], p["wave_scanner_upper"]);
    assert!(p.get("sf_wave_scanner").is_none());
    assert!(cv.report.left.is_empty());
}

#[test]
fn colours_and_sliders_from_ini_win_even_when_opening_json() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("themesettings.JSON");
    fs::write(&file, settings(&[("z104", 200), ("x204", 0xff0000)])).unwrap();
    fs::write(
        dir.path().join("STARTUP-profile.ini"),
        "\u{feff}[Constants]\n Z104 = 100 ; custom\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("Advanced.ini"),
        "x204=0\nY204=0,2159\nz204=1\nw114 = 0\nz109=0\nx73=0",
    )
    .unwrap();
    let cv = convert(&open(&file).unwrap()[0]).unwrap();
    assert_eq!(
        cv.report
            .adjusted
            .iter()
            .filter(|l| l.note.contains("INI"))
            .count(),
        2
    );
    let p = params(&file);
    assert_eq!(p["sf_cockpit_hud"]["h"], 228.8);
    for key in [
        "fss_bg_brightness",
        "own_scan_strength",
        "target_scan_strength",
    ] {
        assert_eq!(p[key]["scalar"], 0);
    }
}

#[test]
fn ini_only_pack_and_folder_have_the_same_ship_and_suit_themes() {
    let dir = tempdir().unwrap();
    let ini = "[Constants]\nz104=100\nx204=1\ny204=0\nz204=1";
    let foot = "w249=100\nx126=0\ny126=0.2159\nz126=1\nw126=0.5";
    let zip = dir.path().join("themes.zip");
    pack(
        &zip,
        &[
            ("pack/α/Startup-Profile.ini", ini),
            ("pack/β/SuitHud.ini", foot),
            ("pack/α/image.jpg", "ignored"),
        ],
    );
    for (name, file, text) in [
        ("α", "Startup-Profile.ini", ini),
        ("β", "SuitHud.ini", foot),
    ] {
        fs::create_dir(dir.path().join(name)).unwrap();
        fs::write(dir.path().join(name).join(file), text).unwrap();
    }
    let read = |path: &Path| {
        open(path)
            .unwrap()
            .iter()
            .map(|f| convert(f).unwrap().json)
            .collect::<Vec<_>>()
    };
    assert_eq!(read(&zip), read(dir.path()));
    assert_eq!(open(&zip).unwrap().len(), 2);
    assert_eq!(params(&dir.path().join("α"))["sf_cockpit_hud"]["h"], 300.7);
    let p = params(&dir.path().join("β/SuitHud.ini"));
    assert_eq!(p["on_foot_oxygen_number"]["v"], 0.5);
    assert_eq!(p["on_foot_oxygen_bar"]["h"], 227);
}

#[test]
fn matrix_precedence_and_game_colours() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut d: Value = serde_json::from_str(&settings(&[
        ("z104", 199),
        ("x75", 200),
        ("w206", 100),
        ("x208", 0x0000ff),
    ]))
    .unwrap();
    d["xml_profile"] = json!(
        [
            "x150", "y150", "z150", "x151", "y151", "z151", "x152", "y152", "z152"
        ]
        .map(|k| json!({"key":k,"value":if k=="y150"{"1,0"}else{"0"}}))
    );
    fs::write(root.join("ThemeSettings.json"), format!("\u{feff}{d}")).unwrap();
    assert_eq!(open(root).unwrap()[0].matrix, Matrix::ThemeSettings);
    assert_eq!(params(root)["sf_cockpit_hud"]["h"], 120.7);
    fs::write(
        root.join("XML-Profile.ini"),
        "x150=0\ny150=0\nz150=1\nx151=0\ny151=0\nz151=0\nx152=0\ny152=0\nz152=0",
    )
    .unwrap();
    assert_eq!(open(root).unwrap()[0].matrix, Matrix::XmlProfile);
    assert_eq!(params(root)["sf_cockpit_hud"]["h"], 240.7);
    let xml = |red: &str| {
        format!(
            "\u{feff}<GraphicsConfig><GUIColour><Other><MatrixRed>bad</MatrixRed></Other><Default><!-- note --><MatrixRed>{red}</MatrixRed><MatrixGreen>0,0, 0,0, 0,0</MatrixGreen><MatrixBlue>0,0,0</MatrixBlue></Default></GUIColour></GraphicsConfig>"
        )
    };
    fs::write(root.join("GraphicsConfiguration.xml"), xml("1, 0, 1")).unwrap();
    assert_eq!(open(root).unwrap()[0].matrix, Matrix::GraphicsConfiguration);
    assert_eq!(params(root)["sf_left_panel"]["h"], 300.7);
    let override_xml = root.join("GraphicsConfigurationOverride.xml");
    fs::write(&override_xml, xml("0,5, 1,0, 0,0")).unwrap();
    let found = open(&override_xml).unwrap().remove(0);
    assert_eq!(found.matrix, Matrix::GraphicsConfigurationOverride);
    let p = params(root);
    assert_eq!(p["sf_cockpit_hud"]["h"], 90.7);
    assert_eq!(p["sf_left_panel"]["h"], 80.9);
    assert_eq!(p["sf_info_panel"]["h"], 240.7);
    assert!(
        convert(&found)
            .unwrap()
            .report
            .adjusted
            .iter()
            .any(|l| l.note.contains("GraphicsConfigurationOverride.xml"))
    );
}

#[test]
fn direct_controls_distinguish_sights_labels_and_gauges() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("ThemeSettings.json"),
        settings(&[
            ("y141", 100),
            ("x58", 0x0000ff),
            ("x59", 0xff00ff),
            ("x60", 0xffffff),
            ("x141", 100),
            ("x45", 0xffff00),
            ("x136", 100),
            ("x221", 0x00ff00),
            ("w87", 101),
            ("x144", 0x00ffff),
            ("x133", 100),
            ("x145", 0xff00ff),
            ("z107", 100),
            ("x185", 0xffffff),
        ]),
    )
    .unwrap();
    let p = params(dir.path());
    assert_eq!(p["sight_weapon"]["h"], 240);
    assert_eq!(p["sight_leading"]["h"], 300);
    assert_eq!(p["sight_weapon_dot"]["s"], 0);
    assert_eq!(p["hud_weapon_ammo_left"]["h"], 60);
    assert_eq!(p["hud_heat_gauge"]["h"], 120);
    assert_eq!(p["hud_analysis_name_right"]["h"], 180);
    assert_eq!(p["sf_fuel_scoop"]["h"], 300.7);
    assert_eq!(p["hud_descent_position"]["s"], 0);
    assert!(p.get("sight_cannot_fire").is_none());
}

#[test]
fn low_middle_high_and_brightness_of_power_bars() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("Advanced.ini"),"y136=102\nx223=0\ny223=1\nz223=0\nw223=0.7\nx224=1\ny224=1\nz224=0\nx225=1\ny225=0\nz225=0").unwrap();
    let p = params(dir.path());
    for k in ["hud_cap_sys", "hud_cap_eng", "hud_cap_wep"] {
        assert_eq!(
            p[k],
            json!({"cap_mode":"bands","h":0,"s":1,"v":1,"h2":60,"s2":1,"v2":1,"h3":120,"s3":1,"v3":0.8})
        );
    }
}

#[test]
fn horizons_coordinates_have_their_own_meaning() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("Startup-Profile.ini"),"; EDHM Horizons v1.52\nw116=4\nx116=0\ny116=1\nz116=0\nw109=0\ny100=3\nw103=0.8\nx72=0\ny72=0\nz72=1").unwrap();
    let p = params(dir.path());
    assert_eq!(p["sf_left_panel_fonts"]["h"], 120.7);
    assert_eq!(p["target_scan_strength"]["scalar"], 0);
    assert_eq!(p["global_gui_brightness"]["scalar"], 0.6);
    assert_eq!(p["cabin_ambient"]["scalar"], 0.8);
    assert_eq!(p["target_holo_neutral"]["h"], 240);
}

#[test]
fn rejects_invalid_numbers_incomplete_matrices_and_broken_json() {
    let dir = tempdir().unwrap();
    for (file, text) in [
        ("ThemeSettings.json", "{"),
        (
            "ThemeSettings.json",
            r#"{"ui_groups":[{"Elements":[{"Key":"x204","Value":1e100}]}]}"#,
        ),
        ("Advanced.ini", "w114=NaN"),
        ("Advanced.ini", "w114=1e999"),
        ("XML-Profile.ini", "x150=1"),
        ("GraphicsConfigurationOverride.xml", "<GUIColour/>"),
    ] {
        let path = dir.path().join(file);
        fs::write(&path, text).unwrap();
        assert!(open(&path).is_err(), "{text}");
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn zip_paths_and_budgets_are_checked_even_for_pictures() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("unsafe.zip");
    for bad in [
        "../a.jpg",
        "folder/../../a.jpg",
        r"..\a.jpg",
        "/home/a.jpg",
        r"C:\temp\a.jpg",
    ] {
        pack(&path, &[("Startup-Profile.ini", "z104=200"), (bad, "")]);
        assert!(open(&path).is_err(), "{bad}");
    }
    pack(&path, &[("Startup-Profile.ini", "z104=200"), ("a.jpg", "")]);
    let mut bytes = fs::read(&path).unwrap();
    let last = bytes.windows(4).rposition(|s| s == b"PK\x01\x02").unwrap();
    bytes[last + 24..last + 28].copy_from_slice(&67108864u32.to_le_bytes());
    fs::write(&path, bytes).unwrap();
    assert!(open(&path).is_err());
    let names: Vec<_> = (0..4000).map(|i| format!("{i}.jpg")).collect();
    let mut entries: Vec<_> = names.iter().map(|s| (s.as_str(), "")).collect();
    entries.push(("Startup-Profile.ini", "z104=200"));
    pack(&path, &entries);
    assert!(open(&path).is_err());
}

#[test]
fn names_are_usable_on_windows_and_keep_unicode() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("Startup-Profile.ini"), "z104=200").unwrap();
    let mut theme = open(dir.path()).unwrap().remove(0);
    for raw in [
        "CON",
        "Stock Orange",
        "NUL.foo",
        "..",
        "bad...name?",
        "\u{7f}",
    ] {
        theme.name = raw.into();
        assert!(shipyard_hud::valid_name(&convert(&theme).unwrap().name));
    }
    theme.name = "é".repeat(80);
    assert_eq!(convert(&theme).unwrap().name, "é".repeat(60));
}

#[test]
fn installed_themes() {
    let Some(themes) = std::env::var_os("SHIPYARD_TEST_THEMES") else {
        return;
    };
    let themes = open(Path::new(&themes)).unwrap();
    assert!(!themes.is_empty());
    for theme in themes {
        let cv = convert(&theme).unwrap();
        let data: Value = serde_json::from_str(&cv.json).unwrap();
        assert!(shipyard_hud::valid_name(&cv.name));
        shipyard_hud::Look::from_params(&data["params"]).unwrap();
        assert_eq!(
            cv.report.read,
            cv.report.carried.len() + cv.report.adjusted.len() + cv.report.left.len()
        );
        assert!(
            !cv.report
                .left
                .iter()
                .any(|l| l.what.starts_with("Unrecognised"))
        );
    }
}

#[test]
fn older_lights_and_hologram_sliders_do_not_replace_unrelated_colours() {
    let dir = tempdir().unwrap();
    let text = json!({"ui_groups":[{"Elements":[
        {"Key":"y68","Value":101},
        {"Key":"x69|y69|z69","Value":16777215},
        {"Key":"x70|y70|z70","Value":65280},
        {"Key":"x71|y71|z71","Value":255},
        {"Key":"y101","Value":100},
        {"Key":"x72|y72|z72","Value":16711935},
        {"Key":"x72","Value":0.7,"ValueType":"Brightness"}
    ]}]});
    fs::write(dir.path().join("ThemeSettings.json"), text.to_string()).unwrap();
    let p = params(dir.path());
    assert_eq!(p["light_left"]["h"], 120);
    assert_eq!(p["light_right"]["h"], 240);
    assert!(p.get("hud_descent_guide").is_none());
    assert_eq!(p["target_holo_neutral"]["h"], 300);
    assert_eq!(p["target_holo_neutral"]["v"], 0.7);
}

#[test]
fn standalone_advanced_colours() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("Advanced.ini");
    fs::write(&file, "x204=0\ny204=1\nz204=0").unwrap();
    assert_eq!(params(&file)["sf_cockpit_hud"]["h"], 120.7);
    fs::write(&file, "x228=1\ny228=0\nz228=0").unwrap();
    let p = params(&file);
    assert_eq!(p["shield_full"]["h"], 0);
    assert_eq!(p["hud_own_shield_outer"]["h"], 0);
    assert_eq!(p["hud_tgt_shield_outer"]["h"], 0);
}

#[test]
fn unrelated_graphics_overrides_leave_the_selected_matrix_alone() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("GraphicsConfiguration.xml"),
        "<GUIColour><Default><MatrixRed>0,1,0</MatrixRed><MatrixGreen>0,0,0</MatrixGreen><MatrixBlue>0,0,1</MatrixBlue></Default></GUIColour>",
    )
    .unwrap();
    fs::write(
        dir.path().join("GraphicsConfigurationOverride.xml"),
        "<GraphicsConfig><Shadows/></GraphicsConfig>",
    )
    .unwrap();
    let theme = open(dir.path()).unwrap().remove(0);
    assert_eq!(theme.matrix, Matrix::GraphicsConfiguration);
    assert_eq!(params(dir.path())["sf_cockpit_hud"]["h"], 120.7);
}

#[test]
fn inactive_colours_are_named_in_the_report() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("ThemeSettings.json"),
        settings(&[("x141", 200), ("x55", 0x00ff00)]),
    )
    .unwrap();
    let theme = open(dir.path()).unwrap().remove(0);
    let report = convert(&theme).unwrap().report;
    assert_eq!(report.left.len(), 1);
    assert_eq!(report.left[0].what, "Combat arc colour");
    assert!(report.left[0].note.contains("does not use"));
}

#[test]
fn xml_on_the_suit_uses_ship_orange_while_game_mode_uses_cyan() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("XML-Profile.ini"),
        "x150=0\ny150=0\nz150=1\nx151=0\ny151=0\nz151=0\nx152=0\ny152=1\nz152=0",
    )
    .unwrap();
    fs::write(dir.path().join("SuitHud.ini"), "x30=199\nz30=200\ny135=200").unwrap();
    // EDHM's own matrix stays off what EDHM leaves to the game.
    let p = params(dir.path());
    assert_eq!(p["sf_on_foot_hud"]["h"], 240.7);
    assert!(p.get("hud_fuel_gauge").is_none());
    fs::write(
        dir.path().join("GraphicsConfigurationOverride.xml"),
        "<GUIColour><Default><MatrixRed>0,0,1</MatrixRed><MatrixGreen>0,0,0</MatrixGreen><MatrixBlue>0,1,0</MatrixBlue></Default></GUIColour>",
    )
    .unwrap();
    let p = params(dir.path());
    assert_eq!(p["sf_on_foot_hud"]["h"], 240.7);
    assert_eq!(p["on_foot_second"]["h"], 120);
}

#[test]
fn archive_names_cannot_overwrite_each_other_after_cleaning() {
    let dir = tempdir().unwrap();
    let zip = dir.path().join("pack.zip");
    pack(
        &zip,
        &[
            ("one/Sky/Advanced.ini", "w114=0"),
            ("two/sky/Advanced.ini", "w114=0.5"),
        ],
    );
    let themes = open(&zip).unwrap();
    let names: Vec<_> = themes.iter().map(|t| convert(t).unwrap().name).collect();
    assert_eq!(names, ["Sky", "sky (2)"]);
}

#[test]
fn a_matrix_alone_also_turns_the_contacts() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("GraphicsConfigurationOverride.xml"),
        "<GUIColour><Default><MatrixRed>0,1,0</MatrixRed><MatrixGreen>1,0,0</MatrixGreen><MatrixBlue>0,0,1</MatrixBlue></Default></GUIColour>",
    )
    .unwrap();
    let cv = convert(&open(dir.path()).unwrap()[0]).unwrap();
    let theme: Value = serde_json::from_str(&cv.json).unwrap();
    assert_eq!(theme["params"]["radar_hostile"]["h"], 120);
    assert_eq!(theme["params"]["radar_friendly"]["h"], 0);
    assert_eq!(cv.report.read, 9);
    assert_eq!(cv.report.adjusted.len(), 9);
}

#[test]
fn the_matrix_leaves_light_and_night_vision_to_the_game() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let write = |mode: i64| {
        let d: Value = serde_json::from_str(&settings(&[
            ("z104", 199),
            ("y93", 200),
            ("z93", 200),
            ("w93", 200),
            ("w249", 200),
            ("y19", mode),
            ("w160", mode),
        ]))
        .unwrap();
        fs::write(root.join("ThemeSettings.json"), d.to_string()).unwrap();
        fs::write(
            root.join("GraphicsConfigurationOverride.xml"),
            "<GUIColour><Default><MatrixRed>0,1,0</MatrixRed><MatrixGreen>0,0,0</MatrixGreen><MatrixBlue>0,0,0</MatrixBlue></Default></GUIColour>",
        )
        .unwrap();
        params(root)
    };
    let p = write(200);
    assert_eq!(p["sf_cockpit_hud"]["h"], 120.7);
    for key in [
        "nv_ship_edge",
        "nv_srv_fill",
        "light_left",
        "light_overhead",
    ] {
        assert!(p.get(key).is_none(), "{key}");
    }
    // The lights that a theme asks to follow the matrix do.
    assert_eq!(write(199)["light_left"]["h"], 120);
}

fn own_matrix(root: &Path, pairs: &[(&str, i64)], matrix: [&str; 9]) {
    let mut d: Value = serde_json::from_str(&settings(pairs)).unwrap();
    let keys = [
        "x150", "y150", "z150", "x151", "y151", "z151", "x152", "y152", "z152",
    ];
    d["xml_profile"] = keys
        .iter()
        .zip(matrix)
        .map(|(k, v)| json!({"key":k,"value":v}))
        .collect();
    fs::write(root.join("ThemeSettings.json"), d.to_string()).unwrap();
}

#[test]
fn panels_and_menus_have_the_matrix_colour_and_not_that_of_their_lines() {
    let dir = tempdir().unwrap();
    // Twice the orange's red in blue: more than full, so it ends there.
    own_matrix(
        dir.path(),
        &[
            ("z104", 100),
            ("x204", 0x00ff00),
            ("x75", 100),
            ("x76", 0xff0000),
            ("w73", 200),
        ],
        ["0", "0.5", "2", "0", "0", "0", "0", "0", "0"],
    );
    let p = params(dir.path());
    for panel in [
        "sf_left_panel",
        "sf_right_panel",
        "sf_menus",
        "sf_gal_sys_maps",
    ] {
        assert_eq!(p[panel]["h"], 210.7, "{panel}");
        assert_eq!(p[panel]["v"], 1, "{panel}");
    }
    assert_eq!(p["sf_cockpit_hud"]["h"], 120.7);
    // The game says with grey, orange and red how badly you are wanted, and with colours of its own what a marker is.
    for sign in [
        "hud_law_faction",
        "hud_law_power",
        "hud_law_federation",
        "hud_law_cargo",
        "hud_law_passenger",
        "hud_law_notoriety",
        "fss_markers",
        "hud_turret_direction",
    ] {
        assert!(p.get(sign).is_none(), "{sign}");
        // Nor does the list of EDHM's elements name one, except the turret's mark, which has an element of its own.
        assert_eq!(
            include_str!("../data/elements.json").contains(&format!("\"{sign}\"")),
            sign == "hud_turret_direction",
            "{sign}"
        );
    }
}

#[test]
fn a_slider_left_where_the_template_has_it_changes_nothing() {
    let dir = tempdir().unwrap();
    let write = |slider: f64| {
        let mut d: Value =
            serde_json::from_str(&settings(&[("y75", 100), ("x44", 0x40a0ff)])).unwrap();
        d["ui_groups"][0]["Elements"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":"w44","Value":slider}));
        fs::write(dir.path().join("ThemeSettings.json"), d.to_string()).unwrap();
        params(dir.path())["exclusion_zones"].clone()
    };
    let light = |p: &Value| p["v"].as_f64().unwrap() * p["brightness"].as_f64().unwrap_or(1.);
    let (rest, less) = (write(0.7), write(0.35));
    assert_eq!(light(&rest), 1.);
    assert_eq!(rest["h"], less["h"]);
    assert!((light(&less) - 0.5).abs() < 0.01, "{less}");
}

#[test]
fn the_compass_is_brighter_and_paler_than_its_colour() {
    let dir = tempdir().unwrap();
    let write = |booster: i64| {
        fs::write(
            dir.path().join("ThemeSettings.json"),
            settings(&[
                ("z104", 100),
                ("x204", 0x00ff00),
                ("w135", 100),
                ("x219", 0xff8000),
                ("w219", booster),
            ]),
        )
        .unwrap();
        params(dir.path())["hud_compass"]["h"].as_f64().unwrap()
    };
    // The middle channel is 0.216 of the light, times 1.435 and the booster.
    assert_eq!(write(0), 18.6);
    assert_eq!(write(1), 31.5);
}

#[test]
fn one_edhm_colour_reaches_all_it_stands_for() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("ThemeSettings.json");
    let write = |extra: &[(&str, i64)]| {
        let mut pairs = vec![
            ("z104", 100),
            ("x204", 0x3060ff),
            ("y139", 100),
            ("x246", 0x00ff00),
            ("w249", 100),
            ("x127", 0x00ffff),
            ("y19", 101),
            ("w160", 101),
            ("x69", 0x0000ff),
            ("x70", 0xff00ff),
        ];
        pairs.extend_from_slice(extra);
        fs::write(&file, settings(&pairs)).unwrap();
        params(dir.path())
    };
    let p = write(&[("x186", 1)]);
    // Two colours light the cockpit from the left and from the right.
    for (light, hue) in [
        ("seat_left_panel", 240),
        ("nomad_left_panel", 240),
        ("seat_right_panel", 300),
        ("footwell_right", 300),
        ("light_right", 300),
    ] {
        assert_eq!(p[light]["h"], hue, "{light}");
    }
    assert!(p.get("srv_left_panel").is_none());
    assert_eq!(write(&[("x186", 0)])["srv_left_panel"]["h"], 240);
    assert_eq!(p["reticle_friendly"]["h"], p["radar_friendly"]["h"]);
    assert_eq!(p["on_foot_energy_bar"]["h"], 180);
    assert_eq!(p["on_foot_energy_sign"]["h"], 180);
}

#[test]
fn stock_modes_and_unprotected_children_follow_their_panel_instead_of_leaking_tones() {
    let dir = tempdir().unwrap();
    // Identity XML (orange panels), blue side-panel lines, Elite-default cockpit lines and holograms.
    own_matrix(
        dir.path(),
        &[
            ("z104", 200),
            ("x204", 0x0080ff),
            ("x75", 100),
            ("x76", 0x0080ff),
            ("y101", 200),
            ("x248", 0x0080ff),
            ("y106", 200),
            ("x237", 0x0080ff),
            ("w206", 200),
            ("x137", 200),
            ("x30", 200),
            ("z118", 200),
            ("z105", 200),
            ("z119", 200),
        ],
        ["1", "0", "0", "0", "1", "0", "0", "0", "1"],
    );
    let p = params(dir.path());
    // None of the stock/panel-inherited rows should pick up blue x76 or synthetic Second/Analysis/Status tones.
    for key in [
        "sf_cockpit_hud",
        "sf_left_panel",
        "sf_right_panel",
        "sf_menus",
        "sf_menus_secondary",
        "sf_info_panel",
        "sf_comms_panel",
        "sf_on_foot_hud",
        "sf_fss_dss",
        "own_ship_holo_edge",
        "own_ship_holo_core",
        "landing_map_surface",
        "terrain_boundary_holo",
        "radar_dome",
        "radar_spheres",
        "radar_sensor_cone",
        "hud_compass",
        "hud_pip_eng_filled",
        "hud_pip_wep_filled",
        "hud_fuel_reserve",
        "hud_own_shield_outer",
        "nav_landfall",
        "rank_trade",
        "rank_explorer",
        "rank_exobiologist",
    ] {
        assert!(p.get(key).is_none(), "{key} leaked: {}", p[key]);
    }
    // Even when cockpit lines ARE blue (z104=100), y101=200 still leaves the ship hologram & loading ship Stock orange,
    // and unprotected cockpit gauges stay omitted so edup-next inherits sf_cockpit_hud cleanly.
    own_matrix(
        dir.path(),
        &[
            ("z104", 100),
            ("x204", 0x0080ff),
            ("y101", 200),
            ("x248", 0x0080ff),
            ("z75", 100),
            ("x178", 0x40e0ff),
            ("w140", 100),
            ("x54", 0x40ffcc),
            ("y141", 100),
            ("x56", 0xffa020),
        ],
        ["1", "0", "0", "0", "1", "0", "0", "0", "1"],
    );
    let p = params(dir.path());
    assert_eq!(p["sf_cockpit_hud"]["h"], 228.8);
    assert!(p.get("own_ship_holo_edge").is_none());
    assert!(p.get("own_ship_holo_core").is_none());
    assert!(p.get("hud_compass").is_none());
    assert!(p.get("hud_pip_eng_filled").is_none());
    assert!(p.get("sf_menus_secondary").is_none());
    assert_eq!(p["nav_landfall"]["h"], 196.1);
    assert_eq!(p["hud_analysis_arc_left"]["h"], 154.9);
    assert_eq!(p["hud_sight_arc"]["h"], 20.5);
}

#[test]
fn landing_map_and_radar_keep_linear_luminance_alpha_strength_and_matching_cone() {
    let dir = tempdir().unwrap();
    // EDHM default landing terrain (linear ~0.20) with w253 = 0.5 -> strength 0.25,
    // plus bright radar disc (w237 = 1.6 -> 2x over template 0.8) and dark radar rim.
    fs::write(
        dir.path().join("Startup-Profile.ini"),
        "y101=100\ny106=100\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("Advanced.ini"),
        "\
x253=0.2016
y253=0.0742
z253=0.0497
w253=0.5
x237=0.6
y237=0.2
z237=0.8
w237=1.6
x236=0.06
y236=0.02
z236=0.08
w236=0.8
",
    )
    .unwrap();
    let p = params(dir.path());
    // Landing surface must NOT be boosted to 0.40 or 0.70 linear light; keep EDHM's ~0.20 and map w253^2 to strength.
    let surface_v = p["landing_map_surface"]["v"].as_f64().unwrap();
    assert!((surface_v - 0.202).abs() < 0.01, "surface_v={surface_v}");
    let edge_v = p["terrain_boundary_holo"]["v"].as_f64().unwrap();
    assert!((edge_v - 0.202).abs() < 0.01, "edge_v={edge_v}");
    assert_eq!(p["landing_map_surface_strength"]["scalar"], 0.25);
    assert_eq!(p["landing_map_edge_strength"]["scalar"], 0.25);

    // Radar disc scales above v=1.0 into brightness; sensor cone matches radar disc (not an unrelated accent).
    assert_eq!(p["radar_dome"]["v"], 1);
    assert!((p["radar_dome"]["brightness"].as_f64().unwrap() - 1.6).abs() < 0.02);
    assert_eq!(p["radar_sensor_cone"], p["radar_dome"]);

    // Dark radar rim (linear 0.08) is preserved instead of discarded or boosted to 0.45.
    let rim_v = p["radar_spheres"]["v"].as_f64().unwrap();
    assert!((rim_v - 0.08).abs() < 0.01, "rim_v={rim_v}");

    // Same alpha check via ThemeSettings.json packed ARGB (alpha byte 128 -> ~0.502 -> strength ~0.25).
    let dir2 = tempdir().unwrap();
    let packed = (128_i64 << 24) | 0x302050;
    fs::write(
        dir2.path().join("ThemeSettings.json"),
        settings(&[("y101", 100), ("x253", packed)]),
    )
    .unwrap();
    let p2 = params(dir2.path());
    let dark_v = p2["landing_map_surface"]["v"].as_f64().unwrap();
    assert!(
        dark_v < 0.12,
        "dark landing terrain was over-brightened: {dark_v}"
    );
    assert_eq!(p2["landing_map_surface_strength"]["scalar"], 0.25);
}

#[test]
fn shaded_hull_mode_and_xml_target_holos_with_radar_sync_are_carried() {
    let dir = tempdir().unwrap();
    own_matrix(
        dir.path(),
        &[
            ("y134", 101),
            ("x212", 0x40e080),
            ("y101", 199),
            ("y112", 100),
            ("y139", 100),
            ("x246", 0x00a0ff),
        ],
        ["0", "1", "0", "0", "0", "1", "1", "0", "0"],
    );
    let found = open(dir.path()).unwrap().remove(0);
    let cv = convert(&found).unwrap();
    assert!(
        !cv.report.left.iter().any(|l| l.what == "Hull gauge"),
        "y134=101 should be carried, not inactive"
    );
    let theme: Value = serde_json::from_str(&cv.json).unwrap();
    assert_eq!(theme["params"]["hud_hull_bar"]["h"], 140.2);
    assert_eq!(
        theme["params"]["target_holo_friendly"]["h"],
        theme["params"]["radar_friendly"]["h"]
    );
}

#[test]
fn throttle_bar_never_inverts_wanted_speed_and_transforms_turn_marks_from_cyan() {
    // 1. Custom blue throttle (x221) with orange optimal-turning marks (x222):
    // hud_speed_wanted must stay omitted so outside the sweet spot it inherits hud_throttle_gauge, not an inverted Status colour.
    let dir = tempdir().unwrap();
    own_matrix(
        dir.path(),
        &[("x136", 100), ("x221", 0x2080ff), ("x222", 0xff8020)],
        ["1", "0", "0", "0", "1", "0", "0", "0", "1"],
    );
    let p = params(dir.path());
    assert!(p["hud_throttle_gauge"]["h"].as_f64().unwrap() > 180.0);
    assert!(p["hud_speed_turn_marks"]["h"].as_f64().unwrap() < 45.0);
    assert!(
        p.get("hud_speed_wanted").is_none(),
        "hud_speed_wanted must inherit hud_throttle_gauge, not be pre-painted"
    );

    // 2. XML matrix mode (x136 = 199) with R<->B swap: stock orange throttle turns blue, stock cyan turn marks turn yellow-orange (not blue).
    let dir2 = tempdir().unwrap();
    own_matrix(
        dir2.path(),
        &[("x136", 199)],
        ["0", "0", "1", "0", "1", "0", "1", "0", "0"],
    );
    let p2 = params(dir2.path());
    let bar_h = p2["hud_throttle_gauge"]["h"].as_f64().unwrap();
    let turn_h = p2["hud_speed_turn_marks"]["h"].as_f64().unwrap();
    assert!(
        (190.0..250.0).contains(&bar_h),
        "expected blue throttle from swapped orange, got h={bar_h}"
    );
    assert!(
        (30.0..70.0).contains(&turn_h),
        "expected warm turn marks from swapped cyan, got h={turn_h}"
    );
    assert!(p2.get("hud_speed_wanted").is_none());
}
