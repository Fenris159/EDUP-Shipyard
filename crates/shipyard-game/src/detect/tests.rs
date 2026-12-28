use super::*;
use serde_json::json;

fn put(path: &Path, data: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn game(root: &Path) -> PathBuf {
    let leaf = root.join("Products/elite-odyssey-64");
    put(&leaf.join(GAME), "");
    leaf
}

#[test]
fn windows_launchers_share_one_user_and_skip_removed_epic_records() {
    let tmp = tempfile::tempdir().unwrap();
    let home = &real(tmp.path());
    let local = home.join("Local");
    let epic = local.join("com.epicgames.eglv2");
    let steam = home.join("Steam");
    let lib = home.join("Other drive");
    put(
        &steam.join("steamapps/libraryfolders.vdf"),
        format!(r#""0" {{ "path" "{}" }}"#, lib.display()),
    );
    let s = game(&steam_game(&lib));
    put(&s.join("XINPUT9_1_0.dll"), "");
    let frontier = home.join("Uninstall");
    let f = game(&frontier.join("EDLaunch"));
    game(&local.join("Frontier_Developments"));
    let store = home.join("Épic");
    let e = game(&store);
    put(
        &home.join("Epic/EpicGamesLauncher/Data/Manifests/game.item"),
        json!({"InstallLocation":store}).to_string(),
    );
    let removed = home.join("removed");
    game(&removed);
    let active = home.join("active");
    game(&active);
    let row = |id: &str, path: &Path| json!({"installationId":id,"complete":true,"platform":"Windows","dir":path});
    put(
        &epic.join("installations.jsonl"),
        format!(
            "\u{feff}{{\"version\":1}}\r\n{}\n{}\n{}\n",
            row("a", &removed),
            row("b", &active),
            json!({"installationId":"a","deleted":true})
        ),
    );
    let w = Windows {
        local: local.clone(),
        epic: epic.clone(),
        journal: home.join(JOURNAL),
        steam: vec![steam],
        frontier: vec![frontier],
        program_data: home.into(),
    };
    let out = w.find(&BTreeMap::new());
    assert_eq!(out.len(), 5);
    assert!(out.iter().all(
        |i| i.data_folder == local.join("edup-next") && i.journal_folder == home.join(JOURNAL)
    ));
    assert!(
        out.iter()
            .any(|i| i.store == Store::Steam && i.game_folder.as_ref() == Some(&s) && i.has_dll)
    );
    assert!(
        out.iter()
            .any(|i| i.store == Store::Epic && i.game_folder.as_ref() == Some(&e))
    );
    assert!(
        out.iter()
            .any(|i| i.store == Store::Frontier && i.game_folder.as_ref() == Some(&f))
    );
    assert!(
        !out.iter()
            .any(|i| i.game_folder.as_ref().unwrap().starts_with(&removed))
    );
    put(
        &epic.join("installations.jsonl"),
        "{\"version\":1}\n{\"installationId\":\"a\"}\n{",
    );
    assert!(epic_log(&epic).is_none());
}

#[test]
fn steam_uses_each_library_prefix_and_manual_replaces_the_store() {
    let tmp = tempfile::tempdir().unwrap();
    let home = &real(tmp.path());
    for root in [
        ".local/share/Steam",
        ".var/app/com.valvesoftware.Steam/data/Steam",
        "snap/steam/common/.local/share/Steam",
    ] {
        let lib = home.join(root);
        game(&steam_game(&lib));
        fs::create_dir_all(lib.join("steamapps/compatdata/359320/pfx/drive_c/users/steamuser"))
            .unwrap();
    }
    let out = linux::find(home, &BTreeMap::new(), |_| None);
    assert_eq!(out.len(), 3);
    for i in out {
        assert_eq!(i.store, Store::Steam);
        assert!(
            i.data_folder
                .ends_with("359320/pfx/drive_c/users/steamuser/AppData/Local/edup-next")
        );
    }
    let manual = game(&home.join("Élite"));
    let folder = manual.parent().unwrap();
    assert_eq!(check_game_folder(folder).unwrap(), manual);
    assert!(check_game_folder(&home.join("empty")).is_err());
    let out = linux::find(
        home,
        &BTreeMap::from([(Store::Steam, folder.to_owned())]),
        |_| None,
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].game_folder.as_ref(), Some(&manual));
    assert!(!out[0].detected);
}

#[test]
fn heroic_legendary_lutris_bottles_and_plain_wine() {
    let tmp = tempfile::tempdir().unwrap();
    let home = &real(tmp.path());
    let config = home.join(".config");
    let heroic = config.join("heroic");
    for (name, source) in [
        ("hero", heroic.join("legendaryConfig/legendary")),
        ("leg", config.join("legendary")),
    ] {
        let root = home.join(name);
        game(&root);
        put(
            &source.join("installed.json"),
            json!({"game":{"install_path":root}}).to_string(),
        );
        fs::create_dir_all(home.join(format!("{name}-prefix/pfx/drive_c/users/player"))).unwrap();
    }
    put(
        &heroic.join("GamesConfig/game.json"),
        r#"{"game":{"winePrefix":"~/hero-prefix"}}"#,
    );
    put(
        &config.join("legendary/config.ini"),
        "[game]\nwine_prefix = ~/leg-prefix",
    );
    put(
        &config.join("lutris/games/game.yml"),
        "game:\n  prefix: '~/lutris prefix'\n",
    );
    let lutris = home.join("lutris prefix/drive_c");
    game(&lutris.join("Epic/Game"));
    put(
        &lutris.join("ProgramData/Epic/EpicGamesLauncher/Data/Manifests/one.item"),
        json!({"InstallLocation":r"C:\Epic\Game"}).to_string(),
    );
    let bottle = home.join(".var/app/com.usebottles.bottles/data/bottles/bottles/b1/drive_c");
    game(&bottle.join("Program Files/Frontier/EDLaunch"));
    let wine = home.join(".wine/drive_c");
    game(&wine.join("users/player/AppData/Local/Frontier_Developments"));
    game(&wine.join("Program Files/Epic Games/EliteDangerous"));
    let out = linux::find(home, &BTreeMap::new(), |_| None);
    assert_eq!(out.iter().filter(|i| i.store == Store::Epic).count(), 4);
    assert_eq!(out.iter().filter(|i| i.store == Store::Frontier).count(), 2);
    for name in ["hero-prefix", "leg-prefix"] {
        assert!(out.iter().any(|i| i.data_folder.ends_with(format!(
            "{name}/pfx/drive_c/users/player/AppData/Local/edup-next"
        ))));
    }
    assert_eq!(
        out.iter()
            .filter(|i| i
                .journal_folder
                .ends_with(Path::new(".wine/drive_c/users/player").join(JOURNAL)))
            .count(),
        2
    );
}

#[test]
fn a_game_folder_is_listed_once_and_for_one_store() {
    let tmp = tempfile::tempdir().unwrap();
    let home = &real(tmp.path());
    let steam = home.join("Steam");
    let leaf = game(&steam_game(&steam));
    fs::create_dir_all(home.join("Local")).unwrap();
    let mut roots = vec![steam.clone(), home.join("Local/../Steam")];
    if cfg!(windows) {
        roots.push(home.join("sTEAM"));
    }
    let out = Windows {
        local: home.join("Local"),
        epic: home.join("none"),
        journal: home.join(JOURNAL),
        steam: roots,
        frontier: vec![home.join("Local/../Steam/steamapps/common/Elite Dangerous")],
        program_data: home.into(),
    }
    .find(&BTreeMap::new());
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].store, Store::Steam);
    assert_eq!(out[0].game_folder, Some(real(&leaf)));
    // What is not there yet keeps its name below what is.
    assert_eq!(
        real(&home.join("Steam/a/b")),
        real(&steam).join("a").join("b")
    );
}
