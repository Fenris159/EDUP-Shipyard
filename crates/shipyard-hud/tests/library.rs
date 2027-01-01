use serde_json::{Value, json};
use shipyard_hud::*;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const A: &str =
    r#"{"theme":true,"credits":{"author":"M","theme":"A"},"params":{"radar_friendly":{"h":120}}}"#;
const B: &str = r#"{"theme":true,"params":{"radar_hostile":{"h":20}}}"#;

fn theme(dir: &Path, name: &str, text: &str, second: u64) -> PathBuf {
    let folder = dir.join("hud-presets");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{name}.json"));
    let mut file = File::create(&path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1700000000 + second))
        .unwrap();
    path
}

fn archive(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    for &(name, text) in entries {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn reserved_names_and_unicode() {
    for bad in [
        "",
        " ",
        ".abc",
        "a.",
        "a ",
        "a..b",
        "a/b",
        "a\\b",
        "a:b",
        "a?",
        "a|",
        "a\"",
        "a<",
        "a>",
        "a*",
        "a\x1f",
        "a\x7f",
        "con",
        " CON .data",
        "prn",
        "AUX",
        "NuL.txt",
        "ConIn$",
        "CONOUT$.t",
        "com1",
        "Lpt9",
        "COM¹",
        "LPT².test",
        "LPT³",
        "stock",
        " Stock Orange",
        "ice cyan",
    ] {
        assert!(!valid_name(bad), "{bad}");
    }
    for good in ["COM0", "COM10", "auxiliary", "日.月", "Été", "🚀", "  A"] {
        assert!(valid_name(good), "{good}");
    }
    assert!(valid_name(&"界".repeat(40)));
    assert!(!valid_name(&"界".repeat(41)));
    assert_eq!(builtin().len(), 7);
    assert_eq!(builtin()[0].name, "Stock Orange");
    assert!(builtin().iter().all(|t| t.sparse && !valid_name(&t.name)));
}

#[test]
fn aliases_clamps_modes_and_colour_sources() {
    let look=Look::from_params(&json!({
        "hud_shield_outer":{"h":-384,"s":2,"v":-4,"brightness":-3},
        "ship_holo_edge":{"h":50},"own_ship_holo_edge":{"h":65},
        "radar_edge_aa":{"scalar":0.1,"flag":false},
        "global_gui_brightness":{"scalar":12},
        "sf_cockpit_hud":{"mode":"HueRotate","h":120,"effect_mode":4,"effect_strength":5,"effect_speed":-2},
        "sf_left_panel":{"colours_from":"sf_cockpit_hud"},
        "sf_info_panel":{"colours_from":"sf_system_map","flag":false},
        "hud_cap_sys":{"cap_mode":"bands","h3":720},
        "radar_friendly":{"overridden":false}
    })).unwrap();
    let v: Value = serde_json::from_str(&format!("{{{}}}", look.params_text())).unwrap();
    let p = &v["params"];
    assert_eq!(p["hud_own_shield_outer"]["h"], 336);
    assert_eq!(p["hud_own_shield_outer"]["s"], 1);
    assert_eq!(p["hud_own_shield_outer"]["v"], 0);
    assert_eq!(p["hud_own_shield_outer"]["brightness"], 0);
    assert_eq!(p["own_ship_holo_edge"]["h"], 65);
    assert_eq!(p["radar_edge_aa"]["flag"], true);
    assert_eq!(p["radar_edge_aa"]["scalar"], 1);
    assert_eq!(p["global_gui_brightness"]["scalar"], 3);
    assert_eq!(p["sf_cockpit_hud"]["effect_mode"], "radial_gradient");
    assert_eq!(p["sf_cockpit_hud"]["effect_strength"], 2);
    assert_eq!(p["sf_cockpit_hud"]["effect_speed"], 0);
    assert_eq!(p["hud_cap_sys"]["h3"], 0);
    for key in [
        "radar_friendly",
        "sf_info_panel",
        "hud_shield_outer",
        "ship_holo_edge",
    ] {
        assert!(p.get(key).is_none());
    }
    let t = Theme {
        name: "Test".into(),
        sparse: true,
        author: None,
        look,
    };
    let swatches = t.swatches();
    assert_eq!(swatches.cockpit, [0, 255, 0]);
    assert_eq!(swatches.panel, [0, 255, 0]);
    assert_eq!(swatches.text, [0, 255, 0]);
    assert_eq!(swatches.ammo, [0, 255, 0]);
    assert_eq!(swatches.arc, [0, 255, 0]);
    assert_eq!(builtin()[0].swatches().cockpit, [255, 111, 0]);
    assert_eq!(builtin()[0].swatches().shield, [130, 255, 255]);
}

#[test]
fn stock_is_kept_where_a_row_follows_another() {
    let look = Look::from_params(&json!({
        "analyser_finds": {"stock": true, "mode": "stock", "h": 200, "alpha": 0.5},
        "hud_speed_bar": {"mode": "stock", "stock": true, "alpha": 0.5},
        "sf_cockpit_hud": {"mode": "stock", "stock": true},
        "radar_hostile": {"stock": true},
        "radar_limpet": {"stock": false, "h": 120},
        "pwa_colour": {"brightness": 2},
        "radar_wing": {"brightness": 2}
    }))
    .unwrap();
    let v: Value = serde_json::from_str(&format!("{{{}}}", look.params_text())).unwrap();
    let p = &v["params"];
    let finds = &p["analyser_finds"];
    assert_eq!(
        (
            &finds["mode"],
            &finds["stock"],
            &finds["h"],
            &finds["alpha"]
        ),
        (&json!("stock"), &json!(true), &json!(24), &json!(1))
    );
    assert_eq!(p["hud_speed_bar"]["stock"], true);
    assert_eq!(p["hud_speed_bar"]["alpha"], 0.5);
    // Unset, these two are the game's own already.
    assert!(p.get("sf_cockpit_hud").is_none() && p.get("radar_hostile").is_none());
    assert!(p["radar_limpet"].get("stock").is_none());
    assert_eq!(p["pwa_colour"]["brightness"], 1);
    assert_eq!(p["radar_wing"]["brightness"], 2);
    assert!(Look::from_params(&json!({"analyser_finds": {"stock": 1}})).is_err());
}

#[test]
fn galaxy_map_ranges_and_enhanced_holos_default() {
    let look = Look::from_params(&json!({
        "on_foot_sampler_arc_1": {"h": 180},
        "enhanced_holos": {"flag": false},
        "galaxy_map_fog": {"scalar": 5},
        "galaxy_cloud_hue": {"scalar": -250},
        "galaxy_cloud_colour": {"scalar": -1},
        "galaxy_cloud_brightness": {"scalar": 4},
        "galaxy_nebula_hue": {"scalar": 250},
        "galaxy_nebula_colour": {"scalar": 1.5},
        "galaxy_nebula_brightness": {"scalar": 0.25},
        "galaxy_star_count": {"scalar": 20},
        "galaxy_cloud_count": {"scalar": 0.1},
        "galaxy_cloud_size": {"scalar": 9},
        "galaxy_nebula_count": {"scalar": -2},
        "galaxy_nebula_detail": {"scalar": 5}
    }))
    .unwrap();
    let v: Value = serde_json::from_str(&format!("{{{}}}", look.params_text())).unwrap();
    let p = &v["params"];
    assert_eq!(p["enhanced_holos"]["scalar"], 1);
    assert_eq!(p["enhanced_holos"]["flag"], false);
    for (key, want) in [
        ("galaxy_map_fog", 1.),
        ("galaxy_cloud_hue", -180.),
        ("galaxy_cloud_colour", 0.),
        ("galaxy_cloud_brightness", 2.),
        ("galaxy_nebula_hue", 180.),
        ("galaxy_nebula_colour", 1.5),
        ("galaxy_nebula_brightness", 0.25),
        ("galaxy_star_count", 10.),
        ("galaxy_cloud_count", 0.25),
        ("galaxy_cloud_size", 3.),
        ("galaxy_nebula_count", 0.),
        ("galaxy_nebula_detail", 2.),
    ] {
        assert_eq!(p[key]["scalar"].as_f64(), Some(want), "{key}");
    }
    // Table order: enhanced_holos, the 12 galaxy map rows, then the part rows.
    let order: Vec<&str> = p.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        order,
        [
            "enhanced_holos",
            "galaxy_map_fog",
            "galaxy_cloud_hue",
            "galaxy_cloud_colour",
            "galaxy_cloud_brightness",
            "galaxy_nebula_hue",
            "galaxy_nebula_colour",
            "galaxy_nebula_brightness",
            "galaxy_star_count",
            "galaxy_cloud_count",
            "galaxy_cloud_size",
            "galaxy_nebula_count",
            "galaxy_nebula_detail",
            "on_foot_sampler_arc_1",
        ]
    );
}

#[test]
fn list_rename_export_and_delete_are_lossless() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let lib = Library::new(dir);
    let bin = Bin::new(&dir.join("bin"));
    let path = theme(dir, "Été", A, 1);
    theme(dir, "Zebra", B, 2);
    let broken = theme(dir, "bad", "not json", 3);
    let entries = lib.list();
    assert_eq!(
        entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["bad", "Zebra", "Été"]
    );
    assert!(entries[0].theme.is_err());
    assert!(lib.find("BAD").is_none());
    assert_eq!(lib.find("été").unwrap().author.as_deref(), Some("M"));
    assert_eq!(lib.find("stock orange").unwrap().name, "Stock Orange");
    assert!(lib.rename("été", "zebra").is_err());
    assert!(lib.rename("été", "../x").is_err());
    assert!(lib.delete("bad", &bin).is_err());
    assert_eq!(fs::read_to_string(broken).unwrap(), "not json");
    lib.rename("été", "ÉTÉ").unwrap();
    assert_eq!(lib.find("été").unwrap().name, "ÉTÉ");
    lib.rename("ÉTÉ", "夕日").unwrap();
    assert!(!path.exists());
    let export = dir.join("my export.json");
    lib.export("夕日", &export).unwrap();
    assert_eq!(fs::read_to_string(&export).unwrap(), A);
    assert!(lib.export("Zebra", &export).is_err());
    assert_eq!(fs::read_to_string(&export).unwrap(), A);
    let item = lib.delete("夕日", &bin).unwrap();
    assert!(lib.find("夕日").is_none());
    let intervening = theme(dir, "夕日", B, 4);
    assert!(bin.restore(&item).is_err());
    assert_eq!(fs::read_to_string(&intervening).unwrap(), B);
    fs::remove_file(intervening).unwrap();
    bin.restore(&item).unwrap();
    assert_eq!(fs::read_to_string(item.original).unwrap(), A);
}

#[test]
fn imports_checked_files_and_undoes_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let lib = Library::new(&root.join("data"));
    let one = theme(&root.join("from"), "One", A, 1);
    let source = root.join("from");
    theme(&source, "two", B, 1);
    theme(&source, "broken", "{}", 2);
    let zip = root.join("pack.zip");
    archive(
        &zip,
        &[
            ("folder/三.json", A),
            ("aux.1.json", A),
            ("file.txt", "unused"),
        ],
    );
    let report = lib.import(&[source, zip], false);
    assert_eq!(report.added, ["One", "two", "三"], "{:?}", report.refused);
    assert_eq!(report.refused.len(), 2);
    assert_eq!(
        lib.import(std::slice::from_ref(&one), false).unchanged,
        ["One"]
    );
    fs::write(&one, B).unwrap();
    assert_eq!(
        lib.import(std::slice::from_ref(&one), false).refused.len(),
        1
    );
    let report = lib.import(&[one], true);
    assert_eq!(report.replaced, ["One"]);
    assert_eq!(lib.find("one").unwrap().author, None);
    lib.bin().restore(&report.backups[0]).unwrap();
    assert_eq!(lib.find("One").unwrap().author.as_deref(), Some("M"));
}

#[test]
fn import_refuses_unsafe_paths_ambiguous_names_and_broken_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let lib = Library::new(&root.join("data"));
    for bad in ["../X.json", "..\\X.json", "C:/X.json", "/X.json"] {
        let path = root.join("bad.zip");
        archive(&path, &[("ok.json", A), (bad, B)]);
        assert_eq!(lib.import(&[path], true).refused.len(), 1);
        assert!(lib.list().is_empty());
    }
    let two = theme(&root.join("other"), "test", B, 2);
    let one = theme(&root.join("from"), "Test", A, 1);
    assert_eq!(lib.import(&[one.clone(), two], true).refused.len(), 1);
    assert!(lib.list().is_empty());
    let bad = theme(&root.join("data"), "test", "unrecognized", 3);
    assert_eq!(lib.import(&[one], true).refused.len(), 1);
    assert_eq!(fs::read_to_string(bad).unwrap(), "unrecognized");
}

#[test]
fn newest_wins_preserving_time_then_sync_is_idle_and_undo_restores_old_copy() {
    let dir = tempfile::tempdir().unwrap();
    let [a, b, c] = ["a", "b", "c"].map(|s| dir.path().join(s));
    let [first, second, third] = [&a, &b, &c].map(|p| Library::new(p));
    let libs = [&first, &second, &third];
    let bin = Bin::new(&dir.path().join("bin"));
    let older = theme(&a, "Coast", A, 1);
    let newer = theme(&b, "coast", B, 2);
    let plan = plan_sync(&libs);
    assert_eq!(plan.copies.len(), 2);
    assert_eq!(
        plan.copies[0],
        SyncCopy {
            name: "coast".into(),
            from: 1,
            to: 0,
            replaces: true
        }
    );
    assert!(!plan.copies[1].replaces);
    assert!(plan.conflicts.is_empty());
    let report = run_sync(&plan, &libs, &bin);
    assert_eq!(report.errors, Vec::<String>::new());
    assert_eq!(report.copied, 2);
    assert_eq!(fs::read_to_string(&older).unwrap(), B);
    let stamp = |p: &Path| fs::metadata(p).unwrap().modified().unwrap();
    assert_eq!(stamp(&older), stamp(&newer));
    assert_eq!(stamp(&c.join("hud-presets/coast.json")), stamp(&newer));
    let second = plan_sync(&libs);
    assert!(second.copies.is_empty() && second.conflicts.is_empty());
    assert_eq!(run_sync(&second, &libs, &bin).copied, 0);
    bin.restore(&report.backups[0]).unwrap();
    assert_eq!(fs::read_to_string(&older).unwrap(), A);
    assert_eq!(
        stamp(&older),
        SystemTime::UNIX_EPOCH + Duration::from_secs(1700000001)
    );
}

#[test]
fn tie_unreadable_and_revised_plan_do_not_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let [a, b] = ["a", "b"].map(|s| dir.path().join(s));
    let libs = [&Library::new(&a), &Library::new(&b)];
    let bin = Bin::new(&dir.path().join("bin"));
    let src = theme(&a, "Tied", A, 1);
    let dst = theme(&b, "tied", B, 1);
    let plan = plan_sync(&libs);
    assert_eq!(plan.conflicts, ["tied"]);
    assert_eq!(run_sync(&plan, &libs, &bin).copied, 0);
    assert_eq!(fs::read_to_string(&src).unwrap(), A);
    assert_eq!(fs::read_to_string(&dst).unwrap(), B);
    theme(&a, "Tied", A, 3);
    let plan = plan_sync(&libs);
    assert_eq!(plan.copies.len(), 1);
    theme(&b, "tied", B, 2);
    assert_eq!(run_sync(&plan, &libs, &bin).errors.len(), 1);
    theme(&b, "tied", "bad", 2);
    let plan = plan_sync(&libs);
    assert!(plan.copies.is_empty());
    assert!(plan.conflicts.is_empty());
    assert_eq!(plan.errors.len(), 1);
    assert_eq!(run_sync(&plan, &libs, &bin).errors, plan.errors);
    assert_eq!(fs::read_to_string(&dst).unwrap(), "bad");
}

#[test]
fn cache_follows_a_new_stamp_and_does_not_mask_a_broken_file() {
    let dir = tempfile::tempdir().unwrap();
    let lib = Library::new(dir.path());
    theme(dir.path(), "Coast", A, 1);
    assert_eq!(lib.find("Coast").unwrap().author.as_deref(), Some("M"));
    theme(dir.path(), "Coast", &A.replace('M', "N"), 2);
    assert_eq!(lib.find("Coast").unwrap().author.as_deref(), Some("N"));
    theme(dir.path(), "Coast", "broken", 3);
    assert!(lib.find("Coast").is_none());
}

#[test]
fn a_damaged_backup_cannot_replace_a_theme() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let lib = Library::new(root);
    let original = theme(root, "One", A, 1);
    let replacement = theme(&root.join("from"), "One", B, 2);
    let report = lib.import(&[replacement], true);
    let item = &report.backups[0];
    fs::write(&item.backup, "broken").unwrap();
    assert!(lib.bin().restore(item).is_err());
    assert_eq!(fs::read_to_string(original).unwrap(), B);
}

#[test]
fn bin_keeps_two_hundred_backups() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("undo");
    let bin = Bin::new(&folder);
    let lib = Library::new(temp.path());
    for _ in 0..201 {
        theme(temp.path(), "Again", A, 1);
        lib.delete("Again", &bin).unwrap();
    }
    assert_eq!(fs::read_dir(folder).unwrap().count(), 200);
}
